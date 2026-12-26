//! Follow the actual root translation and yaw with damped links.
//! A fixed simulation rate makes the result independent of display refresh,
//! render stalls and the number of times a paused pose is redrawn.
use super::{jump, Group, Motion, Rig};
use std::sync::OnceLock;

const HZ: usize = 240;
const BEAT: usize = (jump::BEAT * HZ as f64) as usize;
const CYCLE: usize = 4 * BEAT;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Lag {
    pub(super) lift: f32,
    pub(super) sweep: f32,
}

type Curve = Box<[Lag]>;
struct Curves {
    hair: [Curve; 8],
    tail: [Curve; 13],
    body: [Curve; 4],
}

fn spring(drive: &[jump::Step], frequency: f32, damping: f32) -> Curve {
    let (mut y, mut vy, mut angle, mut spin) = (0.0, 0.0, 0.0, 0.0);
    let stiffness = frequency * frequency;
    let dt = 1.0 / HZ as f32;
    drive
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let base = step.height - step.crouch;
            if i % BEAT == 0 {
                y = base;
                angle = step.angle;
                vy = 0.0;
                spin = 0.0;
            }
            // Semi-implicit Euler. The forcing terms use metres and radians.
            vy += dt * (stiffness * (base - y) - 2.0 * damping * vy);
            spin += dt * (stiffness * (step.angle - angle) - 2.0 * damping * spin);
            y += dt * vy;
            angle += dt * spin;
            // Settle the very last residual during the rest between beats.
            let t = ((BEAT - i % BEAT) as f32 * dt / 0.18).min(1.0);
            let settle = t * t * (3.0 - 2.0 * t);
            Lag {
                lift: 10.0 * (y - base) * settle,
                sweep: 2.0 * (step.angle - angle) * settle,
            }
        })
        .collect()
}

fn curves() -> &'static Curves {
    static TABLE: OnceLock<Curves> = OnceLock::new();
    TABLE.get_or_init(|| {
        let drive: Vec<_> = (0..CYCLE)
            .map(|i| jump::sample(i as f64 / HZ as f64))
            .collect();
        Curves {
            hair: std::array::from_fn(|i| {
                spring(&drive, 19.0 - 0.74 * i as f32, 6.4 - 0.23 * i as f32)
            }),
            tail: std::array::from_fn(|i| {
                spring(&drive, 18.0 - 0.37 * i as f32, 6.1 - 0.14 * i as f32)
            }),
            body: [(18.9, 6.25), (18.1, 6.05), (21.2, 7.3), (20.7, 7.15)]
                .map(|(w, b)| spring(&drive, w, b)),
        }
    })
}

// A long lock has more travel away from the jacket than towards it.
// Blend the two ranges near zero so the velocity does not snap.
fn fan(x: f32) -> f32 {
    x * (0.5 + 0.5 * x / x.hypot(0.09))
}

#[derive(Clone, Copy)]
pub(super) struct Frame {
    a: usize,
    b: usize,
    fraction: f32,
}

impl Frame {
    pub(super) fn at(seconds: f64) -> Self {
        let frame = seconds.rem_euclid(jump::DURATION) * HZ as f64;
        let a = frame.floor() as usize % CYCLE;
        Self {
            a,
            b: (a + 1) % CYCLE,
            fraction: frame.fract() as f32,
        }
    }

    fn sample(self, curve: &Curve) -> Lag {
        let a = curve[self.a];
        let b = curve[self.b];
        Lag {
            lift: a.lift + (b.lift - a.lift) * self.fraction,
            sweep: a.sweep + (b.sweep - a.sweep) * self.fraction,
        }
    }

    pub(super) fn body(self, index: usize) -> Lag {
        self.sample(&curves().body[index])
    }

    pub(super) fn apply(self, motion: &Motion, rig: &mut Rig) {
        let curves = curves();
        let hair = motion.strength(Group::Hair);
        if hair > 0.0 {
            for ((left, right, bend), curve) in HAIR.into_iter().zip(&curves.hair) {
                let lag = self.sample(curve);
                let lift = (lag.lift * hair).clamp(-0.88, 1.45);
                let sweep = (lag.sweep * hair).clamp(-1.35, 1.35);
                let wide = fan(lift);
                let spread = 0.5 * (lift + wide);
                for (name, side) in [(left, 1.0), (right, -1.0)] {
                    let back = 0.42 * wide + 0.24 * (wide - lift) + (0.20 - 0.34 * side) * sweep;
                    rig.tilt(
                        name,
                        bend * back,
                        0.0,
                        -bend * (side * spread + 0.15 * sweep),
                    );
                }
            }
        }
        let tail = motion.strength(Group::Tail);
        if tail > 0.0 {
            for ((name, drop, rise, support, fan_out), curve) in TAIL.into_iter().zip(&curves.tail)
            {
                let lag = self.sample(curve);
                let lift = (lag.lift * tail).clamp(-1.0, 1.4);
                let sweep = (lag.sweep * tail).clamp(-1.4, 1.4);
                let wide = fan(lift);
                rig.tilt(
                    name,
                    rise * wide + drop * (lift - wide),
                    support * lift,
                    fan_out * wide - 1.3 * sweep,
                );
            }
        }
    }
}

// Degrees per unit of spring displacement. Load is spread across the
// chain with smaller rotations near the attachment and the tapered tip.
const HAIR: [(&str, &str, f32); 8] = [
    ("twin.01.L", "twin.01.R", 0.4),
    ("twin.02.L", "twin.02.R", 1.3),
    ("twin.03.L", "twin.03.R", 2.4),
    ("twin.04.L", "twin.04.R", 4.2),
    ("twin.05.L", "twin.05.R", 5.4),
    ("twin.06.L", "twin.06.R", 6.1),
    ("twin.07.L", "twin.07.R", 5.3),
    ("twin.08.L", "twin.08.R", 3.8),
];

// The tail bends through several differently oriented joint frames.
// Each row holds local X on the way down and up, local Y support, and
// local Z clearance. The tip uncurls as the midsection swings upward.
const TAIL: [(&str, f32, f32, f32, f32); 13] = [
    ("plume.01", 0.0, 0.0, -2.0, 0.0),
    ("plume.02", 0.0, 0.0, -2.7, 0.6),
    ("plume.03", 0.0, 0.0, -2.7, 1.0),
    ("plume.04", 0.5, 0.5, -2.0, 2.0),
    ("plume.05", 1.4, 1.0, -1.6, 3.0),
    ("plume.06", 2.5, 0.5, -1.3, 2.0),
    ("plume.07", 2.7, -2.0, -1.0, 1.0),
    ("plume.08", 1.0, -5.0, 0.0, 0.0),
    ("plume.09", -2.4, -6.0, 0.0, 0.0),
    ("plume.10", -3.4, -5.0, 0.0, 0.0),
    ("plume.11", -2.8, -3.0, 0.0, -2.0),
    ("plume.12", 1.5, 1.0, 0.0, -2.0),
    ("plume.13", 2.0, 2.0, 0.0, 0.0),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chains_trail_launch_float_on_descent_and_settle() {
        let table = curves();
        for curve in table.hair.iter().chain(&table.tail).chain(&table.body) {
            let at = |t| Frame::at(t).sample(curve);
            assert!(at(0.48).lift < -0.25);
            assert!(at(0.58).sweep > 0.12);
            assert!(at(0.72).lift > 0.25);
            assert!(at(0.94).lift < -0.08);
            assert!(at(1.49).lift.abs() < 0.002);
            assert_eq!(at(1.5).lift, 0.0);
            assert_eq!(at(6.0).sweep, 0.0);
        }
    }
}
