//! Joint-local rotations, rest transforms and independently addressed morphs.
use crate::format::hair_flow;
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde_json::Value;
use std::collections::HashMap;

struct HairInput {
    joint: usize,
    fraction: f32,
    basis: Quat,
}

struct Bone {
    parent: Option<usize>,
    rest_pos: Vec3,
    pos: Vec3,
    scale: Vec3,
    rest: Quat,
    rotation: Quat,
    inverse: Mat4,
    world: Mat4,
    bind: (Vec3, Quat),
    flow: Vec<HairInput>,
}

pub struct Rig {
    bones: Vec<Bone>,
    by_name: HashMap<String, usize>,
    pub names: Vec<String>,
    order: Vec<usize>,
    pub matrices: Vec<Mat4>,
    pub weights: HashMap<String, f32>,
    elevation: f32,
}

impl Rig {
    pub(crate) fn new(doc: &Value, inverse: impl Iterator<Item = Mat4>) -> Result<Self, String> {
        let joints = doc["skins"][0]["joints"].as_array().unwrap();
        let indices: HashMap<_, _> = joints
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_u64().unwrap() as usize, i))
            .collect();
        let mut parents = vec![None; joints.len()];
        let mut bones = Vec::new();
        let mut names = Vec::new();
        for (id, inverse) in joints.iter().zip(inverse) {
            let n = &doc["nodes"][id.as_u64().unwrap() as usize];
            names.push(n["name"].as_str().unwrap().to_string());
            let i = bones.len();
            for c in n["children"].as_array().into_iter().flatten() {
                if let Some(&j) = indices.get(&(c.as_u64().unwrap() as usize)) {
                    parents[j] = Some(i);
                }
            }
            let value = |k: &str, j: usize, d: f32| n[k][j].as_f64().map_or(d, |x| x as f32);
            let xyz = |k: &str, d: f32| Vec3::new(value(k, 0, d), value(k, 1, d), value(k, 2, d));
            let rest =
                Quat::from_vec4(xyz("rotation", 0.).extend(value("rotation", 3, 1.))).normalize();
            if !rest.is_finite() {
                return Err("Ungültige Gelenkrotation".into());
            }
            let pos = xyz("translation", 0.);
            bones.push(Bone {
                parent: None,
                rest_pos: pos,
                pos,
                scale: xyz("scale", 1.),
                rest,
                rotation: rest,
                inverse,
                world: Mat4::IDENTITY,
                bind: (Vec3::ZERO, Quat::IDENTITY),
                flow: Vec::new(),
            });
        }
        let mut order = Vec::new();
        let mut ready = vec![false; bones.len()];
        while order.len() < bones.len() {
            let previous = order.len();
            for i in 0..bones.len() {
                if ready[i] || parents[i].is_some_and(|p| !ready[p]) {
                    continue;
                }
                let (world, rotation) = parents[i].map_or((Mat4::IDENTITY, Quat::IDENTITY), |p| {
                    (bones[p].world, bones[p].bind.1)
                });
                let b = &mut bones[i];
                b.parent = parents[i];
                b.world = world * Mat4::from_scale_rotation_translation(b.scale, b.rest, b.pos);
                b.bind = (b.world.w_axis.truncate(), rotation * b.rest);
                ready[i] = true;
                order.push(i);
            }
            if order.len() == previous {
                return Err("Zyklus im Rig".into());
            }
        }
        // All rest frames are available now, even when a controller follows
        // the driven strand in the skin's joint list.
        for (i, id) in joints.iter().enumerate() {
            let node = &doc["nodes"][id.as_u64().unwrap() as usize];
            for (source, fraction) in hair_flow(node)? {
                let &joint = indices.get(&source).ok_or("Ungültiges hairFlow-Gelenk.")?;
                let basis = (bones[i].bind.1.inverse() * bones[joint].bind.1).normalize();
                bones[i].flow.push(HairInput {
                    joint,
                    fraction,
                    basis,
                });
            }
        }
        Ok(Self {
            matrices: vec![Mat4::IDENTITY; bones.len()],
            bones,
            by_name: names
                .iter()
                .cloned()
                .enumerate()
                .map(|(i, n)| (n, i))
                .collect(),
            names,
            order,
            weights: HashMap::new(),
            elevation: 0.,
        })
    }
    pub fn reset(&mut self) {
        for b in &mut self.bones {
            b.pos = b.rest_pos;
            b.rotation = b.rest;
        }
        self.weights.values_mut().for_each(|x| *x = 0.);
        self.elevation = 0.;
    }
    pub fn rest(&self, name: &str) -> Option<(Vec3, Quat)> {
        self.by_name.get(name).map(|&i| self.bones[i].bind)
    }
    // glTF channels replace a local transform, including the rest offset.
    pub(crate) fn set_rotation(&mut self, joint: usize, q: Quat) {
        self.bones[joint].rotation = q;
    }
    pub(crate) fn set_translation(&mut self, joint: usize, pos: Vec3) {
        self.bones[joint].pos = pos;
    }
    pub fn tilt(&mut self, name: &str, x: f32, y: f32, z: f32) {
        self.rotate(
            name,
            Quat::from_euler(
                EulerRot::ZYX,
                z.to_radians(),
                y.to_radians(),
                x.to_radians(),
            ),
        )
    }
    pub fn rotate(&mut self, name: &str, q: Quat) {
        if let Some(&i) = self.by_name.get(name) {
            self.bones[i].rotation *= q
        }
    }
    pub fn spin(&mut self, q: Quat) {
        let root = &mut self.bones[self.by_name["root"]];
        root.rotation = q * root.rotation
    }
    pub fn lift(&mut self, meters: f32) {
        self.elevation += meters;
    }
    pub fn weight(&mut self, name: &str, value: f32) {
        if let Some(v) = self.weights.get_mut(name) {
            *v = value;
        } else if value != 0. {
            self.weights.insert(name.into(), value);
        }
    }
    pub fn aim(&mut self, name: &str, axis: Vec3, roll: f32) {
        let Some(&i) = self.by_name.get(name) else {
            return;
        };
        let b = &self.bones[i];
        let mut parent = Quat::IDENTITY;
        let mut j = b.parent;
        while let Some(k) = j {
            parent = self.bones[k].rotation * parent;
            j = self.bones[k].parent;
        }
        let world = (parent * b.rotation).normalize();
        let axis = axis.normalize();
        let target = Quat::from_axis_angle(axis, roll.to_radians())
            * Quat::from_rotation_arc(world * Vec3::Y, axis)
            * world;
        self.bones[i].rotation = parent.inverse() * target;
    }
    // Transport each source's *local* bend to the strand's bind axes.
    // Never write this result back into the animator's local rotation.
    fn hair_rotation(&self, bone: &Bone) -> Quat {
        let mut rotation = bone.rest;
        for input in &bone.flow {
            let source = &self.bones[input.joint];
            if source.rotation == source.rest {
                continue;
            }
            let delta = (source.rest.inverse() * source.rotation).normalize();
            let bend = Quat::IDENTITY.slerp(delta, input.fraction);
            rotation *= input.basis * bend * input.basis.inverse();
        }
        if bone.rotation != bone.rest {
            rotation *= bone.rest.inverse() * bone.rotation;
        }
        rotation
    }

    pub fn update(&mut self) {
        self.update_world(false);
    }

    /// Blend out the loose front hem before the planted high-knee folds
    /// take over. Read the actual FK pose, including manually edited legs.
    pub(crate) fn hem_freedom(&self) -> f32 {
        let lift = ["thigh.L", "thigh.R"].map(|key| self.flexion(key));
        let u = ((0.44 + lift[0].min(lift[1])) / 0.38).clamp(0., 1.);
        u * u * (3. - 2. * u)
    }

    fn flexion(&self, key: &str) -> f32 {
        let b = &self.bones[self.by_name[key]];
        (b.rest.inverse() * b.rotation)
            .normalize()
            .to_euler(EulerRot::ZYX)
            .2
    }
    pub(crate) fn left_flexion(&self) -> f32 {
        self.flexion("thigh.L")
    }

    pub(crate) fn elbow_angle(&self, left: bool) -> f32 {
        let [a, b] = if left {
            ["upper_arm.L", "forearm.L"]
        } else {
            ["upper_arm.R", "forearm.R"]
        };
        let skin = |n: &str| self.matrices[self.by_name[n]];
        let (u, f) = (skin(a), skin(b));
        let cosine =
            (u.x_axis.dot(f.x_axis) + u.y_axis.dot(f.y_axis) + u.z_axis.dot(f.z_axis) - 1.) * 0.5;
        cosine.clamp(-1., 1.).acos().to_degrees()
    }

    /// Read the current control chain in the bind-root frame. This works
    /// before the final skin pass and cancels both jumping and turning.
    pub(crate) fn in_root(&self, name: &str) -> (Vec3, Quat) {
        let root = self.by_name["root"];
        let mut i = self.by_name[name];
        let mut p = Vec3::ZERO;
        let mut q = Quat::IDENTITY;
        while i != root {
            let b = &self.bones[i];
            p = b.pos + b.rotation * (b.scale * p);
            q = b.rotation * q;
            let Some(parent) = b.parent else { break };
            i = parent;
        }
        let (origin, basis) = self.bones[root].bind;
        (origin + basis * p, (basis * q).normalize())
    }

    /// A portable glTF can also contain baked helper tracks. The live
    /// solver regenerates those joints once from the animated controllers.
    pub fn prepare_greeting(&mut self, [hair, ears, tail, tie]: [f32; 4]) {
        for (name, b) in self.names.iter().zip(&mut self.bones) {
            if !b.flow.is_empty() {
                b.rotation = b.rest;
                continue;
            }
            let gain = match name.split('.').next() {
                Some("twin" | "fringe") => hair,
                Some("ear") => ears,
                Some("plume") => tail,
                Some("tie") => tie,
                _ => continue,
            };
            if gain < 1. {
                b.rotation = b.rest.slerp(b.rotation, gain.max(0.));
            }
        }
    }

    pub(crate) fn update_baked(&mut self) {
        self.update_world(true);
    }

    fn update_world(&mut self, baked: bool) {
        let root = self.by_name["root"];
        for &i in &self.order {
            let bone = &self.bones[i];
            let parent = bone.parent.map_or(Mat4::IDENTITY, |p| self.bones[p].world);
            let rotation = if baked || bone.flow.is_empty() {
                bone.rotation
            } else {
                self.hair_rotation(bone)
            };
            let mut p = bone.pos;
            if i == root {
                p.y += self.elevation;
            }
            let world =
                parent * Mat4::from_scale_rotation_translation(bone.scale, rotation.normalize(), p);
            self.matrices[i] = world * bone.inverse;
            self.bones[i].world = world;
        }
    }
    pub fn line(&self, i: usize) -> (Vec3, Vec3) {
        let b = &self.bones[i];
        let key = self.names[i].trim_end_matches(".L").trim_end_matches(".R");
        let len = self
            .bones
            .iter()
            .find(|c| {
                c.parent == Some(i) && c.pos.x.abs() + c.pos.z.abs() < 0.00015 && c.pos.y > 0.
            })
            .map_or_else(
                || match key {
                    "head" => 0.195,
                    "hand" | "ear.tip" => 0.061,
                    "eye" => 0.038,
                    "cuff" => 0.248,
                    "twin.08" => 0.131,
                    _ if key.ends_with(".03") => 0.018,
                    _ if key.starts_with("pleat") => 0.129,
                    _ => 0.066,
                },
                |c| c.pos.y,
            );
        (
            b.world.w_axis.truncate(),
            b.world.transform_point3(Vec3::Y * len),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn live_hair_transports_local_bends_in_order_then_applies_manual_pose() {
        let root = Quat::from_rotation_y(0.37);
        let a = Quat::from_rotation_z(-0.81);
        let b = Quat::from_rotation_x(0.44);
        let first = Quat::from_rotation_y(0.67);
        let second = Quat::from_rotation_x(-0.24);
        let doc = json!({
            "nodes": [
                {"name":"root","children":[1,3],"rotation":root.to_array()},
                {"name":"twin.01.L","children":[2],"rotation":a.to_array()},
                {"name":"twin.02.L","rotation":b.to_array()},
                {"name":"strand.a","children":[4],"rotation":first.to_array(),
                 "translation":[0.2,0.3,-0.1],"extras":{"hairFlow":[[1,0.65],[2,0.35]]}},
                {"name":"strand.b","children":[5],"rotation":second.to_array(),
                 "translation":[0,0.27,0],"extras":{"hairFlow":[[2,0.65],[1,0.35]]}},
                {"name":"tip","translation":[0,0.36,0]}
            ],
            "skins":[{"joints":[4,5,0,3,2,1]}]
        });
        let mut rig = Rig::new(&doc, std::iter::repeat(Mat4::IDENTITY)).unwrap();
        rig.update();
        let rest = rig.matrices.clone();
        let turn = Quat::from_rotation_z(0.53);
        let manual_a = Quat::from_rotation_z(-0.7);
        let manual_b = Quat::from_rotation_y(0.35);
        rig.spin(turn);
        rig.rotate("strand.a", manual_a);
        rig.rotate("strand.b", manual_b);
        rig.rotate("twin.01.L", Quat::from_rotation_x(0.9));
        // The opposite quaternion sign must still take the shorter arc.
        rig.rotate("twin.02.L", -Quat::from_rotation_y(1.25));
        rig.update();

        // Independent reference: rotate around each controller's world
        // bind axis, then carry the resulting frame down the bent strand.
        let bend_a = |w: f32| Quat::from_axis_angle(root * a * Vec3::X, 0.9 * w);
        let bend_b = |w: f32| Quat::from_axis_angle(root * a * b * Vec3::Y, 1.25 * w);
        let bind = root * first;
        let r1 = turn * bend_a(0.65) * bend_b(0.35) * bind * manual_a;
        let r2 = r1 * bind.inverse() * bend_b(0.65) * bend_a(0.35) * bind * second * manual_b;
        let p1 = turn * root * Vec3::new(0.2, 0.3, -0.1);
        let p2 = p1 + r1 * Vec3::Y * 0.27;
        let end = p2 + r2 * Vec3::Y * 0.36;
        for (i, rotation, pos) in [(3, r1, p1), (0, r2, p2), (1, r2, end)] {
            let m = rig.matrices[i];
            assert!(m.transform_point3(Vec3::ZERO).distance(pos) < 1e-5);
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                assert!(m.transform_vector3(axis).distance(rotation * axis) < 1e-5);
            }
        }
        let posed = rig.matrices.clone();
        rig.update();
        assert_eq!(rig.matrices, posed);
        rig.reset();
        rig.update();
        assert_eq!(rig.matrices, rest);
    }
}
