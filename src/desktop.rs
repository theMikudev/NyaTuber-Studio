//! Native frame, file dialogs, and an in-process, origin-isolated resource handler.
//! The renderer never receives a filesystem path or a general read/write channel.
use crate::{host::Host, ui::State};
use nyatuber_studio::{load, Model};
use rfd::FileDialog;
use std::time::{Duration, Instant};
use std::{borrow::Cow, cell::RefCell, path::PathBuf, rc::Rc};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use tao::{
    event::{ElementState, MouseButton},
    keyboard::Key,
    platform::windows::WindowBuilderExtWindows,
};
use wry::{
    http::{Request, Response},
    DragDropEvent, NewWindowResponse, WebContext, WebViewBuilder, WebViewBuilderExtWindows,
};

enum Action {
    Open(Option<PathBuf>),
    Loaded(Result<Model, String>),
    Snapshot(Vec<u8>),
    Sync(serde_json::Value),
    Failed,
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
    native: bool,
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
        ("GET", "/notices.txt") => reply(
            200,
            "text/plain; charset=utf-8",
            &include_bytes!("../docs/THIRD_PARTY.txt")[..],
        ),
        ("GET", "/session.json") => reply(
            200,
            "application/json",
            serde_json::json!({"name":model.map(|m|&m.name),"native":native})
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

// Rust drops struct fields in declaration order. The handles that borrow the
// native HWND are deliberately released before the parent window.
struct Desktop {
    web: wry::WebView,
    host: Option<Host>,
    window: tao::window::Window,
}
impl Desktop {
    fn layout(&self) {
        if let Some(host) = self.host.as_ref() {
            let _ = self.web.set_bounds(host.bounds(&self.window));
        }
    }
    fn drive(&self, cmd: &str) {
        let command = serde_json::json!(cmd);
        let _ = self
            .web
            .evaluate_script(&format!("window.nyaDrive?.({command})"));
    }
    fn notify(&mut self, kind: &str, note: &str) {
        if let Some(host) = self.host.as_mut() {
            host.state_mut().status = note.to_owned();
        }
        let payload = serde_json::json!({"kind":kind,"note":note});
        let _ = self
            .web
            .evaluate_script(&format!("window.nyaStatus?.({payload})"));
    }
}

pub fn run(initial: Option<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoopBuilder::<Action>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("NyaTuber Studio")
        .with_drag_and_drop(true)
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
    let mut state = State::default();
    if let Some(ref item) = first {
        state.model = item.name.clone();
        state.status = "Modell wird geladen …".into();
    }
    // A machine without a usable native GPU surface can still use the
    // standalone controls bundled with the WebGL renderer.
    let mut host = match Host::new(&window, state) {
        Ok(mut ui) => {
            ui.frame();
            Some(ui)
        }
        Err(_) => {
            window.set_title("NyaTuber Studio · Kompatibilitätsmodus");
            None
        }
    };
    let native = host.is_some();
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
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_https_scheme(true)
        .with_devtools(false)
        .with_background_color((246, 249, 253, 255))
        .with_navigation_handler(|s| origin(&s))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_custom_protocol("nya".into(), move |_, req| {
            asset(req, active.borrow().as_ref(), native, |png| {
                let _ = save.send_event(Action::Snapshot(png));
            })
        })
        .with_ipc_handler(move |message| {
            if !origin(&message.uri().to_string()) || message.body().len() > 4096 {
                return;
            }
            let msg = message.body().as_str();
            match msg {
                "open" => {
                    let _ = open.send_event(Action::Open(None));
                }
                "render-error" => {
                    let _ = open.send_event(Action::Failed);
                }
                _ => {
                    if let Some(value) = msg
                        .strip_prefix("sync:")
                        .and_then(|v| serde_json::from_str(v).ok())
                    {
                        let _ = open.send_event(Action::Sync(value));
                    }
                }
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
        .with_url("nya://localhost/");
    let web = if let Some(ref ui) = host {
        let v = builder
            .with_bounds(ui.bounds(&window))
            .with_visible(model.borrow().is_some())
            .build_as_child(&window)?;
        if model.borrow().is_none() {
            let _ = v.set_visible(false);
            let _ = v.focus_parent();
        }
        v
    } else {
        builder.build(&window)?
    };
    let mut app = Desktop {
        web,
        host: host.take(),
        window,
    };
    let mut pending = false;
    let mut ctrl = false;
    event_loop.run(move |event, _, flow| {
        *flow = if native {
            ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16))
        } else {
            ControlFlow::Wait
        };
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *flow = ControlFlow::Exit,
            Event::WindowEvent { event, .. } => {
                if matches!(
                    event,
                    WindowEvent::MouseInput {
                        button: MouseButton::Left,
                        state: ElementState::Pressed,
                        ..
                    }
                ) {
                    let _ = app.web.focus_parent();
                }
                if let Some(host) = app.host.as_mut() {
                    host.event(&app.window, &event)
                }
                match event {
                    WindowEvent::DroppedFile(path) => {
                        let _ = proxy.send_event(Action::Open(Some(path)));
                    }
                    WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                        app.layout()
                    }
                    WindowEvent::ModifiersChanged(m) => ctrl = m.control_key(),
                    WindowEvent::Focused(false) => ctrl = false,
                    WindowEvent::KeyboardInput { event, .. }
                        if event.state == ElementState::Pressed && !event.repeat && native =>
                    {
                        match event.logical_key {
                            Key::Character("o" | "O") if ctrl => {
                                let _ = proxy.send_event(Action::Open(None));
                            }
                            Key::Escape => app.drive("escape"),
                            Key::Character(key) if !ctrl => match key.to_lowercase().as_str() {
                                "b" => app.drive("blink"),
                                "f" => app.drive("fit"),
                                "w" => app.drive("detail-wave"),
                                "r" => app.drive("reset"),
                                "p" => app.drive("motion-toggle"),
                                "h" => app.drive("screen"),
                                "1" => app.drive("view:front"),
                                "2" => app.drive("view:side"),
                                "3" => app.drive("view:back"),
                                "4" => app.drive("view:portrait"),
                                _ => (),
                            },
                            _ => (),
                        }
                    }
                    _ => (),
                }
            }
            Event::RedrawRequested(_) if native => {
                if let Some(host) = app.host.as_mut() {
                    host.request_redraw();
                }
            }
            Event::MainEventsCleared if native => {
                if let Some(action) = app.host.as_mut().and_then(Host::frame) {
                    if action == "open" {
                        let _ = proxy.send_event(Action::Open(None));
                    } else if model.borrow().is_some() {
                        app.drive(&action)
                    }
                }
            }
            Event::UserEvent(Action::Sync(data)) => {
                if let Some(host) = app.host.as_mut() {
                    let state = host.state_mut();
                    let previous = state.clean;
                    state.sync(&data);
                    state.status.clear();
                    if state.clean != previous {
                        app.layout()
                    }
                }
            }
            Event::UserEvent(Action::Failed) => {
                app.notify(
                    "error",
                    "Das Modell konnte nicht gezeichnet werden. Bitte prüfe WebGL 2.",
                );
            }
            Event::UserEvent(Action::Open(path)) if !pending => {
                let Some(path) = path.or_else(|| {
                    FileDialog::new()
                        .set_parent(&app.window)
                        .set_title("NyaTube-Modell öffnen")
                        .add_filter("NyaTube", &["nyatube"])
                        .pick_file()
                }) else {
                    return;
                };
                pending = true;
                app.notify("loading", "Modell wird geprüft …");
                let worker = proxy.clone();
                std::thread::spawn(move || {
                    let _ = worker.send_event(Action::Loaded(load(&path)));
                });
            }
            Event::UserEvent(Action::Loaded(result)) => {
                pending = false;
                match result {
                    Ok(next) => {
                        app.window
                            .set_title(&format!("{}  ·  NyaTuber Studio", next.name));
                        if let Some(host) = app.host.as_mut() {
                            let state = host.state_mut();
                            state.model = next.name.clone();
                            state.clean = false;
                            state.status = "Modell wird geladen …".into();
                        }
                        *model.borrow_mut() = Some(next);
                        app.layout();
                        let _ = app.web.set_visible(true);
                        if let Err(e) = app.web.reload() {
                            app.notify("error", &e.to_string())
                        }
                    }
                    Err(e) => {
                        app.notify("error", &e);
                    }
                }
            }
            Event::UserEvent(Action::Snapshot(bytes)) => {
                if let Some(path) = FileDialog::new()
                    .set_parent(&app.window)
                    .set_title("Freigestelltes PNG speichern")
                    .set_file_name("NyaTuber.png")
                    .add_filter("PNG", &["png"])
                    .save_file()
                {
                    if !path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
                    {
                        app.notify("error", "Bitte einen Dateinamen mit .png wählen.");
                    } else {
                        match std::fs::write(path, bytes) {
                            Ok(()) => app.notify("saved", "PNG gespeichert"),
                            Err(e) => app.notify("error", &e.to_string()),
                        }
                    }
                }
            }
            _ => (),
        }
    })
}
