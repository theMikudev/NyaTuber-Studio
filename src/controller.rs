//! One controller for Rune input, keyboard shortcuts and headless previews.
use crate::ui::State;
use glam::Vec3;
use nyatuber_studio::{
    face::Face,
    hair::Hair,
    motion::Motion,
    render::{Frame, Renderer, View},
    scene::Scene,
};

const LEVELS: [(&str, &str); 8] = [
    ("jiggle-chest", "Brust"),
    ("jiggle-belly", "Bauch"),
    ("jiggle-legs", "Oberschenkel"),
    ("Haare", "Haare"),
    ("Schweif", "Schweif"),
    ("Ohren", "Ohren"),
    ("Haltung", "Haltung"),
    ("Krawatte", "Krawatte"),
];
const AXES: [&str; 3] = ["x", "y", "z"];
const FABRIC: [&str; 3] = ["cloth-sleeves", "cloth-hem", "cloth-ribbons"];
// The static fit is independent of motion amplitude. At the design size
// the stored basis is unchanged. Gravity grows gradually above that point.
fn fit(value: i32) -> [f32; 3] {
    let v = value.clamp(65, 150) as f32 - 100.;
    let large = v.max(0.) / 50.;
    [(-v).max(0.) / 35., large, large * large]
}

pub struct Studio {
    pub scene: Scene,
    pub view: View,
    pub motion: Motion,
    pub hair: Hair,
    greeting: Option<f64>,
    renderer: Renderer,
    face: Face,
    part: usize,
    bone: usize,
    axes: Vec<[i32; 3]>,
    pub dirty: bool,
}
impl Studio {
    pub fn new(scene: Scene, s: &mut State) -> Self {
        s.has_size = scene.has_size();
        s.has_cloth = scene.cloth.is_some();
        let axes = vec![[0; 3]; scene.rig.names.len()];
        let mut this = Self {
            scene,
            axes,
            renderer: Renderer::default(),
            view: View::default(),
            motion: Motion::default(),
            hair: Hair::default(),
            greeting: None,
            face: Face::default(),
            part: 0,
            bone: 0,
            dirty: true,
        };
        this.command(s, "reset");
        this
    }
    fn sync(&self, s: &mut State) {
        s.looping = self.motion.looping();
        s.has_greeting = self.scene.has_greeting();
        s.greeting = self.greeting.is_some();
        s.motion = self.motion.mode().into();
        s.slow = self.face.slow;
        s.wave_name = self.face.mode();
        s.part_name = self.face.part(self.part);
        s.bone_name = self.scene.rig.names[self.bone].clone();
        for (k, v) in AXES.into_iter().zip(self.axes[self.bone]) {
            s.control.insert(k.into(), v);
        }
        for (id, group) in LEVELS {
            s.control
                .insert(id.into(), (self.motion.gain(group) * 100.).round() as i32);
        }
        s.control
            .insert("jiggle-eyes".into(), (self.face.gain * 100.).round() as i32);
        s.control.insert(
            "detail".into(),
            (self.face.strengths[self.part] * 100.).round() as i32,
        );
    }
    fn expression(&mut self, s: &State) {
        let [l, r, smile, vowel] = ["Blink.L", "Blink.R", "smile", "vowel"].map(|k| s.value(k));
        self.face.expression(l, r, smile, vowel, &s.sound);
    }
    fn mood(&mut self, s: &mut State, mood: &str) {
        let [l, r, smile, vowel, relax, brows] = match mood {
            "smile" => [0, 0, 95, 0, 60, 0],
            "wink" => [100, 0, 100, 0, 70, 0],
            "joy" => [100, 100, 42, 84, 0, 0],
            "wow" => [0, 0, 0, 74, 0, 80],
            _ => [0; 6],
        };
        s.mood = mood.into();
        s.sound = if mood == "wow" { "OH" } else { "AA" }.into();
        for (k, v) in [
            "Blink.L", "Blink.R", "smile", "vowel", "relax", "brows", "look",
        ]
        .into_iter()
        .zip([l, r, smile, vowel, relax, brows, 0])
        {
            s.control.insert(k.into(), v);
        }
        self.face.preset(l, r, smile, vowel, &s.sound);
    }
    fn wave(&mut self, s: &mut State, solo: bool) {
        for k in ["Blink.L", "Blink.R"] {
            s.control.insert(k.into(), 0);
        }
        self.face.wave(solo.then_some(self.part));
    }
    fn control(&mut self, s: &mut State, id: &str, value: i32) {
        if FABRIC.contains(&id) {
            if s.has_cloth {
                s.control.insert(id.into(), value.clamp(0, 100));
            }
            return;
        }
        if id == "bust-size" {
            if s.has_size {
                s.control.insert(id.into(), value.clamp(65, 150));
            }
            return;
        }
        // The four spring gains and individual iris strengths apply to the
        // recording too. Manual pose edits return control to the user.
        let layer = s.has_cloth && matches!(id, "Haare" | "Schweif" | "Ohren" | "Krawatte");
        if !id.starts_with("jiggle-") && id != "detail" && !layer {
            self.greeting = None;
        }
        let delta = (value - s.value(id)) as f32;
        s.control.insert(id.into(), value);
        let gain = (value as f32 * 0.01).clamp(0., 3.);
        if let Some((_, group)) = LEVELS.iter().find(|(k, _)| *k == id) {
            self.motion.level(group, gain);
        } else if let Some(axis) = AXES.iter().position(|k| *k == id) {
            self.axes[self.bone][axis] = value;
            self.motion.joint(&s.bone_name, axis, delta);
        } else {
            match id {
                "jiggle-eyes" => self.face.gain = gain,
                "detail" => self.face.strengths[self.part] = gain.min(1.),
                "Blink.L" | "Blink.R" | "smile" | "vowel" | "brows" | "look" => {
                    s.mood.clear();
                    self.expression(s);
                }
                _ => self.motion.control(id, delta),
            }
        }
    }
    pub fn choose(&mut self, s: &mut State, index: usize) {
        self.bone = index;
        self.sync(s);
        self.dirty = true;
    }
    pub fn command(&mut self, s: &mut State, cmd: &str) {
        let (op, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
        if matches!(
            op,
            "reset"
                | "loop"
                | "pose"
                | "mood"
                | "sound"
                | "blink"
                | "detail-wave"
                | "solo"
                | "wave-prev"
                | "wave-next"
                | "axis-reset"
        ) || (op == "motion" && arg == "off")
        {
            self.greeting = None;
        }
        match op {
            "reset" => {
                self.motion.reset();
                self.hair = Hair::default();
                if let Some(cloth) = &mut self.scene.cloth {
                    cloth.reset();
                }
                self.face = Face::default();
                self.part = 0;
                self.bone = 0;
                self.axes.fill([0; 3]);
                self.view = View::default();
                s.control.clear();
                if s.has_cloth {
                    for id in FABRIC {
                        s.control.insert(id.into(), 100);
                    }
                }
                if s.has_size {
                    s.control.insert("bust-size".into(), 100);
                }
                s.pose = "rest".into();
                s.weights = false;
                self.mood(s, "plain");
            }
            "tab" => {
                s.tab = arg.into();
                s.advanced = false;
            }
            "details" => s.advanced = !s.advanced,
            "greeting" if self.scene.has_greeting() => {
                if self.greeting.take().is_none() {
                    if self.motion.looping() {
                        self.motion.toggle_loop();
                    }
                    self.motion.mode_to("on");
                    self.greeting = Some(0.);
                }
            }
            "loop" => self.motion.toggle_loop(),
            "motion-toggle" => self.motion.mode_to(if self.motion.mode() == "on" {
                "pause"
            } else {
                "on"
            }),
            "motion" => {
                self.motion.mode_to(arg);
                if arg == "off" {
                    self.hair = Hair::default();
                    if let Some(cloth) = &mut self.scene.cloth {
                        cloth.reset();
                    }
                }
            }
            "jiggle-reset" => {
                self.face.gain = 1.;
                for (_, key) in &LEVELS[..3] {
                    self.motion.level(key, 1.);
                }
            }
            "pose" => {
                let (values, mood) = match arg {
                    "wave" => ([4, 22, -24, 22, 0], "wink"),
                    "stage" => ([4, -35, 26, 48, 7], "smile"),
                    _ => ([0; 5], "plain"),
                };
                s.pose = arg.into();
                for (id, v) in ["yaw", "ears", "hair", "tail", "curl"]
                    .into_iter()
                    .zip(values)
                {
                    self.control(s, id, v);
                }
                self.mood(s, mood);
            }
            "mood" => self.mood(s, arg),
            "sound" => {
                s.sound = arg.into();
                if s.value("vowel") == 0 {
                    s.control.insert("vowel".into(), 70);
                }
                self.expression(s);
            }
            "blink" => self.face.blink(),
            "detail-wave" | "solo" => self.wave(s, op == "solo"),
            "slow" => self.face.slow = !self.face.slow,
            "part-prev" | "part-next" => {
                self.part = (self.part + if op == "part-next" { 1 } else { 51 }) % 52
            }
            "wave-prev" | "wave-next" => {
                self.face.direction =
                    (self.face.direction + if op == "wave-next" { 1 } else { 7 }) % 8;
                self.wave(s, false);
            }
            "bone-prev" | "bone-next" => {
                let count = self.axes.len();
                self.bone = (self.bone + if op == "bone-next" { 1 } else { count - 1 }) % count;
            }
            "weights" => s.weights = !s.weights,
            "axis-reset" => self.axes[self.bone] = [0; 3],
            "control" => {
                if let Some((id, v)) = arg.split_once(':') {
                    if let Ok(v) = v.parse() {
                        self.control(s, id, v)
                    }
                }
            }
            "screen" => s.clean = !s.clean,
            "spin" => self.view.spin = !self.view.spin,
            "fit" => self.view.preset("fit"),
            "view" => self.view.preset(arg),
            _ => return,
        }
        self.dirty = true;
        self.sync(s);
    }
    fn pose(&mut self, s: &State) {
        if let Some(time) = self.greeting {
            self.scene.apply_greeting(time, &self.motion, &self.face);
            return;
        }
        let b = &mut self.scene.rig;
        b.reset();
        let wave = s.pose == "wave" && !self.motion.looping();
        let stage = s.pose == "stage" && !self.motion.looping();
        b.tilt(
            "head",
            0.,
            s.value("yaw") as f32,
            if wave { -2.8 } else { 0. },
        );
        if wave {
            b.tilt("upper_arm.R", -20.01, 33.75, 35.04);
            b.tilt("forearm.R", -101.53, 20.7, -36.92);
            b.tilt("hand.R", -30.91, 31.06, -27.92);
            b.aim("upper_arm.L", Vec3::new(0.075, -0.20, 0.008), 0.);
        }
        let [look, ears, curl, hair, tail] =
            ["look", "ears", "curl", "hair", "tail"].map(|id| s.value(id) as f32);
        for (sign, side) in [(-1.0, ".R"), (1.0, ".L")] {
            if stage {
                b.aim(
                    &format!("upper_arm{side}"),
                    Vec3::new(sign * 0.17, -0.111, 0.048),
                    0.,
                );
                b.aim(
                    &format!("forearm{side}"),
                    Vec3::new(sign * 0.23, 0.064, 0.125),
                    -sign * 18.,
                );
                b.aim(
                    &format!("hand{side}"),
                    Vec3::new(sign * 0.84, 0.48, 0.12),
                    0.,
                );
            }
            b.tilt(&format!("eye{side}"), 0., 0., look * 0.075);
            b.tilt(&format!("ear{side}"), ears * 0.067, 0., sign * ears * 0.103);
            b.tilt(
                &format!("ear.tip{side}"),
                ears * 0.086,
                0.,
                sign * ears * 0.13,
            );
            for digit in ["thumb", "index", "middle", "ring", "pinky"] {
                let weights = if digit == "thumb" {
                    [0.29, 0.49, 0.59]
                } else {
                    [0.86, 1., 0.72]
                };
                for (i, w) in weights.into_iter().enumerate() {
                    b.tilt(
                        &format!("{digit}.0{}{side}", i + 1),
                        curl * 0.39 * w,
                        0.,
                        0.,
                    );
                }
            }
            for (i, w) in [0.088, 0.127, 0.137, 0.157, 0.18, 0.21, 0.23, 0.27]
                .into_iter()
                .enumerate()
            {
                b.tilt(
                    &format!("twin.0{}{side}", i + 1),
                    hair.abs() * 0.032 * w,
                    0.,
                    hair * 0.137 * w,
                );
            }
        }
        for (i, w) in [2., 3.8, 4., 3.5, 2., 0.75].into_iter().enumerate() {
            b.tilt(&format!("plume.0{}", i + 4), w * tail * 0.01, 0., 0.);
        }
        for (i, &[x, y, z]) in self.axes.iter().enumerate() {
            if [x, y, z] == [0; 3] {
                continue;
            }
            let name = b.names[i].clone();
            b.tilt(&name, x as f32, y as f32, z as f32);
            if let Some(side) = name.strip_prefix("hand.") {
                b.tilt(
                    &format!("cuff.{side}"),
                    (0.4 * (x - 22) as f32).clamp(0., 9.2),
                    0.,
                    0.,
                );
            }
        }
        self.motion.apply(b);
        self.face.apply(
            b,
            if s.mood == "plain" {
                self.motion.joy()
            } else {
                0.
            },
        );
        let brows = s.value("brows") as f32 * 0.01;
        b.weight("BrowUp", brows.max(0.));
        b.weight("BrowAngry", (-brows).max(0.));
        b.weight("BrowRelax", s.value("relax") as f32 * 0.01);
        b.weight(
            "Bell",
            self.motion.flare().max(if stage { 0.8 } else { 0. }),
        );
        b.update();
    }
    pub fn tick(&mut self, s: &State, dt: f32) {
        if let Some(time) = &mut self.greeting {
            // A baked clip continues even when every spring gain is zero.
            if self.motion.mode() == "on" && dt.is_finite() && dt > 0. {
                *time += f64::from(dt);
                self.dirty = true;
            }
        } else {
            self.dirty |= self.motion.active() || self.face.active();
            self.dirty |=
                self.motion.mode() == "on" && self.scene.cloth.as_ref().is_some_and(|c| c.active());
        }
        self.dirty |= self.view.spin;
        if self.view.spin {
            self.view.yaw += dt * 0.5;
        }
        self.motion.advance(dt);
        self.face.tick(dt, self.motion.blink_age());
        self.view.jumping = self.motion.looping();
        let show = s.tab == "rig" && s.advanced && !s.clean;
        self.view.guides = show.then_some(self.bone);
        self.view.weights = (show && s.weights).then_some(self.bone);
        if self.dirty {
            self.pose(s);
            if let Some(cloth) = &mut self.scene.cloth {
                if self.motion.mode() != "off" {
                    let elapsed = if self.motion.mode() == "on" && dt.is_finite() {
                        dt.max(0.)
                    } else {
                        0.
                    };
                    let [sleeves, hem, ribbons] = FABRIC.map(|id| s.value(id) as f32 * 0.01);
                    let rig = &mut self.scene.rig;
                    if self.greeting.is_some() {
                        rig.prepare_greeting(
                            ["Haare", "Ohren", "Schweif", "Krawatte"]
                                .map(|group| self.motion.gain(group)),
                        );
                    }
                    cloth.apply(
                        rig,
                        elapsed,
                        [sleeves, hem, ribbons, self.motion.gain("Krawatte").min(1.)],
                    );
                    if self.greeting.is_none() {
                        cloth.support_lining(rig);
                    }
                    let (amplitude, speed) = cloth.hair_settings();
                    self.hair.apply_tuned(
                        rig,
                        elapsed,
                        self.motion.gain("Haare").min(1.) * amplitude,
                        speed,
                    );
                    Hair::clear_tail(rig, self.motion.gain("Schweif"));
                    rig.update();
                } else {
                    // Keep the fitted layers when the actual simulation is off.
                    let rig = &mut self.scene.rig;
                    cloth.apply(rig, 0., [0.; 4]);
                    cloth.support_lining(rig);
                    rig.update();
                }
            }
            if s.has_size {
                let [small, full, gravity] = fit(s.value("bust-size"));
                let b = &mut self.scene.rig;
                b.weight("BustSmall", small);
                b.weight("BustFull", full);
                b.weight("BustGravity", gravity);
            }
        }
    }
    pub fn draw(&mut self, frame: Frame) -> Vec<u8> {
        self.dirty = false;
        self.renderer.draw(&self.scene, self.view, frame)
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;
    #[test]
    fn size_keeps_the_basis_at_one_hundred_and_adds_quadratic_drop() {
        assert_eq!(fit(i32::MIN), [1., 0., 0.]);
        assert_eq!(fit(65), [1., 0., 0.]);
        assert_eq!(fit(100), [0.; 3]);
        assert_eq!(fit(125), [0., 0.5, 0.25]);
        assert_eq!(fit(150), [0., 1., 1.]);
        assert_eq!(fit(i32::MAX), [0., 1., 1.]);
        for v in 65..=150 {
            let [small, full, gravity] = fit(v);
            assert!(small * full == 0. && gravity <= full);
        }
    }
}
