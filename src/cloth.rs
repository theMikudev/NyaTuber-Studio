//! Reduced cloth dynamics in metres. The pattern supplies continuous
//! displacement fields for the two bell sleeves and hinges for the pleats.
//! Integrate the free part of each panel, never its sewn edge.
use crate::rig::Rig;
use glam::{Mat4, Vec3};
use serde::Deserialize;
use serde_json::Value;

type Axis = [f32; 3];
const SIDES: [&str; 2] = [".L", ".R"];
const MODES: [&str; 4] = ["BellSide", "BellFront", "BellLength", "BellRipple"];
const SCHEMA: &str = "Die Stoffdaten des Modells sind ungültig.";

#[derive(Deserialize)]
struct Profile {
    version: u8,
    #[serde(default)]
    response: Response,
    sleeves: [Bell; 2],
    hem: [Panel; 16],
    ribbons: Vec<Strip>,
}
// Model-level multipliers are distinct from the user-facing switches.
// Retuning these never changes a bind, a clip, or the renderer.
#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Response {
    hair: f32,
    hair_speed: f32,
    sleeves: f32,
    hem: f32,
    ribbons: f32,
    tie: f32,
}
impl Default for Response {
    fn default() -> Self {
        Self {
            hair: 1.,
            hair_speed: 1.,
            sleeves: 1.,
            hem: 1.,
            ribbons: 1.,
            tie: 1.,
        }
    }
}
impl Response {
    fn valid(&self) -> bool {
        (0.0..=1.3).contains(&self.hair)
            && (0.8..=1.25).contains(&self.hair_speed)
            && [self.sleeves, self.hem, self.ribbons, self.tie]
                .iter()
                .all(|v| (0.0..=1.0).contains(v))
    }
}
#[derive(Deserialize)]
struct Bell {
    tip: Axis,
    axes: [Axis; 3],
    limit: [f32; 4],
    raised: [f32; 4],
}
#[derive(Deserialize)]
struct Panel {
    tip: Axis,
    angles: [Axis; 3],
    reserve: f32,
}
#[derive(Deserialize)]
struct Strip {
    name: String,
    parent: String,
    tip: Axis,
    hz: f32,
    // Travel for a sideways pull, twist and lift away from the lining.
    travel: Axis,
    flare: Axis,
}

fn bounded(a: Axis, bound: f32) -> bool {
    a.iter().all(|n| n.is_finite() && n.abs() <= bound)
}

fn orthogonal(axes: [Axis; 3]) -> bool {
    let v = axes.map(Vec3::from_array);
    (0..3).all(|i| {
        (v[i].length_squared() - 1.).abs() < 0.001 && v[i].dot(v[(i + 1) % 3]).abs() < 0.001
    })
}

fn read(doc: &Value) -> Result<Option<Profile>, String> {
    let Some(value) = doc["asset"]["extras"].get("fabric") else {
        return Ok(None);
    };
    let p: Profile = serde_json::from_value(value.clone()).map_err(|_| SCHEMA)?;
    if p.version != 1 || !p.response.valid() || p.ribbons.is_empty() || p.ribbons.len() > 24 {
        return Err(SCHEMA.into());
    }
    let names = |bone: &str| {
        doc["skins"][0]["joints"].as_array().is_some_and(|joints| {
            joints.iter().any(|j| {
                j.as_u64()
                    .is_some_and(|i| doc["nodes"][i as usize]["name"] == bone)
            })
        })
    };
    let target = |key: &str| {
        doc["meshes"].as_array().is_some_and(|meshes| {
            meshes.iter().any(|m| {
                m["extras"]["targetNames"]
                    .as_array()
                    .is_some_and(|keys| keys.iter().any(|k| k == key))
            })
        })
    };
    for (s, m) in SIDES.into_iter().zip(&p.sleeves) {
        if !names(&format!("forearm{s}"))
            || !bounded(m.tip, 4.)
            || !orthogonal(m.axes)
            || !m
                .limit
                .iter()
                .chain(&m.raised)
                .all(|x| (0.0..=1.0).contains(x))
        {
            return Err(SCHEMA.into());
        }
        for mode in MODES {
            for sign in ["Pos", "Neg"] {
                if !target(&format!("{mode}{sign}{s}")) {
                    return Err(SCHEMA.into());
                }
            }
        }
    }
    for (i, panel) in p.hem.iter().enumerate() {
        if !names(&format!("pleat.{:02}", i + 1))
            || !bounded(panel.tip, 4.)
            || !panel.angles.iter().all(|&row| bounded(row, 20.))
            || !(0.0..=1.0).contains(&panel.reserve)
        {
            return Err(SCHEMA.into());
        }
    }
    for (i, b) in p.ribbons.iter().enumerate() {
        if !["waist_ribbon.", "sleeve_ribbon.", "ribbon.", "tie."]
            .iter()
            .any(|prefix| b.name.starts_with(prefix))
            || b.name.len() > 64
            || b.parent.len() > 64
            || !names(&b.name)
            || !names(&b.parent)
            || p.ribbons[..i].iter().any(|r| r.name == b.name)
            || !(1.0..=8.0).contains(&b.hz)
            || !bounded(b.tip, 4.)
            || !bounded(b.travel, 35.)
            || !bounded(b.flare, 35.)
        {
            return Err(SCHEMA.into());
        }
    }
    Ok(Some(p))
}

pub(crate) fn validate(doc: &Value) -> Result<(), String> {
    read(doc).map(|_| ())
}

// Exact underdamped solution for a linearly moving anchor over this step.
// In anchor coordinates e = x-a and u = v-da/dt. Keep WORLD velocity
// between frames so a change of direction transfers momentum immediately.
#[derive(Clone, Copy, Default)]
struct Particle {
    last: Option<Vec3>,
    x: Vec3,
    v: Vec3,
}
impl Particle {
    fn step(&mut self, a: Vec3, force: Vec3, dt: f32, omega: f32, damping: f32) -> Vec3 {
        if !a.is_finite() || !force.is_finite() {
            *self = Self::default();
            return Vec3::ZERO;
        }
        let last = self.last.unwrap_or(a);
        if self.last.is_none() || !dt.is_finite() || dt > 0.25 || a.distance_squared(last) > 0.45 {
            self.last = Some(a);
            self.x = a + force / (omega * omega);
            self.v = Vec3::ZERO;
            return self.x - a;
        }
        if dt < 0.00001 {
            return self.x - last;
        }
        let speed = (a - last) / dt;
        let equilibrium = (force - 2.7 * speed) / (omega * omega);
        let x = self.x - last - equilibrium;
        let v = self.v - speed;
        let w = (omega * omega - damping * damping).sqrt();
        let (sin, cos) = (w * dt).sin_cos();
        let decay = (-damping * dt).exp();
        let t = sin / w;
        self.x = a + equilibrium + decay * (cos * x + t * (v + damping * x));
        self.v = speed + decay * (cos * v - t * (omega * omega * x + damping * v));
        self.last = Some(a);
        self.x - a
    }
}

// Bind meshes are already hanging under gravity. Subtract the captured
// rest load, otherwise gravity would sag the garment twice at rest.
fn gravity(frame: Mat4) -> Vec3 {
    let g = Vec3::NEG_Y * 9.81;
    g - frame.transform_vector3(g)
}
fn axis(m: Mat4, a: Axis) -> Vec3 {
    m.transform_vector3(Vec3::from_array(a)).normalize_or_zero()
}
fn folded_ribbon(angle: f32, sign: f32, free: Vec3) -> Vec3 {
    // At a deep elbow bend the short tied end folds back into the bell.
    // Route the fabric around the elbow and retain half its free swing.
    let t = ((angle - 70.) / 36.).clamp(0., 1.);
    let t = t * t * (3. - 2. * t);
    free * (1. - 0.5 * t) + t * Vec3::new(8.5, 15. * sign, -18. * sign)
}
fn sample(p: &mut Particle, m: Mat4, tip: Axis, dt: f32, omega: f32, damping: f32) -> Vec3 {
    let a = m.transform_point3(Vec3::from_array(tip));
    p.step(a, gravity(m), dt, omega, damping)
}

struct Sleeve {
    forearm: usize,
    keys: [[String; 2]; 4],
    mass: [Particle; 2],
    drive: [f32; 4],
}
impl Sleeve {
    fn step(&mut self, m: Mat4, spec: &Bell, dt: f32) {
        let [side, front, length] = spec.axes.map(|a| axis(m, a));
        let p = sample(&mut self.mass[0], m, spec.tip, dt, 16.9, 6.45);
        let mut edge = Vec3::from_array(spec.tip);
        edge += Vec3::from_array(spec.axes[0]) * 0.064;
        let q = sample(&mut self.mass[1], m, edge.to_array(), dt, 25.4, 8.1);
        // Keep the side travel inside a disk. The second, faster moving
        // mass runs on the rim and excites a travelling compression fold.
        let u = p.dot(side);
        let v = p.dot(front);
        let r = u.hypot(v).max(0.000001);
        let gain = (r / 0.042).tanh() / r;
        let wrinkle = (q - p).dot(front + 0.58 * side - 0.7 * length);
        let values = [
            gain * u,
            gain * v,
            (q.dot(length) / 0.029).tanh(),
            (wrinkle / 0.037).tanh(),
        ];
        let t = ((length.y + 0.25) / 0.86).clamp(0., 1.);
        let t = t * t * (3. - 2. * t);
        self.drive = std::array::from_fn(|i| {
            values[i] * (spec.limit[i] + t * (spec.raised[i] - spec.limit[i]))
        });
    }
}

struct Hinge {
    name: String,
    mass: Particle,
    drive: Vec3,
}
struct Ribbon {
    base: usize,
    basis: [Axis; 3],
    hinge: Hinge,
}
pub struct Cloth {
    profile: Profile,
    arms: [Sleeve; 2],
    hips: usize,
    panels: [Hinge; 16],
    strips: Vec<Ribbon>,
    inputs: [Vec3; 16],
    settled: f32,
}
impl Cloth {
    pub fn hair_settings(&self) -> (f32, f32) {
        (self.profile.response.hair, self.profile.response.hair_speed)
    }
    pub(crate) fn load(doc: &Value, rig: &Rig) -> Result<Option<Self>, String> {
        let Some(profile) = read(doc)? else {
            return Ok(None);
        };
        let bone = |key: &str| {
            rig.names
                .iter()
                .position(|k| k == key)
                .expect("validated fabric joint")
        };
        let hips = bone("hips");
        let arms = SIDES.map(|s| Sleeve {
            forearm: bone(&format!("forearm{s}")),
            keys: MODES.map(|k| ["Pos", "Neg"].map(|p| format!("{k}{p}{s}"))),
            mass: Default::default(),
            drive: [0.; 4],
        });
        let hinge = |name: String| Hinge {
            name,
            mass: Default::default(),
            drive: Vec3::ZERO,
        };
        let panels = std::array::from_fn(|i| hinge(format!("pleat.{:02}", i + 1)));
        let strips = profile
            .ribbons
            .iter()
            .map(|b| {
                let (_, rest) = rig.rest(&b.name).expect("validated fabric joint");
                Ribbon {
                    base: bone(&b.parent),
                    basis: [Vec3::X, Vec3::Y, Vec3::Z].map(|a| (rest * a).to_array()),
                    hinge: hinge(b.name.clone()),
                }
            })
            .collect();
        Ok(Some(Self {
            profile,
            arms,
            hips,
            panels,
            strips,
            inputs: [Vec3::ZERO; 16],
            settled: 0.,
        }))
    }
    pub fn reset(&mut self) {
        for arm in &mut self.arms {
            arm.mass = Default::default();
            arm.drive = [0.; 4];
        }
        for h in self
            .panels
            .iter_mut()
            .chain(self.strips.iter_mut().map(|s| &mut s.hinge))
        {
            h.mass = Default::default();
            h.drive = Vec3::ZERO;
        }
        self.inputs = [Vec3::ZERO; 16];
        self.settled = 0.;
    }
    pub fn active(&self) -> bool {
        self.settled > 0.
    }
    fn integrate(&mut self, rig: &Rig, dt: f32) {
        let mut moving = false;
        for (arm, b) in self.arms.iter_mut().zip(&self.profile.sleeves) {
            let previous = arm.drive;
            arm.step(rig.matrices[arm.forearm], b, dt);
            for x in &mut arm.drive {
                *x *= self.profile.response.sleeves;
            }
            moving |= previous
                .iter()
                .zip(arm.drive)
                .any(|(a, b)| (*a - b).abs() > 1e-4);
        }
        let m = rig.matrices[self.hips];
        let mut force = [Vec3::ZERO; 16];
        for (i, (h, p)) in self.panels.iter_mut().zip(&self.profile.hem).enumerate() {
            let theta = i as f32 * std::f32::consts::TAU / 16.;
            let (s, c) = theta.sin_cos();
            let d = sample(
                &mut h.mass,
                m,
                p.tip,
                dt,
                18.3 + 2.6 * c + 1.3 * s,
                5.95 + 0.9 * c,
            );
            let radial = axis(m, [s, 0., c]);
            let tangent = axis(m, [c, 0., -s]);
            let lift = d.dot(axis(m, [0., 1., 0.]));
            force[i] = Vec3::new(lift / 0.042, d.dot(radial) / 0.031, d.dot(tangent) / 0.042);
        }
        let guard = rig.hem_freedom();
        let bell = rig
            .weights
            .get("Bell")
            .copied()
            .unwrap_or_default()
            .clamp(0., 1.);
        // The narrow opening around the root of the tail takes up some of
        // the available travel only while the whole skirt is already open.
        let notch = [
            0., 0., 0., 0., 0., 0., 0.12, 0.50, 0.80, 0.50, 0.12, 0., 0., 0., 0., 0.,
        ];
        for (i, (h, p)) in self.panels.iter_mut().zip(&self.profile.hem).enumerate() {
            // The ring is closed. Adjacent gathers share tension, including
            // the two neighbours on opposite sides of the front seam.
            let d = 0.56 * force[i] + 0.22 * (force[(i + 15) % 16] + force[(i + 1) % 16]);
            let available = (guard + (1. - guard) * p.reserve)
                * (1. - bell * notch[i])
                * self.profile.response.hem;
            let v = Vec3::new(d.x.tanh(), d.y.tanh(), d.z.tanh()) * available;
            self.inputs[i] = v;
            let [lift, radial, sweep] = p.angles.map(Vec3::from_array);
            let q = v.x * lift + v.y * radial + v.z * sweep;
            moving |= q.distance_squared(h.drive) > 1e-6;
            h.drive = q;
        }
        for (r, b) in self.strips.iter_mut().zip(&self.profile.ribbons) {
            let m = rig.matrices[r.base];
            let w = b.hz * std::f32::consts::TAU;
            let d = sample(&mut r.hinge.mass, m, b.tip, dt, w, w * 0.32);
            let [x, y, z] = r.basis.map(|a| axis(m, a));
            let sway = (d.dot(x) / 0.025).tanh();
            let pitch = (-d.dot(z) / 0.025).tanh();
            let fold = (d.dot(y) / 0.035).tanh();
            // The lined side is a unilateral stop. A sideways pull and
            // compression both lift the free tip away from the seam.
            let rise = (0.50 * (pitch + pitch.hypot(0.035) - 0.035)
                + 0.48 * sway.abs()
                + 0.40 * fold.abs())
            .min(1.);
            let [bend, twist, turn] = b.travel;
            let q = Vec3::new(
                -bend * rise,
                twist * (0.68 * sway + 0.32 * fold),
                -turn * sway,
            );
            let q = q * if b.name.starts_with("tie.") {
                self.profile.response.tie
            } else {
                self.profile.response.ribbons
            };
            moving |= q.distance_squared(r.hinge.drive) > 1e-6;
            r.hinge.drive = q;
        }
        self.settled = if moving {
            0.65
        } else {
            (self.settled - dt).max(0.)
        };
    }

    /// Layers are added to a fresh pose. Scaling changes only the display
    /// gain; a disabled layer still follows the moving anchor in memory.
    pub fn apply(&mut self, rig: &mut Rig, dt: f32, levels: [f32; 4]) {
        if dt.is_finite() && dt > 0. {
            self.integrate(rig, dt)
        }
        let [sleeves, skirt, ribbons, tie] = levels;
        for arm in &self.arms {
            for (keys, value) in arm.keys.iter().zip(arm.drive) {
                rig.weight(&keys[0], value.max(0.) * sleeves);
                rig.weight(&keys[1], (-value).max(0.) * sleeves);
            }
        }
        for h in &self.panels {
            let [x, y, z] = (skirt * h.drive).to_array();
            rig.tilt(&h.name, x, y, z);
        }
        let bell = rig.weights.get("Bell").copied().unwrap_or_default();
        for (r, b) in self.strips.iter().zip(&self.profile.ribbons) {
            let gain = if b.name.starts_with("tie.") {
                tie
            } else {
                ribbons
            };
            let free = gain * r.hinge.drive;
            let q = match b.name.as_str() {
                "sleeve_ribbon.01.L" => folded_ribbon(rig.elbow_angle(true), 1., free),
                "sleeve_ribbon.01.R" => folded_ribbon(rig.elbow_angle(false), -1., free),
                _ => free,
            };
            let [x, y, z] = (q + bell * Vec3::from_array(b.flare)).to_array();
            rig.tilt(&b.name, x, y, z);
        }
    }

    /// The left garter sits higher. When crouching, carry its neighbouring
    /// fold and bow with the leg. The greeting already contains this pass.
    pub fn support_lining(&self, rig: &mut Rig) {
        let k = (-18. * rig.left_flexion()).clamp(0., 5.3);
        rig.tilt("pleat.03", -0.1553473 * k, -0.06509041 * k, -0.9857132 * k);
        rig.tilt(
            "waist_ribbon.L",
            -0.45678246 * k,
            0.30673224 * k,
            -0.3995812 * k,
        );
    }

    #[cfg(feature = "preview")]
    pub fn sample(&self) -> Value {
        let turns: std::collections::BTreeMap<_, _> = self
            .panels
            .iter()
            .chain(self.strips.iter().map(|r| &r.hinge))
            .map(|r| (&r.name, r.drive.to_array()))
            .collect();
        serde_json::json!({"angles":turns,
            "sleeves":[self.arms[0].drive,self.arms[1].drive],
            "hem":self.inputs.map(|v|v.to_array())})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bow_still_clears_a_folded_elbow_at_zero_spring_gain() {
        let free = Vec3::new(-1., 0.4, 1.8);
        assert_eq!(folded_ribbon(60., 1., free), free);
        assert_eq!(
            folded_ribbon(106., 1., Vec3::ZERO),
            Vec3::new(8.5, 15., -18.)
        );
        assert_eq!(
            folded_ribbon(120., -1., free),
            Vec3::new(8.5, -15., 18.) + 0.5 * free
        );
    }
    #[test]
    fn exact_solution_agrees_across_refresh_rates() {
        let sample = |fps: usize| {
            let mut p = Particle::default();
            let dt = 1. / fps as f32;
            p.step(Vec3::ZERO, Vec3::ZERO, dt, 17., 6.);
            for i in 1..=fps {
                let t = i as f32 * dt;
                let x = if i <= fps / 2 { t } else { 1. - t };
                p.step(Vec3::Y * x, Vec3::ZERO, dt, 17., 6.);
            }
            p.x
        };
        let a = sample(24);
        assert!(a.y > 0.004 && a.y < 0.03);
        for fps in [30, 60, 90, 120, 240] {
            assert!(sample(fps).distance(a) < 0.00001);
        }
    }
    #[test]
    fn load_is_relative_to_bind_and_reset_prevents_teleport_kicks() {
        let mut p = Particle::default();
        let m = Mat4::IDENTITY;
        assert_eq!(gravity(m), Vec3::ZERO);
        let turned = Mat4::from_rotation_x(std::f32::consts::PI);
        let mut d = Vec3::ZERO;
        for _ in 0..180 {
            d = sample(&mut p, turned, [0.; 3], 1. / 60., 20., 6.);
        }
        assert!((d.y + 19.62 / 400.).abs() < 1e-5);
        assert!(sample(&mut p, m, [1., 0., 0.], 1. / 60., 20., 6.).length() < 1e-6);
        assert_eq!(sample(&mut p, m, [1., 1., 0.], 2., 20., 6.), Vec3::ZERO);
    }
    #[test]
    fn landing_lag_reverses_and_dies_away() {
        let mut p = Particle::default();
        let mut rest = Vec3::ZERO;
        let mut extremes = [0f32; 2];
        for i in 0..360 {
            let t = ((i as f32 - 8.) / 40.).clamp(0., 1.);
            let a = Vec3::Y * (0.48 * t * (1. - t));
            rest = p.step(a, Vec3::ZERO, 1. / 120., 16.9, 6.45);
            extremes[0] = extremes[0].min(rest.y);
            extremes[1] = extremes[1].max(rest.y);
        }
        assert!(extremes[0] < -0.02 && extremes[1] > 0.02);
        assert!(rest.length() < 0.0001);
    }
    #[test]
    fn ignore_old_files_and_reject_bad_frames() {
        assert!(read(&Value::Null).unwrap().is_none());
        assert!(read(&serde_json::json!({"asset":{"extras":{"fabric":{}}}})).is_err());
        assert!(!orthogonal([[1., 0., 0.], [1., 0., 0.], [0., 0., 1.]]));
        assert!(orthogonal([[1., 0., 0.], [0., 1., 0.], [0., 0., -1.]]));
    }

    #[test]
    fn model_response_defaults_are_identity_and_cannot_exceed_the_fit() {
        let p: Response = serde_json::from_str(r#"{"hairSpeed":0.95,"sleeves":0.8}"#).unwrap();
        assert!(p.valid());
        assert_eq!(
            [p.hair, p.hair_speed, p.hem, p.sleeves],
            [1., 0.95, 1., 0.8]
        );
        assert!(!Response {
            hair_speed: 0.,
            ..Response::default()
        }
        .valid());
        assert!(!Response {
            hem: 1.1,
            ..Response::default()
        }
        .valid());
        assert!(!Response {
            tie: f32::NAN,
            ..Response::default()
        }
        .valid());
    }
}
