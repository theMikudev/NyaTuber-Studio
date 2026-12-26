//! NYATUBE v1. The wire format and the deliberately small GLB profile live in
//! docs/FORMAT.md. A decoded avatar borrows its model from the original file.
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const MAGIC: &[u8; 8] = b"NYATUBE\0";
const VERSION: u32 = 1;
const PROFILE: &str = "aoi-v1";
const HEADER: usize = 28;
const MAX_MANIFEST: usize = 16 * 1024;
const MAX_JSON: usize = 8 * 1024 * 1024;
pub const MAX_GLB_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_FILE_BYTES: usize = HEADER + MAX_MANIFEST + MAX_GLB_BYTES;

#[derive(Debug)]
pub struct Avatar<'a> {
    pub name: String,
    pub glb: &'a [u8],
}

type Check<T> = Result<T, String>;

fn check_name(name: &str) -> Check<()> {
    if name.trim().is_empty() || name.chars().count() > 128 || name.chars().any(char::is_control) {
        return Err("Der Modellname muss 1 bis 128 Zeichen lang sein und darf keine Steuerzeichen enthalten.".into());
    }
    Ok(())
}

/// Validate a self-contained AOI model before writing its envelope.
pub fn encode(name: &str, glb: &[u8]) -> Result<Vec<u8>, String> {
    check_name(name)?;
    validate_glb(glb)?;
    let manifest = serde_json::to_vec(&json!({"name": name, "profile": PROFILE}))
        .map_err(|_| "Das Manifest konnte nicht erstellt werden.")?;
    let mut out = Vec::with_capacity(HEADER + manifest.len() + glb.len());
    out.extend_from_slice(MAGIC);
    for field in [
        VERSION,
        manifest.len() as u32,
        glb.len() as u32,
        crc32fast::hash(&manifest),
        crc32fast::hash(glb),
    ] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.extend_from_slice(&manifest);
    out.extend_from_slice(glb);
    Ok(out)
}

fn word(bytes: &[u8], offset: usize) -> Check<u32> {
    let data = bytes
        .get(offset..offset + 4)
        .and_then(|b| b.try_into().ok())
        .ok_or("Die Datei ist unvollständig.")?;
    Ok(u32::from_le_bytes(data))
}

/// Verify both checksums and validate the embedded model independently.
pub fn decode(bytes: &[u8]) -> Result<Avatar<'_>, String> {
    if bytes.len() < HEADER || &bytes[..8] != MAGIC {
        return Err(
            "Keine gültige .nyatube-Datei. Der Dateikopf fehlt oder ist beschädigt.".into(),
        );
    }
    if word(bytes, 8)? != VERSION {
        return Err("Unbekannte .nyatube-Version. Unterstützt wird Version 1.".into());
    }
    let meta_len = word(bytes, 12)? as usize;
    let glb_len = word(bytes, 16)? as usize;
    // Cap lengths individually before adding, even on a 32-bit target.
    if !(1..=MAX_MANIFEST).contains(&meta_len)
        || !(1..=MAX_GLB_BYTES).contains(&glb_len)
        || bytes.len() != HEADER + meta_len + glb_len
    {
        return Err("Die Größenangaben der .nyatube-Datei sind ungültig.".into());
    }
    let (meta, glb) = bytes[HEADER..].split_at(meta_len);
    if word(bytes, 20)? != crc32fast::hash(meta) || word(bytes, 24)? != crc32fast::hash(glb) {
        return Err("Die CRC-Prüfsumme stimmt nicht. Die Modelldatei ist beschädigt.".into());
    }
    let manifest: Value =
        serde_json::from_slice(meta).map_err(|_| "Ungültiges JSON im Manifest.")?;
    if manifest["profile"] != PROFILE {
        return Err("Unbekanntes Modellprofil. Erwartet wird aoi-v1.".into());
    }
    let name = manifest["name"]
        .as_str()
        .ok_or("Im Manifest fehlt der Modellname.")?;
    check_name(name)?;
    validate_glb(glb)?;
    Ok(Avatar {
        name: name.to_owned(),
        glb,
    })
}

fn chunk<'a>(bytes: &mut &'a [u8], kind: &[u8; 4], limit: usize) -> Check<&'a [u8]> {
    let size = word(bytes, 0)? as usize;
    if size == 0
        || size > limit
        || size % 4 != 0
        || bytes.get(4..8) != Some(kind)
        || bytes.len() < 8 + size
    {
        return Err("Ungültige GLB-Datenblöcke. Erwartet werden JSON und BIN.".into());
    }
    let (part, rest) = bytes[8..].split_at(size);
    *bytes = rest;
    Ok(part)
}

fn validate_glb(bytes: &[u8]) -> Check<()> {
    geometry(bytes, |_, _| Ok(()))
}

pub(crate) fn geometry<T>(
    bytes: &[u8],
    consume: impl FnOnce(&Value, &[Accessor<'_>]) -> Check<T>,
) -> Check<T> {
    if bytes.len() > MAX_GLB_BYTES {
        return Err("Das GLB ist größer als 128 MiB.".into());
    }
    if bytes.get(..4) != Some(b"glTF")
        || word(bytes, 4)? != 2
        || word(bytes, 8)? as usize != bytes.len()
    {
        return Err(
            "Ungültiger GLB-Kopf. Benötigt wird eine vollständige GLB-Datei der Version 2.".into(),
        );
    }
    let mut rest = &bytes[12..];
    let json = chunk(&mut rest, b"JSON", MAX_JSON)?;
    let bin = chunk(&mut rest, b"BIN\0", MAX_GLB_BYTES)?;
    if !rest.is_empty() {
        return Err("Unerwartete Daten nach dem GLB-Binärblock.".into());
    }
    let doc: Value = serde_json::from_slice(json).map_err(|_| "Ungültiges JSON im GLB.")?;
    if doc["asset"]["version"] != "2.0" {
        return Err("Das Modell muss glTF 2.0 verwenden.".into());
    }
    if ["images", "textures", "samplers"]
        .iter()
        .any(|key| doc.get(*key).is_some())
    {
        return Err(
            "Das Profil aoi-v1 verwendet Vertexfarben und unterstützt keine Texturen.".into(),
        );
    }
    embedded_only(&doc)?;
    let buffer = &required(&doc, "buffers", 1)?[0];
    let len = uint(&buffer["byteLength"], "byteLength")?;
    if len == 0 || len > bin.len() || bin.len() - len > 3 || bin[len..].iter().any(|b| *b != 0) {
        return Err("Die GLB-Puffergröße passt nicht zum Binärblock.".into());
    }
    let accessors = read_accessors(&doc, &bin[..len])?;
    let nodes = required(&doc, "nodes", 4096)?;
    let meshes = required(&doc, "meshes", 2048)?;
    let joint_count = validate_rig(&doc, nodes, meshes.len(), &accessors)?;
    let shapes = validate_meshes(&doc, meshes, joint_count, &accessors)?;
    validate_animations(&doc, nodes, &shapes, &accessors)?;
    consume(&doc, &accessors)
}

// Check actual URI fields even if hidden inside metadata or optional extensions.
// This profile uses vertex colours, so the renderer needs no image decoders.
fn embedded_only(value: &Value) -> Check<()> {
    match value {
        Value::Object(map) => {
            for (key, v) in map {
                if key.eq_ignore_ascii_case("uri") || key.eq_ignore_ascii_case("url") {
                    return Err("Das Profil erlaubt nur eingebettete Geometrie mit Vertexfarben, ohne URLs oder Texturen.".into());
                }
                if key == "extensions"
                    && !v
                        .as_object()
                        .is_some_and(|o| o.keys().all(|k| k == "KHR_materials_unlit"))
                {
                    return Err(
                        "Nur die GLB-Erweiterung KHR_materials_unlit wird unterstützt.".into(),
                    );
                }
                if matches!(key.as_str(), "extensionsUsed" | "extensionsRequired")
                    && !v
                        .as_array()
                        .is_some_and(|a| a.iter().all(|k| k == "KHR_materials_unlit"))
                {
                    return Err("Das GLB benötigt eine nicht unterstützte Erweiterung.".into());
                }
                embedded_only(v)?;
            }
        }
        Value::Array(values) => {
            for v in values {
                embedded_only(v)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn list<'a>(obj: &'a Value, key: &str, limit: usize) -> Check<&'a [Value]> {
    match obj.get(key) {
        None => Ok(&[]),
        Some(Value::Array(a)) if a.len() <= limit => Ok(a),
        _ => Err(format!("Die GLB-Liste „{key}“ ist ungültig oder zu groß.")),
    }
}

fn required<'a>(obj: &'a Value, key: &str, limit: usize) -> Check<&'a [Value]> {
    let a = list(obj, key, limit)?;
    if a.is_empty() {
        return Err(format!("Im GLB fehlt die Liste „{key}“."));
    }
    Ok(a)
}

fn uint(v: &Value, key: &str) -> Check<usize> {
    v.as_u64()
        .filter(|x| *x <= MAX_GLB_BYTES as u64)
        .map(|x| x as usize)
        .ok_or_else(|| format!("Ungültiger Zahlenwert im GLB-Feld „{key}“."))
}

fn optional(obj: &Value, key: &str, default: usize) -> Check<usize> {
    obj.get(key).map_or(Ok(default), |v| uint(v, key))
}

fn index(v: &Value, limit: usize, key: &str) -> Check<usize> {
    let i = uint(v, key)?;
    if i >= limit {
        return Err(format!("Ungültiger Verweis im GLB-Feld „{key}“."));
    }
    Ok(i)
}

fn finite(v: &Value) -> bool {
    v.as_f64().is_some_and(|n| (n as f32).is_finite())
}

fn vector(obj: &Value, key: &str, len: usize) -> Check<()> {
    if obj.get(key).is_some() {
        let v = list(obj, key, len)?;
        if v.len() != len || !v.iter().all(finite) {
            return Err(format!("Ungültiger Vektor im GLB-Feld „{key}“."));
        }
    }
    Ok(())
}

const U8: usize = 5121;
const U16: usize = 5123;
const U32: usize = 5125;
const F32: usize = 5126;

pub(crate) struct Accessor<'a> {
    data: &'a [u8],
    kind: &'a str,
    component: usize,
    normalized: bool,
    width: usize,
    count: usize,
}

impl Accessor<'_> {
    pub(crate) fn rows(&self) -> impl Iterator<Item = &[u8]> {
        self.data.chunks_exact(self.width)
    }
    fn float(&self, kind: &str) -> bool {
        self.component == F32 && self.kind == kind
    }
    fn packed_rgba(&self) -> bool {
        self.kind == "VEC4" && self.component == U16 && self.normalized
    }
    fn triangle_indices(&self, vertex_count: usize) -> bool {
        self.kind == "SCALAR"
            && !self.normalized
            && matches!(self.component, U8 | U16 | U32)
            && self.count.is_multiple_of(3)
            && self.unsigned().all(|i| i < vertex_count)
    }
    pub(crate) fn unsigned(&self) -> impl Iterator<Item = usize> + '_ {
        let size = match self.component {
            U8 => 1,
            U16 => 2,
            _ => 4,
        };
        self.data.chunks_exact(size).map(unsigned)
    }
}

fn unsigned(bytes: &[u8]) -> usize {
    match bytes {
        [a] => *a as usize,
        [a, b] => u16::from_le_bytes([*a, *b]) as usize,
        _ => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize,
    }
}

pub(crate) fn float(bytes: &[u8]) -> f32 {
    f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

// The renderer consumes packed rows from the BIN chunk. Validate
// the logical total as well: several accessors can reference the same bytes.
fn read_accessors<'a>(doc: &'a Value, bin: &'a [u8]) -> Check<Vec<Accessor<'a>>> {
    let mut views = Vec::new();
    for v in required(doc, "bufferViews", 32768)? {
        let offset = optional(v, "byteOffset", 0)?;
        let len = uint(&v["byteLength"], "byteLength")?;
        if v["buffer"] != 0 || len == 0 || offset + len > bin.len() {
            return Err("Ein GLB-Pufferbereich liegt außerhalb des Datenblocks.".into());
        }
        if v.get("byteStride").is_some() {
            return Err("Die Vertexdaten müssen ohne byteStride direkt aufeinanderfolgen.".into());
        }
        views.push((offset, len));
    }
    let mut accessors = Vec::new();
    let mut budget = 256 * 1024 * 1024usize;
    for a in required(doc, "accessors", 32768)? {
        if a.get("sparse").is_some() {
            return Err("Sparse-Accessors sind im Profil aoi-v1 nicht vorgesehen.".into());
        }
        let (base, len) = views[index(&a["bufferView"], views.len(), "bufferView")?];
        let offset = optional(a, "byteOffset", 0)?;
        let count = uint(&a["count"], "count")?;
        let component = uint(&a["componentType"], "componentType")?;
        let size = match component {
            U8 => 1,
            U16 => 2,
            U32 | F32 => 4,
            _ => return Err("Nicht unterstützter GLB-Komponententyp.".into()),
        };
        let kind = a["type"].as_str().unwrap_or("");
        let components = match kind {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" if component == F32 => 16,
            _ => return Err("Nicht unterstützter GLB-Accessor-Typ.".into()),
        };
        let normalized = match a.get("normalized") {
            None | Some(Value::Bool(false)) => false,
            Some(Value::Bool(true)) if matches!(component, U8 | U16) => true,
            _ => return Err("Ungültige Normalisierung im GLB.".into()),
        };
        let width = size * components;
        if !(1..=12_000_000).contains(&count)
            || offset % size != 0
            || (base + offset) % size != 0
            || offset > len
            || count > (len - offset) / width
        {
            return Err("Ein GLB-Accessor reicht über seinen Pufferbereich hinaus oder ist falsch ausgerichtet.".into());
        }
        budget = budget
            .checked_sub(count * width)
            .ok_or("Die GLB-Accessors sind insgesamt zu groß.")?;
        let start = base + offset;
        let data = &bin[start..start + count * width];
        let accessor = Accessor {
            data,
            kind,
            component,
            normalized,
            width,
            count,
        };
        if component == F32
            && data
                .as_chunks::<4>()
                .0
                .iter()
                .any(|b| !f32::from_le_bytes(*b).is_finite())
        {
            return Err("Die GLB-Daten enthalten nicht endliche Zahlen.".into());
        }
        vector(a, "min", components)?;
        vector(a, "max", components)?;
        accessors.push(accessor);
    }
    Ok(accessors)
}

// Every chain dereferenced by the pose and cat-motion controllers. Optional
// garment joints may extend the tree without changing the controls.
fn required_joints() -> Vec<(String, String)> {
    let mut edges = Vec::new();
    let mut chain = |start: &str, names: Vec<String>| {
        let mut parent = start.to_owned();
        for child in names {
            edges.push((parent, child.clone()));
            parent = child;
        }
    };
    let numbered = |base: &str, count: usize, side: &str| {
        (1..=count)
            .map(|i| format!("{base}.{i:02}{side}"))
            .collect()
    };
    chain(
        "root",
        ["hips", "spine", "chest", "neck", "head"]
            .map(String::from)
            .to_vec(),
    );
    chain("hips", numbered("plume", 13, ""));
    chain("plume.11", vec!["plume.ribbon".into()]);
    chain("chest", numbered("tie", 4, ""));
    for side in [".L", ".R"] {
        let names = |stems: &[&str]| stems.iter().map(|s| format!("{s}{side}")).collect();
        chain(
            "chest",
            names(&["clavicle", "upper_arm", "forearm", "hand"]),
        );
        chain("hips", names(&["thigh", "shin", "foot", "toe"]));
        chain("head", names(&["eye"]));
        chain("head", names(&["ear", "ear.tip"]));
        chain("head", numbered("twin", 8, side));
        chain("head", numbered("fringe", 2, side));
        for digit in ["thumb", "index", "middle", "ring", "pinky"] {
            chain(&format!("hand{side}"), numbered(digit, 3, side));
        }
    }
    edges
}

fn acc<'a>(all: &'a [Accessor<'a>], reference: &Value, name: &str) -> Check<&'a Accessor<'a>> {
    Ok(&all[index(reference, all.len(), name)?])
}

fn validate_rig(
    doc: &Value,
    nodes: &[Value],
    mesh_count: usize,
    all: &[Accessor<'_>],
) -> Check<usize> {
    let scene = &required(doc, "scenes", 1)?[0];
    if optional(doc, "scene", 0)? != 0 {
        return Err("Die Startszene existiert nicht.".into());
    }
    let skin = &required(doc, "skins", 1)?[0];
    let ids = required(skin, "joints", 512)?;
    let inv = acc(all, &skin["inverseBindMatrices"], "inverseBindMatrices")?;
    if !inv.float("MAT4") || inv.count != ids.len() {
        return Err("Für jedes Gelenk wird eine inverse Bindematrix benötigt.".into());
    }
    let mut parent = vec![None; nodes.len()];
    let mut meshes = HashSet::new();
    let mut joints = HashMap::new();
    let mut bone_ids = HashSet::new();
    for v in ids {
        let i = index(v, nodes.len(), "joints")?;
        let name = nodes[i]["name"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .ok_or("Ein Gelenk hat keinen gültigen Namen.")?;
        if !bone_ids.insert(i) || joints.insert(name, i).is_some() {
            return Err(format!("Doppeltes Gelenk „{name}“."));
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        if !n.is_object() || n.get("matrix").is_some() {
            return Err("Modellknoten müssen getrennte Positions-, Rotations- und Skalierungswerte verwenden.".into());
        }
        vector(n, "translation", 3)?;
        vector(n, "rotation", 4)?;
        vector(n, "scale", 3)?;
        if let Some(width) = n["extras"].get("inkWidth") {
            if !finite(width) || width.as_f64().is_some_and(|x| x < 0.) {
                return Err("Die Breite der Kontur muss eine nicht negative Zahl sein.".into());
            }
        }
        if !bone_ids.contains(&i)
            && ["translation", "rotation", "scale"]
                .iter()
                .any(|key| n.get(*key).is_some())
        {
            return Err(
                "Transformationen außerhalb des Skeletts müssen vor dem Export angewendet werden."
                    .into(),
            );
        }
        if let Some(m) = n.get("mesh") {
            if n["skin"] != 0
                || !meshes.insert(index(m, mesh_count, "mesh")?)
                || bone_ids.contains(&i)
            {
                return Err(
                    "Jedes Mesh muss genau einmal an das gemeinsame Skelett gebunden sein.".into(),
                );
            }
        } else if n.get("skin").is_some() {
            return Err("Ein Knoten ohne Mesh darf keine Hautbindung haben.".into());
        }
        for child in list(n, "children", nodes.len())? {
            let j = index(child, nodes.len(), "children")?;
            if parent[j].replace(i).is_some() {
                return Err(
                    "Ein Modellknoten hat mehrere Eltern oder wurde doppelt verknüpft.".into(),
                );
            }
        }
    }
    if meshes.len() != mesh_count {
        return Err("Im GLB befinden sich ungebundene Meshes.".into());
    }
    // Traverse iteratively, so a malformed hierarchy cannot overflow the stack.
    let mut pending = Vec::new();
    let mut seen = HashSet::new();
    for v in required(scene, "nodes", nodes.len())? {
        let i = index(v, nodes.len(), "scenes.nodes")?;
        if parent[i].is_some() {
            return Err("Eine Szenenwurzel hat einen Elternknoten.".into());
        }
        pending.push((i, 1));
    }
    while let Some((i, depth)) = pending.pop() {
        if !seen.insert(i) || depth > 96 {
            return Err("Die Knotenhierarchie ist doppelt verknüpft oder zu tief.".into());
        }
        for v in list(&nodes[i], "children", nodes.len())? {
            pending.push((index(v, nodes.len(), "children")?, depth + 1));
        }
    }
    if seen.len() != nodes.len() {
        return Err(
            "Die Knotenhierarchie enthält einen Zyklus oder einen unerreichbaren Knoten.".into(),
        );
    }
    let root = *joints.get("root").ok_or("Das Hauptgelenk „root“ fehlt.")?;
    if index(&skin["skeleton"], nodes.len(), "skeleton")? != root {
        return Err("Das Skelett muss mit „root“ beginnen.".into());
    }
    for (p, c) in required_joints() {
        let i = *joints
            .get(c.as_str())
            .ok_or_else(|| format!("Das benötigte Gelenk „{c}“ fehlt."))?;
        if parent[i] != joints.get(p.as_str()).copied() {
            return Err(format!("Das Gelenk „{c}“ muss direkt unter „{p}“ liegen."));
        }
    }
    for (&name, &i) in &joints {
        let attached = parent[i].is_some_and(|p| bone_ids.contains(&p));
        if attached == (i == root) {
            return Err(format!(
                "Das Gelenk „{name}“ ist nicht korrekt mit „root“ verbunden."
            ));
        }
    }
    Ok(ids.len())
}

fn validate_meshes(
    doc: &Value,
    meshes: &[Value],
    joint_count: usize,
    all: &[Accessor<'_>],
) -> Check<Vec<usize>> {
    let materials = list(doc, "materials", 2048)?;
    let mut targets = Vec::new();
    let (mut vertices, mut indices, mut morphs) = (0usize, 0usize, 0usize);
    for mesh in meshes {
        if mesh["name"]
            .as_str()
            .is_none_or(|s| s.is_empty() || s.len() > 256)
        {
            return Err("Ein Mesh hat keinen gültigen Namen.".into());
        }
        let names = list(&mesh["extras"], "targetNames", 64)?;
        let mut distinct = HashSet::new();
        for name in names {
            if !name
                .as_str()
                .is_some_and(|s| !s.is_empty() && s.len() <= 128 && distinct.insert(s))
            {
                return Err("Ein Formschlüssel hat einen ungültigen oder doppelten Namen.".into());
            }
        }
        vector(mesh, "weights", names.len())?;
        targets.push(names.len());
        for primitive in required(mesh, "primitives", 1024)? {
            if optional(primitive, "mode", 4)? != 4 {
                return Err("Es sind nur Dreiecksnetze erlaubt.".into());
            }
            if let Some(v) = primitive.get("material") {
                index(v, materials.len(), "material")?;
            }
            let attrs = &primitive["attributes"];
            let pos = acc(all, &attrs["POSITION"], "POSITION")?;
            let norm = acc(all, &attrs["NORMAL"], "NORMAL")?;
            let paint = acc(all, &attrs["COLOR_0"], "COLOR_0")?;
            let joints = acc(all, &attrs["JOINTS_0"], "JOINTS_0")?;
            let weights = acc(all, &attrs["WEIGHTS_0"], "WEIGHTS_0")?;
            let idx = acc(all, &primitive["indices"], "indices")?;
            if !pos.float("VEC3") || !norm.float("VEC3") || !paint.packed_rgba() {
                return Err("Erwartet werden Positionen, Normalen und normierte 16-Bit-Vertexfarben (COLOR_0, RGBA).".into());
            }
            if joints.kind != "VEC4"
                || !matches!(joints.component, U8 | U16)
                || joints.normalized
                || !weights.packed_rgba()
            {
                return Err("Erwartet werden vier Gelenkindizes und vier normierte 16-Bit-Gewichte pro Vertex.".into());
            }
            let n = pos.count;
            vertices += n;
            indices += idx.count;
            if vertices > 2_000_000 || indices > 12_000_000 {
                return Err("Das Dreiecksnetz ist zu groß.".into());
            }
            for (key, v) in attrs.as_object().ok_or("Ungültige Vertexattribute.")? {
                let a = acc(all, v, key)?;
                if a.count != n
                    || !matches!(
                        key.as_str(),
                        "POSITION"
                            | "NORMAL"
                            | "COLOR_0"
                            | "JOINTS_0"
                            | "WEIGHTS_0"
                            | "TEXCOORD_0"
                            | "TANGENT"
                    )
                    || (key == "TEXCOORD_0" && !a.float("VEC2"))
                    || (key == "TANGENT" && !a.float("VEC4"))
                {
                    return Err(format!("Ungültiges Vertexattribut „{key}“."));
                }
            }
            if !idx.triangle_indices(n) {
                return Err("Die Dreiecksindizes des vollständigen Netzes sind ungültig.".into());
            }
            if let Some(reference) = primitive["extras"].get("previewIndices") {
                let preview = acc(all, reference, "previewIndices")?;
                // Check the count before scanning, bounding the work for both
                // levels by twice the full-resolution index budget.
                if preview.count > idx.count || !preview.triangle_indices(n) {
                    return Err("Die Dreiecksindizes der Vorschau (previewIndices) sind ungültig oder zahlreicher als im vollständigen Netz.".into());
                }
            }
            if joints.unsigned().any(|i| i >= joint_count) {
                return Err("Ein Gelenkindex liegt außerhalb des zulässigen Bereichs.".into());
            }
            if weights.rows().any(|r| {
                r.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| u16::from_le_bytes(*b) as u32)
                    .sum::<u32>()
                    != 65535
            }) {
                return Err("Die Gelenkgewichte müssen pro Vertex zusammen 100 % ergeben.".into());
            }
            let keys = list(primitive, "targets", 64)?;
            if keys.len() != names.len() {
                return Err(
                    "Die Anzahl der Formschlüssel stimmt nicht mit ihren Namen überein.".into(),
                );
            }
            for key in keys {
                morphs += n;
                if morphs > 6_000_000 {
                    return Err("Die Formschlüssel enthalten zu viele Vertexdaten.".into());
                }
                if key.get("POSITION").is_none() {
                    return Err("Ein Formschlüssel enthält keine Positionsdaten.".into());
                }
                for (field, v) in key.as_object().ok_or("Ungültiger Formschlüssel.")? {
                    let a = acc(all, v, field)?;
                    if !matches!(field.as_str(), "POSITION" | "NORMAL")
                        || !a.float("VEC3")
                        || a.count != n
                    {
                        return Err("Ein Formschlüssel passt nicht zu seinem Mesh.".into());
                    }
                }
            }
        }
    }
    Ok(targets)
}

fn validate_animations(
    doc: &Value,
    nodes: &[Value],
    shapes: &[usize],
    all: &[Accessor<'_>],
) -> Check<()> {
    let mut samples = 0usize;
    for clip in list(doc, "animations", 64)? {
        let samplers = required(clip, "samplers", 4096)?;
        let mut sizes = Vec::new();
        for s in samplers {
            let times = acc(all, &s["input"], "input")?;
            let output = acc(all, &s["output"], "output")?;
            samples += times.count;
            if samples > 4_000_000 || !times.float("SCALAR") || output.component != F32 {
                return Err("Zu viele oder ungültige Animationsdaten.".into());
            }
            let mut last = -1.;
            for t in times.rows().map(float) {
                if t < 0. || t <= last {
                    return Err(
                        "Zeitpunkte einer Animation müssen aufsteigend sortiert sein.".into(),
                    );
                }
                last = t;
            }
            let factor = match s.get("interpolation").map(Value::as_str) {
                None | Some(Some("LINEAR" | "STEP")) => 1,
                Some(Some("CUBICSPLINE")) => 3,
                _ => return Err("Unbekannte Animationsinterpolation.".into()),
            };
            sizes.push((times.count * factor, output));
        }
        let mut seen = HashSet::new();
        for channel in required(clip, "channels", 4096)? {
            let (count, output) = sizes[index(&channel["sampler"], sizes.len(), "sampler")?];
            let t = &channel["target"];
            let n = index(&t["node"], nodes.len(), "node")?;
            let path = t["path"].as_str().unwrap_or("");
            let (kind, factor) = match path {
                "translation" | "scale" => ("VEC3", 1),
                "rotation" => ("VEC4", 1),
                "weights" => (
                    "SCALAR",
                    shapes[index(&nodes[n]["mesh"], shapes.len(), "mesh")?],
                ),
                _ => return Err("Unbekanntes Animationsziel.".into()),
            };
            if !seen.insert((n, path)) || output.kind != kind || output.count != count * factor {
                return Err("Die Animationswerte passen nicht zum Ziel.".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Optional local smoke test. No proprietary model or filesystem path is
    /// part of the test suite or the program.
    #[test]
    fn local_glb_roundtrip() {
        let Some(paths) = std::env::var_os("NYATUBE_TEST_GLB") else {
            return;
        };
        for file in std::env::split_paths(&paths) {
            let model = std::fs::read(&file).expect("Lokales Testmodell lesen");
            let data = encode("Lokaler Test", &model)
                .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let avatar = decode(&data).expect("Lokales Modell wieder einlesen");
            assert_eq!(avatar.name, "Lokaler Test");
            assert!(avatar.glb == model);
            eprintln!("{}: {} Bytes", file.display(), data.len());
        }
    }

    // Build an actual coloured, skinned triangle in memory, including identity
    // bind matrices. Mutate its JSON/BIN before packing to exercise rejection.
    fn sample(edit: impl FnOnce(&mut Value, &mut Vec<u8>)) -> Vec<u8> {
        let mut nodes = vec![json!({"name":"root","children":[]})];
        for (parent, name) in required_joints() {
            let i = nodes.iter().position(|n| n["name"] == parent).unwrap();
            let id = nodes.len();
            nodes[i]["children"].as_array_mut().unwrap().push(json!(id));
            nodes.push(json!({"name":name,"children":[]}));
        }
        let count = nodes.len();
        for n in &mut nodes {
            if n["children"] == json!([]) {
                n.as_object_mut().unwrap().remove("children");
            }
        }
        nodes.push(json!({"name":"Test","mesh":0,"skin":0}));
        let mut bin = Vec::new();
        let mut views = Vec::new();
        let mut attrs = Vec::new();
        let mut add =
            |kind: &str, component: usize, num: usize, normalized: bool, bytes: Vec<u8>| {
                let i = views.len();
                views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":bytes.len()}));
                attrs.push(json!({"bufferView":i,"componentType":component,"type":kind,
                              "count":num,"normalized":normalized}));
                bin.extend(bytes);
            };
        let floats = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
        let mut id = [0f32; 16];
        for i in [0, 5, 10, 15] {
            id[i] = 1.;
        }
        add("MAT4", F32, count, false, floats(&id).repeat(count));
        add(
            "VEC3",
            F32,
            3,
            false,
            floats(&[0., 0., 0., 1., 0., 0., 0., 1., 0.]),
        );
        add("VEC3", F32, 3, false, floats(&[0., 0., 1.]).repeat(3));
        add("VEC4", U16, 3, true, vec![255; 24]);
        add("VEC4", U8, 3, false, vec![0; 12]);
        add("VEC4", U16, 3, true, [255, 255, 0, 0, 0, 0, 0, 0].repeat(3));
        add("SCALAR", U16, 3, false, vec![0, 0, 1, 0, 2, 0]);
        attrs[1]["min"] = json!([0, 0, 0]);
        attrs[1]["max"] = json!([1, 1, 0]);
        let mut doc = json!({
            "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,count]}],"nodes":nodes,
            "skins":[{"skeleton":0,"joints":(0..count).collect::<Vec<_>>(),"inverseBindMatrices":0}],
            "meshes":[{"name":"Test","primitives":[{"attributes":{"POSITION":1,"NORMAL":2,
                "COLOR_0":3,"JOINTS_0":4,"WEIGHTS_0":5},"indices":6}]}],
            "buffers":[{"byteLength":bin.len()}],"bufferViews":views,"accessors":attrs
        });
        edit(&mut doc, &mut bin);
        let mut text = serde_json::to_vec(&doc).unwrap();
        while text.len() % 4 != 0 {
            text.push(b' ');
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let mut glb = b"glTF\x02\0\0\0".to_vec();
        glb.extend(((28 + bin.len() + text.len()) as u32).to_le_bytes());
        for (kind, body) in [(b"JSON", text), (b"BIN\0", bin)] {
            glb.extend((body.len() as u32).to_le_bytes());
            glb.extend(kind);
            glb.extend(body);
        }
        glb
    }

    #[test]
    fn native_stage_preserves_silhouette_and_transparent_edges() {
        use crate::{
            render::{Frame, Renderer, View},
            scene::Scene,
        };
        let mut scene = Scene::read(&sample(|_, _| {})).unwrap();
        scene.rig.update();
        let mut view = View {
            center: glam::Vec3::new(0.5, 0.5, 0.),
            ..View::default()
        };
        let mut renderer = Renderer::default();
        for aa in [false, true] {
            let frame = Frame {
                width: 93,
                height: 125,
                transparent: true,
                preview: false,
                aa,
            };
            let image = renderer.draw(&scene, view, frame);
            assert_eq!(image.len(), 93 * 125 * 4);
            let area = image.chunks_exact(4).filter(|p| p[3] > 0).count();
            assert!((1900..2400).contains(&area), "{area}");
            assert!(image
                .chunks_exact(4)
                .filter(|p| p[3] > 0)
                .all(|p| p[..3] == [255, 255, 255]));
            assert_eq!(
                image,
                renderer.draw(
                    &scene,
                    view,
                    Frame {
                        preview: true,
                        ..frame
                    }
                )
            );
            view.yaw = std::f32::consts::PI;
            let reverse = renderer.draw(&scene, view, frame);
            assert_ne!(reverse, image);
            assert!(reverse.chunks_exact(4).any(|p| p[3] != 0));
            view.yaw = 0.;
            scene.rig.lift(3.);
            scene.rig.update();
            assert!(renderer.draw(&scene, view, frame).iter().all(|v| *v == 0));
            scene.rig.reset();
            scene.rig.update();
        }
    }

    #[test]
    fn header_roundtrip_and_borrowed_slice() {
        let model = sample(|_, _| {});
        let data = encode("Mieze 🐾", &model).unwrap();
        assert_eq!(&data[..12], b"NYATUBE\0\x01\0\0\0");
        let length = word(&data, 12).unwrap() as usize;
        assert_eq!(HEADER + length + model.len(), data.len());
        let avatar = decode(&data).unwrap();
        assert_eq!(avatar.name, "Mieze 🐾");
        assert_eq!(avatar.glb, &model);
        assert_eq!(avatar.glb.as_ptr(), data[HEADER + length..].as_ptr());
    }

    #[test]
    fn rejects_truncation_trailing_bytes_length_overflow_and_crc_errors() {
        let mut data = encode("Test", &sample(|_, _| {})).unwrap();
        for i in [0, 1, 7, 8, 11, 15, 19, 23, 27, 28, 29, data.len() - 1] {
            assert!(decode(&data[..i]).is_err());
        }
        for i in [0, 8, 12, 16, 20, 24, 28, data.len() - 1] {
            data[i] ^= 0xff;
            assert!(decode(&data).is_err(), "Byte {i}");
            data[i] ^= 0xff;
        }
        data.push(0);
        assert!(decode(&data).is_err());
        data.pop();
        data[12..20].fill(0xff);
        assert!(decode(&data).is_err());
    }

    #[test]
    fn manifest_and_model_are_checked_even_after_recomputing_crc() {
        let glb = sample(|_, _| {});
        for name in ["", "  ", "abc\n", "\0", &"x".repeat(129)] {
            assert!(encode(name, &glb).is_err());
        }
        let data = encode("Probe", &glb).unwrap();
        let split = HEADER + word(&data, 12).unwrap() as usize;
        let mut invalid = data.clone();
        let index = invalid.windows(6).position(|w| w == b"aoi-v1").unwrap();
        invalid[index + 5] = b'2';
        let crc = crc32fast::hash(&invalid[HEADER..split]);
        invalid[20..24].copy_from_slice(&crc.to_le_bytes());
        assert!(decode(&invalid).unwrap_err().contains("Modellprofil"));
        let mut invalid = data;
        invalid[split] = 0;
        let crc = crc32fast::hash(&invalid[split..]);
        invalid[24..28].copy_from_slice(&crc.to_le_bytes());
        assert!(decode(&invalid).unwrap_err().contains("GLB"));
    }

    #[test]
    fn rejects_remote_resources_and_malformed_glb_chunks() {
        for mutator in [
            (|v: &mut Value| v["buffers"][0]["uri"] = json!("https://example.invalid/a.bin"))
                as fn(&mut Value),
            |v| v["images"] = json!([{"uri":"../icon.png"}]),
            |v| v["extensionsUsed"] = json!(["EXT_meshopt_compression"]),
            |v| v["asset"]["extras"] = json!({"url":"file:///local"}),
        ] {
            assert!(encode("Test", &sample(|v, _| mutator(v))).is_err());
        }
        let glb = sample(|_, _| {});
        let bin_header = 20 + word(&glb, 12).unwrap() as usize;
        for offset in [0, 4, 8, 12, 16, bin_header, bin_header + 4] {
            let mut invalid = glb.clone();
            invalid[offset..offset + 4].fill(0xff);
            assert!(encode("Test", &invalid).is_err(), "Byte {offset}");
        }
    }

    #[test]
    fn rejects_incompatible_hierarchy_and_invalid_mesh_data() {
        for (field, value) in [
            ("/nodes/1/name", json!("falsch")),
            ("/nodes/2/name", json!("hips")),
            ("/nodes/0/children", json!([1, 2])),
            ("/nodes/0/children", json!([0])),
            ("/nodes/0/children", json!([99999])),
            ("/skins/0/joints/0", json!(1)),
            ("/skins/0/skeleton", json!(3)),
            ("/accessors/0/count", json!(1)),
            ("/accessors/1/count", json!(u64::MAX)),
            ("/accessors/1/componentType", json!(U16)),
            ("/accessors/3/normalized", json!(false)),
            ("/accessors/5/bufferView", json!(999)),
            ("/bufferViews/1/byteLength", json!(2)),
            ("/bufferViews/2/byteOffset", json!(1)),
            ("/meshes/0/primitives/0/attributes/COLOR_0", Value::Null),
            ("/meshes/0/primitives/0/indices", json!(99)),
        ] {
            let glb = sample(|doc, _| *doc.pointer_mut(field).unwrap() = value);
            assert!(encode("Test", &glb).is_err(), "{field}");
        }
        // A connected and acyclic skeleton with the wrong direct parents.
        let glb = sample(|doc, _| {
            doc["nodes"][1]["name"] = json!("spine");
            doc["nodes"][2]["name"] = json!("hips");
        });
        assert!(encode("Test", &glb).is_err());
        for view in [1, 4, 5, 6] {
            let glb = sample(|doc, bin| {
                let start = doc["bufferViews"][view]["byteOffset"].as_u64().unwrap() as usize;
                bin[start..start + 4].fill(255);
            });
            assert!(encode("Test", &glb).is_err(), "Pufferbereich {view}");
        }
    }

    // A second index stream sharing the original triangle's attributes.
    fn preview(doc: &mut Value, bin: &mut Vec<u8>, component: usize, indices: &[u32]) {
        let size = match component {
            U8 => 1,
            U16 => 2,
            U32 => 4,
            _ => unreachable!(),
        };
        bin.resize(bin.len().next_multiple_of(4), 0);
        let start = bin.len();
        for i in indices {
            bin.extend_from_slice(&i.to_le_bytes()[..size]);
        }
        doc["buffers"][0]["byteLength"] = json!(bin.len());
        doc["bufferViews"].as_array_mut().unwrap().push(json!({
            "buffer":0, "byteOffset":start, "byteLength":bin.len() - start
        }));
        doc["accessors"].as_array_mut().unwrap().push(json!({
            "bufferView":7, "type":"SCALAR", "componentType":component, "count":indices.len()
        }));
        doc["meshes"][0]["primitives"][0]["extras"] = json!({"previewIndices":7});
    }

    #[test]
    fn preview_indices_are_optional_and_preserved() {
        for component in [U8, U16, U32] {
            let glb = sample(|doc, bin| preview(doc, bin, component, &[2, 0, 1]));
            let data = encode("Test", &glb).unwrap();
            assert_eq!(decode(&data).unwrap().glb, glb);
        }
        let reduced = sample(|doc, bin| {
            preview(doc, bin, U16, &[0, 1, 2, 2, 1, 0]);
            let primitive = &mut doc["meshes"][0]["primitives"][0];
            primitive["indices"] = json!(7);
            primitive["extras"]["previewIndices"] = json!(6);
        });
        assert!(encode("Test", &reduced).is_ok());
    }

    #[test]
    fn rejects_invalid_preview_indices_and_missing_full_mesh() {
        for reference in [Value::Null, json!("6"), json!(-1), json!(99), json!(4)] {
            let glb = sample(|doc, _| {
                doc["meshes"][0]["primitives"][0]["extras"] = json!({"previewIndices": reference});
            });
            assert!(encode("Test", &glb).unwrap_err().contains("previewIndices"));
        }
        for (component, invalid) in [(U8, 3), (U16, 256), (U32, 65536)] {
            let glb = sample(|doc, bin| preview(doc, bin, component, &[0, 1, invalid]));
            assert!(encode("Test", &glb).unwrap_err().contains("previewIndices"));
        }
        for (key, value) in [
            ("count", json!(2)),
            ("count", json!(6)),
            ("componentType", json!(F32)),
            ("normalized", json!(true)),
        ] {
            let glb = sample(|doc, bin| {
                // Room for six U16 or three F32 values, all in bounds.
                preview(doc, bin, U16, &[0, 1, 2, 2, 1, 0]);
                doc["accessors"][7]["count"] = json!(3);
                doc["accessors"][7][key] = value;
            });
            assert!(
                encode("Test", &glb).unwrap_err().contains("previewIndices"),
                "{key}"
            );
        }
        let missing = sample(|doc, bin| {
            preview(doc, bin, U8, &[0, 1, 2]);
            doc["meshes"][0]["primitives"][0]
                .as_object_mut()
                .unwrap()
                .remove("indices");
        });
        assert!(encode("Test", &missing).is_err());
    }

    #[test]
    fn checks_shape_and_animation_bindings() {
        // A two-key animation using one scalar morph. Its weights happen to
        // equal its times, so one accessor can legitimately serve both roles.
        let clip = |edit: fn(&mut Value)| {
            sample(|doc, bin| {
                let mesh_node = doc["nodes"].as_array().unwrap().len() - 1;
                doc["meshes"][0]["extras"] = json!({"targetNames":["Blink.L"]});
                doc["meshes"][0]["primitives"][0]["targets"] = json!([{"POSITION":1}]);
                while bin.len() % 4 != 0 {
                    bin.push(0);
                }
                doc["bufferViews"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":8}));
                bin.extend(0f32.to_le_bytes());
                bin.extend(1f32.to_le_bytes());
                doc["buffers"][0]["byteLength"] = json!(bin.len());
                doc["accessors"].as_array_mut().unwrap().push(json!({
                    "bufferView":7,"type":"SCALAR","componentType":F32,"count":2,"min":[0],"max":[1]
                }));
                doc["animations"] = json!([{
                    "samplers":[{"input":7,"output":7}],
                    "channels":[{"sampler":0,"target":{"node":mesh_node,"path":"weights"}}]
                }]);
                edit(doc);
            })
        };
        assert!(encode("Test", &clip(|_| {})).is_ok());
        assert!(encode(
            "Test",
            &clip(|v| v["animations"][0]["channels"][0]["sampler"] = json!(1))
        )
        .is_err());
        assert!(encode(
            "Test",
            &clip(|v| v["animations"][0]["samplers"][0]["output"] = json!(1))
        )
        .is_err());
        assert!(encode(
            "Test",
            &clip(|v| v["meshes"][0]["extras"]["targetNames"] = json!([]))
        )
        .is_err());
        assert!(encode("Test", &clip(|v| v["accessors"][7]["sparse"] = json!({}))).is_err());
        assert!(encode(
            "Test",
            &clip(|v| v["bufferViews"][7]["byteStride"] = json!(12))
        )
        .is_err());
    }
}
