//! Local pose animation. The renderer passes elapsed seconds to `advance`
//! and applies the resulting offsets to a fresh pose with `apply`.
//! All clocks are in seconds. Bone angles are in degrees, lengths in metres.
use crate::rig::Rig;
use glam::Vec2;

mod clip;
mod flight;
mod jump;
#[cfg(test)]
mod tests;

pub const GROUPS: [&str; 8] = [
    "Schweif",
    "Ohren",
    "Haare",
    "Krawatte",
    "Haltung",
    "Brust",
    "Bauch",
    "Oberschenkel",
];
const IDLE_DURATION: f64 = 12.0;
const MEMORY: f64 = 2.65;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Tail,
    Ears,
    Hair,
    Tie,
    Posture,
    Torso,
    Belly,
    Thighs,
}

impl Group {
    fn named(key: &str) -> Option<Self> {
        Some(match key {
            "Schweif" | "tail" => Self::Tail,
            "Ohren" | "ears" => Self::Ears,
            "Haare" | "hair" => Self::Hair,
            "Krawatte" | "tie" => Self::Tie,
            "Haltung" | "posture" => Self::Posture,
            "Brust" | "torso" => Self::Torso,
            "Bauch" | "belly" => Self::Belly,
            "Oberschenkel" | "thighs" => Self::Thighs,
            _ => return None,
        })
    }

    fn for_joint(name: &str) -> Option<Self> {
        Some(match name.split('.').next()? {
            "plume" => Self::Tail,
            "ear" => Self::Ears,
            "twin" | "fringe" => Self::Hair,
            "tie" => Self::Tie,
            "spine" | "chest" | "head" => Self::Posture,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    On,
    Paused,
    Off,
}

#[derive(Clone, Copy, Debug)]
struct Kick {
    age: f64,
    velocity: Vec2,
}

impl Kick {
    /// Analytic displacement following a velocity impulse. A short fade
    /// makes discarding old impulses continuous even on a delayed frame.
    fn response(&self, delay: f32, frequency: f32, damping: f32) -> Vec2 {
        let age = self.age as f32;
        let t = age - delay;
        if t <= 0.0 {
            return Vec2::ZERO;
        }
        let envelope = (-damping * t).exp() * ((MEMORY as f32 - age) * 5.0).clamp(0.0, 1.0);
        let phase = frequency * t;
        self.velocity * Vec2::new(phase.sin(), (1.16 * phase).sin()) * envelope
    }
}

#[derive(Clone, Debug)]
pub struct Motion {
    mode: Mode,
    time: f64,
    dancing: Option<f64>,
    gains: [f32; GROUPS.len()],
    impulses: [Vec<Kick>; GROUPS.len()],
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            mode: Mode::On,
            time: 0.0,
            dancing: None,
            gains: [1.0; GROUPS.len()],
            impulses: std::array::from_fn(|_| Vec::new()),
        }
    }
}

impl Motion {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn mode(&self) -> &'static str {
        match self.mode {
            Mode::On => "on",
            Mode::Paused => "pause",
            Mode::Off => "off",
        }
    }

    pub fn mode_to(&mut self, mode: &str) {
        match mode {
            "on" => self.mode = Mode::On,
            "pause" => self.mode = Mode::Paused,
            "off" => {
                self.mode = Mode::Off;
                self.time = 0.0;
                self.dancing = None;
                for recent in &mut self.impulses {
                    recent.clear();
                }
            }
            _ => {}
        }
    }

    pub fn active(&self) -> bool {
        self.mode == Mode::On && (self.looping() || self.gains.iter().any(|&v| v > 0.0))
    }

    pub fn toggle_loop(&mut self) {
        self.dancing = if self.looping() {
            None
        } else {
            self.mode = Mode::On;
            Some(0.0)
        };
    }

    pub fn looping(&self) -> bool {
        self.dancing.is_some()
    }

    pub fn level(&mut self, key: &str, gain: f32) {
        if let Some(group) = Group::named(key).filter(|_| gain.is_finite()) {
            let gain = gain.clamp(0.0, 3.0);
            self.gains[group as usize] = gain;
            if gain == 0.0 {
                self.impulses[group as usize].clear();
            }
        }
    }

    pub fn gain(&self, key: &str) -> f32 {
        Group::named(key).map_or(0.0, |g| self.gains[g as usize])
    }

    fn strength(&self, group: Group) -> f32 {
        if self.mode == Mode::Off {
            0.0
        } else {
            self.gains[group as usize]
        }
    }

    // Fit one full idle performance into each four-hop turn. Only the
    // authored tracks are retimed. Gravity and springs use real seconds.
    fn clip_rate(&self) -> f64 {
        if self.looping() {
            IDLE_DURATION / jump::DURATION
        } else {
            1.0
        }
    }

    /// The caller can suppress idle blinking during manual eye control.
    pub fn blink_age(&self) -> Option<f32> {
        if self.strength(Group::Posture) == 0.0 {
            return None;
        }
        clip::data().blinks.iter().find_map(|&start| {
            let age = (self.time - start).rem_euclid(IDLE_DURATION) / self.clip_rate();
            (0.0..1.0).contains(&age).then_some(age as f32)
        })
    }

    /// Temporary facial expression and skirt flare, mixed with the authored
    /// pose by the caller so a jump does not overwrite manual settings.
    pub fn joy(&self) -> f32 {
        self.dancing.map_or(0.0, |t| jump::sample(t).joy)
    }

    pub fn flare(&self) -> f32 {
        self.dancing.map_or(0.0, |t| jump::sample(t).flare)
    }

    pub fn height(&self) -> f32 {
        self.dancing.map_or(0.0, |t| jump::sample(t).height)
    }

    /// Integrate high-rate pointer events into 120 Hz bins. Automatic
    /// contacts carry a precise age even when a frame covers several hits.
    fn kick(&mut self, group: Group, x: f32, y: f32, age: f64) {
        let velocity = Vec2::new(x, y);
        if !self.active()
            || self.strength(group) == 0.0
            || !velocity.is_finite()
            || velocity == Vec2::ZERO
        {
            return;
        }
        let recent = &mut self.impulses[group as usize];
        let limit = Vec2::splat(2.4);
        if age == 0.0 {
            if let Some(last) = recent.last_mut().filter(|p| p.age < 1.0 / 120.0) {
                last.velocity = (last.velocity + velocity).clamp(-limit, limit);
                return;
            }
        }
        recent.push(Kick {
            age,
            velocity: velocity.clamp(-limit, limit),
        });
    }

    fn transfer(&mut self, x: f32, y: f32, age: f64) {
        self.kick(Group::Torso, 0.0, y + 0.15 * x, age);
        self.kick(Group::Belly, 0.0, y + 0.19 * x, age);
        self.kick(Group::Thighs, x, y, age);
    }

    fn impulse(&mut self, x: f32, y: f32, age: f64) {
        self.kick(Group::Hair, x, 0.86 * y, age);
        self.kick(Group::Tail, -0.68 * x, 0.76 * y, age);
        self.kick(Group::Ears, -0.81 * x, 0.9 * y, age);
        self.kick(Group::Tie, 0.9 * x, 0.85 * y, age);
        self.transfer(x * 0.45, y * 0.38, age);
    }

    pub fn gesture(&mut self, x: f32, y: f32) {
        self.impulse(x, y, 0.0);
    }

    pub fn control(&mut self, key: &str, delta: f32) {
        match key {
            "yaw" => self.gesture(-delta * 0.084, delta * 0.018),
            "ears" => self.kick(Group::Ears, 0.0, -delta * 0.022, 0.0),
            "hair" => self.kick(Group::Hair, -delta * 0.018, delta.abs() * 0.003, 0.0),
            "tail" => self.kick(Group::Tail, delta * 0.009, -delta * 0.019, 0.0),
            _ => {}
        }
    }

    pub fn joint(&mut self, name: &str, axis: usize, delta: f32) {
        let v = -0.066 * delta;
        let (x, y) = if axis == 0 { (0.0, v) } else { (v, 0.0) };
        match name.split('.').next().unwrap_or_default() {
            "hips" | "root" | "head" | "neck" | "spine" | "chest" => self.gesture(x, y),
            "thigh" | "shin" | "foot" | "upper_arm" | "clavicle" => {
                self.transfer(0.26 * x, 0.46 * y, 0.0)
            }
            _ => {
                if let Some(group) = Group::for_joint(name) {
                    self.kick(group, x, y, 0.0);
                }
            }
        }
    }

    /// Wall-clock pauses do not advance the action or any response envelope.
    pub fn advance(&mut self, dt: f32) {
        if !self.active() || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = f64::from(dt);
        self.time = (self.time + self.clip_rate() * dt) % IDLE_DURATION;
        for recent in &mut self.impulses {
            recent.retain_mut(|pulse| {
                pulse.age += dt;
                pulse.age < MEMORY
            });
        }
        if let Some(before) = self.dancing {
            let after = (before + dt) % jump::DURATION;
            self.dancing = Some(after);
            jump::impacts(after, dt, |x, y, age| self.impulse(x, y, age));
        }
    }

    /// Pose order matters. First plant the feet and swing the arms, then
    /// add the idle performance and finally the inertia of the long chains.
    pub fn apply(&self, rig: &mut Rig) {
        if let Some(t) = self.dancing {
            jump::sample(t).apply(rig);
        }
        let lag = self.dancing.map(flight::Frame::at);
        clip::data().apply(self, rig, lag);
        if let Some(lag) = lag {
            lag.apply(self, rig);
        }
    }
}
