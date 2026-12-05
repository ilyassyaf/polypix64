use crate::palettes::export_gpl;
use crate::pipeline;
use anyhow::{bail, Result};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use image::codecs::webp::WebPEncoder;
use image::imageops::{self, FilterType};
use image::{ColorType, ImageEncoder, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameRect {
    pub index: usize,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

fn default_tag_direction() -> String {
    "forward".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimTag {
    pub name: String,
    pub from: usize,
    pub to: usize,
    #[serde(default = "default_tag_direction")]
    pub direction: String,
}

fn frame_dur(idx: usize, default_dur: u32, durations_ms: Option<&[u32]>) -> u32 {
    durations_ms
        .and_then(|d| d.get(idx).copied())
        .filter(|&v| v > 0)
        .unwrap_or(default_dur)
        .max(20)
}

fn next_pot(n: u32) -> u32 {
    if n <= 1 { 1 } else { n.next_power_of_two() }
}

pub fn pack_sheet(
    frames: &[RgbaImage],
    columns: u32,
    padding: u32,
    spacing: u32,
    power_of_two: bool,
) -> Result<(RgbaImage, Vec<FrameRect>)> {
    if frames.is_empty() {
        bail!("no frames to pack");
    }
    let n = frames.len() as u32;
    let cols = if columns == 0 || columns >= n { n } else { columns };
    let rows = (n + cols - 1) / cols;
    let fw = frames.iter().map(|f| f.width()).max().unwrap_or(1);
    let fh = frames.iter().map(|f| f.height()).max().unwrap_or(1);
    let mut sw = padding * 2 + cols * fw + cols.saturating_sub(1) * spacing;
    let mut sh = padding * 2 + rows * fh + rows.saturating_sub(1) * spacing;
    if power_of_two {
        sw = next_pot(sw);
        sh = next_pot(sh);
    }
    let mut sheet = RgbaImage::new(sw.max(1), sh.max(1));
    let mut rects = Vec::with_capacity(frames.len());
    for (i, f) in frames.iter().enumerate() {
        let col = (i as u32) % cols;
        let row = (i as u32) / cols;
        let x = padding + col * (fw + spacing);
        let y = padding + row * (fh + spacing);
        imageops::overlay(&mut sheet, f, x as i64, y as i64);
        rects.push(FrameRect {
            index: i,
            x,
            y,
            w: f.width(),
            h: f.height(),
        });
    }
    Ok((sheet, rects))
}

pub fn atlas_json(
    name: &str,
    sheet_size: (u32, u32),
    rects: &[FrameRect],
    fps: u32,
    format_kind: &str,
    durations_ms: Option<&[u32]>,
    tags: &[AnimTag],
) -> Value {
    let default_dur = (1000 / fps.max(1)).max(20);
    let (sw, sh) = sheet_size;
    if format_kind == "phaser" {
        let mut frames_obj = serde_json::Map::new();
        for r in rects {
            let dur = frame_dur(r.index, default_dur, durations_ms);
            frames_obj.insert(
                format!("{name}_{:02}.png", r.index),
                json!({
                    "frame": {"x": r.x, "y": r.y, "w": r.w, "h": r.h},
                    "rotated": false,
                    "trimmed": false,
                    "spriteSourceSize": {"x": 0, "y": 0, "w": r.w, "h": r.h},
                    "sourceSize": {"w": r.w, "h": r.h},
                    "duration": dur
                }),
            );
        }
        return json!({
            "frames": frames_obj,
            "meta": {
                "app": "PolyPix64",
                "version": "1.0",
                "image": "sheet.png",
                "format": "RGBA8888",
                "size": {"w": sw, "h": sh},
                "scale": "1",
                "frameTags": tags.iter().map(|t| json!({
                    "name": t.name,
                    "from": t.from,
                    "to": t.to,
                    "direction": t.direction,
                })).collect::<Vec<_>>()
            }
        });
    }
    if format_kind == "godot" {
        return json!({
            "name": name,
            "texture": "sheet.png",
            "fps": fps,
            "regions": rects.iter().map(|r| json!({
                "index": r.index,
                "region": [r.x, r.y, r.w, r.h],
                "duration": frame_dur(r.index, default_dur, durations_ms),
            })).collect::<Vec<_>>(),
            "tags": tags,
        });
    }
    if format_kind == "unity" {
        return json!({
            "name": name,
            "image": "sheet.png",
            "size": {"w": sw, "h": sh},
            "pixels_per_unit": 16,
            "sprites": rects.iter().map(|r| json!({
                "name": format!("{name}_{:02}", r.index),
                "rect": {
                    "x": r.x,
                    "y": sh.saturating_sub(r.y + r.h),
                    "width": r.w,
                    "height": r.h
                },
                "pivot": {"x": 0.5, "y": 0.0},
                "duration_ms": frame_dur(r.index, default_dur, durations_ms),
            })).collect::<Vec<_>>(),
            "clips": tags,
        });
    }
    json!({
        "name": name,
        "image": "sheet.png",
        "size": {"w": sw, "h": sh},
        "fps": fps,
        "duration_ms": default_dur,
        "frames": rects.iter().map(|r| json!({
            "index": r.index,
            "x": r.x, "y": r.y, "w": r.w, "h": r.h,
            "duration": frame_dur(r.index, default_dur, durations_ms),
        })).collect::<Vec<_>>(),
        "tags": tags,
    })
}

pub fn make_godot_tres(
    name: &str,
    sheet_filename: &str,
    rects: &[FrameRect],
    fps: u32,
    durations_ms: Option<&[u32]>,
    tags: &[AnimTag],
) -> String {
    let default_dur = (1000 / fps.max(1)).max(20) as f32;
    let load_steps = rects.len() + 2;
    let mut out = format!(
        "[gd_resource type=\"SpriteFrames\" load_steps={load_steps} format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://{sheet_filename}\" id=\"1_sheet\"]\n\n"
    );
    for r in rects {
        out.push_str(&format!(
            "[sub_resource type=\"AtlasTexture\" id=\"AtlasTexture_{idx}\"]\natlas = ExtResource(\"1_sheet\")\nregion = Rect2({x}, {y}, {w}, {h})\n\n",
            idx = r.index,
            x = r.x,
            y = r.y,
            w = r.w,
            h = r.h
        ));
    }

    let eff_tags: Vec<AnimTag> = if tags.is_empty() && !rects.is_empty() {
        vec![AnimTag {
            name: if name.trim().is_empty() { "default".into() } else { name.trim().to_string() },
            from: 0,
            to: rects.len() - 1,
            direction: "forward".into(),
        }]
    } else {
        tags.to_vec()
    };

    out.push_str("[resource]\nanimations = [");
    let mut anim_blocks = Vec::new();
    for t in &eff_tags {
        if rects.is_empty() {
            continue;
        }
        let max_i = rects.len() - 1;
        let from = t.from.min(max_i);
        let to = t.to.min(max_i).max(from);
        let mut seq: Vec<usize> = (from..=to).collect();
        if t.direction == "reverse" {
            seq.reverse();
        } else if t.direction == "pingpong" && seq.len() > 2 {
            let rev: Vec<usize> = seq[1..seq.len() - 1].iter().copied().rev().collect();
            seq.extend(rev);
        }
        let frame_entries: Vec<String> = seq
            .into_iter()
            .map(|idx| {
                let dur = frame_dur(idx, default_dur as u32, durations_ms) as f32 / default_dur;
                format!(
                    "{{\n\"duration\": {dur:.3},\n\"texture\": SubResource(\"AtlasTexture_{idx}\")\n}}"
                )
            })
            .collect();
        anim_blocks.push(format!(
            "{{\n\"frames\": [{}],\n\"loop\": true,\n\"name\": &\"{}\",\n\"speed\": {:.1}\n}}",
            frame_entries.join(", "),
            t.name.replace('"', "\\\""),
            fps.max(1) as f32
        ));
    }
    out.push_str(&anim_blocks.join(", "));
    out.push_str("]\n");
    out
}

fn scaled_frames(frames: &[RgbaImage], scale: u32, ping_pong: bool) -> Vec<RgbaImage> {
    let mut seq: Vec<RgbaImage> = frames.to_vec();
    if ping_pong && seq.len() > 2 {
        let mut rev: Vec<RgbaImage> = seq[1..seq.len() - 1].iter().cloned().rev().collect();
        seq.append(&mut rev);
    }
    let s = scale.max(1);
    if s == 1 {
        return seq;
    }
    seq.into_iter()
        .map(|f| imageops::resize(&f, f.width() * s, f.height() * s, FilterType::Nearest))
        .collect()
}

pub fn make_apng(
    frames: &[RgbaImage],
    fps: u32,
    scale: u32,
    loop_anim: bool,
    ping_pong: bool,
) -> Result<Vec<u8>> {
    let imgs = scaled_frames(frames, scale, ping_pong);
    if imgs.is_empty() {
        bail!("no frames");
    }
    let (w, h) = imgs[0].dimensions();
    let dur_ms = (1000 / fps.max(1)).max(20) as u16;
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_animated(imgs.len() as u32, if loop_anim { 0 } else { 1 })?;
        enc.set_frame_delay(dur_ms, 1000)?;
        enc.set_dispose_op(png::DisposeOp::Background)?;
        let mut writer = enc.write_header()?;
        for f in imgs {
            let canvas = if f.dimensions() == (w, h) {
                f
            } else {
                pipeline::fit_canvas(&f, w, h, "center")
            };
            writer.write_image_data(canvas.as_raw())?;
        }
    }
    Ok(out)
}

fn encode_static_webp_vp8l(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let (w, h) = img.dimensions();
    WebPEncoder::new_lossless(&mut buf).write_image(img.as_raw(), w, h, ColorType::Rgba8.into())?;
    Ok(buf)
}

fn extract_vp8l_chunk(webp: &[u8]) -> Option<&[u8]> {
    if webp.len() < 12 || &webp[0..4] != b"RIFF" || &webp[8..12] != b"WEBP" {
        return None;
    }
    let mut pos = 12usize;
    while pos + 8 <= webp.len() {
        let tag = &webp[pos..pos + 4];
        let sz = u32::from_le_bytes(webp[pos + 4..pos + 8].try_into().ok()?) as usize;
        let payload_start = pos + 8;
        let payload_end = (payload_start + sz).min(webp.len());
        if tag == b"VP8L" || tag == b"VP8 " {
            return Some(&webp[pos..payload_end + (sz & 1)]);
        }
        pos = payload_start + sz + (sz & 1);
    }
    None
}

pub fn make_webp(
    frames: &[RgbaImage],
    fps: u32,
    scale: u32,
    loop_anim: bool,
    ping_pong: bool,
) -> Result<Vec<u8>> {
    let imgs = scaled_frames(frames, scale, ping_pong);
    if imgs.is_empty() {
        bail!("no frames");
    }
    if imgs.len() == 1 {
        return encode_static_webp_vp8l(&imgs[0]);
    }
    let (w, h) = imgs[0].dimensions();
    let dur_ms = (1000 / fps.max(1)).max(20);
    let mut body = Vec::new();

    // VP8X chunk (flags: animation=0x02 | alpha=0x10 = 0x12)
    body.extend_from_slice(b"VP8X");
    body.extend_from_slice(&10u32.to_le_bytes());
    body.extend_from_slice(&0x12u32.to_le_bytes());
    let wm1 = (w - 1).to_le_bytes();
    let hm1 = (h - 1).to_le_bytes();
    body.extend_from_slice(&wm1[0..3]);
    body.extend_from_slice(&hm1[0..3]);

    // ANIM chunk
    body.extend_from_slice(b"ANIM");
    body.extend_from_slice(&6u32.to_le_bytes());
    body.extend_from_slice(&0u32.to_le_bytes()); // bgra=0
    body.extend_from_slice(&(if loop_anim { 0u16 } else { 1u16 }).to_le_bytes());

    for f in imgs {
        let canvas = if f.dimensions() == (w, h) {
            f
        } else {
            pipeline::fit_canvas(&f, w, h, "center")
        };
        let static_w = encode_static_webp_vp8l(&canvas)?;
        let Some(chunk) = extract_vp8l_chunk(&static_w) else {
            return encode_static_webp_vp8l(&canvas);
        };
        let anmf_payload_len = 16 + chunk.len() as u32;
        body.extend_from_slice(b"ANMF");
        body.extend_from_slice(&anmf_payload_len.to_le_bytes());
        body.extend_from_slice(&[0u8; 6]); // x=0, y=0
        body.extend_from_slice(&wm1[0..3]);
        body.extend_from_slice(&hm1[0..3]);
        let dbytes = dur_ms.to_le_bytes();
        body.extend_from_slice(&dbytes[0..3]);
        body.push(0x02); // dispose=1, blend=0
        body.extend_from_slice(chunk);
        if chunk.len() % 2 == 1 {
            body.push(0);
        }
    }

    let mut riff = Vec::with_capacity(12 + body.len());
    riff.extend_from_slice(b"RIFF");
    riff.extend_from_slice(&(4 + body.len() as u32).to_le_bytes());
    riff.extend_from_slice(b"WEBP");
    riff.extend_from_slice(&body);
    Ok(riff)
}

fn ase_chunk(ctype: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + data.len());
    out.extend_from_slice(&(6 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(&ctype.to_le_bytes());
    out.extend_from_slice(data);
    out
}

pub fn make_aseprite(
    frames: &[RgbaImage],
    fps: u32,
    palette: Option<&[String]>,
    layer_name: &str,
    durations_ms: Option<&[u32]>,
    tags: &[AnimTag],
) -> Result<Vec<u8>> {
    if frames.is_empty() {
        bail!("no frames");
    }
    let (w, h) = frames[0].dimensions();
    let default_dur = (1000 / fps.max(1)).max(20);
    let dur = default_dur.min(u16::MAX as u32) as u16;
    let pal = palette.unwrap_or(&[]);

    let mut all_frames = Vec::new();
    for (idx, f) in frames.iter().enumerate() {
        let resized = if f.dimensions() == (w, h) {
            f.clone()
        } else {
            imageops::resize(f, w, h, FilterType::Nearest)
        };
        let mut chunks = Vec::new();
        if idx == 0 {
            if !pal.is_empty() {
                let mut pdata = Vec::new();
                pdata.extend_from_slice(&(pal.len() as u32).to_le_bytes());
                pdata.extend_from_slice(&0u32.to_le_bytes());
                pdata.extend_from_slice(&((pal.len() - 1) as u32).to_le_bytes());
                pdata.extend_from_slice(&[0u8; 8]);
                for hx in pal {
                    let rgb = pipeline::hex_to_rgb(hx);
                    pdata.extend_from_slice(&0u16.to_le_bytes());
                    pdata.push(rgb[0]);
                    pdata.push(rgb[1]);
                    pdata.push(rgb[2]);
                    pdata.push(255);
                }
                chunks.push(ase_chunk(0x2019, &pdata));
            }
            let lname = layer_name.as_bytes();
            let mut ldata = Vec::new();
            ldata.extend_from_slice(&1u16.to_le_bytes());
            ldata.extend_from_slice(&0u16.to_le_bytes());
            ldata.extend_from_slice(&0u16.to_le_bytes());
            ldata.extend_from_slice(&0u16.to_le_bytes());
            ldata.extend_from_slice(&0u16.to_le_bytes());
            ldata.extend_from_slice(&0u16.to_le_bytes());
            ldata.push(255);
            ldata.extend_from_slice(&[0u8; 3]);
            ldata.extend_from_slice(&(lname.len() as u16).to_le_bytes());
            ldata.extend_from_slice(lname);
            chunks.push(ase_chunk(0x2004, &ldata));
            if !tags.is_empty() {
                let mut tdata = Vec::new();
                tdata.extend_from_slice(&(tags.len().min(u16::MAX as usize) as u16).to_le_bytes());
                tdata.extend_from_slice(&[0u8; 8]);
                let max_f = frames.len().saturating_sub(1);
                for t in tags {
                    let from = t.from.min(max_f) as u16;
                    let to = t.to.min(max_f).max(t.from.min(max_f)) as u16;
                    let dir_byte: u8 = match t.direction.as_str() {
                        "reverse" => 1,
                        "pingpong" => 2,
                        _ => 0,
                    };
                    tdata.extend_from_slice(&from.to_le_bytes());
                    tdata.extend_from_slice(&to.to_le_bytes());
                    tdata.push(dir_byte);
                    tdata.extend_from_slice(&0u16.to_le_bytes());
                    tdata.extend_from_slice(&[0u8; 6]);
                    tdata.extend_from_slice(&[0u8, 200u8, 255u8]);
                    tdata.push(0u8);
                    let tb = t.name.as_bytes();
                    tdata.extend_from_slice(&(tb.len().min(u16::MAX as usize) as u16).to_le_bytes());
                    tdata.extend_from_slice(tb);
                }
                chunks.push(ase_chunk(0x2018, &tdata));
            }
        }

        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::default());
        zlib.write_all(resized.as_raw())?;
        let comp = zlib.finish()?;

        let mut cel = Vec::new();
        cel.extend_from_slice(&0u16.to_le_bytes());
        cel.extend_from_slice(&0i16.to_le_bytes());
        cel.extend_from_slice(&0i16.to_le_bytes());
        cel.push(255);
        cel.extend_from_slice(&2u16.to_le_bytes());
        cel.extend_from_slice(&0i16.to_le_bytes());
        cel.extend_from_slice(&[0u8; 5]);
        cel.extend_from_slice(&(w as u16).to_le_bytes());
        cel.extend_from_slice(&(h as u16).to_le_bytes());
        cel.extend_from_slice(&comp);
        chunks.push(ase_chunk(0x2005, &cel));

        let fdur = frame_dur(idx, default_dur, durations_ms).min(u16::MAX as u32) as u16;
        let n_chunks = chunks.len();
        let body: Vec<u8> = chunks.into_iter().flatten().collect();
        all_frames.extend_from_slice(&(16 + body.len() as u32).to_le_bytes());
        all_frames.extend_from_slice(&0xF1FAu16.to_le_bytes());
        all_frames.extend_from_slice(&(n_chunks.min(0xFFFF) as u16).to_le_bytes());
        all_frames.extend_from_slice(&fdur.to_le_bytes());
        all_frames.extend_from_slice(&[0u8; 2]);
        all_frames.extend_from_slice(&(n_chunks as u32).to_le_bytes());
        all_frames.extend_from_slice(&body);
    }

    let total_size = (128 + all_frames.len()) as u32;
    let mut header = Vec::with_capacity(128 + all_frames.len());
    header.extend_from_slice(&total_size.to_le_bytes());
    header.extend_from_slice(&0xA5E0u16.to_le_bytes());
    header.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    header.extend_from_slice(&(w as u16).to_le_bytes());
    header.extend_from_slice(&(h as u16).to_le_bytes());
    header.extend_from_slice(&32u16.to_le_bytes());
    header.extend_from_slice(&1u32.to_le_bytes());
    header.extend_from_slice(&dur.to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(&[0u8; 10]);
    header.extend_from_slice(&(pal.len() as u16).to_le_bytes());
    header.push(1);
    header.push(1);
    header.extend_from_slice(&0i16.to_le_bytes());
    header.extend_from_slice(&0i16.to_le_bytes());
    header.extend_from_slice(&16u16.to_le_bytes());
    header.extend_from_slice(&16u16.to_le_bytes());
    header.extend_from_slice(&[0u8; 84]);
    header.extend_from_slice(&all_frames);
    Ok(header)
}

pub fn make_zip_bundle(
    name: &str,
    frames: &[RgbaImage],
    sheet: &RgbaImage,
    atlas: &Value,
    palette: Option<&[String]>,
    gif_bytes: Option<&[u8]>,
    ase_bytes: Option<&[u8]>,
    godot_tres: Option<&str>,
) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (i, f) in frames.iter().enumerate() {
            zw.start_file(format!("frames/frame_{i:02}.png"), opts)?;
            zw.write_all(&pipeline::encode(f)?)?;
        }
        zw.start_file("sheet.png", opts)?;
        zw.write_all(&pipeline::encode(sheet)?)?;
        zw.start_file("atlas.json", opts)?;
        zw.write_all(serde_json::to_string_pretty(atlas)?.as_bytes())?;
        if let Some(pal) = palette.filter(|p| !p.is_empty()) {
            zw.start_file("palette.gpl", opts)?;
            zw.write_all(export_gpl(name, pal).as_bytes())?;
        }
        if let Some(g) = gif_bytes {
            zw.start_file("anim.gif", opts)?;
            zw.write_all(g)?;
        }
        if let Some(a) = ase_bytes {
            zw.start_file(format!("{name}.ase"), opts)?;
            zw.write_all(a)?;
        }
        if let Some(tres) = godot_tres {
            zw.start_file(format!("{name}.tres"), opts)?;
            zw.write_all(tres.as_bytes())?;
        }
        zw.finish()?;
    }
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn exporters_produce_valid_ase_apng_webp_zip() {
        let f1 = RgbaImage::from_pixel(16, 16, Rgba([255, 0, 0, 255]));
        let f2 = RgbaImage::from_pixel(16, 16, Rgba([0, 255, 0, 255]));
        let frames = vec![f1, f2];

        let (sheet, rects) = pack_sheet(&frames, 2, 1, 2, true).unwrap();
        assert!(sheet.width().is_power_of_two());
        let atlas = atlas_json("knight", sheet.dimensions(), &rects, 10, "phaser", None, &[]);
        assert_eq!(atlas["meta"]["app"], "PolyPix64");

        let ase = make_aseprite(&frames, 10, Some(&["#ff0000".into(), "#00ff00".into()]), "Layer 1", None, &[]).unwrap();
        assert_eq!(&ase[4..6], &0xA5E0u16.to_le_bytes());

        let apng = make_apng(&frames, 10, 1, true, false).unwrap();
        assert!(apng.starts_with(b"\x89PNG"));

        let webp = make_webp(&frames, 10, 1, true, false).unwrap();
        assert!(webp.starts_with(b"RIFF"));
        assert_eq!(&webp[8..12], b"WEBP");

        let zip_bytes = make_zip_bundle("knight", &frames, &sheet, &atlas, None, None, Some(&ase), None).unwrap();
        assert!(zip_bytes.starts_with(b"PK"));
    }

    #[test]
    fn exporters_emit_tags_godot_tres_and_unity_slices() {
        let f1 = RgbaImage::from_pixel(16, 16, Rgba([255, 0, 0, 255]));
        let f2 = RgbaImage::from_pixel(16, 16, Rgba([0, 255, 0, 255]));
        let f3 = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 255, 255]));
        let frames = vec![f1, f2, f3];
        let tags = vec![
            AnimTag { name: "idle".into(), from: 0, to: 1, direction: "forward".into() },
            AnimTag { name: "walk".into(), from: 1, to: 2, direction: "pingpong".into() },
        ];
        let durs = vec![120, 250, 80];
        let (sheet, rects) = pack_sheet(&frames, 0, 0, 0, false).unwrap();

        let phaser = atlas_json("hero", sheet.dimensions(), &rects, 10, "phaser", Some(&durs), &tags);
        assert_eq!(phaser["meta"]["frameTags"].as_array().unwrap().len(), 2);
        assert_eq!(phaser["frames"]["hero_01.png"]["duration"], 250);

        let unity = atlas_json("hero", sheet.dimensions(), &rects, 10, "unity", Some(&durs), &tags);
        assert_eq!(unity["sprites"].as_array().unwrap().len(), 3);
        assert_eq!(unity["sprites"][0]["rect"]["y"], 0);
        assert_eq!(unity["clips"].as_array().unwrap().len(), 2);

        let tres = make_godot_tres("hero", "sheet.png", &rects, 10, Some(&durs), &tags);
        assert!(tres.contains("[gd_resource type=\"SpriteFrames\""));
        assert!(tres.contains("\"name\": &\"idle\""));
        assert!(tres.contains("\"name\": &\"walk\""));

        let ase = make_aseprite(&frames, 10, None, "Layer 1", Some(&durs), &tags).unwrap();
        assert!(ase.windows(2).any(|w| w == 0x2018u16.to_le_bytes()));
    }
}
