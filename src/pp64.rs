use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use image::{codecs::png::PngDecoder, DynamicImage, ImageDecoder, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::pipeline;

mod limits;
pub(crate) use limits::{check_file_size, LimitExceeded, MAX_ARCHIVE_BYTES};
use limits::{
    check, layer_bytes, read_member, write_json, Budgets, BUDGETS, MAX_LAYERS, MAX_LAYER_PNG,
    MAX_SIDE,
};

// Matches the editor's portable Undo v1 budget, measured before ZIP compression.
const MAX_FILE_STEPS: usize = 8;
const MAX_UNDO_BYTES: usize = 8 * 1024 * 1024;

fn supported_undo(section: &Value) -> bool {
    section["version"].as_u64() == Some(1)
        && section["snapshots"]
            .as_array()
            .is_some_and(|s| (1..=MAX_FILE_STEPS).contains(&s.len()))
}

fn read_undo(za: &mut ZipArchive<Cursor<&[u8]>>) -> Option<Value> {
    let file = za.by_name("undo.json").ok()?;
    let data = read_member(file, MAX_UNDO_BYTES, "Undo bytes").ok()?;
    serde_json::from_slice(&data).ok().filter(supported_undo)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pp64Manifest {
    format: String,
    version: u32,
    name: String,
    width: u32,
    height: u32,
    fps: u32,
    #[serde(default)]
    current: usize,
    #[serde(default)]
    layer: usize,
    palette: Vec<String>,
    #[serde(default)]
    tags: Vec<Value>,
    #[serde(default)]
    history: Vec<Value>,
    frames: Vec<Pp64Frame>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pp64Frame {
    #[serde(default)]
    duration_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    direction_label: Option<String>,
    layers: Vec<Pp64Layer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pp64Layer {
    name: String,
    #[serde(default = "default_true")]
    visible: bool,
    #[serde(default = "default_one")]
    opacity: f32,
    file: String,
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn composite_preview(width: u32, height: u32, layers: &[(bool, f32, RgbaImage)]) -> RgbaImage {
    let mut out = RgbaImage::new(width, height);
    for (visible, opacity, img) in layers {
        if !*visible || *opacity <= 0.0 {
            continue;
        }
        let op = opacity.clamp(0.0, 1.0);
        for y in 0..height {
            for x in 0..width {
                let src = img.get_pixel(x, y);
                let sa = (src[3] as f32 / 255.0) * op;
                if sa <= 0.0 {
                    continue;
                }
                let dst = out.get_pixel_mut(x, y);
                let da = dst[3] as f32 / 255.0;
                let oa = sa + da * (1.0 - sa);
                if oa > 0.0 {
                    for c in 0..3 {
                        let sc = src[c] as f32;
                        let dc = dst[c] as f32;
                        dst[c] = ((sc * sa + dc * da * (1.0 - sa)) / oa).round().clamp(0.0, 255.0) as u8;
                    }
                    dst[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    out
}

pub fn encode_pp64(project: &Value) -> Result<Vec<u8>> {
    encode_with_budgets(project, BUDGETS)
}

fn encode_with_budgets(project: &Value, budgets: Budgets) -> Result<Vec<u8>> {
    let name = project
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("untitled_rom")
        .to_string();
    let width = project
        .get("width")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| anyhow!("project missing width"))?;
    let height = project
        .get("height")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| anyhow!("project missing height"))?;
    let fps = project.get("fps").and_then(|v| v.as_u64()).unwrap_or(10) as u32;
    let palette: Vec<String> = project
        .get("palette")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let tags: Vec<Value> = project
        .get("tags")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let history: Vec<Value> = project
        .get("history")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let frames_val = project
        .get("frames")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("project missing frames array"))?;
    let expected_len = layer_bytes(
        width, height,
        frames_val.iter().map(|f| f["layers"].as_array().map(Vec::len).context("frame missing layers")),
        budgets.rgba,
    )?;
    let (width, height) = (width as u32, height as u32);
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut pngs_left = budgets.layer_pngs;

    let mut buf = Cursor::new(Vec::new());
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zw = ZipWriter::new(&mut buf);

    let mut manifest_frames = Vec::with_capacity(frames_val.len());
    let mut frame0_layers: Vec<(bool, f32, RgbaImage)> = Vec::new();

    for (fi, fval) in frames_val.iter().enumerate() {
        let duration_ms = fval
            .get("duration_ms")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        let layers_val = fval
            .get("layers")
            .and_then(|v| v.as_array())
            .ok_or_else(|| anyhow!("frame {fi} missing layers"))?;
        let mut manifest_layers = Vec::with_capacity(layers_val.len());

        for (li, lval) in layers_val.iter().enumerate() {
            let lname = lval
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Layer")
                .to_string();
            let visible = lval.get("visible").and_then(|v| v.as_bool()).unwrap_or(true);
            let opacity = lval.get("opacity").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            let pixels_b64 = lval
                .get("pixels")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("frame {fi} layer {li} missing pixels"))?;
            if Some(pixels_b64.len()) != base64::encoded_len(expected_len, true) {
                bail!("frame {fi} layer {li} base64 length does not match the canvas");
            }
            let raw = b64
                .decode(pixels_b64)
                .with_context(|| format!("invalid base64 pixels at frame {fi} layer {li}"))?;
            if raw.len() != expected_len {
                bail!(
                    "frame {fi} layer {li} pixel length {} != expected {}",
                    raw.len(),
                    expected_len
                );
            }
            let img = RgbaImage::from_raw(width, height, raw)
                .ok_or_else(|| anyhow!("failed to construct RGBA image at frame {fi} layer {li}"))?;
            let png_bytes = pipeline::encode(&img)?;
            check(png_bytes.len(), pngs_left.min(MAX_LAYER_PNG), "layer PNG bytes")?;
            pngs_left -= png_bytes.len();
            let rel_path = format!("frames/f{fi:03}_l{li:03}.png");
            zw.start_file(&rel_path, opts)?;
            zw.write_all(&png_bytes)?;

            if fi == 0 {
                frame0_layers.push((visible, opacity, img));
            }
            manifest_layers.push(Pp64Layer {
                name: lname,
                visible,
                opacity,
                file: rel_path,
            });
        }

        manifest_frames.push(Pp64Frame {
            duration_ms,
            direction_label: fval.get("direction_label").and_then(Value::as_str).map(str::to_owned),
            layers: manifest_layers,
        });
    }

    let preview = composite_preview(width, height, &frame0_layers);
    let preview_png = pipeline::encode(&preview)?;
    zw.start_file("preview.png", opts)?;
    zw.write_all(&preview_png)?;

    if let Some(undo) = project.get("undo").filter(|v| !v.is_null()) {
        if !supported_undo(undo) {
            bail!("invalid portable Undo version or snapshot count");
        }
        zw.start_file("undo.json", opts)?;
        write_json(&mut zw, undo, MAX_UNDO_BYTES, "Undo bytes", false)?;
    }

    let manifest = Pp64Manifest {
        format: "pp64".into(),
        version: 1,
        name,
        width,
        height,
        fps,
        current: project["current"].as_u64().unwrap_or(0) as usize,
        layer: project["layer"].as_u64().unwrap_or(0) as usize,
        palette,
        tags,
        history,
        frames: manifest_frames,
    };
    zw.start_file("manifest.json", opts)?;
    write_json(&mut zw, &manifest, budgets.manifest, "manifest.json bytes", true)?;
    zw.finish()?;

    // Include the preview, Undo, central directory and ZIP framing in the file cap.
    check_file_size(buf.get_ref().len(), budgets.file)?;
    Ok(buf.into_inner())
}

pub fn decode_pp64(bytes: &[u8]) -> Result<Value> {
    decode_with_budgets(bytes, BUDGETS)
}

fn decode_with_budgets(bytes: &[u8], budgets: Budgets) -> Result<Value> {
    check_file_size(bytes.len(), budgets.file)?;
    let reader = Cursor::new(bytes);
    let mut za = ZipArchive::new(reader).context("invalid .pp64 archive (expected ZIP)")?;
    check(za.len(), MAX_LAYERS + 3, "ZIP member count")?;

    let manifest: Pp64Manifest = {
        let mf = za
            .by_name("manifest.json")
            .context(".pp64 archive missing manifest.json")?;
        let data = read_member(mf, budgets.manifest, "manifest.json bytes")?;
        serde_json::from_slice(&data).context("invalid manifest.json in .pp64 archive")?
    };

    if manifest.format != "pp64" {
        bail!("unsupported manifest format '{}'", manifest.format);
    }
    layer_bytes(
        manifest.width.into(), manifest.height.into(),
        manifest.frames.iter().map(|f| Ok(f.layers.len())), budgets.rgba,
    )?;

    let b64 = base64::engine::general_purpose::STANDARD;
    let mut out_frames = Vec::with_capacity(manifest.frames.len());
    let mut pngs_left = budgets.layer_pngs;

    for f in &manifest.frames {
        let mut out_layers = Vec::with_capacity(f.layers.len());
        for l in &f.layers {
            let lf = za
                .by_name(&l.file)
                .with_context(|| format!(".pp64 archive missing layer file '{}'", l.file))?;
            let png = read_member(lf, pngs_left.min(MAX_LAYER_PNG), "layer PNG bytes")?;
            pngs_left -= png.len();
            let img = decode_layer(png, manifest.width, manifest.height)
                .with_context(|| format!("layer '{}'", l.file))?;
            let mut layer = json!({
                "name": l.name,
                "visible": l.visible,
                "opacity": l.opacity,
            });
            layer["pixels"] = Value::String(b64.encode(img.as_raw()));
            out_layers.push(layer);
        }
        let mut frame = json!({ "duration_ms": f.duration_ms });
        frame["layers"] = Value::Array(out_layers);
        if let Some(label) = &f.direction_label { frame["direction_label"] = json!(label); }
        out_frames.push(frame);
    }

    let mut project = json!({
        "format": "polypix64-project",
        "version": manifest.version,
        "name": manifest.name,
        "width": manifest.width,
        "height": manifest.height,
        "fps": manifest.fps,
        "current": manifest.current,
        "layer": manifest.layer,
        "palette": manifest.palette,
        "tags": manifest.tags,
        "history": manifest.history,
    });
    project["frames"] = Value::Array(out_frames);
    // Old readers ignore this member. An unknown, truncated or over-budget
    // optional section must not prevent opening the artist's current pixels.
    if let Some(undo) = read_undo(&mut za) {
        project["undo"] = undo;
    }
    Ok(project)
}

fn decode_layer(png: Vec<u8>, width: u32, height: u32) -> Result<RgbaImage> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(64 * 1024 * 1024);
    let png_error = |e: image::ImageError| -> anyhow::Error {
        match e {
            image::ImageError::Limits(_) => LimitExceeded(format!("PNG exceeds decoder limits: {e}")).into(),
            other => other.into(),
        }
    };
    let decoder = PngDecoder::with_limits(Cursor::new(png), limits).map_err(png_error)?;
    let (w, h) = decoder.dimensions();
    if (w, h) != (width, height) {
        bail!("PNG dimensions {w}x{h} != manifest {width}x{height}");
    }
    Ok(DynamicImage::from_decoder(decoder).map_err(png_error)?.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;

    // No browser cache or live server: send real editor output through the ZIP
    // codec, then give only the decoded file to a second editor process.
    #[test]
    fn pp64_roundtrip_restores_edit_in_a_fresh_editor() {
        use std::process::{Command, Stdio};
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/editor-archive.mjs");
        let export = Command::new("node")
            .args([script, "export"])
            .output()
            .expect("Node.js 22+ for editor fixture");
        assert!(export.status.success(), "{}", String::from_utf8_lossy(&export.stderr));
        let project = serde_json::from_slice(&export.stdout).unwrap();
        let archive = encode_pp64(&project).unwrap();
        let reopened = decode_pp64(&archive).unwrap();
        let mut node = Command::new("node")
            .args([script, "reopen"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        serde_json::to_writer(node.stdin.take().unwrap(), &reopened).unwrap();
        assert!(node.wait().unwrap().success(), "fresh editor could not Undo the saved edit");
    }

    #[test]
    fn pp64_roundtrip_multiframe_multilayer_tags_palette() {
        let b64 = base64::engine::general_purpose::STANDARD;
        let mut px_f0_l0 = vec![0u8; 4 * 4 * 4];
        px_f0_l0[0..4].copy_from_slice(&[255, 0, 0, 255]);
        let mut px_f0_l1 = vec![0u8; 4 * 4 * 4];
        px_f0_l1[4..8].copy_from_slice(&[0, 255, 0, 128]);
        let mut px_f1_l0 = vec![0u8; 4 * 4 * 4];
        px_f1_l0[8..12].copy_from_slice(&[0, 0, 255, 255]);

        let proj = json!({
            "format": "polypix64-project",
            "version": 1,
            "name": "hero_pack",
            "width": 4,
            "height": 4,
            "fps": 12,
            "palette": ["#ff0000", "#00ff00", "#0000ff"],
            "tags": [{ "name": "idle", "from": 0, "to": 1, "direction": "forward" }],
            "history": [{ "step": 1, "tool": "pencil" }],
            "frames": [
                {
                    "duration_ms": 180,
                    "layers": [
                        { "name": "Base", "visible": true, "opacity": 1.0, "pixels": b64.encode(&px_f0_l0) },
                        { "name": "FX", "visible": false, "opacity": 0.5, "pixels": b64.encode(&px_f0_l1) }
                    ]
                },
                {
                    "duration_ms": null,
                    "layers": [
                        { "name": "Base", "visible": true, "opacity": 1.0, "pixels": b64.encode(&px_f1_l0) }
                    ]
                }
            ]
        });

        let archive = encode_pp64(&proj).unwrap();
        let mut za = ZipArchive::new(Cursor::new(&archive)).unwrap();
        assert!(za.by_name("preview.png").is_ok());
        assert!(za.by_name("manifest.json").is_ok());
        assert!(za.by_name("frames/f000_l000.png").is_ok());
        assert!(za.by_name("frames/f000_l001.png").is_ok());
        assert!(za.by_name("frames/f001_l000.png").is_ok());
        drop(za);

        let decoded = decode_pp64(&archive).unwrap();
        assert_eq!(decoded["format"], "polypix64-project");
        assert_eq!(decoded["name"], "hero_pack");
        assert_eq!(decoded["width"], 4);
        assert_eq!(decoded["height"], 4);
        assert_eq!(decoded["fps"], 12);
        assert_eq!(decoded["palette"].as_array().unwrap().len(), 3);
        assert_eq!(decoded["tags"][0]["name"], "idle");
        assert_eq!(decoded["history"][0]["tool"], "pencil");
        assert_eq!(decoded["frames"][0]["duration_ms"], 180);
        assert_eq!(decoded["frames"][0]["layers"][1]["visible"], false);
        assert_eq!(decoded["frames"][0]["layers"][1]["opacity"], 0.5);
        assert_eq!(
            decoded["frames"][0]["layers"][0]["pixels"].as_str().unwrap(),
            b64.encode(&px_f0_l0)
        );
        assert_eq!(
            decoded["frames"][1]["layers"][0]["pixels"].as_str().unwrap(),
            b64.encode(&px_f1_l0)
        );
    }

    #[test]
    fn pp64_file_member_and_pixel_budgets_are_symmetric() {
        // Move small budgets around one ordinary archive, not the other way round.
        let frame = json!({"layers": [{"name": "Ink", "pixels": "AQIDBA=="}]});
        let p = json!({"width": 1, "height": 1, "frames": [&frame, &frame]});
        let bytes = encode_pp64(&p).unwrap();
        let mut zip = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let mut size = |name| zip.by_name(name).unwrap().size() as usize;
        let exact = Budgets {
            file: bytes.len(),
            manifest: size("manifest.json"),
            layer_pngs: size("frames/f000_l000.png") + size("frames/f001_l000.png"),
            rgba: 8,
        };
        let accepted = encode_with_budgets(&p, exact).unwrap();
        assert_eq!(decode_with_budgets(&accepted, exact).unwrap()["frames"][1]["layers"][0]["pixels"], "AQIDBA==");
        for smaller in [
            Budgets { file: exact.file - 1, ..exact },
            Budgets { manifest: exact.manifest - 1, ..exact },
            Budgets { layer_pngs: exact.layer_pngs - 1, ..exact },
            Budgets { rgba: exact.rgba - 1, ..exact },
        ] {
            assert!(encode_with_budgets(&p, smaller).unwrap_err().is::<LimitExceeded>());
            assert!(decode_with_budgets(&bytes, smaller).unwrap_err().is::<LimitExceeded>());
        }
    }

    #[test]
    fn pp64_layout_checks_dimensions_and_counts_without_decoding_images() {
        let check_layout = |width, counts: &[usize]| {
            layer_bytes(width, 1, counts.iter().copied().map(Ok), BUDGETS.rgba)
        };
        assert_eq!(check_layout(MAX_SIDE.into(), &[1]).unwrap(), MAX_SIDE as usize * 4);
        assert!(check_layout(u64::from(MAX_SIDE) + 1, &[1]).unwrap_err().is::<LimitExceeded>());
        assert!(check_layout(1, &[MAX_LAYERS - 1, 1]).is_ok());
        assert!(check_layout(1, &[MAX_LAYERS, 1]).unwrap_err().is::<LimitExceeded>());
        assert!(!check_layout(0, &[1]).unwrap_err().is::<LimitExceeded>());
    }

    #[test]
    fn pp64_layer_must_match_the_manifest_canvas() {
        let png = pipeline::encode(&RgbaImage::new(2, 1)).unwrap();
        let err = decode_layer(png, 1, 1).unwrap_err();
        assert!(!err.is::<LimitExceeded>());
        assert!(err.to_string().contains("2x1 != manifest 1x1"));
    }

    #[test]
    fn pp64_rejects_invalid_archive() {
        assert!(decode_pp64(b"not a zip").is_err());

        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut buf);
            zw.start_file("readme.txt", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"missing manifest").unwrap();
            zw.finish().unwrap();
        }
        assert!(decode_pp64(buf.get_ref()).is_err());
    }

    #[test]
    fn pp64_bounds_optional_undo_independently_of_active_pixels() {
        let mut p = json!({"width": 1, "height": 1, "frames": [{"layers": [{"pixels": "AQIDBA=="}]}]});
        let legacy = encode_pp64(&p).unwrap();
        assert!(decode_pp64(&legacy).unwrap().get("undo").is_none());

        let snapshot = p.clone();
        p["undo"] = json!({"version": 1, "snapshots": vec![&snapshot; 9]});
        assert!(encode_pp64(&p).is_err(), "too many Undo states");
        p["undo"] = json!({"version": 1, "snapshots": [snapshot], "padding": "x".repeat(8 * 1024 * 1024)});
        assert!(encode_pp64(&p).is_err(), "oversized Undo payload");

        // A third-party archive's optional member cannot prevent recovering a valid canvas.
        let mut zip = ZipWriter::new_append(Cursor::new(legacy)).unwrap();
        zip.start_file("undo.json", SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).unwrap();
        serde_json::to_writer(&mut zip, &p["undo"]).unwrap();
        let decoded = decode_pp64(zip.finish().unwrap().get_ref()).unwrap();
        assert!(decoded.get("undo").is_none());
        assert_eq!(decoded["frames"][0]["layers"][0]["pixels"], "AQIDBA==");
    }

    #[test]
    fn pp64_reads_original_v1_manifest_without_selection_or_snapshots() {
        // Deliberately independent of today's manifest serializer.
        let mut file = ZipWriter::new(Cursor::new(Vec::new()));
        file.start_file("manifest.json", SimpleFileOptions::default()).unwrap();
        file.write_all(br#"{"format":"pp64","version":1,"name":"v1","width":1,"height":1,"fps":10,"palette":[],"history":[{"step":1,"tool":"pencil"}],"frames":[{"layers":[{"name":"ink","file":"ink.png"}]}]}"#).unwrap();
        file.start_file("ink.png", SimpleFileOptions::default()).unwrap();
        let ink = RgbaImage::from_raw(1, 1, vec![1, 2, 3, 4]).unwrap();
        file.write_all(&pipeline::encode(&ink).unwrap()).unwrap();
        let p = decode_pp64(file.finish().unwrap().get_ref()).unwrap();
        assert_eq!(p["frames"][0]["layers"][0]["pixels"], "AQIDBA==");
        assert_eq!(p["history"], json!([{"step": 1, "tool": "pencil"}]));
        assert!(p.get("undo").is_none());
    }
}
