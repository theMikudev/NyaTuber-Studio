pub mod cloth;
pub mod format;
pub mod hair;

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

pub struct Model {
    pub name: String,
    pub glb: Vec<u8>,
}

fn read_limited(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("Datei lässt sich nicht öffnen. {e}"))?;
    let info = file.metadata().map_err(|e| e.to_string())?;
    if !info.is_file() || info.len() > max as u64 {
        return Err(
            "Bitte wähle eine lokale Modelldatei mit höchstens 128 MiB Modellinhalt.".into(),
        );
    }
    let mut data = Vec::with_capacity(info.len() as usize);
    file.take(max as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > max {
        return Err("Die Datei ist zu groß.".into());
    }
    Ok(data)
}

pub fn load(path: &Path) -> Result<Model, String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("nyatube"))
    {
        return Err("Bitte eine .nyatube-Datei auswählen.".into());
    }
    let mut bytes = read_limited(path, format::MAX_FILE_BYTES)?;
    let avatar = format::decode(&bytes)?;
    let name = avatar.name;
    // The verified GLB is the final slice of a NyaTube v1 file. Reuse its
    // allocation to avoid retaining two copies during a model switch.
    let length = avatar.glb.len();
    let offset = bytes.len() - length;
    bytes.copy_within(offset.., 0);
    bytes.truncate(length);
    Ok(Model { name, glb: bytes })
}

pub fn pack(path: &Path, output: &Path, name: &str) -> Result<(), String> {
    if !output
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("nyatube"))
    {
        return Err("Die Ausgabedatei muss auf .nyatube enden.".into());
    }
    let bytes = read_limited(path, format::MAX_GLB_BYTES)?;
    let packed = format::encode(name, &bytes)?;
    let mut file =
        File::create_new(output).map_err(|e| format!("Kann die Zieldatei nicht anlegen. {e}"))?;
    file.write_all(&packed).map_err(|e| e.to_string())
}

pub mod face;
pub mod motion;
pub mod render;
pub mod rig;
pub mod scene;
