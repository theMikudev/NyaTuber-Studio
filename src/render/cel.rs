//! Linear-light cel shading. Evaluate scalar lighting at the animated
//! vertices, then apply the material ramps after raster interpolation.
use crate::format::{CelKind, Palette, Palettes};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};

pub(super) struct Light {
    key: Vec3,
    half: Vec3,
    face_mix: Vec2,
    face_angle: f32,
}

impl Light {
    pub(super) fn new(view: Quat, head: Mat4) -> Self {
        let key = Vec3::new(-0.46, 0.60, 0.655).normalize();
        let half = (key + Vec3::Z).normalize();
        // The inverse bind matrix is already included. Translation must not
        // affect the light direction as the character moves across the stage.
        let x = key.dot(view * head.x_axis.truncate());
        let z = key.dot(view * head.z_axis.truncate());
        let left = (0.5 - 10. * x).clamp(0., 1.);
        Self {
            key,
            half,
            face_mix: Vec2::new(left, 1. - left),
            face_angle: x.atan2(z).abs() * std::f32::consts::FRAC_1_PI,
        }
    }

    #[inline]
    pub(super) fn vertex(&self, kind: CelKind, n: Vec3, bias: f32, mask: Vec2) -> Vec3 {
        if kind == CelKind::Portrait {
            return Vec3::new(mask.dot(self.face_mix) - self.face_angle + bias, 0., 0.);
        }
        Vec3::new(n.dot(self.key) + bias, n.dot(self.half), 1. - n.z.abs())
    }
}

pub(super) struct Shader {
    low: Vec4,
    scale: Vec4,
    deep: Vec3,
    to_shade: Vec3,
    light: Vec3,
    spec: Vec3,
    rim: Vec3,
    pub ink: [u8; 4],
}

impl Shader {
    pub(super) fn compile(mut palettes: Palettes) -> [Option<Self>; 7] {
        if let Some(face) = &mut palettes[CelKind::Portrait as usize] {
            // Catchlights and glints are painted separately on the portrait.
            face.spec = [0.; 3];
            face.rim = [0.; 3];
        }
        palettes.map(|p| p.map(Self::new))
    }

    fn new(p: Palette) -> Self {
        let bands = [p.base, p.cut, p.flash, p.edge];
        let deep = Vec3::from_array(p.deep);
        let [r, g, b] = p.ink;
        Self {
            low: Vec4::from_array(bands.map(|[lo, _]| lo)),
            scale: Vec4::from_array(bands.map(|[lo, hi]| (hi - lo).recip().min(f32::MAX))),
            deep,
            to_shade: Vec3::from_array(p.shade) - deep,
            light: Vec3::from_array(p.light),
            spec: Vec3::from_array(p.spec),
            rim: Vec3::from_array(p.rim),
            ink: [r, g, b, 255],
        }
    }

    #[inline]
    pub(super) fn color(&self, paint: Vec3, lighting: Vec3) -> Vec3 {
        // One packed operation evaluates the four independent ramps. The
        // flash is additive, allowing metal to catch light in deep shadow.
        let v = Vec4::new(lighting.x, lighting.x, lighting.y, lighting.z);
        let w = ((v - self.low) * self.scale).clamp(Vec4::ZERO, Vec4::ONE);
        let shade = self.deep + self.to_shade * w.x;
        let tone = shade + (self.light - shade) * w.y;
        paint * tone + self.spec * w.z + self.rim * w.w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) {
        assert!(a.distance(b) < 1e-5, "{a:?} != {b:?}");
    }

    #[test]
    fn the_face_uses_the_head_camera_transform_and_crossfades_at_the_midline() {
        let front = Light::new(Quat::IDENTITY, Mat4::IDENTITY);
        let yaw = (-0.46_f32).atan2(0.655);
        let turn = Quat::from_rotation_y(yaw);
        let head = Mat4::from_rotation_translation(turn, Vec3::new(2., 3., 4.));
        let aligned = Light::new(Quat::IDENTITY, head);
        let opposite = Light::new(turn, head);
        let mask = Vec2::new(0.8, 0.1);
        let sample = |light: &Light| light.vertex(CelKind::Portrait, Vec3::X, 0.02, mask).x;
        let angle = yaw.abs() / std::f32::consts::PI;
        assert!((sample(&front) - (0.82 - angle)).abs() < 1e-5);
        assert!((sample(&aligned) - 0.47).abs() < 1e-5);
        assert!((sample(&opposite) - (0.12 - angle)).abs() < 1e-5);
        near(
            front.vertex(CelKind::Hair, Vec3::Z, -0.15, mask),
            Vec3::new(front.key.z - 0.15, front.half.z, 0.),
        );
    }

    #[test]
    fn bands_flash_and_rim_are_independent_and_ink_is_already_srgb() {
        let p = Palette {
            deep: [0.2; 3],
            shade: [0.4; 3],
            light: [1.; 3],
            spec: [0.3, 0., 0.],
            rim: [0., 0., 0.2],
            ink: [10, 20, 30],
            base: [-0.8, -0.4],
            cut: [0., 0.4],
            flash: [0.8, 1.],
            edge: [0.6, 0.8],
        };
        let s = Shader::new(p);
        let sample = |t, spec, rim| s.color(Vec3::splat(0.5), Vec3::new(t, spec, rim));
        near(sample(-1., 0., 0.), Vec3::splat(0.1));
        near(sample(-0.6, 0., 0.), Vec3::splat(0.15));
        near(sample(0.2, 0., 0.), Vec3::splat(0.35));
        near(sample(1., 0., 0.), Vec3::splat(0.5));
        near(sample(-1., 1., 0.7), Vec3::new(0.4, 0.1, 0.2));
        assert_eq!(s.ink, [10, 20, 30, 255]);
    }
}
