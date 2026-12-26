//! Rune owns every visible part of the window, including the live stage.
use rune::{canvas, col, el, row, text, Color, Cursor, Cx, El, LineCap, Pixels, Shape, TextStyle};
use rune::{Drag, Phase, Tx};
use std::collections::BTreeMap;

pub struct State {
    pub command: Option<String>,
    pub model: String,
    pub status: String,
    pub pose: String,
    pub mood: String,
    pub motion: String,
    pub looping: bool,
    pub has_greeting: bool,
    pub has_size: bool,
    pub has_cloth: bool,
    pub greeting: bool,
    pub tab: String,
    pub live: bool,
    pub camera: bool,
    pub clean: bool,
    pub advanced: bool,
    pub control: BTreeMap<String, i32>,
    pub stage: Pixels,
    pub slow: bool,
    pub weights: bool,
    pub sound: String,
    pub bone_name: String,
    pub wave_name: String,
    pub part_name: String,
    pub devices: Vec<String>,
    pub device: usize,
    pub camera_picture: Pixels,
    pub gesture: bool,
    pub shifted: bool,
    pub navigation: Vec<Input>,
    pub spinning: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            command: None,
            model: String::new(),
            status: String::new(),
            pose: "rest".into(),
            mood: "plain".into(),
            motion: "on".into(),
            looping: false,
            has_greeting: false,
            has_size: false,
            has_cloth: false,
            greeting: false,
            tab: "body".into(),
            clean: false,
            advanced: false,
            camera: false,
            live: false,
            control: BTreeMap::new(),
            stage: Pixels::new(),
            slow: false,
            weights: false,
            sound: "AA".into(),
            bone_name: String::new(),
            wave_name: String::new(),
            part_name: String::new(),
            devices: Vec::new(),
            device: 0,
            camera_picture: Pixels::new(),
            gesture: false,
            shifted: false,
            navigation: Vec::new(),
            spinning: false,
        }
    }
}

pub enum Input {
    Orbit(glam::Vec2),
    Pan(glam::Vec2),
    Pick(glam::Vec2),
    Zoom(f32, glam::Vec2),
}
impl State {
    pub fn value(&self, k: &str) -> i32 {
        self.control.get(k).copied().unwrap_or_default()
    }
}
const INK: u32 = 0x19243c;
const SEA: u32 = 0x007680;
const ACCENT: u32 = 0x14bdc1;

/// Single-key commands when a native control owns keyboard focus.
#[cfg(any(windows, test))]
pub fn shortcut(key: &str) -> Option<&'static str> {
    Some(match key {
        "b" | "B" => "blink",
        "f" | "F" => "fit",
        "w" | "W" => "detail-wave",
        "r" | "R" => "reset",
        "p" | "P" => "motion-toggle",
        "l" | "L" => "loop",
        "h" | "H" => "screen",
        "s" | "S" => "spin",
        "1" => "view:front",
        "2" => "view:side",
        "3" => "view:back",
        "4" => "view:portrait",
        _ => return None,
    })
}

fn line(label: impl Into<String>, size: f32, weight: f32, color: u32) -> El {
    text(label.into())
        .font(TextStyle::new(size, weight))
        .color(Color::srgb(color))
}
fn button(action: &'static str, label: &str, primary: bool, active: bool, large: bool) -> El {
    let bg = if primary {
        INK
    } else if active {
        0xe0f8f6
    } else {
        0xffffff
    };
    let fg = if primary {
        0xffffff
    } else if active || action == "open" {
        SEA
    } else {
        INK
    };
    row()
        .key(format!("action-{action}"))
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(if large { 50. } else { 38. })
        .px(if large { 28. } else { 15. })
        .gap(8.)
        .center()
        .radius(if large { 13. } else { 10. })
        .fill(Color::srgb(bg))
        .hover_fill(Color::srgb(if primary { 0x294058 } else { 0xedf5f8 }))
        .press_fill(Color::srgb(if primary { SEA } else { 0xc8eeef }))
        .child(line(label, if large { 16. } else { 14. }, 600., fg))
        .on_press(move |s: &mut State| s.command = Some(action.to_owned()))
}

fn loop_button(active: bool, compact: bool) -> El {
    let fg = if active { 0xffffff } else { SEA };
    let label = if active {
        "Bewegungstest stoppen"
    } else {
        "Bewegungstest starten"
    };
    let arrows = Shape::new()
        .view_box(24., 24.)
        .stroke_svg(
            "M3 11V9a4 4 0 0 1 4-4H20M17 2l3 3-3 3
             M21 13v2a4 4 0 0 1-4 4H4M7 22l-3-3 3-3",
            1.8,
            LineCap::Round,
            Color::srgb(fg),
        )
        .fill_svg(
            if active {
                "M9.5 9.5h5v5h-5Z"
            } else {
                "M10 8.5l5.5 3.5-5.5 3.5Z"
            },
            Color::srgb(fg),
        );
    let button = row()
        .key("action-loop")
        .role("button")
        .label(label)
        .a11y_selected(active)
        .shortcut_hint("L")
        .help(format!("{label} · L"))
        .focusable(true)
        .focus_ring(2., 2., Color::srgb(SEA))
        .cursor(Cursor::Pointer)
        .h(38.)
        .px(if compact { 10. } else { 12. })
        .gap(7.)
        .center()
        .radius(10.)
        .fill(Color::srgb(if active { SEA } else { 0xe7f8f8 }))
        .hover_fill(Color::srgb(if active { 0x005e69 } else { 0xcff3f3 }))
        .press_offset(0., 1.)
        .child(canvas(arrows).size(19., 19.).a11y_hidden())
        .child(line(
            if compact { "Test" } else { "Bewegungstest" },
            14.,
            600.,
            fg,
        ))
        .on_press(|s: &mut State| s.command = Some("loop".into()));
    if compact {
        return button;
    }
    let keycap = el()
        .size(18., 19.)
        .radius(4.)
        .border(1., Color::srgb(if active { 0x68b4b8 } else { 0x9bd9dc }))
        .center()
        .child(line("L", 11., 600., fg))
        .a11y_hidden();
    button.child(keycap)
}

fn header(s: &State, width: f32) -> El {
    let left = row().center_y().gap(10.).child(crate::brand::logo()).child(
        row()
            .center_y()
            .gap(4.)
            .child(line("NyaTuber", 20., 730., INK))
            .child(line("Studio", 20., 440., 0x52617a)),
    );
    let mut bar = row()
        .key("mast")
        .w_full()
        .h(64.)
        .px(22.)
        .center_y()
        .gap(8.)
        .fill(Color::WHITE)
        .child(left);
    if s.model.is_empty() {
        bar = bar.child(el().grow(1.)).child(line(
            concat!("v", env!("CARGO_PKG_VERSION")),
            13.,
            530.,
            0x64768a,
        ));
    } else {
        bar = bar
            .child(el().w(9.))
            .child(el().size(1., 23.).fill(Color::srgb(0xdce6ec)))
            .child(
                line(&s.model, 14., 520., 0x51637a)
                    .grow(1.)
                    .shrink()
                    .truncate(),
            )
            .child(button("open", "Öffnen", false, false, false))
            .child(loop_button(s.looping, width < 1024.))
            .child(button(
                "camera",
                if s.live { "Kamera · Live" } else { "Kamera" },
                false,
                s.camera,
                false,
            ))
            .child(button("reset", "Zurücksetzen", false, false, false))
            .child(button("save", "PNG speichern", true, false, false));
    }
    bar
}
fn welcome(s: &State) -> El {
    col()
        .key("welcome")
        .grow(1.)
        .w_full()
        .center()
        .gap(10.)
        .fill(Color::srgb(0xf3f8fc))
        .child(el().grow(1.))
        .child(crate::brand::mascot().key("cat"))
        .child(line("Dein Modell auf der Bühne", 35., 710., INK))
        .child(line(
            "Zieh eine .nyatube-Datei hierher oder öffne sie vom Computer.",
            16.,
            440.,
            0x4c6078,
        ))
        .child(el().h(8.))
        .child(button("open", "Modell öffnen", true, false, true))
        .child(line(&s.status, 14., 550., SEA).h(32.).w(730.).truncate())
        .child(el().grow(1.))
        .child(
            row()
                .center()
                .gap(8.)
                .child(el().size(7., 7.).radius(4.).fill(Color::srgb(ACCENT)))
                .child(line(
                    "Deine Dateien bleiben auf diesem Computer.",
                    13.,
                    480.,
                    0x65788f,
                )),
        )
        .child(el().h(16.))
}

fn camera_card(s: &State) -> El {
    let name = s
        .devices
        .get(s.device)
        .map_or("Keine Kamera verfügbar", String::as_str);
    let picker = row()
        .w_full()
        .h(38.)
        .center_y()
        .child(button("cam-prev", "‹", false, false, false))
        .child(line(name, 13., 550., INK).grow(1.).shrink().truncate())
        .child(button("cam-next", "›", false, false, false));
    let frame = el()
        .size(244., 154.)
        .radius(10.)
        .center()
        .fill(Color::srgb(0xe9f1f7));
    let frame = if s.live {
        frame.pixels(&s.camera_picture)
    } else {
        frame.child(line("Vorschau aus", 13., 520., 0x5d7189))
    };
    col()
        .w(272.)
        .padding(14.)
        .gap(7.)
        .radius(14.)
        .fill(Color::WHITE)
        .shadow(3., 16., Color::srgba(0x10294324))
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(line("Kamera", 16., 650., INK))
                .child(button("camera-close", "Schließen", false, false, false)),
        )
        .child(frame)
        .child(picker)
        .child(
            row()
                .w_full()
                .justify_between()
                .child(button(
                    "cam-power",
                    if s.live { "Stoppen" } else { "Starten" },
                    true,
                    false,
                    false,
                ))
                .child(button("cam-refresh", "Aktualisieren", false, false, false)),
        )
        .child(button(
            "gesture",
            if s.gesture {
                "Bewegungsimpulse an"
            } else {
                "Auf Bewegung reagieren"
            },
            false,
            s.gesture,
            false,
        ))
        .child(line("Nur lokal  ·  ohne Mikrofon", 12., 500., 0x64768a))
        .absolute(16., 16.)
}
fn viewport(s: &State, width: f32, height: f32) -> El {
    let mut stage = col()
        .key("stage")
        .w_full()
        .h(if s.clean { height } else { height - 62. })
        .cursor(Cursor::Grab)
        .pixels(&s.stage)
        .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| {
            use glam::Vec2;
            if d.cancelled() {
                return;
            }
            let pos = Vec2::new(d.x, d.y);
            match d.phase {
                Phase::Down => d.data_xy = pos.to_array(),
                Phase::Move => {
                    let delta = pos - Vec2::from_array(d.data_xy);
                    d.data_xy = pos.to_array();
                    s.navigation.push(if s.shifted {
                        Input::Pan(delta)
                    } else {
                        Input::Orbit(delta)
                    });
                }
                Phase::Up if d.dx.hypot(d.dy) < 3. => {
                    if d.clicks == 2 {
                        s.command = Some("fit".into())
                    } else {
                        s.navigation.push(Input::Pick(pos))
                    }
                }
                _ => {}
            }
            tx.instant();
        });
    if s.clean {
        return stage;
    }
    let mut tools = row()
        .center_y()
        .gap(2.)
        .padding(4.)
        .radius(13.)
        .fill(Color::WHITE)
        .shadow(2., 10., Color::srgba(0x24374517));
    for (cmd, label, active) in [
        ("view:front", "Vorne", false),
        ("view:portrait", "Porträt", false),
        ("view:low", "Tief", false),
        ("spin", "Drehen", s.spinning),
        ("fit", "Einpassen", false),
        ("screen", "Ansicht", false),
    ] {
        if width < 680. && cmd == "view:front" {
            continue;
        }
        tools = tools.child(button(cmd, label, false, active, false));
    }

    if s.camera {
        stage = stage.child(camera_card(s));
    }
    if !s.status.is_empty() {
        stage = stage.child(
            el().padding(9.)
                .radius(8.)
                .fill(Color::WHITE)
                .child(line(&s.status, 13., 550., SEA).w(width - 60.).truncate())
                .absolute(14., height - 105.),
        );
    }
    col().key("viewport").grow(1.).h_full().child(stage).child(
        row()
            .w_full()
            .h(62.)
            .center()
            .fill(Color::srgb(0xf2f7fc))
            .child(tools),
    )
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    let root = col()
        .key("studio")
        .w_full()
        .h_full()
        .fill(Color::srgb(0xeff4fa));
    if s.clean {
        return root.child(viewport(s, w, h));
    }
    let root = root.child(header(s, w));
    if s.model.is_empty() {
        return root.child(welcome(s));
    }
    root.child(
        row()
            .key("workspace")
            .w_full()
            .grow(1.)
            .shrink()
            .child(viewport(s, w - 328., h - 64.))
            .child(
                col()
                    .key("controls")
                    .w(328.)
                    .h_full()
                    .fill(Color::WHITE)
                    .child(crate::panel::panel(s)),
            ),
    )
}
#[cfg(feature = "preview")]
pub fn preview() {
    fn inspector(s: &mut State) {
        use nyatuber_studio::{load, render::Frame, scene::Scene};
        let Some(path) = std::env::var_os("NYA_PREVIEW") else {
            return;
        };
        let model = load(path.as_ref()).expect("preview model");
        s.model = model.name;
        let mut studio = crate::controller::Studio::new(Scene::read(&model.glb).unwrap(), s);
        studio.command(s, "tab:jiggle");
        if let Ok(actions) = std::env::var("NYA_CONTROLS") {
            for cmd in actions.split(',') {
                studio.command(s, cmd);
            }
        }
        studio.tick(s, if s.greeting { 6.25 } else { 0.28 });
        s.stage.set(
            852,
            654,
            studio.draw(Frame {
                width: 852,
                height: 654,
                preview: false,
                aa: true,
                transparent: false,
            }),
        );
    }
    rune::run(rune::AppSpec::<State> {
        scenes: &[("studio", inspector)],
        ..rune::AppSpec::new("NyaTuber Studio", (1180., 780.), State::default, view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn movement_test_is_independent_of_motion_and_camera() {
        assert_eq!(shortcut("l"), Some("loop"));
        assert_eq!(shortcut("L"), Some("loop"));
        assert_eq!(shortcut("p"), Some("motion-toggle"));
        assert_eq!(shortcut("loop"), None);
        assert_eq!(shortcut("w"), Some("detail-wave"));
        assert!(!State::default().looping);
    }

    #[test]
    fn loop_toolbar_fits_with_live_camera_and_long_name() {
        for width in [896., 1023., 1024., 1220.] {
            let mut s = State {
                model: "Langes Modell mit sehr vielen Buchstaben ".repeat(3),
                ..State::default()
            };
            s.looping = true;
            s.live = true;
            s.camera = true;
            let mut ui = Runtime::new(
                s,
                view,
                (width, 590.),
                Env {
                    system_dark: false,
                    scale: 1.25,
                },
            );
            ui.frame(0.);
            let mut last = 0.;
            for key in [
                "action-open",
                "action-loop",
                "action-camera",
                "action-reset",
                "action-save",
            ] {
                let ([x, y, w, h], _) = ui.presented(key).unwrap();
                assert!(
                    x >= last && y > 0. && w >= 38. && x + w <= width && y + h < 64.,
                    "{key} did not fit at {width} pt: {x} {y} {w} {h}"
                );
                if key == "action-loop" {
                    assert_eq!(w < 100., width < 1024.);
                }
                last = x + w;
            }
            let (x, y) = ui.find("action-loop").unwrap();
            ui.pointer_down(x, y);
            ui.pointer_up(x, y);
            ui.frame(1. / 60.);
            assert_eq!(ui.state.command.take().as_deref(), shortcut("L"));
            // The renderer owns the actual playback state until it replies.
            assert!(ui.state.looping);
            ui.state.looping = false;
            assert!(!ui.state.looping);
        }
    }

    #[test]
    fn native_controls_respond_at_window_sizes() {
        for (width, height) in [(896., 590.), (1220., 830.), (1600., 1000.)] {
            for loaded in [false, true] {
                let mut s = State::default();
                if loaded {
                    s.model = "AOI".into()
                }
                let mut ui = Runtime::new(
                    s,
                    view,
                    (width, height),
                    Env {
                        system_dark: false,
                        scale: 1.,
                    },
                );
                ui.frame(0.);
                let mut click = |key: &str, expected: &str| {
                    let (x, y) = ui.find(key).unwrap_or_else(|| panic!("missing {key}"));
                    assert!(
                        x > 0. && y > 0. && x < width && y < height,
                        "{key} outside {width} x {height}"
                    );
                    ui.pointer_down(x, y);
                    ui.pointer_up(x, y);
                    ui.frame(1. / 60.);
                    assert_eq!(ui.state.command.take().as_deref(), Some(expected), "{key}");
                };
                click("action-open", "open");
                if loaded {
                    click("action-loop", "loop");
                    click("action-camera", "camera");
                    click("action-save", "save");
                    click("pose:wave", "pose:wave");
                    click("blink", "blink");
                    click("details", "details");
                    let (r, _) = ui.presented("viewport").unwrap();
                    assert_eq!(r, [0., 64., width - 328., height - 64.]);
                } else {
                    assert!(ui.find("action-loop").is_none());
                }
            }
        }
    }
}
