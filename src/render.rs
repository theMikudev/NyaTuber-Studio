//! Orthographic, vertex-painted renderer. Parallel bands have exclusive depth
//! and colour storage. No graphics context or display is needed for export.
use crate::{format::CelKind, rig::Rig, scene::Scene};
use glam::{Quat, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::path::Path;

mod cel;
pub(crate) mod texture;

#[derive(Clone, Copy)]
pub struct View {
    pub center: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub spin: bool,
    pub jumping: bool,
    pub weights: Option<usize>,
    pub guides: Option<usize>,
}
impl Default for View {
    fn default() -> Self {
        Self {
            center: Vec3::new(0., 0.858, -0.045),
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
            spin: false,
            jumping: false,
            weights: None,
            guides: None,
        }
    }
}
impl View {
    pub fn preset(&mut self, which: &str) {
        self.spin = false;
        self.pitch = 0.;
        self.zoom = 1.;
        self.center = Self::default().center;
        self.yaw = match which {
            "side" => std::f32::consts::FRAC_PI_2,
            "back" => std::f32::consts::PI,
            "portrait" => {
                self.zoom = 3.92;
                self.center = Vec3::new(0., 1.503, 0.01);
                0.
            }
            "low" => {
                self.pitch = -0.57;
                self.yaw = 0.36;
                0.36
            }
            "fit" => self.yaw,
            _ => 0.,
        };
    }
    fn transform(&self, w: f32, h: f32) -> (Quat, f32) {
        let span = (1.908_f32.max(1.34 * h / w) + if self.jumping { 0.18 } else { 0. }) / self.zoom;
        (
            Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-self.pitch),
            h / span,
        )
    }
    pub fn pan(&mut self, delta: Vec2, size: Vec2) {
        let (rot, scale) = self.transform(size.x, size.y);
        self.center = (self.center + rot * Vec3::new(-delta.x, delta.y, 0.) / scale)
            .clamp(Vec3::new(-1., -0.35, -1.), Vec3::new(1., 2.1, 1.));
    }
    pub fn magnify(&mut self, factor: f32, point: Vec2, size: Vec2) {
        let prev = self.zoom;
        self.zoom = (prev * factor).clamp(0.5, 9.);
        self.pan((1. - self.zoom / prev) * (point - 0.5 * size), size)
    }
    pub fn orbit(&mut self, delta: Vec2) {
        self.spin = false;
        self.yaw -= delta.x * 0.009;
        self.pitch = (self.pitch + delta.y * 0.007).clamp(-1.47, 1.47);
    }
    fn segments<'a>(
        &self,
        rig: &'a Rig,
        size: Vec2,
    ) -> impl Iterator<Item = (usize, Vec2, Vec2)> + 'a {
        let (rot, scale) = self.transform(size.x, size.y);
        let center = self.center;
        let project = move |p: Vec3| {
            (rot.inverse() * (p - center)).truncate() * Vec2::new(scale, -scale) + size * 0.5
        };
        (0..rig.names.len()).map(move |i| {
            let (a, b) = rig.line(i);
            (i, project(a), project(b))
        })
    }
    pub fn pick(&self, rig: &Rig, p: Vec2, size: Vec2) -> Option<usize> {
        self.guides?;
        self.segments(rig, size)
            .map(|(i, a, b)| (i, distance(p, a, b)))
            .filter(|(_, d)| *d < 10.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
}
fn distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let v = b - a;
    (a + v * ((p - a).dot(v) / v.length_squared().max(0.00001)).clamp(0., 1.) - p).length()
}

#[derive(Clone, Copy, Default)]
struct Point {
    pos: Vec3,
    color: Vec3,
    edge: Vec3,
    cel: Option<CelKind>,
    lighting: Vec3,
    texture: Option<u8>,
    uv: Vec2,
}
const BAND: usize = 32;
const CHUNK: usize = 16384;
#[derive(Default)]
struct Batch {
    // Use local triangle indices. Multiple bands share a single mip choice.
    rows: Vec<Vec<u16>>,
    lod: Vec<f32>,
}

#[derive(Default)]
pub struct Renderer {
    points: Vec<Point>,
    source: Vec<(Vec3, Vec3)>,
    bands: Vec<Batch>,
    depth: Vec<f32>,
}
fn gradient(x: f32) -> Vec3 {
    let stops = [
        Vec3::new(0.025, 0.041, 0.102),
        Vec3::new(0.04, 0.212, 0.791),
        Vec3::new(0.0056, 0.665, 0.591),
        Vec3::new(0.939, 0.76, 0.08),
        Vec3::new(0.965, 0.046, 0.138),
    ];
    let i = ((4. * x) as usize).min(3);
    stops[i].lerp(stops[i + 1], 4. * x - i as f32)
}
fn srgb(x: f32) -> u8 {
    static LUT: std::sync::OnceLock<[u8; 4096]> = std::sync::OnceLock::new();
    let table = LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let f = i as f32 / 4095.;
            let v = if f < 0.0031308 {
                12.92 * f
            } else {
                1.055 * f.powf(1. / 2.4) - 0.055
            };
            (v * 255. + 0.5) as u8
        })
    });
    table[((4095. * x + 0.5) as usize).min(4095)]
}
fn bounds(a: f32, b: f32, c: f32, max: usize) -> (usize, usize) {
    (
        ((a.min(b).min(c) + 0.5) as usize).min(max),
        ((a.max(b).max(c) + 0.5) as usize).min(max),
    )
}
#[derive(Clone, Copy)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub transparent: bool,
    pub preview: bool,
    pub aa: bool,
}
impl Renderer {
    pub fn draw(&mut self, scene: &Scene, view: View, frame: Frame) -> Vec<u8> {
        let factor = if frame.aa { 2 } else { 1 };
        let (w, h) = (frame.width * factor, frame.height * factor);
        let (rotation, scale) = view.transform(w as f32, h as f32);
        let rotate = rotation.inverse();
        let pixels = Vec3::new(scale, -scale, 1.);
        let middle = Vec3::new(w as f32 * 0.5, h as f32 * 0.5, 0.);
        self.source
            .resize(scene.vertices.len(), (Vec3::ZERO, Vec3::ZERO));
        self.source
            .par_iter_mut()
            .zip(&scene.vertices)
            .for_each(|(dst, v)| *dst = (v.p, v.normal));
        for key in &scene.targets {
            let Some(&v) = scene.rig.weights.get(&key.name) else {
                continue;
            };
            if v == 0. {
                continue;
            }
            let dst = &mut self.source[key.first..];
            for (p, d) in dst.iter_mut().zip(&key.pos) {
                p.0 += v * *d;
            }
            for (p, d) in dst.iter_mut().zip(&key.normals) {
                p.1 += v * *d;
            }
        }
        let joints = &scene.rig.matrices;
        let light = cel::Light::new(rotate, joints[scene.head]);
        let shaders = cel::Shader::compile(scene.palettes);
        self.points.resize(scene.vertices.len(), Point::default());
        self.points
            .par_iter_mut()
            .zip(&scene.vertices)
            .zip(&self.source)
            .enumerate()
            .for_each(|(i, ((out, v), &(p, n)))| {
                // In the moving view, skip skinning vertices unused by the smaller list.
                if frame.preview && !scene.visible[i] {
                    return;
                }
                let mut xyz = Vec4::ZERO;
                let mut normal = Vec4::ZERO;
                let mut influence = 0.;
                for k in 0..4 {
                    let weight = v.weights[k];
                    if weight == 0. {
                        continue;
                    }
                    let joint = v.joints[k] as usize;
                    if Some(joint) == view.weights {
                        influence += weight;
                    }
                    let m = joints[joint];
                    xyz += (m * p.extend(1.)) * weight;
                    normal += (m * n.extend(0.)) * weight;
                }
                let n = (rotate * normal.truncate()).normalize_or_zero();
                let pos = (rotate * (xyz.truncate() - view.center)) * pixels + middle;
                let edge = pos + n * pixels * v.ink - Vec3::Z * (v.ink * 0.5).min(0.00048);
                let (color, cel, lighting) = if view.weights.is_some() {
                    (gradient(influence), None, Vec3::ZERO)
                } else if let Some(kind) = v.cel {
                    (v.paint, Some(kind), light.vertex(kind, n, v.bias, v.mask))
                } else if v.texture.is_some() {
                    (v.paint, None, Vec3::ZERO)
                } else {
                    let rim = (1. - n.z.abs()).powi(3) * (v.ink * 1000.).min(1.);
                    (
                        v.paint + Vec3::new(0.018, 0.031, 0.04) * rim,
                        None,
                        Vec3::ZERO,
                    )
                };
                *out = Point {
                    pos,
                    color,
                    edge,
                    cel,
                    lighting,
                    texture: if view.weights.is_none() {
                        v.texture
                    } else {
                        None
                    },
                    uv: v.uv,
                };
            });
        let points = &self.points;
        let tris = if frame.preview {
            &scene.preview
        } else {
            &scene.full
        };
        let rows = h.div_ceil(BAND);
        // Keep stable triangle order even when using many worker threads.
        self.bands
            .resize_with(tris.len().div_ceil(CHUNK), Batch::default);
        self.bands
            .par_iter_mut()
            .enumerate()
            .for_each(|(batch, bins)| {
                bins.rows.resize_with(rows, Vec::new);
                bins.rows.iter_mut().for_each(Vec::clear);
                let first = batch * CHUNK;
                let mut budget = CHUNK * 32;
                if !scene.textures.is_empty() && view.weights.is_none() {
                    bins.lod.resize(CHUNK, 0.);
                }
                for (j, &[a, b, c]) in tris[first..tris.len().min(first + CHUNK)]
                    .iter()
                    .enumerate()
                {
                    let [a, b, c] = [a, b, c].map(|i| &points[i as usize]);
                    let y0 = a
                        .pos
                        .y
                        .min(b.pos.y)
                        .min(c.pos.y)
                        .min(a.edge.y.min(b.edge.y).min(c.edge.y));
                    let y1 = a
                        .pos
                        .y
                        .max(b.pos.y)
                        .max(c.pos.y)
                        .max(a.edge.y.max(b.edge.y).max(c.edge.y));
                    if y0 >= h as f32 || y1 < 0. {
                        continue;
                    }
                    let start = (y0 as usize / BAND).min(rows);
                    let end = (y1 as usize / BAND + 1).min(rows);
                    if start >= end || end - start > budget {
                        continue;
                    }
                    if let Some(id) = a.texture {
                        bins.lod[j] = scene.textures[id as usize].lod(
                            (b.pos - a.pos).truncate(),
                            (c.pos - a.pos).truncate(),
                            b.uv - a.uv,
                            c.uv - a.uv,
                        );
                    }
                    budget -= end - start;
                    for bin in &mut bins.rows[start..end] {
                        bin.push(j as u16);
                    }
                }
            });
        let bands = &self.bands;
        self.depth.resize(w * h, 0.);
        let mut output = vec![0u8; w * h * 4];
        let dx = w as f32 / 2.;
        let floor = if view.jumping { 0.923 } else { 0.947 };
        let shadow = view.pitch.abs() < 0.45 && view.zoom <= 1.05 && view.center.y > 0.8;
        output
            .par_chunks_mut(w * 4 * BAND)
            .zip(self.depth.par_chunks_mut(w * BAND))
            .enumerate()
            .for_each(|(row, (rgba, z))| {
                let top = row * BAND;
                let bottom = top + z.len() / w;
                z.fill(f32::NEG_INFINITY);
                if !frame.transparent {
                    for (line, scan) in rgba.chunks_exact_mut(w * 4).enumerate() {
                        let v = (line + top) as f32 / h as f32;
                        let vertical = ((v - floor) * 57.).powi(2);
                        for (x, pixel) in scan.chunks_exact_mut(4).enumerate() {
                            let side = ((x as f32 - dx) / dx).powi(2);
                            let fall = side * 6. + 7. * v;
                            let shade = if shadow && vertical < 1. {
                                26. * (1. - vertical - side * 13.).max(0.).powi(2)
                            } else {
                                0.
                            };
                            pixel.copy_from_slice(&[
                                (248. - fall - shade) as u8,
                                (252. - 0.65 * fall - 0.84 * shade) as u8,
                                (255. - 0.38 * fall - 0.51 * shade) as u8,
                                255,
                            ]);
                        }
                    }
                }
                for (batch, bins) in bands.iter().enumerate() {
                    for &j in &bins.rows[row] {
                        let ids = tris[batch * CHUNK + j as usize];
                        let [p, q, r] = ids.map(|i| &points[i as usize]);
                        // All indices in a triangle address one primitive.
                        let shader = p.cel.and_then(|kind| shaders[kind as usize].as_ref());
                        let sampler = p
                            .texture
                            .map(|id| scene.textures[id as usize].sampler(bins.lod[j as usize]));
                        for ink in [false, true] {
                            if ink && p.edge == p.pos {
                                continue;
                            }
                            let [a, b, c] = if ink {
                                [p.edge, q.edge, r.edge]
                            } else {
                                [p.pos, q.pos, r.pos]
                            };
                            let (x0, x1) = bounds(a.x, b.x, c.x, w);
                            if x0 >= x1 {
                                continue;
                            }
                            let (y0, y1) = bounds(a.y, b.y, c.y, bottom);
                            let y0 = y0.max(top);
                            if y0 >= y1 {
                                continue;
                            }
                            let ab = b - a;
                            let ac = c - a;
                            let area = ab.x * ac.y - ab.y * ac.x;
                            if area.abs() < 0.000001 || (ink && area <= 0.) {
                                continue;
                            }
                            let inv = area.recip();
                            for y in y0..y1 {
                                let dy = y as f32 + 0.5 - a.y;
                                for x in x0..x1 {
                                    let dx = x as f32 + 0.5 - a.x;
                                    let u = (dx * ac.y - dy * ac.x) * inv;
                                    let v = (dy * ab.x - dx * ab.y) * inv;
                                    if u < -0.00001 || v < -0.00001 || u + v > 1.00001 {
                                        continue;
                                    }
                                    let depth = a.z + u * ab.z + v * ac.z;
                                    let i = (y - top) * w + x;
                                    if !depth.is_finite() || depth <= z[i] {
                                        continue;
                                    }
                                    z[i] = depth;
                                    let color = if ink {
                                        shader.map_or([22, 25, 48, 255], |s| s.ink)
                                    } else {
                                        let w = 1. - u - v;
                                        let mut color = w * p.color + u * q.color + v * r.color;
                                        if let Some(sampler) = &sampler {
                                            let uv = w * p.uv + u * q.uv + v * r.uv;
                                            color *= sampler.sample(uv);
                                        }
                                        if let Some(shader) = shader {
                                            let lighting =
                                                w * p.lighting + u * q.lighting + v * r.lighting;
                                            color = shader.color(color, lighting);
                                        }
                                        [srgb(color.x), srgb(color.y), srgb(color.z), 255]
                                    };
                                    rgba[i * 4..i * 4 + 4].copy_from_slice(&color);
                                }
                            }
                        }
                    }
                }
            });
        if let Some(selected) = view.guides.filter(|_| !frame.transparent) {
            for hot in [false, true] {
                for (i, a, b) in view.segments(&scene.rig, Vec2::new(w as f32, h as f32)) {
                    if (i == selected) != hot {
                        continue;
                    }
                    let radius = if hot { 3.5 } else { 1.8 } * factor as f32;
                    let color = if hot {
                        [247, 41, 125, 255]
                    } else {
                        [0, 127, 150, 255]
                    };
                    for y in ((a.y.min(b.y) - radius) as usize)
                        ..((a.y.max(b.y) + radius + 1.) as usize).min(h)
                    {
                        for x in ((a.x.min(b.x) - radius) as usize)
                            ..((a.x.max(b.x) + radius + 1.) as usize).min(w)
                        {
                            let d = distance(Vec2::new(x as f32, y as f32), a, b);
                            if d < radius {
                                let off = (y * w + x) * 4;
                                output[off..off + 4].copy_from_slice(if d < radius * 0.64 {
                                    &color
                                } else {
                                    &[255; 4]
                                });
                            }
                        }
                    }
                }
            }
        }
        if !frame.aa {
            return output;
        }
        let mut result = vec![0u8; w * h];
        result
            .par_chunks_exact_mut(w * 2)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, p) in row.chunks_exact_mut(4).enumerate() {
                    let a = 8 * (y * w + x);
                    let offsets = [a, a + 4, a + 4 * w, a + 4 * w + 4];
                    let count = offsets.iter().filter(|&&i| output[i + 3] != 0).count();
                    if count == 0 {
                        continue;
                    }
                    for k in 0..3 {
                        p[k] = ((offsets
                            .iter()
                            .map(|&i| output[i + k] as usize)
                            .sum::<usize>()
                            + count / 2)
                            / count) as u8;
                    }
                    p[3] = ((255 * count + 2) / 4) as u8;
                }
            });
        result
    }
}
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}
