//! Joint-local rotations, rest transforms and independently addressed morphs.
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde_json::Value;
use std::collections::HashMap;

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
            .map(|(i, id)| (id.as_u64().unwrap(), i))
            .collect();
        let mut parents = vec![None; joints.len()];
        let mut bones = Vec::new();
        let mut names = Vec::new();
        for (id, inverse) in joints.iter().zip(inverse) {
            let n = &doc["nodes"][id.as_u64().unwrap() as usize];
            names.push(n["name"].as_str().unwrap().to_string());
            let i = bones.len();
            for c in n["children"].as_array().into_iter().flatten() {
                if let Some(&j) = indices.get(&c.as_u64().unwrap()) {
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
    pub fn update(&mut self) {
        let root = self.by_name["root"];
        for &i in &self.order {
            let parent = self.bones[i]
                .parent
                .map_or(Mat4::IDENTITY, |p| self.bones[p].world);
            let bone = &mut self.bones[i];
            let mut p = bone.pos;
            if i == root {
                p.y += self.elevation;
            }
            bone.world = parent
                * Mat4::from_scale_rotation_translation(bone.scale, bone.rotation.normalize(), p);
            self.matrices[i] = bone.world * bone.inverse;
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
