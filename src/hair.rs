//! Secondary motion for the two long tails and the shorter temple locks.
//! Inputs are sampled from a fresh animated pose. The offsets never drive
//! their own attachment points or replace the authored hair performance.
use crate::rig::Rig;
use glam::{Mat4, Vec3};

const JOINTS: [[&str; 10]; 2] = [
    [
        "twin.01.L",
        "twin.02.L",
        "twin.03.L",
        "twin.04.L",
        "twin.05.L",
        "twin.06.L",
        "twin.07.L",
        "twin.08.L",
        "fringe.01.L",
        "fringe.02.L",
    ],
    [
        "twin.01.R",
        "twin.02.R",
        "twin.03.R",
        "twin.04.R",
        "twin.05.R",
        "twin.06.R",
        "twin.07.R",
        "twin.08.R",
        "fringe.01.R",
        "fringe.02.R",
    ],
];

#[derive(Default, Clone, Copy)]
struct Link {
    // Displacement in metres relative to the moving attachment, with
    // velocity in the world frame. This avoids differentiating pose data.
    offset: Vec3,
    velocity: Vec3,
}

#[derive(Default)]
struct Strand {
    roots: Option<[Vec3; 2]>,
    links: [Link; 10],
    angles: [[f32; 3]; 10],
}

#[derive(Default)]
pub struct Hair {
    strands: [Strand; 2],
    gain: f32,
}

// Each mass follows the preceding one, with a weaker restoring force
// towards the authored silhouette. The coupling transports the bend down
// the chain without feeding a distal overshoot back into the crown.
const COUPLING: f32 = 0.78;

fn follow(links: &mut [Link], travel: Vec3, dt: f32, rate: f32) {
    // Interpolate the pivot trajectory at up to 1/240 s per step. Limit
    // teleports between presets to the speed of a fast head movement.
    let steps = (dt * 240.).ceil().max(1.) as usize;
    let h = dt / steps as f32;
    let shift = travel.clamp_length_max(2.4 * dt) / steps as f32;
    for _ in 0..steps {
        let mut support = Vec3::ZERO;
        for (i, link) in links.iter_mut().enumerate() {
            let omega = rate / (1. + 0.12 * i as f32);
            let damping = 0.64 - 0.023 * i as f32;
            link.offset -= shift;
            let spring = (support - link.offset) * (omega * omega);
            link.velocity = ((link.velocity + h * spring) / (1. + 2. * damping * omega * h))
                .clamp_length_max(3.2);
            link.offset = (link.offset + h * link.velocity).clamp_length_max(0.32);
            support = COUPLING * link.offset;
        }
    }
}

fn matrix(rig: &Rig, name: &str) -> Option<Mat4> {
    let slot = rig.names.iter().position(|n| n == name)?;
    rig.matrices.get(slot).copied().filter(|m| m.is_finite())
}

fn position(rig: &Rig, name: &str) -> Option<Vec3> {
    let p = matrix(rig, name)?.transform_point3(rig.rest(name)?.0);
    p.is_finite().then_some(p)
}

#[derive(Default)]
struct Clearance {
    sleeve: f32,
    tail: f32,
}

impl Clearance {
    // A soft constraint on *new* excursions near the sleeve and curved
    // tail. Measure the unmodified pose so a still frame never creeps.
    fn measure(rig: &Rig, side: usize) -> Self {
        let arm = [["forearm.L", "hand.L"], ["forearm.R", "hand.R"]][side];
        let proximity = |distance: f32, near: f32, far: f32| {
            let t = ((far - distance) / (far - near)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let mut guard = Self::default();
        if let [Some(a), Some(b)] = arm.map(|name| position(rig, name)) {
            let axis = b - a;
            for name in &JOINTS[side][3..7] {
                if let Some(p) = position(rig, name) {
                    let t = (p - a).dot(axis) / axis.length_squared().max(1e-8);
                    let gap = p.distance(a + axis * t.clamp(0., 1.));
                    guard.sleeve = guard.sleeve.max(proximity(gap, 0.19, 0.31));
                }
            }
        }
        if let Some(p) = position(rig, JOINTS[side][5]) {
            for name in ["plume.05", "plume.06", "plume.07", "plume.08"] {
                if let Some(q) = position(rig, name) {
                    guard.tail = guard.tail.max(proximity(p.distance(q), 0.15, 0.23));
                }
            }
        }
        guard
    }
}

fn soft(x: f32, radius: f32) -> f32 {
    x / x.hypot(radius)
}

impl Strand {
    fn sample(&mut self, rig: &Rig, head: Mat4, neck: Vec3, index: usize, dt: f32, speed: f32) {
        let names = JOINTS[index];
        let anchor = |name| rig.rest(name).map(|(p, _)| head.transform_point3(p));
        let (Some(tie), Some(temple)) = (anchor(names[0]), anchor(names[8])) else {
            *self = Self::default();
            return;
        };
        // The elastic tie moves with the head. A short lever into the fan
        // captures winding around the neck even when the head only turns.
        let side = if index == 0 { 1. } else { -1. };
        let lever = head.transform_vector3(Vec3::new(side * 0.044, 0.04, -0.07));
        let roots = [neck.lerp(tie, 0.86) + lever, temple];
        if !roots.iter().all(|p| p.is_finite()) {
            *self = Self::default();
            return;
        }
        let previous = self.roots.replace(roots).filter(|last| {
            (0.0..=0.25).contains(&dt)
                && last[0].distance(roots[0]) < 0.7
                && last[1].distance(roots[1]) < 0.7
        });
        let Some([last_tie, last_temple]) = previous else {
            self.links.fill(Link::default());
            self.angles.fill([0.; 3]);
            return;
        };
        if dt == 0. {
            return;
        }
        follow(&mut self.links[..8], roots[0] - last_tie, dt, 31. * speed);
        follow(
            &mut self.links[8..],
            roots[1] - last_temple,
            dt,
            43. * speed,
        );

        // Project world lag into the current yaw frame. Gravity stays
        // vertical even when the head tilts during a landing.
        let x = head.transform_vector3(Vec3::X);
        let right = Vec3::new(x.x, 0., x.z).normalize_or(Vec3::X);
        let front = right.cross(Vec3::Y);
        let guard = Clearance::measure(rig, index);
        let mut support = Vec3::ZERO;
        for (i, link) in self.links.iter().enumerate() {
            if i == 8 {
                support = Vec3::ZERO;
            }
            let lag = link.offset - support;
            support = COUPLING * link.offset;
            let lift = soft(lag.y, 0.041);
            let sway = side * soft(right.dot(lag), 0.005);
            let back = soft(-front.dot(lag), 0.008);
            let (out, depth, twist) = if i < 8 {
                // Rising hair fans out on descent. On takeoff it can fall
                // inward only a little before meeting the sleeve.
                let fan = 0.76 * lift.max(0.) + 0.27 * lift.min(0.);
                let swing = 0.88 * sway + fan;
                let spread = swing.max(0.) + swing.min(0.) * (0.72 - 0.46 * guard.sleeve);
                let trail = 0.70 * back + 0.21 * lift.abs() + 0.12 * guard.sleeve * sway.abs();
                let depth = trail.max(0.) * (1. - 0.90 * guard.tail)
                    + trail.min(0.) * (0.78 - 0.68 * guard.sleeve);
                (spread / (1. + 0.24 * spread.abs()), depth, -0.29 * back)
            } else {
                // Keep the shorter locks clear of the cheek and eye.
                let swing = 0.7 * sway + 0.32 * lift;
                let depth = 0.23 * back.max(0.) + 0.75 * back.min(0.) - 0.24 * lift.abs();
                (swing.max(0.) + 0.23 * swing.min(0.), depth, -0.13 * back)
            };
            let bend = [0.14, 0.36, 0.74, 1.36, 2.12, 3.1, 4.1, 4.8, 0.94, 1.82][i];
            self.angles[i] = [bend * depth, side * bend * twist, -side * bend * out];
        }
    }
}

impl Hair {
    /// The two long locks sweep past the curled tail on one side. Make
    /// room at the tail root first, then open the outer arc. Use the same
    /// reference frame for the azimuth, the narrow nape and the tip.
    pub fn clear_tail(rig: &mut Rig, gain: f32) {
        if gain <= 0. || !gain.is_finite() {
            return;
        }
        let (lock, _) = rig.in_root("twin.04.L");
        let (hinge, base) = rig.in_root("plume.02");
        let (_, arc) = rig.in_root("plume.03");
        let (curl, _) = rig.in_root("plume.10");
        let (tip, _) = rig.in_root("plume.13");
        let angles = clearance_angles(lock, hinge, curl, tip);
        for ((key, q), a) in [("plume.02", base), ("plume.03", arc)]
            .into_iter()
            .zip(angles)
        {
            if a.abs() > 0.00001 {
                let yaw = glam::Quat::from_rotation_y((gain.min(1.) * a).to_radians());
                rig.rotate(key, q.inverse() * yaw * q);
            }
        }
    }
    /// Add to a freshly evaluated pose. The caller updates skinning after
    /// all secondary controls have contributed their local rotations.
    pub fn apply(&mut self, rig: &mut Rig, dt: f32, gain: f32) {
        self.apply_tuned(rig, dt, gain, 1.)
    }
    pub fn apply_tuned(&mut self, rig: &mut Rig, dt: f32, gain: f32, speed: f32) {
        let speed = if speed.is_finite() {
            speed.clamp(0.8, 1.25)
        } else {
            1.
        };
        let neck = position(rig, "neck").or_else(|| position(rig, "head"));
        let (Some(head), Some(neck)) = (matrix(rig, "head"), neck) else {
            *self = Self::default();
            return;
        };
        self.gain = if gain.is_finite() {
            gain.clamp(0., 1.3)
        } else {
            0.
        };
        for (i, strand) in self.strands.iter_mut().enumerate() {
            strand.sample(rig, head, neck, i, dt, speed);
        }
        if self.gain == 0. {
            return;
        }
        for (name, [x, y, z]) in self.angles() {
            rig.tilt(name, x, y, z);
        }
    }

    /// The exact additive local XYZ angles, in degrees, used by the rig.
    pub fn angles(&self) -> impl Iterator<Item = (&'static str, [f32; 3])> + '_ {
        let gain = self.gain;
        JOINTS.into_iter().flatten().zip(
            self.strands
                .iter()
                .flat_map(|strand| strand.angles.iter())
                .map(move |xyz| xyz.map(|v| gain * v)),
        )
    }
}

fn clearance_angles(lock: Vec3, hinge: Vec3, curl: Vec3, tip: Vec3) -> [f32; 2] {
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let depth = smooth(0.160, 0.207, -lock.z);
    let nape = smooth(0.170, 0.108, lock.x - hinge.x) * depth;
    // Don't snap the tip between two extremes on a small side-to-side
    // motion. A short lock or a tail already behind it needs less room.
    let near = 12.4
        * smooth(0.362, 0.288, curl.x - lock.x)
        * smooth(0.166, 0.200, lock.y - hinge.y)
        * smooth(-0.203, -0.020, tip.z - lock.z);
    let yaw = smooth(-0.004, 0.058, tip.z - lock.z);
    let arc = (1. - yaw) * near + yaw * (8. + 9. * smooth(0.310, 0.204, tip.x - lock.x));
    [22. * nape, arc * (1. - nape) - 12. * nape]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tail_clears_the_lock_without_rotating_a_distant_tip() {
        let still = clearance_angles(
            Vec3::new(0.24, 1.3, -0.1),
            Vec3::ZERO,
            Vec3::new(0.60, 1., -0.6),
            Vec3::new(0.57, 1.2, -0.5),
        );
        assert_eq!(still, [0., 0.]);
        let [base, arc] = clearance_angles(
            Vec3::new(0.1, 1.3, -0.21),
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
        );
        assert_eq!(base, 22.);
        assert!(arc.is_finite());
    }
    use serde_json::json;

    // Feed the same world * inverse_bind transforms that the animation
    // controller supplies, without a renderer or a model on disk.
    fn pose() -> Rig {
        let mut nodes = vec![
            json!({"name":"root"}),
            json!({"name":"neck","translation":[0,1.37,0]}),
            json!({"name":"head","translation":[0,1.45,0]}),
        ];
        for (i, names) in JOINTS.into_iter().enumerate() {
            let x = if i == 0 { 0.11 } else { -0.11 };
            for (j, name) in names.into_iter().enumerate() {
                let p = if j < 8 {
                    [x, 1.63 - 0.14 * j as f32, -0.08]
                } else {
                    [x, 1.54, 0.05]
                };
                nodes.push(json!({"name":name, "translation":p}));
            }
        }
        let ids = (0..nodes.len()).collect::<Vec<_>>();
        let doc = json!({"nodes":nodes, "skins":[{"joints":ids}]});
        Rig::new(&doc, std::iter::repeat(Mat4::IDENTITY)).unwrap()
    }

    fn frame(hair: &mut Hair, rig: &mut Rig, transform: Mat4, dt: f32, gain: f32) -> Vec<Vec3> {
        rig.reset();
        rig.matrices.fill(transform);
        hair.apply(rig, dt, gain);
        hair.angles().map(|(_, v)| Vec3::from_array(v)).collect()
    }

    #[test]
    fn airborne_strands_trail_lift_and_fan_during_descent() {
        for direction in [-1., 1.] {
            let mut hair = Hair::default();
            let mut rig = pose();
            frame(&mut hair, &mut rig, Mat4::IDENTITY, 0., 1.);
            let moved = Mat4::from_translation(Vec3::Y * (0.03 * direction));
            let a = frame(&mut hair, &mut rig, moved, 1. / 48., 1.);
            assert_eq!(a.len(), 20);
            assert!(a[0].z * direction > 0. && a[10].z * direction < 0.);
            assert!((a[0].z + a[10].z).abs() < 1e-6);
            assert!(a[8].x < 0. && a[18].x < 0.);
        }
    }

    #[test]
    fn reversal_reaches_the_tip_later_and_then_settles() {
        let mut links = [Link::default(); 8];
        let mut reversal = [None; 8];
        for i in 0..960 {
            let dx = if i == 0 { Vec3::X * 0.005 } else { Vec3::ZERO };
            follow(&mut links, dx, 1. / 240., 31.);
            for (j, link) in links.iter().enumerate() {
                if link.offset.x > 0. {
                    reversal[j].get_or_insert(i);
                }
            }
        }
        assert!(reversal[7].unwrap() > reversal[0].unwrap() + 10);
        for link in links {
            assert!(link.offset.length() < 1e-5 && link.velocity.length() < 1e-4);
        }
    }

    #[test]
    fn yaw_winds_both_locks_and_pause_holds_exact_local_additions() {
        let mut rig = pose();
        let mut hair = Hair::default();
        frame(&mut hair, &mut rig, Mat4::IDENTITY, 0., 1.);
        let turn = Mat4::from_rotation_y(0.31);
        let a = frame(&mut hair, &mut rig, turn, 1. / 24., 1.);
        assert!(a[0].x < 0. && a[10].x > 0.);
        assert!(a[7].length() > 0.5 && a[17].length() > 0.5);
        assert_eq!(frame(&mut hair, &mut rig, turn, 0., 1.), a);
        let half = frame(&mut hair, &mut rig, turn, 0., 0.5);
        for (full, half) in a.into_iter().zip(half) {
            assert_eq!(half, full * 0.5);
        }
        for (dt, gain) in [(0., 0.), (0.26, 1.), (f32::NAN, 1.)] {
            let still = frame(&mut hair, &mut rig, Mat4::IDENTITY, dt, gain);
            assert!(still.into_iter().all(|v| v == Vec3::ZERO));
        }
    }

    #[test]
    fn the_same_pivot_path_agrees_at_24_and_120_hz() {
        let record = |fps: u32| {
            let mut rig = pose();
            let mut hair = Hair::default();
            let mut output = Vec::new();
            for tick in 0..=fps {
                let t = tick as f32 / fps as f32;
                let p = Vec3::new(0.08, 0.4, -0.02) * (0.25 - (t - 0.25).abs()).max(0.);
                let pose = frame(
                    &mut hair,
                    &mut rig,
                    Mat4::from_translation(p),
                    1. / fps as f32,
                    1.,
                );
                if tick % (fps / 24) == 0 {
                    output.extend(pose);
                }
            }
            output
        };
        for (a, b) in record(24).into_iter().zip(record(120)) {
            assert!(a.distance(b) < 0.01, "{a:?} / {b:?}");
        }
    }
}
