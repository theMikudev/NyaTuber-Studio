//! Single-window native host. All model reads and exports are local.
use crate::{
    camera::Camera,
    controller::Studio,
    host::Host,
    ui::{shortcut, Input, State},
};
use glam::Vec2;
use nyatuber_studio::{
    load,
    render::{write_png, Frame},
    scene::Scene,
};
use rfd::FileDialog;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{ElementState, Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    keyboard::Key,
    platform::windows::WindowBuilderExtWindows,
    window::{Window, WindowBuilder},
};

enum Action {
    Open(Option<PathBuf>),
    Loaded(Result<(String, Scene), String>),
    Saved(Result<(), String>),
}

struct Desktop {
    host: Host,
    window: Window,
    camera: Camera,
    studio: Option<Studio>,
    size: Vec2,
    last: Instant,
    load_pending: bool,
    save_pending: bool,
    status_until: Option<Instant>,
    detail: f32,
}
impl Desktop {
    fn note(&mut self, note: impl Into<String>) {
        self.host.state_mut().status = note.into();
        self.status_until = Some(Instant::now() + Duration::from_secs(5));
    }
    fn stop(&mut self) {
        self.camera.stop();
        let s = self.host.state_mut();
        s.live = false;
        s.camera_picture = rune::Pixels::new();
    }
    fn camera(&mut self, cmd: &str) {
        if cmd == "gesture" {
            let s = self.host.state_mut();
            s.gesture = !s.gesture;
            self.camera.set_gesture(s.gesture);
            return;
        }
        let start = cmd == "cam-power" && !self.host.state().live;
        self.stop();
        let s = self.host.state_mut();
        match cmd {
            "camera-close" => s.camera = false,
            "camera" | "cam-refresh" => {
                s.camera = cmd == "cam-refresh" || !s.camera;
                if s.camera {
                    s.devices = self.camera.devices();
                    s.device = 0;
                }
            }
            "cam-prev" | "cam-next" => {
                let n = s.devices.len().max(1);
                s.device = (s.device + if cmd == "cam-prev" { n - 1 } else { 1 }) % n;
            }
            _ if start => {
                self.camera.set_gesture(s.gesture);
                match self.camera.start(s.device) {
                    Ok(()) => s.live = true,
                    Err(e) => self.note(e),
                }
            }
            _ => {}
        }
    }
    fn tick(&mut self) {
        if !self.host.visible() {
            self.last = Instant::now();
            return;
        }
        if self.status_until.is_some_and(|t| t <= Instant::now()) {
            self.status_until = None;
            self.host.state_mut().status.clear();
        }
        if self.host.state().live {
            match self.camera.poll() {
                Ok(Some(f)) => {
                    self.host
                        .state()
                        .camera_picture
                        .set(f.width, f.height, f.rgba);
                    self.host.request_redraw();
                    if self.host.state().gesture {
                        if let Some(studio) = self.studio.as_mut() {
                            studio.motion.gesture(f.gesture.0, f.gesture.1);
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    self.stop();
                    self.note(e);
                }
            }
        }
        let Some(studio) = self.studio.as_mut() else {
            return;
        };
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32();
        if dt < 0.015 && !studio.dirty && self.host.state().navigation.is_empty() {
            return;
        }
        self.last = now;
        let scale = self.window.scale_factor();
        let dims = self.window.inner_size().to_logical::<f32>(scale);
        let mut size = Vec2::new(dims.width, dims.height);
        if !self.host.state().clean {
            size -= Vec2::new(328., 126.);
        }
        size = size.max(Vec2::ONE);
        studio.dirty |= size != self.size;
        self.size = size;
        if !self.host.state().navigation.is_empty() {
            let s = self.host.state_mut();
            for action in std::mem::take(&mut s.navigation) {
                match action {
                    Input::Pan(d) => {
                        studio.view.pan(d, size);
                        studio.motion.gesture(d.x / 115., d.y / 95.);
                    }
                    Input::Orbit(d) => {
                        studio.view.orbit(d);
                        studio.motion.gesture(d.x * 0.0137, d.y * 0.00945);
                    }
                    Input::Zoom(f, p) => studio.view.magnify(f, p, size),
                    Input::Pick(p) => {
                        if let Some(i) = studio.view.pick(&studio.scene.rig, p, size) {
                            studio.choose(s, i);
                        }
                    }
                }
            }
            studio.dirty = true;
        }
        if self.host.state().spinning != studio.view.spin {
            self.host.state_mut().spinning = studio.view.spin;
        }
        studio.tick(self.host.state(), dt.min(0.18));
        if !studio.dirty {
            return;
        }
        let moving = studio.motion.active() || studio.view.spin;
        let reduced = moving && studio.view.zoom < 1.65 && studio.view.guides.is_none();
        let budget = if moving { 1220. * self.detail } else { 1720. };
        let pixels = (size * (scale as f32).min(budget / size.max_element()))
            .round()
            .max(Vec2::ONE);
        let frame = Frame {
            width: pixels.x as usize,
            height: pixels.y as usize,
            transparent: false,
            preview: reduced,
            aa: !moving,
        };
        let image = studio.draw(frame);
        self.host
            .state()
            .stage
            .set(frame.width as u32, frame.height as u32, image);
        self.host.request_redraw();
        if moving {
            let cost = now.elapsed().as_secs_f32();
            self.detail = (self.detail
                + if cost > 0.033 {
                    -0.025
                } else if cost < 0.017 {
                    0.01
                } else {
                    0.
                })
            .clamp(0.64, 1.);
        }
    }
}

pub fn run(initial: Option<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoopBuilder::<Action>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("NyaTuber Studio")
        .with_drag_and_drop(true)
        .with_window_icon(tao::window::Icon::from_rgba(crate::brand::icon(), 64, 64).ok())
        .with_inner_size(LogicalSize::new(1220., 830.))
        .with_min_inner_size(LogicalSize::new(896., 590.))
        .build(&event_loop)?;
    let host = Host::new(&window, State::default())?;
    let mut app = Desktop {
        host,
        window,
        camera: Camera::default(),
        studio: None,
        size: Vec2::ONE,
        last: Instant::now(),
        load_pending: false,
        save_pending: false,
        status_until: None,
        detail: 1.,
    };
    let proxy = event_loop.create_proxy();
    if let Some(path) = initial {
        let _ = proxy.send_event(Action::Open(Some(path)));
    }
    let mut ctrl = false;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(8));
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                app.stop();
                *flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event, .. } => {
                app.host.event(&app.window, &event);
                match event {
                    WindowEvent::DroppedFile(path) => {
                        let _ = proxy.send_event(Action::Open(Some(path)));
                    }
                    WindowEvent::ModifiersChanged(m) => ctrl = m.control_key(),
                    WindowEvent::Focused(false) => ctrl = false,
                    WindowEvent::KeyboardInput {
                        event,
                        is_synthetic: false,
                        ..
                    } if event.state == ElementState::Pressed && !event.repeat => {
                        let command = match event.logical_key {
                            Key::Character("o" | "O") if ctrl => Some("open"),
                            Key::Escape => Some("escape"),
                            Key::Character(k) if !ctrl => shortcut(k),
                            _ => None,
                        };
                        if let Some(cmd) = command {
                            app.host.state_mut().command = Some(cmd.into());
                        }
                    }
                    WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                        if let Some(studio) = app.studio.as_mut() {
                            studio.dirty = true;
                        }
                    }
                    _ => {}
                }
            }
            Event::RedrawRequested(_) => app.host.request_redraw(),
            Event::MainEventsCleared => {
                app.tick();
                let Some(cmd) = app.host.frame() else { return };
                match cmd.as_str() {
                    "open" => {
                        let _ = proxy.send_event(Action::Open(None));
                    }
                    _ if app.studio.is_none() => {}
                    "save" if !app.save_pending => {
                        let Some(path) = FileDialog::new()
                            .add_filter("PNG", &["png"])
                            .set_file_name("NyaTuber.png")
                            .save_file()
                        else {
                            return;
                        };
                        let size = (app.size * (2400. / app.size.max_element()))
                            .round()
                            .max(Vec2::ONE);
                        let frame = Frame {
                            width: size.x as usize,
                            height: size.y as usize,
                            preview: false,
                            transparent: true,
                            aa: true,
                        };
                        let rgba = app.studio.as_mut().unwrap().draw(frame);
                        app.save_pending = true;
                        let send = proxy.clone();
                        std::thread::spawn(move || {
                            let _ = send.send_event(Action::Saved(write_png(
                                &path,
                                size.x as u32,
                                size.y as u32,
                                &rgba,
                            )));
                        });
                    }
                    "camera" | "camera-close" | "gesture" | "cam-prev" | "cam-next"
                    | "cam-refresh" | "cam-power" => app.camera(&cmd),
                    "escape" => {
                        app.camera("camera-close");
                        let s = app.host.state_mut();
                        s.clean = false;
                        s.advanced = false;
                        app.studio.as_mut().unwrap().dirty = true;
                    }
                    _ => {
                        if cmd == "screen" {
                            app.camera("camera-close");
                        }
                        app.studio
                            .as_mut()
                            .unwrap()
                            .command(app.host.state_mut(), &cmd);
                    }
                }
            }
            Event::UserEvent(Action::Open(path)) if !app.load_pending => {
                let Some(path) = path.or_else(|| {
                    FileDialog::new()
                        .add_filter("NyaTube", &["nyatube"])
                        .pick_file()
                }) else {
                    return;
                };
                app.note("Modell wird geladen …");
                app.load_pending = true;
                let send = proxy.clone();
                std::thread::spawn(move || {
                    let data =
                        load(&path).and_then(|model| Ok((model.name, Scene::read(&model.glb)?)));
                    let _ = send.send_event(Action::Loaded(data));
                });
            }
            Event::UserEvent(Action::Loaded(data)) => {
                app.load_pending = false;
                match data {
                    Ok((name, scene)) => {
                        app.stop();
                        app.window.set_title(&format!("{name}  ·  NyaTuber Studio"));
                        let s = app.host.state_mut();
                        *s = State {
                            model: name,
                            ..State::default()
                        };
                        app.studio = Some(Studio::new(scene, s));
                        app.last = Instant::now();
                    }
                    Err(e) => app.note(e),
                }
            }
            Event::UserEvent(Action::Saved(result)) => {
                app.save_pending = false;
                app.note(result.err().unwrap_or_else(|| "PNG gespeichert".into()));
            }
            _ => {}
        }
    })
}
