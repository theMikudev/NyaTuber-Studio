//! glTF's default repeating UV map, with v=0 at the top. Decode sRGB
//! before filtering and store the active mip levels in linear RGB16.
use crate::format::texture::Image;
use glam::{Vec2, Vec3};
use std::sync::OnceLock;

struct Level {
    width: usize,
    height: usize,
    texels: Vec<[u16; 3]>,
}

pub(crate) struct Texture {
    levels: Vec<Level>,
    dimensions: Vec2,
    max_lod: f32,
}

pub(super) struct Sampler<'a> {
    fine: &'a Level,
    coarse: Option<(&'a Level, f32)>,
}

impl Texture {
    pub(crate) fn new(image: Image) -> Self {
        static LINEAR: OnceLock<[u16; 256]> = OnceLock::new();
        let lut = LINEAR.get_or_init(|| {
            std::array::from_fn(|i| {
                let f = i as f32 / 255.;
                let linear = if f <= 0.04045 {
                    f / 12.92
                } else {
                    ((f + 0.055) / 1.055).powf(2.4)
                };
                (65535. * linear).round() as u16
            })
        });
        let Image {
            width,
            height,
            pixels,
            channels,
            max_lod,
        } = image;
        let texels = pixels
            .chunks_exact(channels)
            .map(|p| [lut[p[0] as usize], lut[p[1] as usize], lut[p[2] as usize]])
            .collect();
        drop(pixels);
        let mut levels = vec![Level {
            width,
            height,
            texels,
        }];
        // Atlases can cap the filter footprint to keep adjacent islands from
        // leaking into each other. A fractional limit needs the next mip too.
        let last = width.max(height).ilog2() as f32;
        let max_lod = max_lod.unwrap_or(last).min(last);
        while levels.len() <= max_lod.ceil() as usize {
            let next = levels.last().unwrap().reduce();
            levels.push(next);
        }
        Self {
            levels,
            dimensions: Vec2::new(width as f32, height as f32),
            max_lod,
        }
    }

    // Orthographic projection makes the two screen-space UV derivatives
    // constant over a triangle. Compute them once before splitting into bands.
    pub(super) fn lod(&self, ab: Vec2, ac: Vec2, uv_ab: Vec2, uv_ac: Vec2) -> f32 {
        let a = uv_ab * self.dimensions;
        let b = uv_ac * self.dimensions;
        let dx = a * ac.y - b * ab.y;
        let dy = b * ab.x - a * ac.x;
        let area = ab.perp_dot(ac);
        let spread = dx.length_squared().max(dy.length_squared()) / (area * area);
        if spread > 1. {
            (0.5 * spread.log2()).min(self.max_lod)
        } else {
            0.
        }
    }

    pub(super) fn sampler(&self, lod: f32) -> Sampler<'_> {
        let i = lod as usize;
        let blend = lod - i as f32;
        Sampler {
            fine: &self.levels[i],
            coarse: (blend > 0.).then(|| (&self.levels[i + 1], blend)),
        }
    }
}

impl Level {
    fn reduce(&self) -> Self {
        let width = (self.width / 2).max(1);
        let height = (self.height / 2).max(1);
        let mut texels = Vec::with_capacity(width * height);
        // Common power-of-two atlases need only four additions and a shift.
        if self.width.is_multiple_of(2) && self.height.is_multiple_of(2) {
            for pair in self.texels.chunks_exact(2 * self.width) {
                let (top, bottom) = pair.split_at(self.width);
                for x in (0..self.width).step_by(2) {
                    texels.push(std::array::from_fn(|k| {
                        let sum = u32::from(top[x][k])
                            + u32::from(top[x + 1][k])
                            + u32::from(bottom[x][k])
                            + u32::from(bottom[x + 1][k]);
                        ((sum + 2) >> 2) as u16
                    }));
                }
            }
            return Self {
                width,
                height,
                texels,
            };
        }
        // Integer box coverage retains both borders of odd-sized maps.
        let area = (self.width * self.height) as u64;
        for y in 0..height {
            let y0 = y * self.height;
            let y1 = y0 + self.height;
            for x in 0..width {
                let x0 = x * self.width;
                let x1 = x0 + self.width;
                let mut sum = [0_u64; 3];
                for j in y0 / height..y1.div_ceil(height) {
                    let dy = y1.min((j + 1) * height) - y0.max(j * height);
                    for i in x0 / width..x1.div_ceil(width) {
                        let dx = x1.min((i + 1) * width) - x0.max(i * width);
                        let weight = (dx * dy) as u64;
                        let texel = self.texels[j * self.width + i];
                        for k in 0..3 {
                            sum[k] += texel[k] as u64 * weight;
                        }
                    }
                }
                texels.push(sum.map(|v| ((v + area / 2) / area) as u16));
            }
        }
        Self {
            width,
            height,
            texels,
        }
    }

    #[inline]
    fn bilinear(&self, uv: Vec2) -> Vec3 {
        let pos = uv * Vec2::new(self.width as f32, self.height as f32) - Vec2::splat(0.5);
        let start = pos.floor();
        let t = pos - start;
        let pair = |i: i32, size: usize| {
            let lo = if (i as usize) < size {
                i as usize
            } else {
                i.rem_euclid(size as i32) as usize
            };
            (lo, if lo + 1 == size { 0 } else { lo + 1 })
        };
        let (x0, x1) = pair(start.x as i32, self.width);
        let (y0, y1) = pair(start.y as i32, self.height);
        let read = |x: usize, y: usize| {
            let [r, g, b] = self.texels[y * self.width + x];
            Vec3::new(r as f32, g as f32, b as f32)
        };
        let top = read(x0, y0).lerp(read(x1, y0), t.x);
        let bottom = read(x0, y1).lerp(read(x1, y1), t.x);
        top.lerp(bottom, t.y)
    }
}

impl Sampler<'_> {
    #[inline]
    pub(super) fn sample(&self, uv: Vec2) -> Vec3 {
        let fine = self.fine.bilinear(uv);
        let rgb = match self.coarse {
            Some((level, blend)) => fine.lerp(level.bilinear(uv), blend),
            None => fine,
        };
        rgb * (1. / 65535.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: usize, height: usize, pixels: Vec<u8>) -> Texture {
        Texture::new(Image {
            width,
            height,
            channels: 3,
            pixels,
            max_lod: None,
        })
    }

    #[test]
    fn texel_centres_top_down_repeat_and_linear_filtering() {
        let t = image(2, 2, vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
        let near = |u, v, expected| {
            let actual = t.sampler(0.).sample(Vec2::new(u, v));
            assert!(actual.distance(expected) < 1e-5, "{actual:?}");
        };
        near(0.25, 0.25, Vec3::X);
        near(0.25, 0.75, Vec3::Z);
        near(-0.25, 1.25, Vec3::Y);
        near(0.5, 0.5, Vec3::splat(0.5));
        near(0., 0.25, Vec3::new(0.5, 0.5, 0.));
        let gray = image(1, 1, vec![128; 3]);
        assert!((gray.sampler(0.).sample(Vec2::ZERO).x - 0.21586).abs() < 1e-5);
    }

    #[test]
    fn atlas_lod_is_optional_and_limits_minification_at_grazing_angles() {
        let make = |max_lod| {
            Texture::new(Image {
                width: 32,
                height: 16,
                channels: 3,
                pixels: vec![0; 32 * 16 * 3],
                max_lod,
            })
        };
        for (limit, expected, count) in [
            (None, 5., 6),
            (Some(3.), 3., 4),
            (Some(2.25), 2.25, 4),
            (Some(0.), 0., 1),
            (Some(12.), 5., 6),
        ] {
            let t = make(limit);
            let lod = t.lod(Vec2::X, Vec2::Y * 0.01, Vec2::X, Vec2::Y);
            assert_eq!(t.levels.len(), count);
            assert_eq!(lod, expected);
            assert_eq!(t.sampler(lod).sample(Vec2::ZERO), Vec3::ZERO);
        }
    }

    #[test]
    fn minification_uses_both_derivatives_and_blends_two_mip_levels() {
        let t = image(2, 2, vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
        let lod = |w, h| t.lod(Vec2::new(w, 0.), Vec2::new(0., h), Vec2::X, Vec2::Y);
        assert_eq!(lod(2., 2.), 0.);
        assert_eq!(lod(1., 4.), 1.);
        assert_eq!(lod(4., 1.), 1.);
        let middle = lod(2., std::f32::consts::SQRT_2);
        let rgb = t.sampler(middle).sample(Vec2::splat(0.25));
        assert!(rgb.distance(Vec3::new(0.75, 0.25, 0.25)) < 2e-5);
        let mut pixels = vec![0; 5 * 3 * 3];
        pixels[..3].fill(255);
        pixels[42..].fill(255);
        let odd = image(5, 3, pixels);
        let rgb = odd.sampler(2.).sample(Vec2::ZERO);
        assert!((rgb.x - 2. / 15.).abs() < 2e-5);
    }
}
