//! Import the validated aoi-v1 profile. A single bind-space mesh supports
//! both triangle lists and only allocates displacement data where it exists.
use crate::{
    face::Face,
    format::{self, float, CelKind, Palettes},
    motion::Motion,
    render::texture::Texture,
    rig::Rig,
};
use glam::{Mat4, Vec2, Vec3};
use serde_json::Value;

mod greeting;

pub(crate) struct Vertex {
    pub p: Vec3,
    pub normal: Vec3,
    pub paint: Vec3,
    pub cel: Option<CelKind>,
    pub bias: f32,
    pub mask: Vec2,
    pub texture: Option<u8>,
    pub uv: Vec2,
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
    pub cloth: Option<crate::cloth::Cloth>,
    greeting: Option<greeting::Greeting>,
    pub(crate) head: usize,
    pub(crate) palettes: Palettes,
    pub(crate) textures: Vec<Texture>,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) targets: Vec<Target>,
    pub(crate) full: Vec<[u32; 3]>,
    pub(crate) preview: Vec<[u32; 3]>,
    pub(crate) visible: Vec<bool>,
}
fn v2(b: &[u8]) -> Vec2 {
    Vec2::new(float(b), float(&b[4..]))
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
    /// Only show the fit control if the model supplies all three shapes.
    pub fn has_size(&self) -> bool {
        ["BustSmall", "BustFull", "BustGravity"]
            .iter()
            .all(|key| self.targets.iter().any(|target| target.name == *key))
    }

    pub fn has_greeting(&self) -> bool {
        self.greeting.is_some()
    }

    pub fn apply_greeting(&mut self, seconds: f64, motion: &Motion, face: &Face) {
        if let Some(clip) = &self.greeting {
            clip.apply(&mut self.rig, seconds, motion, face);
        }
    }

    pub fn read(glb: &[u8]) -> Result<Self, String> {
        format::geometry(glb, |doc, data, palettes, images| {
            let get = |v: &Value| &data[index(v)];
            let matrices = get(&doc["skins"][0]["inverseBindMatrices"])
                .rows()
                .map(|r| Mat4::from_cols_array(&std::array::from_fn(|i| float(&r[i * 4..]))));
            let rig = Rig::new(doc, matrices)?;
            let cloth = crate::cloth::Cloth::load(doc, &rig)?;
            let textures = images.pixels.into_iter().map(Texture::new).collect();
            let head = rig
                .names
                .iter()
                .position(|n| n == "head")
                .ok_or("Das Kopfgelenk fehlt.")?;
            let mut vertices = Vec::new();
            let mut targets = Vec::new();
            let mut full = Vec::new();
            let mut preview = Vec::new();
            let eyes: Value =
                serde_json::from_str(include_str!("../assets/eye-motion.json")).unwrap();
            let mut owner = std::collections::HashMap::new();
            let layers = eyes.as_array().unwrap();
            for (i, item) in layers.iter().enumerate() {
                for dir in ["up", "down"] {
                    for (eye, side) in [".L", ".R"].into_iter().enumerate() {
                        owner.insert(
                            format!("{}{side}", item[dir].as_str().unwrap()),
                            (
                                format!("Iris | {}{side}", item["part"].as_str().unwrap()),
                                eye * layers.len() + i,
                            ),
                        );
                    }
                }
            }
            let greeting = greeting::Greeting::read(doc, &owner, |id| {
                data[id]
                    .rows()
                    .flat_map(|row| row.chunks_exact(4).map(float))
                    .collect()
            });
            for node in doc["nodes"].as_array().unwrap() {
                let Some(id) = node.get("mesh") else { continue };
                let mesh = &doc["meshes"][index(id)];
                let name = mesh["name"].as_str().unwrap();
                let ink = (node["extras"]["inkWidth"].as_f64().unwrap_or(0.) as f32).min(0.01);
                for part in mesh["primitives"].as_array().unwrap() {
                    let first = vertices.len();
                    let attr = |k: &str| get(&part["attributes"][k]);
                    let mut joints = attr("JOINTS_0").unsigned();
                    let cel = CelKind::read(part)?;
                    let extra = &part["extras"]["cel"];
                    let colors = match cel {
                        Some(_) => get(&extra["paint"]),
                        None => attr("COLOR_0"),
                    };
                    let mut masks = extra.get("mask").map(|id| get(id).rows());
                    let binding = part
                        .get("material")
                        .and_then(|id| images.bindings[index(id)]);
                    let tint = binding.map_or(Vec3::ONE, |b| Vec3::from_array(b.tint));
                    let mut coords = binding.map(|_| attr("TEXCOORD_0").rows());
                    for (((p, n), paint), w) in attr("POSITION")
                        .rows()
                        .zip(attr("NORMAL").rows())
                        .zip(colors.rows())
                        .zip(attr("WEIGHTS_0").rows())
                    {
                        vertices.push(Vertex {
                            p: v3(p),
                            normal: v3(n),
                            ink,
                            cel,
                            bias: channel(&paint[6..]) - 0.5,
                            mask: masks
                                .as_mut()
                                .map_or(Vec2::ZERO, |rows| v2(rows.next().unwrap())),
                            texture: binding.map(|b| b.image),
                            uv: coords
                                .as_mut()
                                .map_or(Vec2::ZERO, |rows| v2(rows.next().unwrap())),
                            paint: Vec3::new(
                                channel(paint),
                                channel(&paint[2..]),
                                channel(&paint[4..]),
                            ) * tint,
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
                            .map_or(name.starts_with("Iris | "), |(expected, _)| {
                                expected != name
                            })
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
                cloth,
                greeting,
                head,
                palettes,
                textures,
                vertices,
                targets,
                full,
                preview,
            })
        })
    }
}
