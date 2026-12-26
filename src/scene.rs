//! Import the validated aoi-v1 profile. A single bind-space mesh supports
//! both triangle lists and only allocates displacement data where it exists.
use crate::{
    format::{self, float},
    rig::Rig,
};
use glam::{Mat4, Vec3};
use serde_json::Value;

pub(crate) struct Vertex {
    pub p: Vec3,
    pub normal: Vec3,
    pub paint: Vec3,
    pub ink: f32,
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}
pub(crate) struct Target {
    pub name: String,
    pub first: usize,
    pub pos: Vec<Vec3>,
    pub normals: Vec<Vec3>,
}
pub struct Scene {
    pub rig: Rig,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) targets: Vec<Target>,
    pub(crate) full: Vec<[u32; 3]>,
    pub(crate) preview: Vec<[u32; 3]>,
    pub(crate) visible: Vec<bool>,
}
fn v3(b: &[u8]) -> Vec3 {
    Vec3::new(float(b), float(&b[4..]), float(&b[8..]))
}
fn channel(b: &[u8]) -> f32 {
    u16::from_le_bytes([b[0], b[1]]) as f32 / 65535.
}
fn index(x: &Value) -> usize {
    x.as_u64().unwrap() as usize
}
impl Scene {
    pub fn read(glb: &[u8]) -> Result<Self, String> {
        format::geometry(glb, |doc, data| {
            let get = |v: &Value| &data[index(v)];
            let matrices = get(&doc["skins"][0]["inverseBindMatrices"])
                .rows()
                .map(|r| Mat4::from_cols_array(&std::array::from_fn(|i| float(&r[i * 4..]))));
            let rig = Rig::new(doc, matrices)?;
            let mut vertices = Vec::new();
            let mut targets = Vec::new();
            let mut full = Vec::new();
            let mut preview = Vec::new();
            let eyes: Value =
                serde_json::from_str(include_str!("../assets/eye-motion.json")).unwrap();
            let mut owner = std::collections::HashMap::new();
            for item in eyes.as_array().unwrap() {
                for dir in ["up", "down"] {
                    for side in [".L", ".R"] {
                        owner.insert(
                            format!("{}{side}", item[dir].as_str().unwrap()),
                            format!("Iris | {}{side}", item["part"].as_str().unwrap()),
                        );
                    }
                }
            }
            for node in doc["nodes"].as_array().unwrap() {
                let Some(id) = node.get("mesh") else { continue };
                let mesh = &doc["meshes"][index(id)];
                let name = mesh["name"].as_str().unwrap();
                let ink = (node["extras"]["inkWidth"].as_f64().unwrap_or(0.) as f32).min(0.01);
                for part in mesh["primitives"].as_array().unwrap() {
                    let first = vertices.len();
                    let attr = |k: &str| get(&part["attributes"][k]);
                    let mut joints = attr("JOINTS_0").unsigned();
                    for (((p, n), paint), w) in attr("POSITION")
                        .rows()
                        .zip(attr("NORMAL").rows())
                        .zip(attr("COLOR_0").rows())
                        .zip(attr("WEIGHTS_0").rows())
                    {
                        vertices.push(Vertex {
                            p: v3(p),
                            normal: v3(n),
                            ink,
                            paint: Vec3::new(
                                channel(paint),
                                channel(&paint[2..]),
                                channel(&paint[4..]),
                            ),
                            joints: std::array::from_fn(|_| joints.next().unwrap() as u16),
                            weights: std::array::from_fn(|i| channel(&w[i * 2..])),
                        });
                    }
                    let triangles = |id: &Value, dst: &mut Vec<[u32; 3]>| {
                        let mut it = get(id).unsigned().map(|i| (i + first) as u32);
                        while let Some(a) = it.next() {
                            dst.push([a, it.next().unwrap(), it.next().unwrap()]);
                        }
                    };
                    triangles(&part["indices"], &mut full);
                    triangles(
                        part["extras"]
                            .get("previewIndices")
                            .unwrap_or(&part["indices"]),
                        &mut preview,
                    );
                    for (i, key) in part["targets"].as_array().into_iter().flatten().enumerate() {
                        let target = mesh["extras"]["targetNames"][i].as_str().unwrap();
                        if owner
                            .get(target)
                            .map_or(name.starts_with("Iris | "), |expected| expected != name)
                        {
                            continue;
                        }
                        let points = |v: &Value| get(v).rows().map(v3).collect::<Vec<_>>();
                        targets.push(Target {
                            name: target.into(),
                            first,
                            pos: points(&key["POSITION"]),
                            normals: key.get("NORMAL").map(points).unwrap_or_default(),
                        });
                    }
                }
            }
            let mut visible = vec![false; vertices.len()];
            for &i in preview.iter().flatten() {
                visible[i as usize] = true;
            }
            Ok(Self {
                visible,
                rig,
                vertices,
                targets,
                full,
                preview,
            })
        })
    }
}
