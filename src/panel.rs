//! Native Rune inspector. Presets, keyboard commands and sliders all send
//! commands to the same controller and display its current values.
use crate::ui::State;
use rune::{
    canvas, col, el, row, text, Align, Color, Cursor, Drag, El, LineCap, Phase, Shape, TextStyle,
    Tx,
};

const WIDTH: f32 = 328.;
const INSET: f32 = 20.;
const INNER: f32 = WIDTH - 2. * INSET;
const RADIUS: f32 = 6.5;
const LENGTH: f32 = INNER - 2. * RADIUS;
const INK: u32 = 0x192238;
const LABEL: u32 = 0x40516c;
const MUTED: u32 = 0x62718a;
const RULE: u32 = 0xdce3ee;
const WASH: u32 = 0xf3f6fa;
const TEAL: u32 = 0x087482;
const CYAN: u32 = 0x09adbc;
const PALE: u32 = 0xe6fafa;
const PINK: u32 = 0xf42e86;
const WAVE: &str = "M2 12H4Q5 12 6 8Q8 1 10 12Q12 23 14 12Q16 3 18 12Q19 16 20 12H22";
const RESET: &str = "M4 5V11H10M4 11A8 8 0 1 1 6 18";
const FIGURE: &str = "M10 4a2 2 0 1 0 4 0a2 2 0 1 0-4 0ZM4 8l8 1.5L20 8M12 10v4M9 21l3-7 3 7";
const FABRIC: &str = "M6 4H18V7H6ZM6 7Q5 14 2 19Q5 17 8 19Q12 22 16 19Q19 17 22 19Q19 14 18 7
                      M10 7L8 16M14 7L16 16";

fn rgb(value: u32) -> Color {
    Color::srgb(value)
}

fn label(value: &str, size: f32, weight: f32, color: u32) -> El {
    text(value.to_owned())
        .font(TextStyle::new(size, weight))
        .color(rgb(color))
}

// Distribute spare height among controls and gaps, keeping a 526 pt layout
// usable without scrolling on short displays.
fn flexible(item: El, min: f32, max: f32) -> El {
    item.grow(max - min).flex_basis(min).min_h(min).max_h(max)
}

fn space(min: f32, max: f32) -> El {
    flexible(el(), min, max)
}

fn action(item: El, command: &'static str, name: &'static str) -> El {
    item.key(command)
        .role("button")
        .label(name)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .focus_ring(2., 2., rgb(TEAL))
        .press_offset(0., 1.)
        .on_press(move |s: &mut State| s.command = Some(command.into()))
}

fn choice(item: El, command: &'static str, name: &'static str, active: bool, fill: u32) -> El {
    action(item, command, name)
        .a11y_selected(active)
        .fill(rgb(if active { PALE } else { fill }))
        .border(
            if active { 1.5 } else { 1. },
            rgb(if active {
                CYAN
            } else if fill == WASH {
                WASH
            } else {
                RULE
            }),
        )
        .hover_border(rgb(CYAN))
        .hover_fill(rgb(0xecfafc))
}

fn symbol(path: &str, color: u32, size: f32) -> El {
    let shape = Shape::new()
        .stroke_svg(path, 1.9, LineCap::Round, rgb(color))
        .view_box(24., 24.);
    canvas(shape).size(size, size).a11y_hidden()
}

// Draw the mascot in the three poses with the same silhouette and highlights
// as the viewport. All artwork is scalable Rune geometry.
fn pose_art(id: &str, active: bool) -> El {
    let ink = rgb(if active { 0x11495b } else { LABEL });
    let hair = "M24 8C18 5 16 11 16 16C16 20 14 24 11 26C17 26 21 22 22 16L23 10Z
                M34 8C40 5 42 11 42 16C42 20 44 24 47 26C41 26 37 22 36 16L35 10Z";
    let arms = match id {
        "wave" => "M24 18L15 22L10 12M34 18L41 31",
        "stage" => "M24 18L14 21L4 18M34 18L44 21L54 18",
        _ => "M24 18L17 31M34 18L41 31",
    };
    let mut shape = Shape::new()
        .fill_svg(hair, rgb(0xbdeff1))
        .stroke_svg(hair, 1.35, LineCap::Round, rgb(0x03a3b0))
        .stroke_svg(
            "M23.7 9a5.3 5.3 0 1 0 10.6 0a5.3 5.3 0 1 0-10.6 0Z
                     M21 32L25.3 23.5L24 17.5Q29 15.5 34 17.5L32.7 23.5L37 32Q29 34.6 21 32Z
                     M26.4 33.4L25.6 44.2M31.6 33.4L32.4 44.2",
            1.85,
            LineCap::Round,
            ink,
        )
        .stroke_svg(arms, 1.95, LineCap::Round, ink);
    if id != "rest" {
        let sparkle = if id == "wave" {
            "M11 7L12 4M7 8L5.5 6M5 12L2 12"
        } else {
            "M47 6V12M44 9H50"
        };
        shape = shape.stroke_svg(sparkle, 2., LineCap::Round, rgb(PINK));
    }
    canvas(shape.view_box(58., 48.))
        .size(45., 37.)
        .a11y_hidden()
}

fn pose_header(s: &State) -> El {
    let title = row()
        .w_full()
        .center_y()
        .child(label("Pose", 17., 650., INK));
    if !s.has_greeting {
        return title.h(22.);
    }
    let active = s.greeting;
    let hint = if active {
        "Pfoten stoppen"
    } else {
        "Pfoten abspielen"
    };
    let color = if active { 0xffffff } else { TEAL };
    let paw = Shape::new().view_box(24., 24.).fill_svg(
        "M5 18C5 15 9 11 12 11C15 11 19 15 19 18C19 23 14 20 12 20C10 20 5 23 5 18Z
         M2 11C1 7 5 6 6.5 10C8 14 3.5 15 2 11Z M6 6C5.5 1 11 1 11 6C11 10 6.5 10 6 6Z
         M22 11C23 7 19 6 17.5 10C16 14 20.5 15 22 11Z M18 6C18.5 1 13 1 13 6C13 10 17.5 10 18 6Z",
        rgb(color),
    );
    let icon = Shape::new().view_box(12., 12.).fill_svg(
        if active {
            "M2 2H10V10H2Z"
        } else {
            "M2 1L11 6L2 11Z"
        },
        rgb(color),
    );
    let button = row()
        .size(100., 26.)
        .radius(8.)
        .center()
        .gap(6.)
        .fill(rgb(if active { TEAL } else { PALE }))
        .hover_fill(rgb(if active { 0x075f6d } else { 0xcff3f5 }))
        .child(canvas(paw).size(16., 16.).a11y_hidden())
        .child(label("Pfoten", 12.5, 600., color))
        .child(canvas(icon).size(11., 11.).a11y_hidden());
    title.h(26.).justify_between().child(
        action(button, "greeting", hint)
            .a11y_selected(active)
            .help(hint),
    )
}

fn poses(s: &State) -> El {
    let mut tiles = row().w_full().gap(9.).role("group").label("Pose wählen");
    for (id, name, cmd) in [
        ("rest", "Neutral", "pose:rest"),
        ("wave", "Winken", "pose:wave"),
        ("stage", "Bühne", "pose:stage"),
    ] {
        let active = !s.greeting && (s.pose == id || (s.pose.is_empty() && id == "rest"));
        let tile = col()
            .grow(1.)
            .h_full()
            .center()
            .gap(2.)
            .radius(11.)
            .child(pose_art(id, active))
            .child(label(name, 12., 600., if active { TEAL } else { LABEL }));
        tiles = tiles.child(choice(tile, cmd, name, active, 0xffffff));
    }
    flexible(tiles, 60., 91.)
}

const MOODS: [(&str, &str, &str, &str); 5] = [
    (
        "plain",
        "Neutral",
        "mood:plain",
        "M11.5 13.5v1.4M20.5 13.5v1.4M12.7 19h6.6",
    ),
    (
        "smile",
        "Lächeln",
        "mood:smile",
        "M11.5 13v1.4M20.5 13v1.4M11 18.5q5 6.5 10 0",
    ),
    (
        "wink",
        "Zwinkern",
        "mood:wink",
        "M11 13v1.5M18 14q2-3 4-.5M11.5 19q4.7 6.2 9.2-.5",
    ),
    (
        "joy",
        "Freude",
        "mood:joy",
        "M9.4 14q2-4 4 0M18.5 14q2-4 4 0M10.6 18a5.4 4.6 0 0 0 10.8 0Z",
    ),
    (
        "wow",
        "Staunen",
        "mood:wow",
        "M11.5 12v1.8M20.5 12v1.8M13 20a3 3.3 0 1 0 6 0a3 3.3 0 1 0-6 0Z",
    ),
];

fn expression(s: &State) -> El {
    let mood = MOODS
        .iter()
        .find(|m| s.mood == m.0)
        .map_or("Angepasst", |m| m.1);
    let eye = Shape::new()
        .view_box(24., 24.)
        .stroke_svg(
            "M2.5 9.5Q12 19.5 21.5 9.5M5.5 12.5L3.3 15M9.8 14l-.8 3M14.2 14l.8 3M18.5 12.5l2.2 2.5",
            1.9,
            LineCap::Round,
            rgb(TEAL),
        )
        .stroke_svg("M17 3V7M15 5H19", 2., LineCap::Round, rgb(PINK));
    let blink = row()
        .size(91., 28.)
        .center()
        .gap(5.)
        .radius(8.)
        .fill(rgb(PALE))
        .hover_fill(rgb(0xd0f5f7))
        .hover_border(rgb(CYAN))
        .border(1., rgb(0x9fe0e5))
        .child(canvas(eye).size(18., 18.).a11y_hidden())
        .child(label("Blinzeln", 12., 600., TEAL));
    row()
        .w_full()
        .h(28.)
        .center_y()
        .gap(8.)
        .child(label("Ausdruck", 17., 650., INK))
        .child(label(if s.greeting { "Im Clip" } else { mood }, 12., 500., MUTED).grow(1.))
        .child(action(blink, "blink", "Blinzeln"))
}

fn moods(s: &State) -> El {
    let mut choices = row()
        .w_full()
        .gap(8.)
        .role("group")
        .label("Ausdruck wählen");
    for (id, name, cmd, path) in MOODS {
        let active = !s.greeting && s.mood == id;
        let ink = rgb(if active { TEAL } else { LABEL });
        let face = Shape::new()
            .view_box(32., 32.)
            .stroke_svg(
                "M4 16a12 12 0 1 0 24 0a12 12 0 1 0-24 0Z",
                1.8,
                LineCap::Round,
                ink,
            )
            .stroke_svg(path, 1.9, LineCap::Round, ink);
        let tile = el()
            .grow(1.)
            .h_full()
            .center()
            .radius(9.)
            .child(canvas(face).size(26., 26.).a11y_hidden());
        choices = choices.child(choice(tile, cmd, name, active, WASH).help(name));
    }
    flexible(choices, 34., 47.)
}

fn tabs(tab: &str) -> El {
    let mut bar = row().w_full().role("tablist").label("Feinsteuerung");
    for (id, name, cmd, path) in [
        ("body", "Körper", "tab:body", FIGURE),
        (
            "face",
            "Gesicht",
            "tab:face",
            "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0ZM9 10v1M15 10v1M8.5 14Q12 19 15.5 14",
        ),
        ("jiggle", "Jiggle", "tab:jiggle", WAVE),
        (
            "rig",
            "Rig",
            "tab:rig",
            "M6.5 6a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0Z
             M3 18a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0Z
             M16 15a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0Z
             M6.2 15.4L8.3 8.6M11 8l5.5 5M8 17.4l8-1.9",
        ),
    ] {
        let active = id == tab;
        let ink = if active { INK } else { MUTED };
        let item = row()
            .grow(1.)
            .h_full()
            .center()
            .gap(4.)
            .hover_fill(rgb(WASH))
            .border_sides(
                [0., 0., if active { 3. } else { 1. }, 0.],
                rgb(if active { CYAN } else { RULE }),
            )
            .child(symbol(path, ink, 15.))
            .child(label(name, 12.5, if active { 650. } else { 550. }, ink));
        bar = bar.child(action(item, cmd, name).role("tab").a11y_selected(active));
    }
    flexible(bar, 36., 46.)
}

fn motion(s: &State) -> El {
    let mut group = row()
        .size(148., 32.)
        .padding(3.)
        .radius(9.)
        .fill(rgb(WASH))
        .role("group")
        .label("Bewegung");
    for (mode, cmd, name, w) in [
        ("on", "motion:on", "An", 42.),
        ("pause", "motion:pause", "Pause", 56.),
        ("off", "motion:off", "Aus", 44.),
    ] {
        let active = s.motion == mode;
        let button = el()
            .size(w, 26.)
            .center()
            .radius(7.)
            .fill(if active {
                rgb(TEAL)
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(rgb(if active { 0x075f6d } else { 0xe4ebf3 }))
            .child(label(
                name,
                12.,
                600.,
                if active { 0xffffff } else { LABEL },
            ));
        group = group.child(action(button, cmd, name).a11y_selected(active));
    }
    row()
        .h(32.)
        .w_full()
        .center_y()
        .justify_between()
        .child(label("Bewegung", 13., 600., INK))
        .child(group)
}

type Field = (&'static str, &'static str, i32, i32);
const BODY: [Field; 5] = [
    ("yaw", "Kopf drehen", -13, 13),
    ("ears", "Ohren neigen", -100, 100),
    ("hair", "Zöpfe schwingen", -100, 100),
    ("curl", "Finger beugen", 0, 100),
    ("tail", "Schweif heben", -100, 100),
];
const FACE: [Field; 6] = [
    ("look", "Blickrichtung", -100, 100),
    ("Blink.L", "Linkes Auge schließen", 0, 100),
    ("Blink.R", "Rechtes Auge schließen", 0, 100),
    ("brows", "Augenbrauen", -100, 100),
    ("smile", "Mundwinkel", -100, 100),
    ("vowel", "Mund öffnen", 0, 100),
];
const MOTION: [Field; 5] = [
    ("Haare", "Haare", 0, 100),
    ("Schweif", "Schweif", 0, 100),
    ("Ohren", "Ohren", 0, 100),
    ("Haltung", "Haltung", 0, 100),
    ("Krawatte", "Krawatte", 0, 100),
];
const CLOTH: [Field; 3] = [
    ("cloth-sleeves", "Ärmel", 0, 100),
    ("cloth-hem", "Rock", 0, 100),
    ("cloth-ribbons", "Bänder", 0, 100),
];
const JIGGLE: [Field; 4] = [
    ("jiggle-eyes", "Augen", 0, 300),
    ("jiggle-belly", "Bauch", 0, 300),
    ("jiggle-legs", "Beine", 0, 300),
    ("jiggle-chest", "Brust / Oberweite", 0, 300),
];
const SIZE: Field = ("bust-size", "Brustgröße", 65, 150);
const DETAIL: Field = ("detail", "Federweg des Augendetails", 0, 100);
const AXES: [Field; 3] = [
    ("x", "X-Achse", -120, 120),
    ("y", "Y-Achse", -120, 120),
    ("z", "Z-Achse", -120, 120),
];

fn initial(id: &str) -> i32 {
    if id == "detail" {
        97
    } else if id == SIZE.0
        || JIGGLE
            .iter()
            .chain(&MOTION)
            .chain(&CLOTH)
            .any(|field| field.0 == id)
    {
        100
    } else {
        0
    }
}

fn readout(id: &str, value: i32) -> String {
    match (id, value) {
        ("yaw" | "x" | "y" | "z", _) => format!("{value}°"),
        (_, 0) if id.starts_with("jiggle-") || id.starts_with("cloth-") => "0 % · Aus".into(),
        (_, 300) if id.starts_with("jiggle-") => "300 % · extrem".into(),
        _ => format!("{value} %"),
    }
}

fn slider(s: &State, field: Field) -> El {
    slider_width(s, field, INNER)
}

fn slider_width(s: &State, (id, name, min, max): Field, width: f32) -> El {
    let value = s
        .control
        .get(id)
        .copied()
        .unwrap_or_else(|| initial(id))
        .clamp(min, max);
    let readout = readout(id, value);
    let jiggle = id.starts_with("jiggle-");
    let boosted = jiggle && value > 100;
    let length = width - 2. * RADIUS;
    let position = |v: i32| RADIUS + length * (v - min) as f32 / (max - min) as f32;
    let x = position(value);
    let zero = position(if id == SIZE.0 { 100 } else { 0 });
    let submit = move |s: &mut State, v: i32| {
        s.command = Some(format!("control:{id}:{}", v.clamp(min, max)));
    };
    let mut track = el()
        .size(width, 16.)
        .key(format!("control:{id}"))
        .role("slider")
        .label(name)
        .focusable(true)
        .focus_ring(2., 2., rgb(TEAL))
        .cursor(Cursor::Pointer)
        .range_value(value as f64, min as f64, max as f64)
        .range_step(1.)
        .a11y_value(readout.clone())
        .on_step(move |s: &mut State, steps: i32, _: &mut Tx| {
            submit(s, value.saturating_add(steps))
        })
        .on_set_value(move |s: &mut State, v: f64, _: &mut Tx| submit(s, v.round() as i32))
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
            if d.phase == Phase::Down {
                d.data = value as f32;
            }
            let t = ((d.x - RADIUS) / length).clamp(0., 1.);
            let v = if d.cancelled() {
                d.data as i32
            } else {
                min + (t * (max - min) as f32).round() as i32
            };
            submit(s, v);
            tx.instant();
        })
        .child(
            el().size(width, 4.)
                .radius(2.)
                .fill(rgb(RULE))
                .absolute(0., 6.),
        );
    if zero != x {
        track = track.child(
            el().size((zero - x).abs(), 4.)
                .radius(2.)
                .fill(rgb(CYAN))
                .absolute(zero.min(x), 6.),
        );
    }
    if jiggle || id == SIZE.0 {
        // The small mark remains at the authored 100% response. Only the
        // additional travel beyond that point uses the accent colour.
        let normal = position(100);
        if boosted {
            track = track.child(
                el().size(x - normal, 4.)
                    .radius(2.)
                    .fill(rgb(PINK))
                    .absolute(normal, 6.),
            );
        }
        track = track.child(
            el().key(format!("normal:{id}"))
                .size(2., 16.)
                .radius(1.)
                .fill(rgb(TEAL))
                .absolute(normal - 1., 0.)
                .a11y_hidden(),
        );
    }
    track = track.child(
        el().size(13., 13.)
            .radius(RADIUS)
            .fill(Color::WHITE)
            .border(2., rgb(if boosted { PINK } else { 0x078f9e }))
            .shadow(1., 2., Color::srgba(0x003c7029))
            .absolute(x - RADIUS, 8. - RADIUS),
    );
    let title = row()
        .size(width, 15.)
        .center_y()
        .justify_between()
        .child(label(name, 12.5, 500., 0x293750))
        .child(label(
            &readout,
            12.,
            500.,
            if boosted { 0xb01a5a } else { MUTED },
        ));
    col().w(width).h(31.).child(title).child(track)
}

fn rig() -> El {
    let mut views = row().w_full().h(34.).gap(4.);
    for (name, cmd) in [
        ("Vorne", "view:front"),
        ("Seite", "view:side"),
        ("Hinten", "view:back"),
        ("Porträt", "view:portrait"),
    ] {
        let button = el()
            .grow(1.)
            .h_full()
            .center()
            .radius(8.)
            .fill(rgb(WASH))
            .hover_fill(rgb(PALE))
            .child(label(name, 12., 600., LABEL));
        views = views.child(action(button, cmd, name));
    }
    let hint = "Öffne die Rig-Details, um Knochen zu drehen und Gewichte zu prüfen.";
    col()
        .w_full()
        .justify_center()
        .gap(12.)
        .child(label("Ansicht", 14., 600., INK))
        .child(views)
        .child(el().h(1.).w_full().fill(rgb(RULE)))
        .child(label("Knochen und Gewichte", 14., 600., INK))
        .child(label(hint, 13., 450., LABEL).w(INNER).wrap())
}

fn sliders(s: &State, parent: El, fields: &[Field]) -> El {
    fields
        .iter()
        .fold(parent, |items, &field| items.child(slider(s, field)))
}

// Two columns keep all eight gains in reach at the minimum window height.
// Even at this width there is more than one logical pixel per 1% step.
fn motion_details(s: &State) -> El {
    if !s.has_cloth {
        return sliders(
            s,
            col()
                .w_full()
                .justify_between()
                .child(label("Bewegungsstärke", 13., 600., INK).h(17.)),
            &MOTION,
        );
    }
    let width = (INNER - 20.) / 2.;
    let column = |title: &'static str, icon: &str, fields: [Field; 4]| {
        let heading = row()
            .w_full()
            .h(20.)
            .center_y()
            .gap(6.)
            .child(symbol(icon, TEAL, 17.))
            .child(label(title, 13., 600., INK));
        let group = col()
            .w(width)
            .h_full()
            .role("group")
            .label(title)
            .justify_between()
            .child(heading);
        fields.into_iter().fold(group, |group, field| {
            group.child(slider_width(s, field, width))
        })
    };
    let [hair, tail, ears, posture, tie] = MOTION;
    let [sleeves, hem, ribbons] = CLOTH;
    row()
        .w_full()
        .justify_between()
        .child(column("Figur", FIGURE, [hair, tail, ears, posture]))
        .child(el().w(1.).h_full().fill(rgb(RULE)))
        .child(column("Stoff", FABRIC, [sleeves, hem, ribbons, tie]))
}

fn selector(
    value: &str,
    title: &'static str,
    previous: (&'static str, &'static str),
    next: (&'static str, &'static str),
) -> El {
    let arrow = |(command, name), path| {
        let tile = el()
            .size(34., 28.)
            .radius(8.)
            .center()
            .fill(rgb(WASH))
            .hover_fill(rgb(PALE))
            .child(symbol(path, TEAL, 16.));
        action(tile, command, name).help(name)
    };
    let display = if value.is_empty() { title } else { value };
    row()
        .w_full()
        .h(28.)
        .center_y()
        .justify_between()
        .role("group")
        .label(title)
        .child(arrow(previous, "M15 5L8 12L15 19"))
        .child(
            label(display, 12.5, 600., INK)
                .w(202.)
                .align(Align::Center)
                .truncate()
                .help_when_truncated(display),
        )
        .child(arrow(next, "M9 5L16 12L9 19"))
}

fn chip(name: &'static str, command: &'static str, icon: &str, selected: Option<bool>) -> El {
    let active = selected.unwrap_or(false);
    let tile = row()
        .grow(1.)
        .h_full()
        .center()
        .gap(4.)
        .radius(8.)
        .child(symbol(icon, if active { TEAL } else { LABEL }, 15.))
        .child(label(name, 12., 600., if active { TEAL } else { LABEL }));
    if selected.is_some() {
        choice(tile, command, name, active, WASH)
    } else {
        action(tile.fill(rgb(WASH)).hover_fill(rgb(PALE)), command, name)
    }
}

fn jiggle(s: &State) -> El {
    // Keep the 100% label centred on the physical tick, a third of the
    // distance between the two knob positions.
    let normal = RADIUS + LENGTH / 3.;
    let scale = row()
        .w(INNER)
        .h(16.)
        .center_y()
        .child(label("0 % Aus", 11.5, 500., MUTED).w(normal - 42.))
        .child(
            label("100 % normal", 11.5, 600., TEAL)
                .w(84.)
                .align(Align::Center),
        )
        .child(
            label("300 % extrem", 11.5, 500., 0xb01a5a)
                .grow(1.)
                .align(Align::End),
        );
    if s.has_size {
        let mut springs = JIGGLE;
        springs[3].1 = "Brustfederung";
        return sliders(s, col().w_full().justify_between().child(scale), &springs)
            .child(el().w_full().h(1.).fill(rgb(RULE)))
            .child(slider(s, SIZE));
    }
    let preview = row()
        .w_full()
        .h(30.)
        .center()
        .gap(6.)
        .radius(8.)
        .fill(rgb(PALE))
        .hover_fill(rgb(0xcff3f5))
        .child(symbol(WAVE, TEAL, 17.))
        .child(label("Augenwelle abspielen", 12., 600., TEAL));
    sliders(s, col().w_full().justify_between().child(scale), &JIGGLE).child(action(
        preview,
        "detail-wave",
        "Augenwelle abspielen",
    ))
}

fn face_details(s: &State) -> El {
    let layer = selector(
        &s.part_name,
        "Augendetail",
        ("part-prev", "Vorheriges Augendetail"),
        ("part-next", "Nächstes Augendetail"),
    );
    let wave = selector(
        &s.wave_name,
        "Wellenrichtung",
        ("wave-prev", "Vorherige Wellenrichtung"),
        ("wave-next", "Nächste Wellenrichtung"),
    );
    let play = row()
        .w_full()
        .h(30.)
        .gap(6.)
        .child(
            chip("Solo", "solo", "M7 4L20 12L7 20Z", None).help("Nur dieses Augendetail abspielen"),
        )
        .child(chip("Welle", "detail-wave", WAVE, None).help("Alle Augendetails abspielen"))
        .child(chip(
            "Zeitlupe",
            "slow",
            "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0ZM12 7V12L16 15",
            Some(s.slow),
        ));
    let mut vowels = row()
        .w_full()
        .h(29.)
        .center_y()
        .gap(6.)
        .role("group")
        .label("Vokal wählen")
        .child(label("Vokal", 12.5, 600., INK));
    for (id, name, cmd) in [
        ("AA", "A", "sound:AA"),
        ("IH", "I", "sound:IH"),
        ("OU", "U", "sound:OU"),
        ("EE", "E", "sound:EE"),
        ("OH", "O", "sound:OH"),
    ] {
        let active = s.sound == id;
        let tile = el()
            .flex_basis(0.)
            .grow(1.)
            .h_full()
            .center()
            .radius(7.)
            .child(label(name, 13., 600., if active { TEAL } else { LABEL }));
        vowels = vowels.child(choice(tile, cmd, name, active, WASH));
    }
    col()
        .w_full()
        .justify_between()
        .child(layer)
        .child(slider(s, DETAIL))
        .child(wave)
        .child(play)
        .child(el().w_full().h(1.).fill(rgb(RULE)))
        .child(vowels)
}

fn rig_details(s: &State) -> El {
    let bone = selector(
        &s.bone_name,
        "Knochen",
        ("bone-prev", "Vorheriger Knochen"),
        ("bone-next", "Nächster Knochen"),
    );
    let controls = col().w_full().justify_between().child(bone).child(
        label("Knochen direkt am Modell auswählen", 11.5, 500., MUTED)
            .w(INNER)
            .h(15.)
            .align(Align::Center),
    );
    let buttons = row()
        .w_full()
        .h(30.)
        .gap(7.)
        .child(chip(
            "Gewichte",
            "weights",
            "M12 3V20M4 7H20M4 7L1 14Q4 17 7 14L4 7M20 7L17 14Q20 17 23 14L20 7M7 20H17",
            Some(s.weights),
        ))
        .child(chip("Drehung zurücksetzen", "axis-reset", RESET, None));
    sliders(s, controls, &AXES).child(buttons)
}

fn details(tab: &str, advanced: bool, has_cloth: bool) -> El {
    if tab == "jiggle" {
        let title = "Jiggle auf 100 % setzen";
        let button = row()
            .w_full()
            .h(36.)
            .radius(9.)
            .center()
            .gap(8.)
            .fill(rgb(PALE))
            .hover_fill(rgb(0xcff3f5))
            .child(symbol(RESET, TEAL, 17.))
            .child(label(title, 12.5, 600., TEAL));
        return action(button, "jiggle-reset", title);
    }
    let title = match (advanced, tab) {
        (true, _) => "Details schließen",
        (false, "face") => "Augen und Mund im Detail",
        (false, "rig") => "Rig-Details öffnen",
        (false, "body") if has_cloth => "Bewegung und Stoff im Detail",
        _ => "Körper und Bewegung im Detail",
    };
    let color = if advanced { 0xffffff } else { TEAL };
    let tuning = "M3 6H14M18 6H21M3 12H6M10 12H21M3 18H14M18 18H21
        M14 6a2 2 0 1 0 4 0a2 2 0 1 0-4 0ZM6 12a2 2 0 1 0 4 0a2 2 0 1 0-4 0ZM14 18a2 2 0 1 0 4 0a2 2 0 1 0-4 0Z";
    let button = row()
        .w_full()
        .h(36.)
        .radius(9.)
        .center()
        .gap(8.)
        .fill(rgb(if advanced { TEAL } else { PALE }))
        .hover_fill(rgb(if advanced { 0x075f6d } else { 0xcff3f5 }))
        .child(symbol(tuning, color, 17.))
        .child(label(title, 12.5, 600., color));
    action(button, "details", title).a11y_selected(advanced)
}

pub fn panel(s: &State) -> El {
    let tab = match s.tab.as_str() {
        "face" => "face",
        "jiggle" => "jiggle",
        "rig" => "rig",
        _ => "body",
    };
    let advanced = s.advanced && tab != "jiggle";
    let fields = || col().w_full().justify_between();
    let controls = match (tab, advanced) {
        ("jiggle", _) => jiggle(s),
        ("face", true) => face_details(s),
        ("rig", true) => rig_details(s),
        ("body", true) => motion_details(s),
        ("face", false) => sliders(s, fields(), &FACE),
        ("rig", false) => rig(),
        _ => sliders(s, fields(), &BODY),
    };
    let form = flexible(
        controls.role("tabpanel").key(format!(
            "sheet:{tab}{}",
            if advanced { ":details" } else { "" }
        )),
        186.,
        if tab == "face" { 309. } else { 269. },
    );
    col()
        .key("inspector")
        .role("group")
        .label("Figur einstellen")
        .w(WIDTH)
        .h_full()
        .px(INSET)
        .fill(Color::WHITE)
        .border_sides([0., 0., 0., 1.], rgb(RULE))
        .child(if s.has_greeting {
            space(6., 19.)
        } else {
            space(10., 23.)
        })
        .child(pose_header(s))
        .child(space(6., 12.))
        .child(poses(s))
        .child(space(9., 25.))
        .child(expression(s))
        .child(space(6., 11.))
        .child(moods(s))
        .child(space(5., 20.))
        .child(tabs(tab))
        .child(space(8., 18.))
        .child(motion(s))
        .child(space(6., 15.))
        .child(el().w_full().h(1.).fill(rgb(RULE)))
        .child(space(7., 18.))
        .child(form)
        .child(el().grow(12.).flex_basis(9.).min_h(9.))
        .child(el().w_full().h(1.).fill(rgb(RULE)))
        .child(space(9., 16.))
        .child(if tab == "jiggle" && s.has_size {
            row()
                .w_full()
                .h(36.)
                .gap(6.)
                .child(chip("Augenwelle", "detail-wave", WAVE, None).help("Augenwelle abspielen"))
                .child(
                    chip("Jiggle zurück", "jiggle-reset", RESET, None)
                        .help("Nur die vier Federungen auf 100 % setzen"),
                )
        } else {
            details(tab, advanced, s.has_cloth)
        })
        .child(space(9., 18.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn inspector(tab: &str, advanced: bool, height: f32, scale: f32) -> Runtime<State> {
        let mut s = State::default();
        tab.clone_into(&mut s.tab);
        s.advanced = advanced;
        s.part_name = "Rechts · Lichtreflex 11".into();
        s.wave_name = "Gegen den Uhrzeigersinn".into();
        s.bone_name = "Ein langer Name eines Knochens am Modell".into();
        s.slow = true;
        s.weights = true;
        s.sound = "OH".into();
        let mut ui = Runtime::new(
            s,
            |state, _| panel(state),
            (WIDTH, height),
            Env {
                system_dark: false,
                scale,
            },
        );
        ui.frame(0.);
        ui
    }

    #[test]
    fn greeting_only_appears_for_models_with_the_clip() {
        assert!(inspector("body", false, 526., 1.)
            .find("greeting")
            .is_none());
        for active in [false, true] {
            let mut ui = Runtime::new(
                State {
                    has_greeting: true,
                    greeting: active,
                    ..State::default()
                },
                |s, _| panel(s),
                (WIDTH, 526.),
                Env {
                    system_dark: false,
                    scale: 1.25,
                },
            );
            ui.frame(0.);
            let ([x, y, w, h], _) = ui.presented("greeting").unwrap();
            let below = ui.presented("pose:stage").unwrap().0;
            assert!(x > INSET && x + w <= WIDTH && y >= 0. && y + h < below[1]);
            let (x, y) = ui.find("greeting").unwrap();
            ui.pointer_down(x, y);
            ui.pointer_up(x, y);
            ui.frame(1. / 60.);
            assert_eq!(ui.state.command.take().as_deref(), Some("greeting"));
        }
    }

    #[test]
    fn compact_panel_commands_and_views_are_reachable() {
        let mut ui = inspector("rig", false, 526., 1.25);
        for key in [
            "pose:rest",
            "pose:wave",
            "pose:stage",
            "blink",
            "mood:plain",
            "mood:smile",
            "mood:wink",
            "mood:joy",
            "mood:wow",
            "tab:body",
            "tab:face",
            "tab:jiggle",
            "tab:rig",
            "motion:on",
            "motion:pause",
            "motion:off",
            "view:front",
            "view:side",
            "view:back",
            "view:portrait",
            "details",
        ] {
            let (r, _) = ui
                .presented(key)
                .unwrap_or_else(|| panic!("Missing: {key}"));
            assert!(
                r[0] >= 0. && r[0] + r[2] <= WIDTH + 0.5 && r[1] >= 0. && r[1] + r[3] <= 526.5,
                "{key} outside panel: {r:?}"
            );
            let (x, y) = ui.find(key).unwrap();
            ui.pointer_down(x, y);
            ui.pointer_up(x, y);
            ui.frame(1. / 60.);
            assert_eq!(ui.state.command.take().as_deref(), Some(key));
        }
    }

    #[test]
    fn drag_all_controls_to_both_ends() {
        for (tab, advanced, fields) in [
            ("body", false, &BODY[..]),
            ("face", false, &FACE[..]),
            ("jiggle", false, &JIGGLE[..]),
            ("body", true, &MOTION[..]),
            ("face", true, std::slice::from_ref(&DETAIL)),
            ("rig", true, &AXES[..]),
        ] {
            let mut ui = inspector(tab, advanced, 526., 1.);
            let reset = if tab == "jiggle" {
                "jiggle-reset"
            } else {
                "details"
            };
            let footer = ui.presented(reset).unwrap().0[1];
            let mut bottom = 0.;
            for &(id, _, min, max) in fields {
                let key = format!("control:{id}");
                let ([x, y, w, h], _) = ui.presented(&key).unwrap();
                assert!(
                    x >= 0. && x + w <= WIDTH && y >= bottom && y + h < footer,
                    "{key} outside panel"
                );
                bottom = y + h;
                let mid = y + h / 2.;
                ui.pointer_down(x + 1., mid);
                ui.frame(1. / 60.);
                assert_eq!(ui.state.command.take(), Some(format!("{key}:{min}")));
                ui.pointer_move(x + w - 1., mid);
                ui.pointer_up(x + w - 1., mid);
                ui.frame(1. / 60.);
                assert_eq!(ui.state.command.take(), Some(format!("{key}:{max}")));
            }
        }
    }

    #[test]
    fn advanced_commands_are_reachable_and_replace_the_basic_form() {
        let cases: [(&str, &str, &[&str]); 4] = [
            ("body", "control:yaw", &["details"]),
            (
                "face",
                "control:look",
                &[
                    "part-prev",
                    "part-next",
                    "wave-prev",
                    "wave-next",
                    "solo",
                    "detail-wave",
                    "slow",
                    "sound:AA",
                    "sound:IH",
                    "sound:OU",
                    "sound:EE",
                    "sound:OH",
                    "details",
                ],
            ),
            ("jiggle", "details", &["detail-wave", "jiggle-reset"]),
            (
                "rig",
                "view:front",
                &["bone-prev", "bone-next", "weights", "axis-reset", "details"],
            ),
        ];
        for (tab, absent, commands) in cases {
            for (height, scale) in [(526., 1.25), (766., 1.)] {
                let mut ui = inspector(tab, true, height, scale);
                assert!(ui.presented(absent).is_none());
                for key in ["tab:body", "tab:face", "tab:jiggle", "tab:rig"]
                    .into_iter()
                    .chain(commands.iter().copied())
                {
                    let ([x, y, w, h], _) =
                        ui.presented(key).unwrap_or_else(|| panic!("Missing {key}"));
                    assert!(
                        x >= 0.
                            && y >= 0.
                            && w > 20.
                            && h >= 24.
                            && x + w <= WIDTH + 0.5
                            && y + h <= height + 0.5,
                        "{tab} {key} at {x} {y} {w} {h}"
                    );
                    let (x, y) = ui.find(key).unwrap();
                    ui.pointer_down(x, y);
                    ui.pointer_up(x, y);
                    ui.frame(1. / 60.);
                    assert_eq!(ui.state.command.take().as_deref(), Some(key));
                }
            }
        }
    }

    #[test]
    fn cloth_models_keep_eight_independent_motion_controls_in_reach() {
        let legacy = inspector("body", true, 526., 1.);
        for (id, _, min, max) in CLOTH {
            assert_eq!((min, initial(id), max), (0, 100, 100));
            assert_eq!(readout(id, 0), "0 % · Aus");
            assert!(legacy.presented(&format!("control:{id}")).is_none());
        }
        for (id, ..) in MOTION {
            let ([_, _, width, _], _) = legacy.presented(&format!("control:{id}")).unwrap();
            assert!((width - INNER).abs() <= 1.);
        }
        for (height, scale) in [(526., 1.25), (716., 1.)] {
            let mut ui = Runtime::new(
                State {
                    has_cloth: true,
                    has_size: true,
                    has_greeting: true,
                    advanced: true,
                    control: [("cloth-sleeves".into(), 0), ("cloth-hem".into(), 65)].into(),
                    ..State::default()
                },
                |s, _| panel(s),
                (WIDTH, height),
                Env {
                    system_dark: false,
                    scale,
                },
            );
            ui.frame(0.);
            let ([_, y, _, h], _) = ui.presented("motion:pause").unwrap();
            let ([_, footer, _, _], _) = ui.presented("details").unwrap();
            let mut bottom = y + h;
            for (left, right) in [
                ("Haare", "cloth-sleeves"),
                ("Schweif", "cloth-hem"),
                ("Ohren", "cloth-ribbons"),
                ("Haltung", "Krawatte"),
            ] {
                let mut end = 0.;
                let mut row_end = bottom;
                for id in [left, right] {
                    let key = format!("control:{id}");
                    let ([x, y, w, h], _) = ui.presented(&key).unwrap();
                    assert!(
                        x > end
                            && w > 115.
                            && x + w < WIDTH
                            && h >= 15.
                            && y > bottom
                            && y + h < footer
                            && footer < height,
                        "{key} at {height} pt: {x} {y} {w} {h}"
                    );
                    end = x + w;
                    row_end = row_end.max(y + h);
                    let mid = y + h / 2.;
                    ui.pointer_down(x + 1., mid);
                    ui.frame(1. / 60.);
                    assert_eq!(ui.state.command.take(), Some(format!("{key}:0")));
                    ui.pointer_move(x + w - 1., mid);
                    ui.pointer_up(x + w - 1., mid);
                    ui.frame(1. / 60.);
                    assert_eq!(ui.state.command.take(), Some(format!("{key}:100")));
                }
                bottom = row_end;
            }
        }
    }

    #[test]
    fn fitted_models_show_a_separate_live_slider_at_small_heights() {
        assert_eq!((SIZE.2, initial(SIZE.0), SIZE.3), (65, 100, 150));
        assert!(inspector("jiggle", false, 526., 1.)
            .find("control:bust-size")
            .is_none());
        for h in [526., 654.] {
            let mut ui = Runtime::new(
                State {
                    has_size: true,
                    has_greeting: true,
                    has_cloth: true,
                    tab: "jiggle".into(),
                    ..State::default()
                },
                |s, _| panel(s),
                (WIDTH, h),
                Env {
                    system_dark: false,
                    scale: 1.,
                },
            );
            ui.frame(0.);
            let ([x, y, w, height], _) = ui.presented("control:bust-size").unwrap();
            let ([_, j, _, hj], _) = ui.presented("control:jiggle-chest").unwrap();
            let ([_, b, _, _], _) = ui.presented("jiggle-reset").unwrap();
            assert!(j + hj <= y && y + height <= b && b < h);
            assert!(ui.find("detail-wave").is_some());
            for (id, ..) in JIGGLE {
                assert!(ui.find(&format!("control:{id}")).is_some());
            }
            for v in [65, 100, 150] {
                let px = x + 6.5 + (w - 13.) * (v - 65) as f32 / 85.;
                ui.pointer_down(px, y + height / 2.);
                ui.frame(1. / 60.);
                ui.pointer_up(px, y + height / 2.);
                ui.frame(1. / 60.);
                assert_eq!(
                    ui.state.command.take(),
                    Some(format!("control:bust-size:{v}"))
                );
            }
        }
    }

    #[test]
    fn jiggle_defaults_and_tick_mark_are_at_one_third_of_the_drag_range() {
        let mut ui = inspector("jiggle", false, 526., 1.);
        for (id, _, min, max) in JIGGLE {
            assert_eq!((min, initial(id), max), (0, 100, 300));
            assert_eq!(readout(id, 0), "0 % · Aus");
            assert_eq!(readout(id, 300), "300 % · extrem");
            let key = format!("control:{id}");
            let ([x, y, w, h], _) = ui.presented(&key).unwrap();
            let ([mark, _, width, _], _) = ui.presented(&format!("normal:{id}")).unwrap();
            let normal = x + 6.5 + (w - 13.) / 3.;
            assert!((mark + width / 2. - normal).abs() <= 1.);
            ui.pointer_down(normal, y + h / 2.);
            ui.frame(1. / 60.);
            ui.pointer_up(normal, y + h / 2.);
            ui.frame(1. / 60.);
            assert_eq!(ui.state.command.take(), Some(format!("{key}:100")));
        }
        assert_eq!(readout("z", -120), "-120°");
        assert_eq!(initial("detail"), 97);
        assert!(MOTION.iter().all(|field| initial(field.0) == 100));
    }
}
