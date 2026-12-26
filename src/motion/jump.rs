//! Four planted quarter turns. Solve each leg in its own sagittal plane,
//! preserving the asymmetric stance and both sole orientations on contact.
use super::{Rig, MEMORY};
use glam::{Quat, Vec3};
use std::f32::consts::FRAC_PI_2;

pub(super) const BEAT: f64 = 1.5;
pub(super) const DURATION: f64 = 4.0 * BEAT;
const LAUNCH: f64 = 0.43;
const FLIGHT: f64 = 0.316;
const LAND: f64 = LAUNCH + FLIGHT;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Step {
    pub(super) angle: f32,
    pub(super) height: f32,
    pub(super) crouch: f32,
    pub(super) flare: f32,
    pub(super) joy: f32,
    air: f32,
    side: f32,
    accent: f32,
    paw: f32,
    reach: f32,
    lean: f32,
    twist: f32,
    tilt: f32,
}

fn smooth(t: f32) -> f32 {
    let v = t.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}
fn bump(t: f32, a: f32, b: f32, c: f32) -> f32 {
    smooth((t - a) / (b - a)) * (1.0 - smooth((t - b) / (c - b)))
}

pub(super) fn sample(seconds: f64) -> Step {
    let cycle = seconds.rem_euclid(DURATION);
    let beat = (cycle / BEAT).floor() as usize;
    let t = (cycle % BEAT) as f32;
    let launch = LAUNCH as f32;
    let land = LAND as f32;
    let flight = FLIGHT as f32;
    let u = ((t - launch) / flight).clamp(0.0, 1.0);
    let air = 4.0 * u * (1.0 - u);
    let take = bump(t, 0.07, 0.316, launch);
    let catch = bump(t, land, land + 0.113, 1.19);
    let side = [-1.0, 1.0, -1.0, 1.0][beat];
    // Vary the gesture without moving a foot before take-off or changing
    // gravity. A little anticipation precedes the fully raised paw.
    let accent = [1.0, 0.92, 1.04, 0.96][beat];
    let paw = accent * bump(t, 0.16, 0.558, 1.13);
    Step {
        angle: (beat as f32 + smooth(u)) * FRAC_PI_2,
        height: 0.5 * 9.81 * flight * flight * u * (1.0 - u),
        crouch: 0.039 * take + 0.048 * catch,
        flare: 0.38 * take + 0.74 * bump(t, launch + 0.055, land, 1.18) + 0.21 * catch,
        joy: (0.09 * take + 0.93 * accent * bump(t, 0.27, 0.61, 1.12)).min(1.0),
        air,
        side,
        accent,
        paw,
        reach: bump(t, 0.19, 0.58, 1.12) + 0.22 * take + 0.29 * catch,
        lean: 6.0 * take + 7.0 * catch - 2.6 * air,
        twist: -8.0 * take + 11.0 * air - 5.0 * catch,
        tilt: side * (5.2 * paw - 3.1 * catch),
    }
}

/// Emit all recent impulses in chronological order, even after a slow
/// redraw. Nothing older than the spring memory can affect the pose.
pub(super) fn impacts(after: f64, dt: f64, mut send: impl FnMut(f32, f32, f64)) {
    let horizon = dt.min(MEMORY);
    for previous in (0..=2).rev() {
        let end = after.rem_euclid(BEAT) + f64::from(previous) * BEAT;
        for (phase, x, y) in [
            (0.245, -0.52, -0.72),
            (LAUNCH, -1.7, 1.95),
            (LAND, 1.82, 2.38),
            (LAND + 0.137, -0.56, -1.38),
        ] {
            let age = end - phase;
            if (0.0..horizon).contains(&age) {
                send(x, y, age)
            }
        }
    }
}

#[derive(Copy, Clone)]
struct Foot {
    lift: f32,
    forward: f32,
    pitch: f32,
}

impl Step {
    fn foot(&self, side: f32) -> Foot {
        let flick = self.air * self.air * self.accent;
        let kicking = side != self.side;
        Foot {
            lift: self.crouch
                + 0.019 * self.air
                + if kicking {
                    0.112 * flick
                } else {
                    0.004 * flick
                },
            forward: if kicking {
                -0.157 * flick
            } else {
                0.019 * flick
            },
            pitch: if kicking {
                18.0_f32.to_radians() * flick
            } else {
                4.0_f32.to_radians() * flick
            },
        }
    }

    fn leg(&self, rig: &mut Rig, side: f32, names: [&str; 3]) {
        let foot = self.foot(side);
        if foot.lift == 0.0 {
            return;
        }
        let [Some((a, qa)), Some((b, qb)), Some((c, qc))] = names.map(|name| rig.rest(name)) else {
            return;
        };
        let Some(angles) = solve(b - a, c - b, foot) else {
            return;
        };
        // Convert the shared world hinge axis to each joint's local frame.
        for ((name, rest), angle) in names.into_iter().zip([qa, qb, qc]).zip(angles) {
            let axis = (rest.conjugate() * Vec3::X).normalize();
            rig.rotate(name, Quat::from_axis_angle(axis, angle));
        }
    }

    fn arm(&self, rig: &mut Rig, side: f32, names: [&str; 3]) {
        let [shoulder, elbow, wrist] = names;
        if side != self.side {
            rig.tilt(shoulder, -9.0 * self.reach, 0.0, -side * 21.0 * self.reach);
            rig.tilt(elbow, -6.0 * self.reach, 0.0, -side * 3.0 * self.reach);
            return;
        }
        let k = self.paw;
        if k == 0.0 {
            return;
        }
        rig.tilt(shoulder, -24.0 * k, -side * 26.0 * k, -side * 29.0 * k);
        rig.tilt(elbow, -94.0 * k, -side * 16.0 * k, side * 44.0 * k);
        rig.tilt(wrist, 13.0 * k, -side * 12.0 * k, side * 18.0 * k);
        // Curl all phalanges rather than closing a rigid hand. The thumb
        // folds more gently so the fingertips remain separated.
        let fingers = if side > 0.0 { &LEFT } else { &RIGHT };
        for (i, digit) in fingers.iter().enumerate() {
            let curl = if i == 0 {
                [6.0, 10.0, 12.0]
            } else {
                [22.0, 30.0, 18.0]
            };
            for (bone, angle) in digit.iter().zip(curl) {
                rig.tilt(bone, angle * k, 0.0, 0.0);
            }
        }
    }

    pub(super) fn apply(&self, rig: &mut Rig) {
        self.leg(rig, 1.0, ["thigh.L", "shin.L", "foot.L"]);
        self.leg(rig, -1.0, ["thigh.R", "shin.R", "foot.R"]);
        rig.tilt("spine", self.lean, self.twist * 0.48, -0.23 * self.tilt);
        rig.tilt(
            "chest",
            -self.lean * 0.32,
            self.twist * 0.30,
            0.15 * self.tilt,
        );
        rig.tilt("head", -self.lean * 0.47, self.twist * 0.22, self.tilt);
        self.arm(rig, 1.0, ["upper_arm.L", "forearm.L", "hand.L"]);
        self.arm(rig, -1.0, ["upper_arm.R", "forearm.R", "hand.R"]);
        rig.lift(self.height - self.crouch);
        rig.spin(Quat::from_rotation_y(self.angle));
    }
}

const LEFT: [[&str; 3]; 5] = [
    ["thumb.01.L", "thumb.02.L", "thumb.03.L"],
    ["index.01.L", "index.02.L", "index.03.L"],
    ["middle.01.L", "middle.02.L", "middle.03.L"],
    ["ring.01.L", "ring.02.L", "ring.03.L"],
    ["pinky.01.L", "pinky.02.L", "pinky.03.L"],
];
const RIGHT: [[&str; 3]; 5] = [
    ["thumb.01.R", "thumb.02.R", "thumb.03.R"],
    ["index.01.R", "index.02.R", "index.03.R"],
    ["middle.01.R", "middle.02.R", "middle.03.R"],
    ["ring.01.R", "ring.02.R", "ring.03.R"],
    ["pinky.01.R", "pinky.02.R", "pinky.03.R"],
];

/// Solve in double precision near full knee extension. The return values
/// are rotations relative to each link's parent, including ankle compensation.
fn solve(thigh: Vec3, shin: Vec3, foot: Foot) -> Option<[f32; 3]> {
    let thigh = thigh.as_dvec3();
    let shin = shin.as_dvec3();
    let p = thigh.y.hypot(thigh.z);
    let q = shin.y.hypot(shin.z);
    let height = -thigh.y - shin.y - f64::from(foot.lift);
    let depth = thigh.z + shin.z + f64::from(foot.forward);
    let r = height.hypot(depth);
    if p.min(q).min(r) < 1e-6 {
        return None;
    }
    let direction = depth.atan2(height);
    let elbow = |v: f64, w: f64| {
        ((v * v + r * r - w * w) / (2.0 * v * r))
            .clamp(-1.0, 1.0)
            .acos()
    };
    let hip = thigh.z.atan2(-thigh.y) - direction - elbow(p, q);
    let knee = shin.z.atan2(-shin.y) - direction + elbow(q, p);
    Some([hip as f32, (knee - hip) as f32, foot.pitch - knee as f32])
}
