//! Independent eyelid travel, delayed iris springs and lip articulation.
//! All clocks are in seconds. Only the embedded phase tables use milliseconds.
use crate::rig::Rig;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const PER_EYE: usize = 26;
const PARTS: usize = PER_EYE * 2;
const DOWN: usize = 4;
const CLOSE: f32 = 0.110;
const RELEASE: f32 = CLOSE + 0.060;
const OPEN: f32 = 0.155;
const LIPS: [&str; 9] = [
    "Smile", "Frown", "AA", "IH", "OU", "EE", "OH", "LipPress", "LipSoft",
];
type LipWeights = [f32; LIPS.len()];

#[derive(Deserialize)]
struct Layer {
    part: String,
    down: String,
    up: String,
    period: f32,
    #[serde(rename = "periodR")]
    period_r: f32,
    damping: f32,
    gain: f32,
}

#[derive(Deserialize)]
struct Propagation {
    name: String,
    sign: f32,
    lag: HashMap<String, f32>,
}

struct Channel {
    label: String,
    down: String,
    up: String,
    omega: f32,
    damping: f32,
    gain: f32,
}

struct Direction {
    name: String,
    sign: f32,
    lag: [f32; PARTS],
    end_hit: f32,
}

struct Tables {
    channels: [Channel; PARTS],
    directions: [Direction; 8],
}

// Resolve channel names and side-specific timing only once. The per-frame
// paths require neither JSON lookups nor temporary strings.
fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let layers: [Layer; PER_EYE] =
            serde_json::from_str(include_str!("../assets/eye-motion.json"))
                .expect("invalid embedded eye layers");
        let modes: [Propagation; 8] =
            serde_json::from_str(include_str!("../assets/eye-directions.json"))
                .expect("invalid embedded eye directions");
        let side = |i| if i < PER_EYE { "L" } else { "R" };
        let keys: [String; PARTS] =
            std::array::from_fn(|i| format!("{}.{}", layers[i % PER_EYE].part, side(i)));
        let channels = std::array::from_fn(|i| {
            let item = &layers[i % PER_EYE];
            let (prefix, period) = if i < PER_EYE {
                ("Links", item.period)
            } else {
                ("Rechts", item.period_r)
            };
            let part = item
                .part
                .replace("Lagoon", "Irisrand")
                .replace("Pupil", "Pupille")
                .replace("Ray", "Farbstrahl ")
                .replace("Shine", "Lichtreflex ");
            Channel {
                label: format!("{prefix} · {part}"),
                down: format!("{}.{}", item.down, side(i)),
                up: format!("{}.{}", item.up, side(i)),
                omega: std::f32::consts::TAU * 1000.0 / period,
                damping: item.damping,
                gain: item.gain,
            }
        });
        let directions = modes.map(|m| {
            let lag: [f32; PARTS] = std::array::from_fn(|i| m.lag[&keys[i]] * 0.001);
            Direction {
                name: m.name,
                sign: m.sign,
                end_hit: 0.100 + lag.iter().copied().fold(0.0, f32::max),
                lag,
            }
        });
        Tables {
            channels,
            directions,
        }
    })
}

fn smooth(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Copy, Debug)]
enum Motion {
    Preview(Option<usize>),
    Blink,
    // Both lids were already closed. Reveal the rebound before closing again.
    Peek,
    Travel {
        opening: bool,
        manual: bool,
        origin: f32,
    },
}

#[derive(Clone, Debug)]
struct Play {
    motion: Motion,
    from: f32,
    initial: [f32; PER_EYE],
    strength: f32,
    age: f64,
}

struct Phase {
    lid: f32,
    time: f32,
    hit: f32,
    ring: f32,
}

impl Phase {
    fn blink(from: f32, to: f32, time: f32, hit: f32) -> Self {
        let lid = if time < RELEASE {
            mix(from, 1.0, smooth(time / CLOSE))
        } else {
            mix(1.0, to, smooth((time - RELEASE) / OPEN))
        };
        Self {
            lid,
            time,
            hit,
            ring: (1.0 - to).sqrt(),
        }
    }

    fn displacement(&self, c: &Channel, lag: f32, sign: f32) -> f32 {
        let local = self.time - lag;
        let tap = self.hit * 0.72 * (1.0 - (20.0 * local - 1.0).abs()).max(0.0);
        let t = local - 0.270;
        let envelope = (16.0 * t + 1.0)
            .min(12.0 * (1.0 - self.time))
            .clamp(0.0, 1.0);
        // The tap and the damped rebound travel along the same wavefront.
        let wave = if self.ring == 0.0 || envelope == 0.0 {
            0.0
        } else {
            self.ring * (c.omega * t).cos() * envelope * (-c.damping * (t - 0.100).max(0.0)).exp()
        };
        sign * c.gain * (tap.max(wave) - (-wave).max(0.0))
    }
}

impl Play {
    fn phase(&self, to: f32, end_hit: f32) -> Option<Phase> {
        let age = self.age as f32;
        let strength = self.strength;
        match self.motion {
            Motion::Preview(_) => (age < 1.0).then_some(Phase {
                lid: 0.0,
                time: age,
                hit: 1.0,
                ring: 1.0,
            }),
            Motion::Blink => (age < 1.0).then(|| Phase::blink(self.from, to, age, strength)),
            Motion::Peek => {
                let lid = if age < 0.500 {
                    self.from * (1.0 - smooth(age / OPEN))
                } else {
                    smooth((age - 0.500) / CLOSE)
                };
                (age + RELEASE < 1.0).then_some(Phase {
                    lid,
                    time: age + RELEASE,
                    hit: 0.0,
                    ring: strength,
                })
            }
            Motion::Travel {
                opening, manual, ..
            } => {
                let span = (to - self.from).abs();
                let base = if opening { OPEN } else { CLOSE };
                let duration = if manual {
                    (base * span.sqrt()).max(0.028)
                } else {
                    base
                };
                let u = (age / duration).min(1.0);
                let travel = if manual && span < 0.25 {
                    ease_out(u)
                } else {
                    smooth(u)
                };
                let lid = if u >= 1.0 {
                    to
                } else {
                    mix(self.from, to, travel)
                };
                // A short drag changes travel time only. The springs retain
                // the same physical period after the eyelid reaches its goal.
                let elapsed = if age < duration {
                    base * u
                } else {
                    base + (age - duration)
                };
                if opening {
                    let time = elapsed + RELEASE;
                    (time < 1.0).then_some(Phase {
                        lid,
                        time,
                        hit: 0.0,
                        ring: strength,
                    })
                } else {
                    (elapsed < end_hit).then_some(Phase {
                        lid,
                        time: elapsed,
                        hit: strength,
                        ring: 0.0,
                    })
                }
            }
        }
    }
}

#[derive(Default, Clone, Debug)]
struct Eye {
    lid: f32,
    target: f32,
    offsets: [f32; PER_EYE],
    play: Option<Play>,
}

impl Eye {
    fn start(&mut self, motion: Motion, strength: f32) {
        self.play = Some(Play {
            motion,
            from: self.lid,
            initial: self.offsets,
            strength,
            age: 0.0,
        });
    }

    fn travel(&mut self, to: f32, manual: bool) {
        // Repeated UI snapshots, including mouth-only changes, leave a
        // running blink or preview alone.
        if self.target == to {
            return;
        }
        let opening = to < self.lid;
        let origin = match self.play.as_ref().map(|p| p.motion) {
            Some(Motion::Travel {
                opening: prev,
                manual: true,
                origin,
            }) if manual && prev == opening => origin,
            _ => self.lid,
        };
        self.target = to;
        self.start(
            Motion::Travel {
                opening,
                manual,
                origin,
            },
            (to - origin).abs().sqrt(),
        );
    }

    fn tick(&mut self, base: usize, dt: f32, slow: bool, idle: Option<f32>, direction: &Direction) {
        let phase = if let Some(p) = &mut self.play {
            let half = slow && !matches!(p.motion, Motion::Travel { .. });
            p.age += f64::from(dt) * if half { 0.5 } else { 1.0 };
            p.phase(self.target, direction.end_hit)
        } else {
            idle.map(|t| Phase::blink(0.0, 0.0, t, 1.0))
        };
        let Some(phase) = phase else {
            self.lid = self.target;
            self.offsets.fill(0.0);
            self.play = None;
            return;
        };
        self.lid = phase.lid;
        let solo = match self.play.as_ref().map(|p| p.motion) {
            Some(Motion::Preview(index)) => index,
            _ => None,
        };
        let residual = self
            .play
            .as_ref()
            .map_or(0.0, |p| 1.0 - smooth(p.age as f32 / 0.054));
        let channels = &tables().channels;
        for (index, out) in self.offsets.iter_mut().enumerate() {
            let i = base + index;
            if solo.is_some_and(|selected| selected != i) {
                *out = 0.0;
                continue;
            }
            let previous = self.play.as_ref().map_or(0.0, |p| p.initial[index]);
            let wave = phase.displacement(&channels[i], direction.lag[i], direction.sign);
            *out = (wave + residual * previous).clamp(-1.0, 1.0);
        }
    }
}

#[derive(Clone, Debug)]
struct Speech {
    from: LipWeights,
    duration: f32,
    age: f64,
    contact: bool,
    manual: bool,
}

#[derive(Default, Clone, Debug)]
struct Mouth {
    weights: LipWeights,
    target: LipWeights,
    opened: bool,
    play: Option<Speech>,
}

fn lip_contact(t: f32) -> (f32, f32) {
    let press = if t <= 0.042 {
        0.60 * smooth(t / 0.042)
    } else if t <= 0.103 {
        0.60 - 0.55 * smooth((t - 0.042) / 0.061)
    } else if t <= 0.158 {
        0.05 + 0.13 * smooth((t - 0.103) / 0.055)
    } else {
        0.18 * (1.0 - smooth((t - 0.158) / 0.110))
    };
    let soft = if t < 0.105 {
        smooth((t - 0.046) / 0.059)
    } else {
        1.0 - smooth((t - 0.105) / 0.097)
    };
    (press, 0.35 * soft)
}

impl Mouth {
    fn travel(&mut self, smile: f32, vowel: f32, sound: &str, manual: bool) {
        let mut target = [0.0; LIPS.len()];
        target[0] = smile.max(0.0);
        target[1] = (-smile).max(0.0);
        let channel = match sound {
            "IH" | "I" => 3,
            "OU" | "U" => 4,
            "EE" | "E" => 5,
            "OH" | "O" => 6,
            _ => 2,
        };
        target[channel] = vowel;
        if self.target == target {
            return;
        }
        let contact = vowel == 0.0 && self.opened;
        if vowel > 0.04 {
            self.opened = true;
        }
        if contact {
            self.opened = false;
        }
        let span = self.weights[..7]
            .iter()
            .zip(&target[..7])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        self.target = target;
        self.play = Some(Speech {
            from: self.weights,
            duration: if manual {
                0.026 + 0.072 * span.sqrt()
            } else {
                0.144
            },
            age: 0.0,
            contact,
            manual,
        });
    }

    fn tick(&mut self, dt: f32) {
        let Some(p) = &mut self.play else { return };
        p.age += f64::from(dt);
        let age = p.age as f32;
        let t = age - p.duration;
        let tail = if p.contact { 0.268 } else { 0.0 };
        if t >= tail {
            self.weights = self.target;
            self.play = None;
            return;
        }
        let u = (age / p.duration).min(1.0);
        let blend = if p.manual { ease_out(u) } else { smooth(u) };
        for ((w, a), b) in self.weights.iter_mut().zip(p.from).zip(self.target) {
            *w = mix(a, b, blend);
        }
        if p.contact {
            let (press, soft) = lip_contact(t);
            self.weights[7] += press;
            self.weights[8] += soft;
        }
    }
}

/// UI-facing controls. The 52 layer strengths use the source order,
/// all 26 left-eye layers followed by all 26 right-eye layers.
#[derive(Clone, Debug)]
pub struct Face {
    pub gain: f32,
    pub direction: usize,
    pub slow: bool,
    pub strengths: [f32; PARTS],
    eyes: [Eye; 2],
    mouth: Mouth,
}

impl Default for Face {
    fn default() -> Self {
        Self {
            gain: 1.0,
            direction: DOWN,
            slow: false,
            strengths: [0.97; PARTS],
            eyes: Default::default(),
            mouth: Mouth::default(),
        }
    }
}

impl Face {
    fn direction_data(&self) -> &'static Direction {
        let modes = &tables().directions;
        modes.get(self.direction).unwrap_or(&modes[DOWN])
    }

    pub fn mode(&self) -> String {
        self.direction_data().name.clone()
    }

    pub fn part(&self, i: usize) -> String {
        tables()
            .channels
            .get(i)
            .map_or_else(String::new, |c| c.label.clone())
    }

    pub fn active(&self) -> bool {
        self.mouth.play.is_some() || self.eyes.iter().any(|e| e.play.is_some())
    }

    /// Manual sliders in percent. Signed smile controls both mouth corners.
    pub fn expression(&mut self, blink_l: i32, blink_r: i32, smile: i32, vowel: i32, sound: &str) {
        self.set([blink_l, blink_r], smile, vowel, sound, true);
    }

    /// Poses have the same endpoints as sliders but use a fixed crossfade.
    pub fn preset(&mut self, blink_l: i32, blink_r: i32, smile: i32, vowel: i32, sound: &str) {
        self.set([blink_l, blink_r], smile, vowel, sound, false);
    }

    fn set(&mut self, lids: [i32; 2], smile: i32, vowel: i32, sound: &str, manual: bool) {
        let lids = lids.map(|value| value.clamp(0, 100) as f32 / 100.0);
        // A new eyelid gesture ends the whole preview, even if it is
        // currently soloing a detail on the opposite side.
        if !manual || self.eyes.iter().zip(lids).any(|(eye, to)| eye.target != to) {
            for eye in &mut self.eyes {
                if matches!(
                    eye.play.as_ref().map(|p| p.motion),
                    Some(Motion::Preview(_))
                ) {
                    *eye = Eye::default();
                }
            }
        }
        for (eye, value) in self.eyes.iter_mut().zip(lids) {
            eye.travel(value, manual);
        }
        self.mouth.travel(
            smile.clamp(-100, 100) as f32 / 100.0,
            vowel.clamp(0, 100) as f32 / 100.0,
            sound,
            manual,
        );
    }

    /// Return to the displayed expression, even for a wink or closed eyes.
    pub fn blink(&mut self) {
        let shut = self.eyes.iter().all(|e| e.target == 1.0);
        for eye in &mut self.eyes {
            if shut {
                eye.start(Motion::Peek, eye.lid.sqrt());
            } else {
                eye.start(Motion::Blink, (1.0 - eye.lid).sqrt());
            }
        }
    }

    /// Open the lids and preview all channels or a single global layer index.
    pub fn wave(&mut self, solo: Option<usize>) {
        if solo.is_some_and(|i| i >= PARTS) {
            return;
        }
        for (side, eye) in self.eyes.iter_mut().enumerate() {
            *eye = Eye::default();
            if solo.is_none() || solo.map(|i| i / PER_EYE) == Some(side) {
                eye.start(Motion::Preview(solo), 1.0);
            }
        }
    }

    /// Elapsed time and optional absolute age of the looping blink, in seconds.
    pub fn tick(&mut self, dt: f32, idle_blink: Option<f32>) {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let direction = self.direction_data();
        let idle = idle_blink.filter(|t| {
            (0.0..1.0).contains(t)
                && self
                    .eyes
                    .iter()
                    .all(|e| e.play.is_none() && e.target == 0.0)
        });
        for (side, eye) in self.eyes.iter_mut().enumerate() {
            eye.tick(side * PER_EYE, dt, self.slow, idle, direction);
        }
        self.mouth.tick(dt);
    }

    pub fn apply(&self, rig: &mut Rig, joy: f32) {
        self.write(joy, |key, value| {
            rig.weight(key, value);
        });
    }

    fn write(&self, joy: f32, mut emit: impl FnMut(&str, f32)) {
        let gain = self.gain.max(0.0).min(3.0);
        let channels = &tables().channels;
        for (side, eye) in self.eyes.iter().enumerate() {
            emit(["Blink.L", "Blink.R"][side], eye.lid);
            for (index, &offset) in eye.offsets.iter().enumerate() {
                let i = side * PER_EYE + index;
                let c = &channels[i];
                let value = offset * self.strengths[i].max(0.0).min(1.0) * gain;
                // Scale the signed spring before splitting it into positive
                // morphs. Always clear the opposite key, including at rest.
                emit(&c.down, value.max(0.0));
                emit(&c.up, (-value).max(0.0));
            }
        }
        let mut lips = self.mouth.weights;
        if self.mouth.play.is_none() && lips.iter().all(|&w| w == 0.0) {
            lips[0] = joy.max(0.0).min(1.0);
        }
        // Two additive shapes per side. The open cheek lift fades into
        // a closed smile arch. Neither borrows any of the iris spring.
        let smile = (1.35 * lips[0]).clamp(0.0, 1.0);
        for (side, eye) in self.eyes.iter().enumerate() {
            emit(["Cheer.L", "Cheer.R"][side], smile * (1. - eye.lid));
            emit(["Joy.L", "Joy.R"][side], smile * eye.lid);
        }
        for (key, value) in LIPS.into_iter().zip(lips) {
            emit(key, value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.00003,
            "{actual} vs {expected}"
        );
    }

    // Test the same positive morph stream passed to Rig::weight. A missing
    // zero here could leave a stale key behind on a subsequent frame.
    fn sample(face: &Face, joy: f32) -> HashMap<String, f32> {
        let mut out = HashMap::new();
        face.write(joy, |name, value| {
            assert!((0.0..=3.0).contains(&value), "{name}: {value}");
            assert!(out.insert(name.to_owned(), value).is_none());
        });
        assert_eq!(out.len(), 119);
        for c in &tables().channels {
            assert!(out[&c.down] == 0.0 || out[&c.up] == 0.0);
        }
        out
    }

    #[test]
    fn cheek_lift_follows_smile_and_lids_independently_of_the_eye_spring() {
        let mut face = Face::default();
        for gain in [0., 1., 3.] {
            face.gain = gain;
            face.eyes[0].lid = 0.25;
            face.eyes[1].lid = 1.;
            let a = sample(&face, 0.4);
            close(a["Joy.L"], 0.135);
            close(a["Cheer.L"], 0.405);
            close(a["Joy.R"], 0.54);
            close(a["Cheer.R"], 0.);
            let b = sample(&face, 1.);
            close(b["Joy.L"] + b["Cheer.L"], 1.);
            close(b["Joy.R"], 1.);
            let rest = sample(&face, 0.);
            for k in ["Cheer.L", "Cheer.R", "Joy.L", "Joy.R"] {
                close(rest[k], 0.);
            }
            close(rest["Blink.L"], 0.25);
            close(rest["Blink.R"], 1.);
        }
    }

    #[test]
    fn neutral_labels_and_all_morph_targets() {
        let face = Face::default();
        assert_eq!(face.mode(), "Nach unten");
        assert_eq!(face.part(0), "Links · Irisrand");
        assert_eq!(face.part(1), "Links · Pupille");
        assert_eq!(face.part(14), "Links · Farbstrahl 13");
        assert_eq!(face.part(26), "Rechts · Irisrand");
        assert_eq!(face.part(51), "Rechts · Lichtreflex 11");
        assert_eq!(face.strengths, [0.97; 52]);
        assert!(!face.active());
        assert!(sample(&face, 0.0).values().all(|&x| x == 0.0));
    }

    #[test]
    fn native_rig_receives_overdrive_and_releases_the_opposite_key() {
        let doc = serde_json::json!({
            "skins": [{"joints": [0]}],
            "nodes": [{"name": "root", "rotation": [0,0,0,1]}]
        });
        let mut rig = Rig::new(&doc, std::iter::once(glam::Mat4::IDENTITY)).unwrap();
        rig.weight("Bell", 0.52);
        let mut face = Face {
            direction: 0,
            gain: 3.0,
            ..Default::default()
        };
        face.wave(Some(1));
        face.tick(0.270, None);
        face.apply(&mut rig, 0.42);
        close(rig.weights["PupilDown.L"], 2.91);
        close(rig.weights["Smile"], 0.42);
        // Half a pupil oscillation later, only the up key is active.
        face.tick(0.133, None);
        face.apply(&mut rig, 0.0);
        assert!(rig.weights["PupilUp.L"] > 1.0);
        close(rig.weights["PupilDown.L"], 0.0);
        close(rig.weights["Smile"], 0.0);
        face.tick(0.600, None);
        face.apply(&mut rig, 0.0);
        close(rig.weights["PupilUp.L"], 0.0);
        close(rig.weights["Bell"], 0.52);
    }

    #[test]
    fn a_lid_drag_ends_the_other_eyes_solo_but_speech_does_not() {
        let mut face = Face {
            direction: 0,
            ..Default::default()
        };
        face.wave(Some(27));
        face.tick(0.272, None);
        close(sample(&face, 0.0)["PupilDown.R"], 0.97);
        face.expression(0, 0, 0, 60, "EE");
        face.tick(0.0, None);
        close(sample(&face, 0.0)["PupilDown.R"], 0.97);
        face.expression(100, 0, 0, 60, "EE");
        face.tick(0.055, None);
        let weights = sample(&face, 0.0);
        close(weights["Blink.L"], 0.5);
        close(weights["Blink.R"], 0.0);
        close(weights["PupilDown.R"], 0.0);
        assert!(weights["EE"] > 0.0);
    }

    #[test]
    fn all_eight_directions_match_the_signed_reference() {
        // Independent double-precision samples at 424 ms, before the
        // down/up split. This checks distinct periods, damping and polarity.
        let expected = [
            [
                -0.6505281, -0.6593150, 0.7395692, 0.7903495, -0.2747741, -0.3369048,
            ],
            [
                -0.7654663, -0.8020727, 0.5333018, 0.5891467, 0.6147742, 0.6601851,
            ],
            [
                0.4515616, 0.5016270, 0.9504594, 0.9625900, 0.2768669, -0.5595175,
            ],
            [
                0.2381209, 0.2463880, -0.6901896, -0.6466756, -0.7468342, 0.1959983,
            ],
            [
                0.6047851, 0.5878139, -0.1336566, -0.2024566, -0.8108956, 0.6653223,
            ],
            [
                -0.9567705, -0.9630878, -0.4130059, -0.4710813, 0.2747741, -0.4367987,
            ],
            [
                -0.6731522, -0.6821639, 0.8480643, 0.8098273, 0.1831798, 0.0192657,
            ],
            [
                -0.6731522, -0.6821639, 0.8480643, 0.8098273, 0.5330124, -0.6081958,
            ],
        ];
        let pairs = [
            ("PupilDown.L", "PupilUp.L"),
            ("PupilDown.R", "PupilUp.R"),
            ("Jelly.L", "Stretch.L"),
            ("Jelly.R", "Stretch.R"),
            ("Shine07Down.R", "Shine07Up.R"),
            ("Ray11Down.L", "Ray11Up.L"),
        ];
        for (direction, row) in expected.into_iter().enumerate() {
            let mut face = Face {
                direction,
                ..Default::default()
            };
            face.wave(None);
            face.tick(0.424, None);
            let weights = sample(&face, 0.0);
            for ((down, up), value) in pairs.into_iter().zip(row) {
                close(weights[down] - weights[up], value);
            }
            face.tick(0.6, None);
            assert!(!face.active());
            assert!(sample(&face, 0.0).values().all(|&v| v == 0.0));
        }
    }

    #[test]
    fn every_layer_has_an_isolated_preview_and_live_strength() {
        let mut face = Face {
            direction: 0,
            gain: 3.0,
            ..Default::default()
        };
        for (i, c) in tables().channels.iter().enumerate() {
            face.strengths.fill(1.0);
            face.wave(Some(i));
            let lag = face.direction_data().lag[i];
            face.tick(lag + 0.050, None);
            let w = sample(&face, 0.0);
            close(w[&c.down], 3.0 * 0.72 * c.gain);
            assert_eq!(w.values().filter(|&&v| v != 0.0).count(), 1);
            face.tick(0.220, None);
            close(sample(&face, 0.0)[&c.down], 3.0 * c.gain);
            face.strengths[i] = 0.0;
            assert!(sample(&face, 0.0).values().all(|&v| v == 0.0));
        }
    }

    #[test]
    fn blink_timing_and_gain_do_not_change_each_other() {
        let mut face = Face {
            direction: 0,
            gain: 0.0,
            ..Default::default()
        };
        face.blink();
        face.tick(0.055, None);
        let half = sample(&face, 0.0);
        close(half["Blink.L"], 0.5);
        close(half["PupilDown.L"], 0.0);
        face.gain = 3.0;
        let boosted = sample(&face, 0.0);
        close(boosted["Blink.L"], 0.5);
        assert!(boosted["PupilDown.L"] > 1.0);
        face.tick(0.055, None);
        close(sample(&face, 0.0)["Blink.R"], 1.0);
        face.tick(0.060, None);
        close(sample(&face, 0.0)["Blink.R"], 1.0);
        face.tick(0.0775, None);
        close(sample(&face, 0.0)["Blink.R"], 0.5);
        face.tick(0.0775, None);
        close(sample(&face, 0.0)["Blink.R"], 0.0);
        assert!(face.active());
        face.tick(0.700, None);
        assert!(!face.active());
    }

    #[test]
    fn idle_presets_and_slow_preview_use_separate_clocks() {
        let mut face = Face {
            slow: true,
            ..Default::default()
        };
        face.tick(0.0, Some(0.110));
        close(sample(&face, 0.0)["Blink.L"], 1.0);
        face.tick(0.0, None);
        close(sample(&face, 0.0)["Blink.L"], 0.0);
        face.blink();
        face.tick(0.110, Some(0.110));
        close(sample(&face, 0.0)["Blink.L"], 0.5);
        face.tick(2.0, None);
        face.preset(100, 0, 95, 0, "AA");
        face.tick(0.110, None);
        close(sample(&face, 0.0)["Blink.L"], 1.0);
        face.tick(0.350, Some(0.110));
        close(sample(&face, 0.0)["Blink.R"], 0.0);
        face.blink();
        face.tick(2.1, None);
        let wink = sample(&face, 0.0);
        close(wink["Blink.L"], 1.0);
        close(wink["Blink.R"], 0.0);
        close(wink["Smile"], 0.95);
        face.preset(100, 100, 42, 84, "AA");
        face.tick(0.4, None);
        face.blink();
        face.tick(0.4, None);
        close(sample(&face, 0.0)["Blink.L"], 0.0);
        face.tick(1.4, None);
        let restored = sample(&face, 0.0);
        close(restored["Blink.L"], 1.0);
        close(restored["Blink.R"], 1.0);
        close(restored["AA"], 0.84);
    }

    #[test]
    fn retargeting_preserves_the_drag_and_mouth_input_leaves_eyes_alone() {
        let mut face = Face::default();
        face.expression(25, 0, 0, 0, "AA");
        face.tick(0.025, None);
        let before = sample(&face, 0.0);
        face.expression(100, 0, 0, 0, "AA");
        face.tick(0.0, None);
        let after = sample(&face, 0.0);
        for (key, value) in before {
            close(after[&key], value);
        }
        close(face.eyes[0].play.as_ref().unwrap().strength, 1.0);
        face.tick(0.04, None);
        let mut reference = face.clone();
        face.expression(100, 0, -55, 90, "OH");
        face.tick(0.06, None);
        reference.tick(0.06, None);
        let frame = sample(&face, 1.0);
        for (key, value) in sample(&reference, 0.0) {
            if !LIPS.contains(&key.as_str()) {
                close(frame[&key], value)
            }
        }
        assert!(frame["Frown"] > 0.0 && frame["OH"] > 0.0);
        close(frame["Smile"], 0.0);
    }

    #[test]
    fn vowel_crossfade_contact_and_loop_smile() {
        let mut face = Face::default();
        close(sample(&face, 0.42)["Smile"], 0.42);
        face.expression(0, 0, 0, 100, "AA");
        face.tick(0.049, None);
        close(sample(&face, 1.0)["AA"], 0.875);
        face.preset(0, 0, 0, 100, "OH");
        face.tick(0.072, None);
        let mix = sample(&face, 0.42);
        close(mix["AA"], 0.4375);
        close(mix["OH"], 0.5);
        close(mix["Smile"], 0.0);
        for sound in ["IH", "OU", "EE", "AA", "OH"] {
            face.preset(0, 0, 0, 100, sound);
            face.tick(0.150, None);
            close(sample(&face, 0.0)[sound], 1.0);
        }
        face.expression(0, 0, 0, 0, "OH");
        face.tick(0.140, None);
        close(sample(&face, 0.0)["LipPress"], 0.60);
        face.tick(0.061, None);
        close(sample(&face, 0.0)["LipPress"], 0.05);
        face.tick(0.002, None);
        close(sample(&face, 0.0)["LipSoft"], 0.35);
        face.tick(0.053, None);
        close(sample(&face, 0.0)["LipPress"], 0.18);
        face.tick(0.120, None);
        assert!(!face.active());
        close(sample(&face, 0.42)["Smile"], 0.42);
        close(sample(&face, 0.0)["LipSoft"], 0.0);
    }
}
