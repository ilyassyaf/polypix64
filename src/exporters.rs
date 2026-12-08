use crate::palettes::export_gpl;
use crate::pipeline::{self, FrameDelay};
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

#[derive(Debug, Clone, Serialize)]
pub struct BiomeTileEntry {
    pub index: usize,
    pub col: u32,
    pub row: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub name: String,
    pub role: String,
    pub mask: Option<u8>,
}

pub fn pack_biome_sheet(
    tiles: &[(String, String, Option<u8>, RgbaImage)],
    tile_size: u32,
    columns: u32,
    power_of_two: bool,
) -> Result<(RgbaImage, Vec<BiomeTileEntry>, u32, u32)> {
    if tiles.is_empty() {
        bail!("no biome tiles to pack");
    }
    let n = tiles.len() as u32;
    let cols = if columns == 0 {
        (n as f32).sqrt().ceil().max(1.0) as u32
    } else {
        columns.min(n).max(1)
    };
    let rows = (n + cols - 1) / cols;
    let mut sw = cols * tile_size;
    let mut sh = rows * tile_size;
    if power_of_two {
        sw = next_pot(sw);
        sh = next_pot(sh);
    }
    let mut sheet = RgbaImage::new(sw.max(1), sh.max(1));
    let mut entries = Vec::with_capacity(tiles.len());
    for (i, (name, role, mask, img)) in tiles.iter().enumerate() {
        let col = (i as u32) % cols;
        let row = (i as u32) / cols;
        let x = col * tile_size;
        let y = row * tile_size;
        imageops::overlay(&mut sheet, img, x as i64, y as i64);
        entries.push(BiomeTileEntry {
            index: i,
            col,
            row,
            x,
            y,
            w: img.width(),
            h: img.height(),
            name: name.clone(),
            role: role.clone(),
            mask: *mask,
        });
    }
    Ok((sheet, entries, cols, rows))
}

#[allow(clippy::too_many_arguments)]
pub fn make_biome_atlas_json(
    name: &str,
    sheet_filename: &str,
    sheet_size: (u32, u32),
    tile_size: u32,
    cols: u32,
    rows: u32,
    autotile_layout: &str,
    edge_style: &str,
    palette: &[String],
    tiles: &[BiomeTileEntry],
) -> Value {
    let (sw, sh) = sheet_size;
    let mut phaser_frames = serde_json::Map::new();
    let mut unity_sprites = Vec::with_capacity(tiles.len());
    for t in tiles {
        phaser_frames.insert(
            t.name.clone(),
            json!({
                "frame": { "x": t.x, "y": t.y, "w": t.w, "h": t.h },
                "spriteSourceSize": { "x": 0, "y": 0, "w": t.w, "h": t.h },
                "sourceSize": { "w": t.w, "h": t.h },
                "role": t.role,
                "mask": t.mask,
            }),
        );
        unity_sprites.push(json!({
            "name": t.name,
            "role": t.role,
            "mask": t.mask,
            "rect": { "x": t.x, "y": sh.saturating_sub(t.y + t.h), "width": t.w, "height": t.h },
            "pivot": { "x": 0.5, "y": 0.5 },
        }));
    }
    json!({
        "format": "polypix64-biome",
        "name": name,
        "image": sheet_filename,
        "tile_size": tile_size,
        "cols": cols,
        "rows": rows,
        "size": { "w": sw, "h": sh },
        "autotile_layout": autotile_layout,
        "edge_style": edge_style,
        "palette": palette,
        "tiles": tiles,
        "phaser_frames": phaser_frames,
        "unity_slices": unity_sprites,
    })
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn mask_to_wangid(mask: u8, layout: &str) -> [u8; 8] {
    // Tiled wangid order: [Top, TopRight, Right, BottomRight, Bottom, BottomLeft, Left, TopLeft]
    if layout == "47" {
        let n = ((mask & 1) != 0) as u8;
        let ne = ((mask & 2) != 0) as u8;
        let e = ((mask & 4) != 0) as u8;
        let se = ((mask & 8) != 0) as u8;
        let s = ((mask & 16) != 0) as u8;
        let sw = ((mask & 32) != 0) as u8;
        let w = ((mask & 64) != 0) as u8;
        let nw = ((mask & 128) != 0) as u8;
        [n, ne, e, se, s, sw, w, nw]
    } else {
        let n = ((mask & 1) != 0) as u8;
        let e = ((mask & 2) != 0) as u8;
        let s = ((mask & 4) != 0) as u8;
        let w = ((mask & 8) != 0) as u8;
        [n, (n & e), e, (e & s), s, (s & w), w, (w & n)]
    }
}

pub fn make_tiled_tsx(
    name: &str,
    sheet_filename: &str,
    sheet_size: (u32, u32),
    tile_size: u32,
    cols: u32,
    autotile_layout: &str,
    tiles: &[BiomeTileEntry],
) -> String {
    let (sw, sh) = sheet_size;
    let esc_name = xml_escape(if name.trim().is_empty() { "biome" } else { name.trim() });
    let esc_img = xml_escape(sheet_filename);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tileset version=\"1.10\" tiledversion=\"1.10.2\" name=\"{esc_name}\" tilewidth=\"{tile_size}\" tileheight=\"{tile_size}\" tilecount=\"{}\" columns=\"{cols}\">\n <image source=\"{esc_img}\" width=\"{sw}\" height=\"{sh}\"/>\n",
        tiles.len()
    );
    for t in tiles {
        let tname = xml_escape(&t.name);
        let trole = xml_escape(&t.role);
        out.push_str(&format!(
            " <tile id=\"{}\" type=\"{trole}\">\n  <properties>\n   <property name=\"name\" value=\"{tname}\"/>\n   <property name=\"role\" value=\"{trole}\"/>\n  </properties>\n </tile>\n",
            t.index
        ));
    }
    out.push_str(" <wangsets>\n  <wangset name=\"Biome Terrain\" type=\"mixed\" tile=\"-1\">\n   <wangcolor name=\"Path\" color=\"#ff7700\" tile=\"-1\" probability=\"1\"/>\n");
    for t in tiles {
        if let Some(m) = t.mask {
            let w = mask_to_wangid(m, autotile_layout);
            out.push_str(&format!(
                "   <wangtile tileid=\"{}\" wangid=\"{},{},{},{},{},{},{},{}\"/>\n",
                t.index, w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7]
            ));
        }
    }
    out.push_str("  </wangset>\n </wangsets>\n</tileset>\n");
    out
}

pub fn make_godot_tileset_tres(
    name: &str,
    sheet_filename: &str,
    tile_size: u32,
    autotile_layout: &str,
    tiles: &[BiomeTileEntry],
) -> String {
    let clean_name = if name.trim().is_empty() { "biome" } else { name.trim() }.replace('"', "");
    let mut out = format!(
        "[gd_resource type=\"TileSet\" load_steps=3 format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://{sheet_filename}\" id=\"1_atlas\"]\n\n[sub_resource type=\"TileSetAtlasSource\" id=\"TileSetAtlasSource_1\"]\nresource_name = \"{clean_name}\"\ntexture = ExtResource(\"1_atlas\")\ntexture_region_size = Vector2i({tile_size}, {tile_size})\n"
    );
    for t in tiles {
        out.push_str(&format!("{}:{}/0 = 0\n", t.col, t.row));
        if let Some(m) = t.mask {
            out.push_str(&format!(
                "{}:{}/0/terrain_set = 0\n{}:{}/0/terrain = 0\n",
                t.col, t.row, t.col, t.row
            ));
            let is47 = autotile_layout == "47";
            let bits: &[(&str, bool)] = if is47 {
                &[
                    ("top_side", (m & 1) != 0),
                    ("top_right_corner", (m & 2) != 0),
                    ("right_side", (m & 4) != 0),
                    ("bottom_right_corner", (m & 8) != 0),
                    ("bottom_side", (m & 16) != 0),
                    ("bottom_left_corner", (m & 32) != 0),
                    ("left_side", (m & 64) != 0),
                    ("top_left_corner", (m & 128) != 0),
                ]
            } else {
                &[
                    ("top_side", (m & 1) != 0),
                    ("right_side", (m & 2) != 0),
                    ("bottom_side", (m & 4) != 0),
                    ("left_side", (m & 8) != 0),
                ]
            };
            for (bit_name, on) in bits {
                if *on {
                    out.push_str(&format!(
                        "{}:{}/0/terrains_peering_bit/{bit_name} = 0\n",
                        t.col, t.row
                    ));
                }
            }
        }
    }
    out.push_str("\n[resource]\n");
    out.push_str(&format!("tile_size = Vector2i({tile_size}, {tile_size})\n"));
    out.push_str("terrain_set_0/mode = 0\n");
    out.push_str("terrain_set_0/terrain_0/name = \"Path\"\n");
    out.push_str("terrain_set_0/terrain_0/color = Color(0.85, 0.55, 0.25, 1)\n");
    out.push_str("sources/0 = SubResource(\"TileSetAtlasSource_1\")\n");
    out
}

pub fn make_iso_tiled_tsx(
    name: &str,
    sheet_filename: &str,
    sheet_size: (u32, u32),
    tile_w: u32,
    tile_h: u32,
    full_h: u32,
    cols: u32,
    tile_count: u32,
) -> String {
    let (sw, sh) = sheet_size;
    let esc_name = xml_escape(if name.trim().is_empty() { "iso_tiles" } else { name.trim() });
    let esc_img = xml_escape(sheet_filename);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tileset version=\"1.10\" tiledversion=\"1.10.2\" name=\"{esc_name}\" tilewidth=\"{tile_w}\" tileheight=\"{full_h}\" tilecount=\"{tile_count}\" columns=\"{cols}\">\n <grid orientation=\"isometric\" width=\"{tile_w}\" height=\"{tile_h}\"/>\n"
    );
    if full_h > tile_h {
        let off_y = full_h - tile_h;
        out.push_str(&format!(" <tileoffset x=\"0\" y=\"{off_y}\"/>\n"));
    }
    out.push_str(&format!(
        " <image source=\"{esc_img}\" width=\"{sw}\" height=\"{sh}\"/>\n</tileset>\n"
    ));
    out
}

pub fn make_iso_godot_tileset_tres(
    name: &str,
    sheet_filename: &str,
    tile_w: u32,
    tile_h: u32,
    full_h: u32,
    cols: u32,
    tile_count: u32,
) -> String {
    let clean_name = if name.trim().is_empty() { "iso_tiles" } else { name.trim() }.replace('"', "");
    let mut out = format!(
        "[gd_resource type=\"TileSet\" load_steps=3 format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://{sheet_filename}\" id=\"1_atlas\"]\n\n[sub_resource type=\"TileSetAtlasSource\" id=\"TileSetAtlasSource_1\"]\nresource_name = \"{clean_name}\"\ntexture = ExtResource(\"1_atlas\")\ntexture_region_size = Vector2i({tile_w}, {full_h})\n"
    );
    let c = cols.max(1);
    for i in 0..tile_count.max(1) {
        out.push_str(&format!("{}:{}/0 = 0\n", i % c, i / c));
    }
    out.push_str("\n[resource]\n");
    out.push_str("tile_shape = 1\n");
    out.push_str("tile_layout = 5\n");
    out.push_str(&format!("tile_size = Vector2i({tile_w}, {tile_h})\n"));
    out.push_str("sources/0 = SubResource(\"TileSetAtlasSource_1\")\n");
    out
}

pub fn atlas_json(
    name: &str,
    sheet: (&str, (u32, u32)),
    rects: &[FrameRect],
    fps: u32,
    format_kind: &str,
    durations_ms: Option<&[u32]>,
    tags: &[AnimTag],
) -> Value {
    let duration = |i| FrameDelay::for_frame(fps, durations_ms, i).ms();
    let (filename, (sw, sh)) = sheet;
    if format_kind == "phaser" {
        let mut frames_obj = serde_json::Map::new();
        for r in rects {
            let dur = duration(r.index);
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
                "image": filename,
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
            "texture": filename,
            "fps": fps,
            "regions": rects.iter().map(|r| json!({
                "index": r.index,
                "region": [r.x, r.y, r.w, r.h],
                "duration": duration(r.index),
            })).collect::<Vec<_>>(),
            "tags": tags,
        });
    }
    if format_kind == "unity" {
        return json!({
            "name": name,
            "image": filename,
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
                "duration_ms": duration(r.index),
            })).collect::<Vec<_>>(),
            "clips": tags,
        });
    }
    json!({
        "name": name,
        "image": filename,
        "size": {"w": sw, "h": sh},
        "fps": fps,
        "duration_ms": FrameDelay::nominal(fps).ms(),
        "frames": rects.iter().map(|r| json!({
            "index": r.index,
            "x": r.x, "y": r.y, "w": r.w, "h": r.h,
            "duration": duration(r.index),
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
    let speed = f64::from(fps.max(1));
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
                // Godot's duration is a weight at the resource's playback speed, not milliseconds.
                let dur = f64::from(FrameDelay::for_frame(fps, durations_ms, idx).ms()) * speed / 1000.0;
                format!(
                    "{{\n\"duration\": {dur:.3},\n\"texture\": SubResource(\"AtlasTexture_{idx}\")\n}}"
                )
            })
            .collect();
        anim_blocks.push(format!(
            "{{\n\"frames\": [{}],\n\"loop\": true,\n\"name\": &{},\n\"speed\": {:.1}\n}}",
            frame_entries.join(", "),
            json!(t.name),
            speed
        ));
    }
    out.push_str(&anim_blocks.join(", "));
    out.push_str("]\n");
    out
}

fn playback_size(seq: &[(&RgbaImage, FrameDelay)], scale: u32) -> Result<(u32, u32)> {
    let (f, _) = seq.first().ok_or_else(|| anyhow::anyhow!("no frames"))?;
    let s = scale.max(1);
    Ok((f.width().checked_mul(s).ok_or_else(|| anyhow::anyhow!("scaled width too large"))?,
        f.height().checked_mul(s).ok_or_else(|| anyhow::anyhow!("scaled height too large"))?))
}

fn playback_image(f: &RgbaImage, w: u32, h: u32) -> std::borrow::Cow<'_, RgbaImage> {
    if f.dimensions() == (w, h) { std::borrow::Cow::Borrowed(f) }
    else { std::borrow::Cow::Owned(imageops::resize(f, w, h, FilterType::Nearest)) }
}

fn apng_delay(ms: u32) -> (u16, u16) {
    // fcTL stores seconds as a pair of u16s. Reduce before discarding any precision.
    let (mut gcd, mut rem) = (ms, 1000);
    while rem != 0 {
        (gcd, rem) = (rem, gcd % rem);
    }
    if let Ok(n) = u16::try_from(ms / gcd) {
        return (n, (1000 / gcd) as u16);
    }
    for denominator in [100u16, 10, 1] {
        let numerator = (u64::from(ms) * u64::from(denominator) + 500) / 1000;
        if let Ok(n) = u16::try_from(numerator) { return (n.max(1), denominator); }
    }
    (u16::MAX, 1)
}

pub fn make_apng(
    frames: &[(&RgbaImage, FrameDelay)],
    scale: u32,
    loop_anim: bool,
) -> Result<Vec<u8>> {
    let (w, h) = playback_size(frames, scale)?;
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_animated(u32::try_from(frames.len())?, if loop_anim { 0 } else { 1 })?;
        enc.set_dispose_op(png::DisposeOp::Background)?;
        let mut writer = enc.write_header()?;
        for &(f, delay) in frames {
            let (num, den) = apng_delay(delay.ms());
            writer.set_frame_delay(num, den)?;
            writer.write_image_data(playback_image(f, w, h).as_raw())?;
        }
        writer.finish()?;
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
    frames: &[(&RgbaImage, FrameDelay)],
    scale: u32,
    loop_anim: bool,
) -> Result<Vec<u8>> {
    let (w, h) = playback_size(frames, scale)?;
    if frames.len() == 1 {
        return encode_static_webp_vp8l(&playback_image(frames[0].0, w, h));
    }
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

    for &(f, delay) in frames {
        let static_w = encode_static_webp_vp8l(&playback_image(f, w, h))?;
        let Some(chunk) = extract_vp8l_chunk(&static_w) else {
            bail!("missing frame payload in WebP encoder output");
        };
        let anmf_payload_len = 16 + chunk.len() as u32;
        body.extend_from_slice(b"ANMF");
        body.extend_from_slice(&anmf_payload_len.to_le_bytes());
        body.extend_from_slice(&[0u8; 6]); // x=0, y=0
        body.extend_from_slice(&wm1[0..3]);
        body.extend_from_slice(&hm1[0..3]);
        let dbytes = delay.ms().min(0x00ff_ffff).to_le_bytes();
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
    let dur = FrameDelay::nominal(fps).ms() as u16;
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

        let fdur = FrameDelay::for_frame(fps, durations_ms, idx).ms().min(u32::from(u16::MAX)) as u16;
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

#[derive(Default)]
pub struct BundleExtras<'a> {
    pub palette: Option<&'a [String]>,
    pub gif: Option<&'a [u8]>,
    pub ase: Option<&'a [u8]>,
    pub godot: Option<&'a str>,
}

pub fn make_zip_bundle(
    title: &str,
    frames: &[RgbaImage],
    sheet: &RgbaImage,
    atlas: &Value,
    extras: BundleExtras<'_>,
) -> Result<Vec<u8>> {
    let file_stem = crate::asset_paths::export_slug(title, ".tres");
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
        if let Some(pal) = extras.palette.filter(|p| !p.is_empty()) {
            zw.start_file("palette.gpl", opts)?;
            zw.write_all(export_gpl(&title.replace(['\r', '\n'], " "), pal).as_bytes())?;
        }
        if let Some(g) = extras.gif {
            zw.start_file("anim.gif", opts)?;
            zw.write_all(g)?;
        }
        if let Some(a) = extras.ase {
            zw.start_file(format!("{file_stem}.ase"), opts)?;
            zw.write_all(a)?;
        }
        if let Some(tres) = extras.godot {
            zw.start_file(format!("{file_stem}.tres"), opts)?;
            zw.write_all(tres.as_bytes())?;
        }
        zw.finish()?;
    }
    Ok(buf.into_inner())
}

fn find_tag_slice<'a>(frames: &'a [RgbaImage], tags: &[AnimTag], keys: &[&str]) -> Option<&'a [RgbaImage]> {
    for t in tags {
        let low = t.name.to_ascii_lowercase();
        if keys.iter().any(|k| low == *k || low.contains(k)) {
            let start = t.from.min(frames.len().saturating_sub(1));
            let end = t.to.min(frames.len().saturating_sub(1));
            if end >= start && !frames.is_empty() {
                return Some(&frames[start..=end]);
            }
        }
    }
    None
}

fn pick_three_poses(len: usize, pose_indices: Option<[usize; 3]>) -> [usize; 3] {
    if len <= 1 {
        return [0, 0, 0];
    }
    if let Some([a, b, c]) = pose_indices {
        return [a.min(len - 1), b.min(len - 1), c.min(len - 1)];
    }
    match len {
        2 => [1, 0, 1],
        3 => [0, 1, 2],
        _ => [1, 0, (len / 2).min(len - 1)],
    }
}

/// Exports a 3×4 RPG Maker character sheet (`$character.png`):
/// Row 0 = Down (`south`), Row 1 = Left (`west`), Row 2 = Right (`east`), Row 3 = Up (`north`),
/// Columns = `[Step L, Rest/Idle, Step R]`, each cell `cell_size × cell_size` (48 for MV/MZ, 32 for VX Ace).
pub fn make_rpgmaker_sheet(
    frames: &[RgbaImage],
    tags: &[AnimTag],
    cell_size: u32,
    pose_indices: Option<[usize; 3]>,
) -> Result<RgbaImage> {
    if frames.is_empty() {
        bail!("no frames to export for RPG Maker");
    }
    let cell = cell_size.clamp(16, 256);
    let mut sheet = RgbaImage::new(cell * 3, cell * 4);

    let down_slice = find_tag_slice(frames, tags, &["south", "down", "front"]);
    let left_slice = find_tag_slice(frames, tags, &["west", "left"]);
    let right_slice = find_tag_slice(frames, tags, &["east", "right"]);
    let up_slice = find_tag_slice(frames, tags, &["north", "up", "back"]);

    let rows: [(&[RgbaImage], bool); 4] = [
        (down_slice.unwrap_or(frames), false),
        if let Some(ls) = left_slice {
            (ls, false)
        } else if let Some(rs) = right_slice {
            (rs, true)
        } else {
            (frames, true)
        },
        (right_slice.unwrap_or(frames), false),
        (up_slice.unwrap_or_else(|| down_slice.unwrap_or(frames)), false),
    ];

    for (row_idx, (slice, mirror)) in rows.iter().enumerate() {
        let poses = pick_three_poses(slice.len(), pose_indices);
        for (col_idx, &pidx) in poses.iter().enumerate() {
            let mut src = slice[pidx].clone();
            if *mirror {
                src = imageops::flip_horizontal(&src);
            }
            let (sw, sh) = src.dimensions();
            if sw > cell || sh > cell {
                let sc = (cell as f32 / sw.max(1) as f32).min(cell as f32 / sh.max(1) as f32);
                let nw = ((sw as f32 * sc).round() as u32).max(1);
                let nh = ((sh as f32 * sc).round() as u32).max(1);
                src = imageops::resize(&src, nw, nh, FilterType::Nearest);
            }
            let fitted = pipeline::fit_canvas(&src, cell, cell, "bottom_center");
            let ox = (col_idx as u32 * cell) as i64;
            let oy = (row_idx as u32 * cell) as i64;
            imageops::overlay(&mut sheet, &fitted, ox, oy);
        }
    }
    Ok(sheet)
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
        let atlas = atlas_json("knight", ("sheet.png", sheet.dimensions()), &rects, 10, "phaser", None, &[]);
        assert_eq!(atlas["meta"]["app"], "PolyPix64");

        let ase = make_aseprite(&frames, 10, Some(&["#ff0000".into(), "#00ff00".into()]), "Layer 1", None, &[]).unwrap();
        assert_eq!(&ase[4..6], &0xA5E0u16.to_le_bytes());

        let seq = pipeline::playback_frames(&frames, 10, None, false);
        let apng = make_apng(&seq, 1, true).unwrap();
        assert!(apng.starts_with(b"\x89PNG"));

        let webp = make_webp(&seq, 1, true).unwrap();
        assert!(webp.starts_with(b"RIFF"));
        assert_eq!(&webp[8..12], b"WEBP");

        let zip_bytes = make_zip_bundle("knight", &frames, &sheet, &atlas, BundleExtras { ase: Some(&ase), ..Default::default() }).unwrap();
        assert!(zip_bytes.starts_with(b"PK"));
    }

    #[test]
    fn apng_reduces_long_holds_before_losing_precision() {
        let img = RgbaImage::from_pixel(2, 2, Rgba([80, 20, 40, 255]));
        let frames = [img.clone(), img];
        let seq = pipeline::playback_frames(&frames, 10, Some(&[65_536, u32::MAX]), false);
        let encoded = make_apng(&seq, 1, true).unwrap();
        let mut reader = png::Decoder::new(Cursor::new(encoded)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size()];
        for expected in [(8192, 125), (u16::MAX, 1)] {
            reader.next_frame(&mut pixels).unwrap();
            let control = reader.info().frame_control.unwrap();
            assert_eq!((control.delay_num, control.delay_den), expected);
        }
    }

    #[test]
    fn godot_duration_weights_include_the_fps_floor() {
        let rects = [FrameRect { index: 0, x: 0, y: 0, w: 1, h: 1 }];
        // At speed 100 a frame weight of 2, not 1, plays the minimum 20 ms.
        let tres = make_godot_tres("hero", "sheet.png", &rects, 100, None, &[]);
        assert!(tres.contains("\"speed\": 100.0"));
        assert!(tres.contains("\"duration\": 2.000"), "{tres}");
    }

    #[test]
    fn godot_animation_names_are_quoted_as_data() {
        let rects = [FrameRect { index: 0, x: 0, y: 0, w: 1, h: 1 }];
        let title = "月の\\walk\"v2\"\nnext";
        let tres = make_godot_tres(title, "sheet.png", &rects, 10, None, &[]);
        assert!(tres.contains(r#""name": &"月の\\walk\"v2\"\nnext""#), "{tres}");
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

        let phaser = atlas_json("hero", ("sheet.png", sheet.dimensions()), &rects, 10, "phaser", Some(&durs), &tags);
        assert_eq!(phaser["meta"]["frameTags"].as_array().unwrap().len(), 2);
        assert_eq!(phaser["frames"]["hero_01.png"]["duration"], 250);

        let unity = atlas_json("hero", ("sheet.png", sheet.dimensions()), &rects, 10, "unity", Some(&durs), &tags);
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

    #[test]
    fn biome_pack_json_tiled_tsx_and_godot_tileset() {
        let tile_g = RgbaImage::from_pixel(32, 32, Rgba([70, 160, 70, 255]));
        let tile_p = RgbaImage::from_pixel(32, 32, Rgba([140, 100, 60, 255]));
        let tile_prop = RgbaImage::from_pixel(32, 32, Rgba([220, 200, 60, 255]));
        let input = vec![
            ("ground_base".into(), "ground_base".into(), None, tile_g.clone()),
            ("ground_var_1".into(), "ground_variant".into(), None, tile_g),
            ("path_mask_5".into(), "autotile_transition".into(), Some(5u8), tile_p),
            ("prop_1".into(), "scatter_prop".into(), None, tile_prop),
        ];
        let (sheet, entries, cols, rows) = pack_biome_sheet(&input, 32, 2, false).unwrap();
        assert_eq!(sheet.dimensions(), (64, 64));
        assert_eq!((cols, rows), (2, 2));
        assert_eq!(entries.len(), 4);

        let pal = vec!["#46a046".into(), "#8c643c".into()];
        let atlas = make_biome_atlas_json(
            "meadow",
            "tileset.png",
            sheet.dimensions(),
            32,
            cols,
            rows,
            "16",
            "flat_blend",
            &pal,
            &entries,
        );
        assert_eq!(atlas["format"], "polypix64-biome");
        assert_eq!(atlas["tiles"].as_array().unwrap().len(), 4);
        assert_eq!(atlas["unity_slices"].as_array().unwrap().len(), 4);

        let tsx = make_tiled_tsx("meadow", "tileset.png", sheet.dimensions(), 32, cols, "16", &entries);
        assert!(tsx.contains("<wangsets>"));
        assert!(tsx.contains("wangtile tileid=\"2\""));

        let tres = make_godot_tileset_tres("meadow", "tileset.png", 32, "16", &entries);
        assert!(tres.contains("[gd_resource type=\"TileSet\""));
        assert!(tres.contains("terrains_peering_bit/top_side = 0"));
        assert!(tres.contains("terrains_peering_bit/bottom_side = 0"));
    }

    #[test]
    fn rpgmaker_exporter_produces_mv_and_vxace_grids() {
        let frames: Vec<RgbaImage> = (0..16)
            .map(|i| RgbaImage::from_pixel(32, 32, Rgba([(i * 15) as u8, 120, 200, 255])))
            .collect();
        let tags = vec![
            AnimTag { name: "south".into(), from: 0, to: 3, direction: "forward".into() },
            AnimTag { name: "east".into(), from: 4, to: 7, direction: "forward".into() },
            AnimTag { name: "north".into(), from: 8, to: 11, direction: "forward".into() },
            AnimTag { name: "west".into(), from: 12, to: 15, direction: "forward".into() },
        ];
        let mv = make_rpgmaker_sheet(&frames, &tags, 48, None).unwrap();
        assert_eq!(mv.dimensions(), (144, 192));
        let vx = make_rpgmaker_sheet(&frames, &tags, 32, Some([0, 1, 2])).unwrap();
        assert_eq!(vx.dimensions(), (96, 128));
        // Row 0 col 0 should match tag "south" frame 0 when pose_indices=[0,1,2]
        assert_eq!(vx.get_pixel(16, 16).0, [0, 120, 200, 255]);
        // Row 3 col 0 should match tag "north" frame 8
        assert_eq!(vx.get_pixel(16, 3 * 32 + 16).0, [120, 120, 200, 255]);
    }

    #[test]
    fn iso_tiled_tsx_and_godot_tileset_emit_diamond_metadata() {
        let tsx = make_iso_tiled_tsx("moss_iso", "tile.png", (64, 48), 64, 32, 48, 1, 1);
        assert!(tsx.contains("<grid orientation=\"isometric\" width=\"64\" height=\"32\"/>"));
        assert!(tsx.contains("<tileoffset x=\"0\" y=\"16\"/>"));
        let tres = make_iso_godot_tileset_tres("moss_iso", "tile.png", 64, 32, 48, 1, 1);
        assert!(tres.contains("tile_shape = 1"));
        assert!(tres.contains("tile_size = Vector2i(64, 32)"));
        assert!(tres.contains("texture_region_size = Vector2i(64, 48)"));
    }
}
