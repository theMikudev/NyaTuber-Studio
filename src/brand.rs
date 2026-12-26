//! NyaTuber's native Rune artwork. The 64-unit badge geometry also supplies
//! the Windows icon, so the two marks cannot diverge when the design changes.

use rune::{
    canvas,
    shape::{Gradient, Path, StrokeStyle},
    Color, El, LineCap, Shape,
};

const BADGE: &str = "M19 1H45A18 18 0 0 1 63 19V45A18 18 0 0 1 45 63
                     H19A18 18 0 0 1 1 45V19A18 18 0 0 1 19 1Z";
const CAT: &str = "M10 15Q10 10 15 13L26 20Q32 18 38 20L49 13Q54 10 54 15
                   L53 35C53 57 11 57 11 35Z";
const FACE: &str = "M17 33q4-6 10 0M37 33q5-6 10 0M27 39q3 4 5 0 2 4 5 0";
const SPARK: &str = "M49 8V20M43 14H55";
const NAVY: u32 = 0x19243c;
const MINT: u32 = 0x42e1d6;
const INK: u32 = 0x15213a;
const PINK: u32 = 0xff75a1;

// Rune stretches the geometry to the canvas, but stroke widths stay in points.
const LOGO_SCALE: f32 = 36.0 / 64.0;
const CAT_SCALE: f32 = 344.0 / 430.0;

thread_local! {
    static MARK: Shape = Shape::new()
        .view_box(64., 64.)
        .fill_svg(BADGE, Color::srgb(NAVY))
        .fill_svg(CAT, Color::srgb(MINT))
        .stroke_svg(FACE, 3. * LOGO_SCALE, LineCap::Round, Color::srgb(INK))
        .stroke_svg(SPARK, 3. * LOGO_SCALE, LineCap::Round, Color::srgb(PINK));
    static MASCOT: Shape = mascot_art();
}

pub fn logo() -> El {
    MARK.with(|shape| canvas(shape.clone()).size(36., 36.).a11y_hidden())
}

pub fn mascot() -> El {
    MASCOT.with(|shape| canvas(shape.clone()).size(344., 196.).a11y_hidden())
}

fn mascot_art() -> Shape {
    const SHADOW: &str = "M109 209a106 13 0 1 1 212 0a106 13 0 1 1-212 0Z";
    const TAIL: &str = "M267 186q48 8 48-31c0-32 31-22 23 0q-7 11-11 0-5 53-59 46";
    const BODY: &str = "M154 177q-7 32 19 29h84q26 3 19-29";
    const HOOD: &str = "M124 126C124 79 113 32 129 38l54 27q34-9 64 0l48-33
                        q14-7 12 16l-2 74q14 74-89 73-98 1-92-69Z";
    const EARS: &str = "M137 58L163 73L139 87ZM292 53L267 73L291 84Z";
    const VISOR: &str = "M139 119q5-28 37-30 47-6 83 0 33 3 33 35 2 50-78 50-85 0-75-55Z";
    const PAWS: &str = "M151 201q1-23 23-22 19 3 19 22c1 13-38 15-42 0Z
                        M238 202q-2-22 20-23 20 0 21 21-1 14-41 2Z";
    const STAR_R: &str = "M343 60q2 15 17 18-15 3-17 18-4-15-17-18 13-3 17-18Z";
    const STAR_L: &str = "M86 100q1 11 12 13-11 2-12 13-2-11-12-13 10-2 12-13Z";

    let rim = Color::srgb(0x192640);
    let sea = Color::srgb(0x70ffec);
    let mist = Color::srgb(0x93baca);
    let cap = LineCap::Round;
    let w = CAT_SCALE;
    let orbit = Path::from_svg("M59 116a156 82 0 1 1 312 0a156 82 0 1 1-312 0Z")
        .rotated(-16_f32.to_radians(), [215., 116.]);
    let dash = StrokeStyle::new()
        .with_cap(LineCap::Butt)
        .with_dash_array([4. * w, 7. * w]);
    let hood = Gradient::linear(
        [120., 30.],
        [248., 210.],
        [(0., Color::srgb(0x88fff0)), (1., Color::srgb(0x04c4c6))],
    );
    let visor = Gradient::linear(
        [138., 86.],
        [154., 179.],
        [(0., Color::srgb(0x354965)), (1., Color::srgb(0x18223b))],
    );

    Shape::new()
        .view_box(430., 245.)
        .stroke_svg(
            "M75 209a140 21 0 1 1 280 0a140 21 0 1 1-280 0Z",
            w,
            cap,
            mist.alpha(0.3),
        )
        .fill_svg(SHADOW, Color::srgb(0xbedce6).alpha(0.35))
        .stroke_svg(SHADOW, w, cap, mist.alpha(0.35))
        .stroke_path_styled(&orbit, w, &dash, mist.alpha(0.74))
        .fill_svg(TAIL, Color::srgb(0x15d1cd))
        .stroke_svg(TAIL, 4. * w, cap, rim)
        .fill_svg(BODY, Color::srgb(0x1eacba))
        .stroke_svg(BODY, 4. * w, cap, rim)
        .fill_svg_gradient(HOOD, hood)
        .stroke_svg(HOOD, 4. * w, cap, rim)
        .fill_svg(EARS, Color::srgb(0xff91b6))
        .stroke_svg(EARS, 3. * w, cap, rim)
        .fill_svg_gradient(VISOR, visor)
        .stroke_svg(VISOR, 4. * w, cap, rim)
        .stroke_svg("M166 127q13-19 25 0M239 127q13-19 25 0", 6. * w, cap, sea)
        .stroke_svg("M203 139q7 9 12-1 6 10 12 0", 4. * w, cap, sea)
        .stroke_svg("M153 138h12m99 0h12", 5. * w, cap, Color::srgb(0xfa7fa7))
        .fill_svg(PAWS, Color::WHITE)
        .stroke_svg(PAWS, 4. * w, cap, rim)
        .stroke_svg("M165 201v8m13-8v8m73-8v8m14-8v8", 3. * w, cap, rim)
        .fill_svg(STAR_R, Color::srgb(0xff8daf))
        .stroke_svg(STAR_R, 3. * w, cap, rim)
        .fill_svg(STAR_L, Color::srgb(0x4be0d5))
        .stroke_svg(STAR_L, 2.5 * w, cap, rim)
        .stroke_svg("M154 102q7-7 21-7", 4. * w, cap, Color::WHITE.alpha(0.4))
        .fill_svg(
            "M96 166a5 5 0 1 1 10 0a5 5 0 1 1-10 0Z",
            Color::srgb(0xfa77a9),
        )
        .fill_svg(
            "M271 22a4 4 0 1 1 8 0a4 4 0 1 1-8 0Z",
            Color::srgb(0x0abbbb),
        )
}

/// Tao expects a straight-alpha RGBA buffer. Rasterise the badge at startup
/// with 4×4 coverage per pixel, before there is a renderer or a window.
pub fn icon() -> Vec<u8> {
    let badge = Path::from_svg(BADGE);
    let cat = Path::from_svg(CAT);
    let face = Path::from_svg(FACE);
    let spark = Path::from_svg(SPARK);
    let mut image = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let mut rgb = [0u32; 3];
            let mut hits = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let p = [
                        x as f32 + (sx as f32 + 0.5) / 4.,
                        y as f32 + (sy as f32 + 0.5) / 4.,
                    ];
                    if !inside(&badge, p) {
                        continue;
                    }
                    let c = if y <= 21 && inked(&spark, p) {
                        PINK
                    } else if (28..=42).contains(&y) && inked(&face, p) {
                        INK
                    } else if inside(&cat, p) {
                        MINT
                    } else {
                        NAVY
                    };
                    hits += 1;
                    rgb[0] += c >> 16;
                    rgb[1] += (c >> 8) & 255;
                    rgb[2] += c & 255;
                }
            }
            image.extend(rgb.map(|v| ((v + hits / 2) / hits.max(1)) as u8));
            image.push(((hits * 255 + 8) / 16) as u8);
        }
    }
    image
}

// Each filled badge path is a single simple contour. The stroke paths are
// open, with round caps, so the nearest point may be either segment endpoint.
fn inside(path: &Path, [x, y]: [f32; 2]) -> bool {
    let mut hit = false;
    for line in &path.subpaths {
        let Some(&[mut a, mut b]) = line.points.last() else {
            continue;
        };
        for &[u, v] in &line.points {
            if (v > y) != (b > y) && x < u + (a - u) * (y - v) / (b - v) {
                hit = !hit;
            }
            (a, b) = (u, v);
        }
    }
    hit
}

fn inked(path: &Path, [x, y]: [f32; 2]) -> bool {
    path.subpaths.iter().any(|line| {
        line.points.windows(2).any(|pair| {
            let [a, b] = pair[0];
            let (dx, dy) = (pair[1][0] - a, pair[1][1] - b);
            let t = (((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy).max(1e-8)).clamp(0., 1.);
            let (rx, ry) = (x - a - t * dx, y - b - t * dy);
            rx * rx + ry * ry <= 1.5 * 1.5
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_badge_uses_straight_rgba() {
        let rgba = icon();
        assert_eq!(rgba.len(), 64 * 64 * 4);
        let pixel = |x: usize, y: usize| {
            let offset = 4 * (64 * y + x);
            &rgba[offset..offset + 4]
        };
        assert_eq!(pixel(0, 0), &[0, 0, 0, 0]);
        assert_eq!(pixel(3, 32), &[0x19, 0x24, 0x3c, 255]);
        assert_eq!(pixel(32, 25), &[0x42, 0xe1, 0xd6, 255]);
        assert_eq!(pixel(49, 14), &[0xff, 0x75, 0xa1, 255]);
        assert!(rgba.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255));
    }
}
