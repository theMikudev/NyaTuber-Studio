//! Bounded PNG import for glTF base colour maps. Images live in the GLB
//! buffer. Every material referencing the same image shares one decode.
use super::{index, list, optional, vector, Check, Value, MAX_GLB_BYTES};
use std::io::Cursor;

const MAX_IMAGES: usize = 64;
const MAX_PIXELS: usize = 18_000_000;
const MAX_SIDE: u32 = 4096;

pub(crate) struct Image {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub pixels: Vec<u8>,
    pub max_lod: Option<f32>,
}

#[derive(Clone, Copy)]
pub(crate) struct Binding {
    pub image: u8,
    pub tint: [f32; 3],
}

pub(crate) struct Images {
    pub pixels: Vec<Image>,
    pub bindings: Vec<Option<Binding>>,
}

impl Images {
    pub(super) fn read(doc: &Value, bin: &[u8], views: &[(usize, usize)]) -> Check<Self> {
        let images = list(doc, "images", MAX_IMAGES)?;
        let textures = list(doc, "textures", 2048)?;
        let mut sources = Vec::new();
        if !list(doc, "samplers", 2048)?.is_empty() {
            return Err("Für Texturen ist nur der glTF-Standardsampler erlaubt.".into());
        }
        for texture in textures {
            if texture.get("sampler").is_some() {
                return Err("Bitte für die Textur den Standardsampler verwenden.".into());
            }
            sources.push(index(&texture["source"], images.len(), "texture.source")? as u8);
        }
        let bindings = list(doc, "materials", 2048)?
            .iter()
            .map(|m| binding(m, &sources))
            .collect::<Check<Vec<_>>>()?;

        // Count logical input bytes too, because buffer views may overlap.
        let mut compressed = MAX_GLB_BYTES;
        let mut budget = MAX_PIXELS;
        let mut pixels = Vec::with_capacity(images.len());
        for image in images {
            if image["mimeType"] != "image/png" {
                return Err("Nur eingebettete PNG-Bilder sind erlaubt.".into());
            }
            let id = index(&image["bufferView"], views.len(), "image.bufferView")?;
            let (start, len) = views[id];
            compressed = compressed
                .checked_sub(len)
                .ok_or("Die PNG-Daten sind insgesamt zu groß.")?;
            let max_lod = image["extras"]
                .get("maxLod")
                .map(|v| {
                    v.as_f64()
                        .filter(|x| (0.0..=12.0).contains(x))
                        .map(|x| x as f32)
                        .ok_or("maxLod muss eine Zahl zwischen 0 und 12 sein.")
                })
                .transpose()?;
            pixels.push(decode(&bin[start..start + len], &mut budget, max_lod)?);
        }
        Ok(Self { pixels, bindings })
    }
}

fn binding(material: &Value, sources: &[u8]) -> Check<Option<Binding>> {
    let pbr = &material["pbrMetallicRoughness"];
    if material
        .as_object()
        .is_some_and(|m| m.keys().any(|k| k.ends_with("Texture")))
        || pbr.as_object().is_some_and(|m| {
            m.keys()
                .any(|k| k.ends_with("Texture") && k != "baseColorTexture")
        })
    {
        return Err("Nur baseColorTexture ist als Materialtextur zulässig.".into());
    }
    let Some(base) = pbr.get("baseColorTexture") else {
        return Ok(None);
    };
    if optional(base, "texCoord", 0)? != 0 {
        return Err("Die Textur muss den UV-Satz TEXCOORD_0 verwenden.".into());
    }
    let image = sources[index(&base["index"], sources.len(), "baseColorTexture.index")?];
    if material.get("alphaMode").is_some_and(|m| m != "OPAQUE") {
        return Err("Texturierte Materialien müssen vollständig deckend sein.".into());
    }
    let mut tint = [1.; 3];
    if let Some(color) = pbr.get("baseColorFactor") {
        vector(pbr, "baseColorFactor", 4)?;
        tint = std::array::from_fn(|i| color[i].as_f64().unwrap() as f32);
        if color[3].as_f64() != Some(1.) || tint.iter().any(|x| !(0.0..=1.0).contains(x)) {
            return Err("baseColorFactor muss RGB-Werte von 0 bis 1 und Alpha 1 enthalten.".into());
        }
    }
    Ok(Some(Binding { image, tint }))
}

pub(super) fn decode(bytes: &[u8], budget: &mut usize, max_lod: Option<f32>) -> Check<Image> {
    let invalid = |e| format!("Ungültige PNG-Textur. {e}");
    let mut options = png::DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    // glTF defines base colours as sRGB. Never inflate user-supplied text
    // or colour profiles. This budget is for decoder scratch space only.
    options.set_ignore_text_chunk(true);
    options.set_ignore_iccp_chunk(true);
    let mut decoder = png::Decoder::new_with_options(Cursor::new(bytes), options);
    decoder.set_limits(png::Limits {
        bytes: 4 * 1024 * 1024,
    });
    let header = decoder.read_header_info().map_err(invalid)?;
    if !(1..=MAX_SIDE).contains(&header.width) || !(1..=MAX_SIDE).contains(&header.height) {
        return Err("Eine Textur darf höchstens 4096 × 4096 Pixel groß sein.".into());
    }
    let (width, height) = (header.width as usize, header.height as usize);
    let channels = match (header.color_type, header.bit_depth) {
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        _ => return Err("Texturen benötigen RGB oder RGBA mit 8 Bit je Farbkanal.".into()),
    };
    // Check IHDR and the aggregate budget before allocating any pixel rows.
    *budget = budget
        .checked_sub(width * height)
        .ok_or("Alle Texturen zusammen dürfen höchstens 18 Millionen Pixel enthalten.")?;
    let mut reader = decoder.read_info().map_err(invalid)?;
    let info = reader.info();
    let size = width * height * channels;
    if info.trns.is_some()
        || info.animation_control.is_some()
        || info.frame_control.is_some()
        || reader.output_buffer_size() != Some(size)
    {
        return Err("Die PNG-Textur muss ein einzelnes deckendes Bild sein.".into());
    }
    let mut pixels = vec![0; size];
    let frame = reader.next_frame(&mut pixels).map_err(invalid)?;
    reader.finish().map_err(invalid)?;
    if frame.buffer_size() != size || (channels == 4 && pixels.chunks_exact(4).any(|p| p[3] != 255))
    {
        return Err("Die PNG-Textur enthält transparente oder fehlende Bildpunkte.".into());
    }
    Ok(Image {
        width,
        height,
        channels,
        pixels,
        max_lod,
    })
}
