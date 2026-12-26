//! Headless verification for the preview feature. Use the same controller,
//! pose, camera and complete indexed mesh as a normal full-resolution export.
use crate::{controller::Studio, ui::State};
use glam::Vec3;
use nyatuber_studio::{
    load,
    render::{write_png, Frame},
    scene::Scene,
};
use std::{collections::BTreeMap, ffi::OsString, fs, path::Path};

const FPS: usize = 24;
const COUNT: usize = 6 * FPS;
const MOVIE: [usize; 2] = [680, 810];
const STILL: [usize; 2] = [1024, 1280];
const USAGE: &str = "Aufruf mit --render, --movie oder --trace, Modell.nyatube und Zielordner";

pub fn render(args: &[OsString]) -> Result<(), String> {
    let [option, input, folder] = args else {
        return Err(USAGE.into());
    };
    let movie = match option.to_str() {
        Some("--render" | "--trace") => false,
        Some("--movie") => true,
        _ => return Err(USAGE.into()),
    };
    let model = load(Path::new(input))?;
    let scene = Scene::read(&model.glb)?;
    drop(model.glb);
    let mut state = State::default();
    state.model = model.name;
    state.clean = true;
    let mut studio = Studio::new(scene, &mut state);
    let folder = Path::new(folder);
    fs::create_dir_all(folder).map_err(|e| {
        format!(
            "Zielordner {} lässt sich nicht anlegen. {e}",
            folder.display()
        )
    })?;
    if option == "--trace" {
        return trace(&mut studio, &mut state, folder);
    }
    if movie {
        studio.command(&mut state, "loop");
        // Start after one whole turn so the latest spring impulses are
        // present on both sides of the wrap. Omit the duplicate end frame.
        studio.view.center.y = 0.883;
        let dt = 1.0 / FPS as f32;
        for _ in 1..COUNT {
            studio.tick(&state, dt);
        }
        for i in 0..COUNT {
            studio.tick(&state, dt);
            save(&mut studio, folder, &format!("{:04}", i + 1), MOVIE)?;
        }
        Ok(())
    } else {
        stills(&mut studio, &mut state, folder)
    }
}

// Record transforms, not pictures. A cold seek cannot reproduce the
// velocity history of a spring. Always pre-roll one complete period.
fn trace(studio: &mut Studio, state: &mut State, folder: &Path) -> Result<(), String> {
    if !state.has_cloth {
        return Err("Das Modell enthält keine Stoffdaten.".into());
    }
    for (name, cmd, seconds) in [
        ("loop", "loop", 6),
        ("idle", "", 12),
        ("greeting", "greeting", 12),
    ] {
        if cmd == "greeting" && !studio.scene.has_greeting() {
            continue;
        }
        studio.command(state, "reset");
        if !cmd.is_empty() {
            studio.command(state, cmd);
        }
        let dt = 1. / 48.;
        let count = seconds * 48;
        let mut frames = Vec::with_capacity(count + 1);
        for _ in 1..count {
            studio.tick(state, dt);
        }
        for _ in 0..=count {
            studio.tick(state, dt);
            let rig = &studio.scene.rig;
            let mut f = studio.scene.cloth.as_ref().unwrap().sample();
            let hair: BTreeMap<_, _> = studio.hair.angles().collect();
            f["hair"] = serde_json::json!(hair);
            f["weights"] = serde_json::json!(weights(studio));
            let skin: Vec<_> = rig.matrices.iter().map(|m| m.to_cols_array()).collect();
            f["skin"] = serde_json::json!(skin);
            frames.push(f);
        }
        let record = serde_json::json!({"fps":48, "joints":studio.scene.rig.names,"frames":frames});
        let bytes = serde_json::to_vec(&record).map_err(|e| e.to_string())?;
        fs::write(folder.join(format!("{name}.json")), bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn save(
    studio: &mut Studio,
    folder: &Path,
    stem: &str,
    [width, height]: [usize; 2],
) -> Result<(), String> {
    let rgba = studio.draw(Frame {
        width,
        height,
        transparent: false,
        preview: false,
        aa: true,
    });
    let path = folder.join(format!("{stem}.png"));
    write_png(&path, width as u32, height as u32, &rgba)
        .map_err(|e| format!("Bild {} ließ sich nicht speichern. {e}", path.display()))
}

fn stills(studio: &mut Studio, state: &mut State, folder: &Path) -> Result<(), String> {
    studio.command(state, "motion:off");
    // All viewpoints share exactly the same rest pose.
    for view in ["front", "quarter", "side", "back", "low", "portrait"] {
        studio.command(state, &format!("view:{view}"));
        if view == "quarter" {
            studio.view.yaw = std::f32::consts::FRAC_PI_4;
        }
        studio.tick(state, 0.0);
        let size = if view == "portrait" {
            [1080, 900]
        } else {
            STILL
        };
        save(studio, folder, view, size)?;
    }
    studio.command(state, "view:front");
    for pose in ["wave", "stage"] {
        studio.command(state, &format!("pose:{pose}"));
        studio.tick(state, 1.1);
        save(studio, folder, pose, STILL)?;
    }

    // Change only the selected amplitudes between samples. Record actual
    // rig weights so a visual difference can be checked numerically too.
    let mut report = BTreeMap::new();
    for gain in [0, 100, 300] {
        studio.command(state, "reset");
        for group in ["chest", "belly", "legs"] {
            studio.command(state, &format!("control:jiggle-{group}:{gain}"));
        }
        studio.command(state, "loop");
        studio.view.center = Vec3::new(0.0, 1.15, -0.025);
        studio.view.zoom = 1.38;
        studio.view.yaw = 0.73;
        studio.tick(state, 0.515);
        let body = format!("body-{gain}");
        save(studio, folder, &body, [960, 1100])?;
        report.insert(body, weights(studio));

        studio.command(state, "reset");
        studio.command(state, "motion:off");
        studio.command(state, &format!("control:jiggle-eyes:{gain}"));
        studio.command(state, "detail-wave");
        studio.view.center = Vec3::new(0.0, 1.518, 0.075);
        studio.view.zoom = 16.8;
        // The default downward wave reaches the left iris rim at 367 ms.
        studio.tick(state, 0.367);
        let iris = format!("iris-{gain}");
        save(studio, folder, &iris, [1080, 600])?;
        report.insert(iris, weights(studio));
    }
    if state.has_size {
        for size in [65, 100, 125, 150] {
            studio.command(state, "reset");
            studio.command(state, "motion:off");
            studio.command(state, &format!("control:bust-size:{size}"));
            studio.view.center = Vec3::new(0.0, 1.22, 0.);
            studio.view.zoom = 1.65;
            studio.view.yaw = 0.87;
            studio.tick(state, 0.);
            let tag = format!("fit-{size}");
            save(studio, folder, &tag, [864, 1024])?;
            report.insert(tag, weights(studio));
        }
    }
    if studio.scene.has_greeting() {
        studio.command(state, "reset");
        studio.command(state, "greeting");
        // The two paws frame the face at frame 151 (24 fps, first frame 1).
        studio.view.center = Vec3::new(0.067, 1.345, 0.12);
        studio.view.zoom = 2.32;
        studio.tick(state, 6.25);
        save(studio, folder, "greeting", [1080, 900])?;
        report.insert("greeting".into(), weights(studio));
        if state.has_size {
            studio.command(state, "motion:pause");
            studio.command(state, "control:bust-size:125");
            studio.command(state, "jiggle-reset");
            studio.tick(state, 0.);
            report.insert("greeting-fit".into(), weights(studio));
        }
    }
    let bytes = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
    fs::write(folder.join("weights.json"), bytes)
        .map_err(|e| format!("Die Vergleichswerte ließen sich nicht speichern. {e}"))
}

fn weights(studio: &Studio) -> BTreeMap<String, f32> {
    studio
        .scene
        .rig
        .weights
        .iter()
        .map(|(name, &value)| (name.clone(), value))
        .collect()
}
