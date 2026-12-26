//! Native frame, file dialogs, and an in-process, origin-isolated resource handler.
//! The renderer never receives a filesystem path or a general read/write channel.
use nyatuber_studio::{load, Model};
use rfd::FileDialog;
use std::{borrow::Cow, cell::RefCell, path::PathBuf, rc::Rc};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{
    http::{Request, Response},
    DragDropEvent, NewWindowResponse, WebContext, WebViewBuilder, WebViewBuilderExtWindows,
};

enum Action {
    Open(Option<PathBuf>),
    Loaded(Result<Model, String>),
    Snapshot(Vec<u8>),
}

type Bytes = Cow<'static, [u8]>;
fn reply(status: u16, mime: &str, data: impl Into<Bytes>) -> Response<Bytes> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header(
            "Permissions-Policy",
            "camera=(self), microphone=(), geolocation=()",
        )
        .body(data.into())
        .unwrap()
}
fn asset(
    request: Request<Vec<u8>>,
    model: Option<&Model>,
    save: impl FnOnce(Vec<u8>),
) -> Response<Bytes> {
    match (request.method().as_str(), request.uri().path()) {
        ("GET", "/") => reply(
            200,
            "text/html; charset=utf-8",
            &include_bytes!("../dist/index.html")[..],
        ),
        ("GET", "/studio.js") => reply(
            200,
            "application/javascript; charset=utf-8",
            &include_bytes!("../dist/studio.js")[..],
        ),
        ("GET", "/studio.css") => reply(
            200,
            "text/css; charset=utf-8",
            &include_bytes!("../dist/studio.css")[..],
        ),
        ("GET", "/session.json") => reply(
            200,
            "application/json",
            serde_json::json!({"name":model.map(|m|&m.name)})
                .to_string()
                .into_bytes(),
        ),
        ("GET", "/avatar.glb") if model.is_some() => {
            reply(200, "model/gltf-binary", model.unwrap().glb.clone())
        }
        ("POST", "/snapshot.png")
            if model.is_some()
                && request.body().len() <= 32 * 1024 * 1024
                && request.body().starts_with(b"\x89PNG\r\n\x1a\n") =>
        {
            save(request.into_body());
            reply(202, "text/plain", Vec::new())
        }
        _ => reply(404, "text/plain", Vec::new()),
    }
}

fn origin(url: &str) -> bool {
    matches!(url, "https://nya.localhost/" | "nya://localhost/")
}

pub fn run(initial: Option<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoopBuilder::<Action>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("NyaTuber Studio")
        .with_window_icon(
            tao::window::Icon::from_rgba(include_bytes!("../dist/icon.rgba").to_vec(), 64, 64).ok(),
        )
        .with_inner_size(LogicalSize::new(1220., 830.))
        .with_min_inner_size(LogicalSize::new(896., 590.))
        .build(&event_loop)?;
    // If the EXE received a dropped file from Explorer, load it before
    // constructing WebView2. Reloading a still-blank tab can lose this event.
    let first = initial.and_then(|path| match load(&path) {
        Ok(model) => {
            window.set_title(&format!("{}  ·  NyaTuber Studio", model.name));
            Some(model)
        }
        Err(err) => {
            super::message(&err, true);
            None
        }
    });
    let model = Rc::new(RefCell::new(first));
    let active = model.clone();
    let open = event_loop.create_proxy();
    let dropper = event_loop.create_proxy();
    let save = event_loop.create_proxy();
    let proxy = event_loop.create_proxy();
    // Keep WebView cache off the portable drive even in a read-only folder.
    let mut context = WebContext::new(Some(
        std::env::temp_dir().join("NyaTuberStudio").join("WebView2"),
    ));
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_https_scheme(true)
        .with_devtools(false)
        .with_background_color((246, 249, 253, 255))
        .with_navigation_handler(|s| origin(&s))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_custom_protocol("nya".into(), move |_, req| {
            asset(req, active.borrow().as_ref(), |png| {
                let _ = save.send_event(Action::Snapshot(png));
            })
        })
        .with_ipc_handler(move |message| {
            if origin(&message.uri().to_string()) && message.body() == "open" {
                let _ = open.send_event(Action::Open(None));
            }
        })
        .with_drag_drop_handler(move |event| {
            if let DragDropEvent::Drop { paths, .. } = event {
                if let Some(path) = paths.into_iter().next() {
                    let _ = dropper.send_event(Action::Open(Some(path)));
                }
            }
            true
        })
        .with_url("nya://localhost/")
        .build(&window)?;
    let mut pending = false;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let signal = |kind: &str, note: &str| {
            // No content from the model is ever evaluated as script.
            let payload = serde_json::json!({"kind":kind,"note":note});
            let _ = view.evaluate_script(&format!("window.nyaStatus?.({payload})"));
        };
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *flow = ControlFlow::Exit,
            Event::UserEvent(Action::Open(path)) if !pending => {
                let Some(path) = path.or_else(|| {
                    FileDialog::new()
                        .set_parent(&window)
                        .set_title("NyaTube-Modell öffnen")
                        .add_filter("NyaTube", &["nyatube"])
                        .pick_file()
                }) else {
                    return;
                };
                pending = true;
                signal("loading", "Modell wird geprüft …");
                let worker = proxy.clone();
                std::thread::spawn(move || {
                    let _ = worker.send_event(Action::Loaded(load(&path)));
                });
            }
            Event::UserEvent(Action::Loaded(result)) => {
                pending = false;
                match result {
                    Ok(next) => {
                        window.set_title(&format!("{}  ·  NyaTuber Studio", next.name));
                        *model.borrow_mut() = Some(next);
                        if let Err(e) = view.reload() {
                            signal("error", &e.to_string())
                        }
                    }
                    Err(e) => {
                        signal("error", &e);
                    }
                }
            }
            Event::UserEvent(Action::Snapshot(bytes)) => {
                if let Some(path) = FileDialog::new()
                    .set_parent(&window)
                    .set_title("Freigestelltes PNG speichern")
                    .set_file_name("NyaTuber.png")
                    .add_filter("PNG", &["png"])
                    .save_file()
                {
                    if !path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
                    {
                        signal("error", "Bitte einen Dateinamen mit .png wählen.");
                    } else {
                        match std::fs::write(path, bytes) {
                            Ok(()) => signal("saved", "PNG gespeichert"),
                            Err(e) => signal("error", &e.to_string()),
                        }
                    }
                }
            }
            _ => (),
        }
    })
}
