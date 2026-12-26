//! The 48 Hz performance is baked once and embedded with the application.
//! Decode it on first use, then sample the typed tracks without allocations.
use super::{flight, Group, Motion, Rig, GROUPS, IDLE_DURATION, MEMORY};
use glam::{vec3, Vec2, Vec3};
use serde::Deserialize;
use std::{
    collections::HashMap,
    ops::{Add, Mul},
    sync::OnceLock,
};

#[derive(Deserialize)]
struct Performance {
    fps: f64,
    frames: usize,
    groups: HashMap<String, Vec<String>>,
    rotations: HashMap<String, Vec<[f32; 3]>>,
    soft: HashMap<String, Vec<f32>>,
    blinks: Vec<f64>,
}

pub(super) fn data() -> &'static Clip {
    static CLIP: OnceLock<Clip> = OnceLock::new();
    CLIP.get_or_init(Clip::load)
}

pub(super) struct Clip {
    pub(super) blinks: Vec<f64>,
    fps: f64,
    frames: usize,
    tracks: Vec<Track>,
    tissue: Vec<SoftTrack>,
}

struct Track {
    name: String,
    group: Group,
    angles: Vec<Vec3>,
    response: Option<Response>,
}

struct SoftTrack {
    down: &'static str,
    up: &'static str,
    group: Group,
    support: f32,
    delay: f32,
    frequency: f32,
    damping: f32,
    samples: Vec<f32>,
}

struct Response {
    delay: f32,
    frequency: f32,
    damping: f32,
    across: Vec3,
    vertical: Vec3,
}

impl Response {
    /// Resolve incoming screen-space impulses in each joint's local frame.
    /// More distal links are softer and receive each impulse a little later.
    fn for_joint(name: &str) -> Option<Self> {
        let mut fields = name.split('.');
        let kind = fields.next()?;
        let link = fields.next()?;
        let side = if name.ends_with(".R") { -1.0 } else { 1.0 };
        let i = link.parse::<usize>().unwrap_or(1).saturating_sub(1) as f32;
        let (delay, frequency, damping, across, vertical) = match kind {
            "ear" => {
                let tip = if link == "tip" { 1.0 } else { 0.0 };
                (
                    0.024 * tip,
                    32.0 - 4.0 * tip + side * 0.7,
                    8.7 - tip,
                    vec3(side * 0.52, 0.0, 2.8 + 1.8 * tip),
                    vec3(1.75 + 1.35 * tip, 0.0, side * (1.1 + tip)),
                )
            }
            "fringe" => (
                0.025 * i,
                21.0 - 3.0 * i + side * 0.44,
                6.1,
                Vec3::Z * (0.85 + 0.44 * i),
                -Vec3::X * (0.44 + 0.23 * i),
            ),
            "twin" => {
                let f = i / 7.0;
                let scale = if side > 0.0 { 0.79 } else { 1.0 };
                let x = 0.16 + 0.42 * f;
                let z = 0.28 + 1.05 * f;
                (
                    0.024 * i,
                    13.6 - 3.3 * f + side * 0.34,
                    4.65 - 1.2 * f,
                    vec3(x * side * 0.23, 0.13 + 0.48 * f, z) * scale,
                    vec3(x * 0.78, 0.0, z * side * 0.21) * scale,
                )
            }
            "tie" => {
                let x = 0.16 + 0.15 * i;
                let z = 1.7 + 0.61 * i;
                (
                    0.023 * i,
                    16.5 - i * 0.92,
                    4.9 - i * 0.23,
                    vec3(x * 0.38, 0.37 + 0.36 * i, z),
                    vec3(x, 0.0, z * 0.31),
                )
            }
            "plume" if link == "ribbon" => (0.19, 19.1, 5.25, Vec3::Z * 5.4, Vec3::X * 5.1),
            "plume" => {
                let f = i / 12.0;
                let x = 0.14 + (std::f32::consts::PI * f).sin() * 1.35;
                let z = 0.11 + f * f * 1.68;
                (
                    0.016 * i,
                    12.1 - 3.7 * f,
                    4.5 - 1.26 * f,
                    vec3(x * 0.24, 0.0, z),
                    vec3(x, 0.0, z * 0.27),
                )
            }
            _ => return None,
        };
        Some(Self {
            delay,
            frequency,
            damping,
            across,
            vertical,
        })
    }
}

// Periodic Catmull-Rom interpolation. Compute all four coefficients only
// once per pose. The last sample in the file duplicates the first one.
struct Phase {
    indices: [usize; 4],
    weights: [f32; 4],
}

impl Phase {
    fn new(frame: f64, count: usize) -> Self {
        let k = frame.floor() as usize % count;
        let t = frame.fract() as f32;
        let t2 = t * t;
        let t3 = t2 * t;
        Self {
            indices: [(k + count - 1) % count, k, (k + 1) % count, (k + 2) % count],
            weights: [
                -0.5 * t + t2 - 0.5 * t3,
                1.0 - 2.5 * t2 + 1.5 * t3,
                0.5 * t + 2.0 * t2 - 1.5 * t3,
                -0.5 * t2 + 0.5 * t3,
            ],
        }
    }

    fn sample<T>(&self, values: &[T]) -> T
    where
        T: Copy + Add<Output = T> + Mul<f32, Output = T>,
    {
        let [a, b, c, d] = self.indices;
        let [x, y, z, w] = self.weights;
        values[a] * x + values[b] * y + values[c] * z + values[d] * w
    }
}

impl Track {
    fn sample(&self, motion: &Motion, phase: &Phase) -> Vec3 {
        let strength = motion.strength(self.group);
        if strength == 0.0 {
            return Vec3::ZERO;
        }
        let mut angles = phase.sample(&self.angles);
        if let Some(response) = &self.response {
            let mut deflection = Vec2::ZERO;
            for pulse in &motion.impulses[self.group as usize] {
                deflection += pulse.response(response.delay, response.frequency, response.damping);
            }
            let mut extra =
                response.across * deflection.x.tanh() + response.vertical * deflection.y.tanh();
            // The tie can lift away from the jacket but must not fold through it.
            if self.group == Group::Tie {
                extra.x = -extra.x.abs()
            }
            angles += extra;
        }
        angles * strength
    }
}

impl SoftTrack {
    fn sample(
        &self,
        motion: &Motion,
        phase: &Phase,
        lag: Option<flight::Frame>,
        index: usize,
    ) -> f32 {
        let strength = motion.strength(self.group);
        if strength == 0.0 {
            return 0.0;
        }
        let mut response = 0.0;
        for pulse in &motion.impulses[self.group as usize] {
            let age = pulse.age as f32;
            let t = age - self.delay;
            if t <= 0.0 {
                continue;
            }
            // A lateral movement loads the two legs in opposite directions.
            let support = self.support * pulse.velocity.x * 0.51;
            let speed = pulse.velocity.y + support;
            let fade = ((MEMORY as f32 - age) * 5.0).clamp(0.0, 1.0);
            response += speed * (self.frequency * t).sin() * (-self.damping * t).exp() * fade;
        }
        let base = phase.sample(&self.samples);
        let value = if let Some(frame) = lag {
            let follow = frame.body(index);
            // Positive weights mean down. The delayed layer falls behind
            // during take-off and keeps moving up as the body descends.
            0.46 * base + 0.91 * response.tanh() - 0.88 * follow.lift
                + 0.10 * self.support * follow.sweep
        } else {
            base + 0.84 * response.tanh()
        };
        // One authored excursion is 17, 11 or 8 mm. Apply the user gain
        // after bounding the response, so values above 100% still work.
        value.clamp(-1.0, 1.0) * strength
    }
}

impl Clip {
    fn load() -> Self {
        let mut source: Performance =
            serde_json::from_str(include_str!("../../assets/cat-motion.json"))
                .expect("Eingebettete Bewegungsdaten");
        let frames = source.frames;
        let fps = source.fps;
        assert_eq!(frames as f64 / fps, IDLE_DURATION);
        let mut tracks = Vec::with_capacity(source.rotations.len());
        for &key in &GROUPS[..5] {
            let group = Group::named(key).unwrap();
            for name in source.groups.remove(key).expect("Gelenkgruppe") {
                assert_eq!(Group::for_joint(&name), Some(group));
                let samples = source.rotations.remove(&name).expect("Gelenkrotationen");
                assert_eq!(samples.len(), frames + 1);
                tracks.push(Track {
                    response: Response::for_joint(&name),
                    name,
                    group,
                    angles: samples.into_iter().map(Vec3::from_array).collect(),
                });
            }
        }
        let tissue = [
            (
                "Torso",
                "TorsoDown",
                "TorsoUp",
                Group::Torso,
                0.0,
                0.032,
                22.4,
                6.65,
            ),
            (
                "Belly",
                "BellyDown",
                "BellyUp",
                Group::Belly,
                0.0,
                0.043,
                20.8,
                6.05,
            ),
            (
                "Thigh.L",
                "ThighDown.L",
                "ThighUp.L",
                Group::Thighs,
                1.0,
                0.021,
                25.3,
                7.3,
            ),
            (
                "Thigh.R",
                "ThighDown.R",
                "ThighUp.R",
                Group::Thighs,
                -1.0,
                0.029,
                24.6,
                7.1,
            ),
        ]
        .into_iter()
        .map(
            |(key, down, up, group, support, delay, frequency, damping)| {
                let samples = source.soft.remove(key).expect("Formschlüsseldaten");
                assert_eq!(samples.len(), frames + 1);
                SoftTrack {
                    down,
                    up,
                    group,
                    support,
                    delay,
                    frequency,
                    damping,
                    samples,
                }
            },
        )
        .collect();
        Self {
            frames,
            fps,
            tracks,
            tissue,
            blinks: source.blinks,
        }
    }

    pub(super) fn apply(&self, motion: &Motion, rig: &mut Rig, lag: Option<flight::Frame>) {
        let phase = Phase::new(motion.time * self.fps, self.frames);
        for track in &self.tracks {
            let d = track.sample(motion, &phase);
            if d != Vec3::ZERO {
                rig.tilt(&track.name, d.x, d.y, d.z);
            }
        }
        for (i, tissue) in self.tissue.iter().enumerate() {
            let w = tissue.sample(motion, &phase, lag, i);
            rig.weight(tissue.down, w.max(0.0));
            rig.weight(tissue.up, (-w).max(0.0));
        }
    }
}
