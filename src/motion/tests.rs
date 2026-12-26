use super::*;
use glam::{Mat4, Quat, Vec3};
use serde_json::json;

// Small asymmetric rig for ordinary CI. It uses no model assets. Mirroring the
// shoulders and leaving a slight knee bend exercises the real pose path.
fn fixture() -> Rig {
    let nodes = json!([
        {"name":"root","children":[1]},
        {"name":"hips","translation":[0,0.96,0],"children":[2,6,10]},
        {"name":"thigh.L","translation":[0.08,0,0],"children":[3]},
        {"name":"shin.L","translation":[0.006,-0.39,0.019],"children":[4]},
        {"name":"foot.L","translation":[0.047,-0.40,-0.041],"children":[5]},
        {"name":"toe.L","translation":[-0.02,-0.115,0.11]},
        {"name":"thigh.R","translation":[-0.08,0,0],"children":[7]},
        {"name":"shin.R","translation":[0.017,-0.39,0.015],"children":[8]},
        {"name":"foot.R","translation":[-0.042,-0.40,-0.037],"children":[9]},
        {"name":"toe.R","translation":[0.02,-0.115,0.11]},
        {"name":"chest","translation":[0,0.37,0],"children":[11,14,17]},
        {"name":"upper_arm.L","translation":[0.12,0,0],"rotation":[1,0,0,0],"children":[12]},
        {"name":"forearm.L","translation":[0,0.21,0],"children":[13]},
        {"name":"hand.L","translation":[0,0.26,0]},
        {"name":"upper_arm.R","translation":[-0.12,0,0],"rotation":[1,0,0,0],"children":[15]},
        {"name":"forearm.R","translation":[0,0.21,0],"children":[16]},
        {"name":"hand.R","translation":[0,0.26,0]},
        {"name":"head","translation":[0,0.12,0],"children":[18,19]},
        {"name":"ear.L","translation":[0.09,0.1,0]},
        {"name":"twin.08.R","translation":[-0.12,0,0]}
    ]);
    let ids = (0..nodes.as_array().unwrap().len()).collect::<Vec<_>>();
    Rig::new(
        &json!({"nodes":nodes,"skins":[{"joints":ids}]}),
        std::iter::repeat(Mat4::IDENTITY),
    )
    .unwrap()
}

fn pose(m: &Motion, rig: &mut Rig) {
    rig.reset();
    m.apply(rig);
    rig.update();
}

fn position(rig: &Rig, name: &str) -> Vec3 {
    let i = rig.names.iter().position(|key| key == name).unwrap();
    rig.line(i).0
}

fn dancing_at(time: f32) -> Motion {
    let mut m = Motion::default();
    m.toggle_loop();
    m.advance(time);
    m
}

fn weight(rig: &Rig, name: &str) -> f32 {
    rig.weights.get(name).copied().unwrap_or_default()
}

#[test]
fn planted_boot_contact_and_alternating_paws() {
    let mut rig = fixture();
    for beat in 0..4 {
        let start = beat as f32 * 1.5;
        let phases = (0..=150)
            .map(|k| k as f32 * 0.01)
            .chain([0.316, 0.43, 0.588, 0.746, 0.859]);
        for phase in phases {
            let time = start + phase;
            let m = dancing_at(time);
            pose(&m, &mut rig);
            let landed = phase >= 0.746;
            let turns = if landed { beat + 1 } else { beat };
            let yaw = turns as f32 * std::f32::consts::FRAC_PI_2;
            for name in ["foot.L", "foot.R", "toe.L", "toe.R"] {
                let (rest, _) = rig.rest(name).unwrap();
                let actual = position(&rig, name);
                assert!(actual.y >= rest.y - 1e-5, "{name} sank at {time}");
                if phase <= 0.43 || landed {
                    let expected = Quat::from_rotation_y(yaw) * rest;
                    assert!(actual.distance(expected) < 1e-5, "{name} slipped at {time}");
                }
            }
        }
        let m = dancing_at(start + 0.588);
        pose(&m, &mut rig);
        let side = if beat % 2 == 0 { 1.0 } else { -1.0 };
        let wrist = position(&rig, "hand.R").y - position(&rig, "hand.L").y;
        let heel = position(&rig, "foot.L").y - position(&rig, "foot.R").y;
        assert!(side * wrist > 0.20 && side * heel > 0.08);
        assert!((m.height() - 0.12245).abs() < 0.0001);
        assert!(m.joy() > 0.8 && m.flare() > 0.2);
    }
}

#[test]
fn delayed_frames_recover_all_recent_contacts_once() {
    let mut contacts = Vec::new();
    jump::impacts(1.0, 1.0, |_, _, age| {
        contacts.push(((1.0 - age) * 1000.0).round() as u32)
    });
    assert_eq!(contacts, [245, 430, 746, 883]);
    let one = dancing_at(7.0);
    let mut many = dancing_at(0.0);
    for _ in 0..448 {
        many.advance(1.0 / 64.0)
    }
    for (a, b) in one.impulses.iter().zip(&many.impulses) {
        assert_eq!(a.len(), b.len());
        for (u, v) in a.iter().zip(b) {
            assert!((u.age - v.age).abs() < 1e-9);
            assert_eq!(u.velocity, v.velocity);
        }
    }
}

#[test]
fn pause_reset_and_morph_controls() {
    let mut m = dancing_at(0.515);
    let mut rig = fixture();
    pose(&m, &mut rig);
    let matrices = rig.matrices.clone();
    let weights = rig.weights.clone();
    m.mode_to("pause");
    m.advance(9.0);
    pose(&m, &mut rig);
    assert_eq!(rig.matrices, matrices);
    assert_eq!(rig.weights, weights);
    assert!(!m.active() && m.looping());
    for (group, down, up) in [
        ("Brust", "TorsoDown", "TorsoUp"),
        ("Bauch", "BellyDown", "BellyUp"),
        ("Oberschenkel", "ThighDown.L", "ThighUp.L"),
        ("Oberschenkel", "ThighDown.R", "ThighUp.R"),
    ] {
        let base = weight(&rig, down) + weight(&rig, up);
        assert!(base > 0.05 && base <= 1.0);
        assert_eq!(weight(&rig, down) * weight(&rig, up), 0.0);
        m.level(group, 3.0);
        pose(&m, &mut rig);
        assert!((weight(&rig, down) + weight(&rig, up) - 3.0 * base).abs() < 1e-5);
        m.level(group, 1.0);
        pose(&m, &mut rig);
    }
    m.level("Bauch", 0.0);
    pose(&m, &mut rig);
    assert_eq!(weight(&rig, "BellyDown") + weight(&rig, "BellyUp"), 0.0);
    m.mode_to("off");
    pose(&m, &mut rig);
    assert!(!m.looping() && !m.active());
    assert!(rig.weights.values().all(|&x| x == 0.0));
    assert!(m.impulses.iter().all(Vec::is_empty));
    m.reset();
    assert_eq!(m.mode(), "on");
    assert!(GROUPS.iter().all(|key| m.gain(key) == 1.0));
}

#[test]
fn idle_blinks_and_input_impulses() {
    let mut m = Motion::default();
    m.advance(2.35);
    assert!((m.blink_age().unwrap() - 0.15).abs() < 1e-5);
    m.level("Haltung", 0.0);
    assert!(m.blink_age().is_none());
    m.control("ears", 20.0);
    m.control("ears", 10.0);
    assert_eq!(m.impulses[Group::Ears as usize].len(), 1);
    m.joint("thigh.R", 1, 22.0);
    assert_eq!(m.impulses[Group::Thighs as usize].len(), 1);
    m.advance(3.0);
    assert!(m.impulses.iter().all(Vec::is_empty));
}

#[test]
fn turns_close_continuously_with_live_secondary_motion() {
    let mut rig = fixture();
    pose(&dancing_at(6.0), &mut rig);
    let seam = rig.matrices.clone();
    let weights = rig.weights.clone();
    for time in [5.99999, 6.00001, 12.0, 18.0] {
        pose(&dancing_at(time), &mut rig);
        for (a, b) in rig.matrices.iter().zip(&seam) {
            assert!(a.abs_diff_eq(*b, 0.001), "Discontinuous matrix at {time}");
        }
        for (key, value) in &weights {
            assert!(
                (weight(&rig, key) - value).abs() < 0.001,
                "{key} changed at {time}"
            );
        }
    }
    let before = dancing_at(5.99999).blink_age().unwrap();
    let after = dancing_at(6.00001).blink_age().unwrap();
    assert!((after - before - 0.00002).abs() < 1e-6);
}
