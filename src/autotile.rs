use anyhow::{bail, Result};
use image::{Rgba, RgbaImage};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutotileLayout {
    Cardinal16,
    Blob47,
}

impl AutotileLayout {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "16" | "cardinal" | "cardinal16" => Ok(Self::Cardinal16),
            "47" | "blob" | "blob47" => Ok(Self::Blob47),
            other => bail!("unknown autotile layout '{other}' (expected '16' or '47')"),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cardinal16 => "16",
            Self::Blob47 => "47",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainEdgeMode {
    FlatBlend,
    RaisedLedge,
}

impl TerrainEdgeMode {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "flat" | "flat_blend" | "flatblend" => Ok(Self::FlatBlend),
            "raised" | "raised_ledge" | "raisedledge" | "ledge" | "wall" => Ok(Self::RaisedLedge),
            other => bail!("unknown terrain edge style '{other}' (expected 'flat_blend' or 'raised_ledge')"),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::FlatBlend => "flat_blend",
            Self::RaisedLedge => "raised_ledge",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AutotileSlot {
    pub index: usize,
    pub col: u32,
    pub row: u32,
    pub mask: u8,
}

pub struct AutotileResult {
    pub sheet: RgbaImage,
    pub preview: RgbaImage,
    pub tile_size: u32,
    pub layout: &'static str,
    pub edge_style: &'static str,
    pub cols: u32,
    pub rows: u32,
    pub tile_count: usize,
    pub mask_map: Vec<AutotileSlot>,
}

/// 4-bit cardinal bits: N=1, E=2, S=4, W=8.
pub fn canonical_16_masks() -> Vec<u8> {
    (0u8..16).collect()
}

/// 8-bit Blob bits: N=1, NE=2, E=4, SE=8, S=16, SW=32, W=64, NW=128.
/// A diagonal bit is valid only when both adjacent cardinals are set.
pub fn canonical_47_masks() -> Vec<u8> {
    (0u16..256)
        .filter_map(|m| {
            let mask = m as u8;
            if mask == normalize_blob_mask(mask) {
                Some(mask)
            } else {
                None
            }
        })
        .collect()
}

/// Clears diagonal bits whose adjacent cardinal bits are not both present.
pub fn normalize_blob_mask(mask: u8) -> u8 {
    let n = (mask & 1) != 0;
    let e = (mask & 4) != 0;
    let s = (mask & 16) != 0;
    let w = (mask & 64) != 0;
    let mut out = mask & (1 | 4 | 16 | 64);
    if n && e && (mask & 2) != 0 {
        out |= 2;
    }
    if e && s && (mask & 8) != 0 {
        out |= 8;
    }
    if s && w && (mask & 32) != 0 {
        out |= 32;
    }
    if w && n && (mask & 128) != 0 {
        out |= 128;
    }
    out
}

pub fn parse_bg_color(bg: &str, base: &RgbaImage) -> Rgba<u8> {
    let trimmed = bg.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("transparent") {
        return Rgba([0, 0, 0, 0]);
    }
    if let Some(hex) = trimmed.strip_prefix('#') {
        if hex.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            ) {
                return Rgba([r, g, b, 255]);
            }
        }
    }
    // "ground" or any named fallback: darkened complementary earth/slate tone derived from base.
    let (mut sr, mut sg, mut sb, mut cnt) = (0u64, 0u64, 0u64, 0u64);
    for p in base.pixels() {
        if p[3] > 0 {
            sr += p[0] as u64;
            sg += p[1] as u64;
            sb += p[2] as u64;
            cnt += 1;
        }
    }
    if cnt == 0 {
        return Rgba([28, 32, 42, 255]);
    }
    let avg_r = (sr / cnt) as f32;
    let avg_g = (sg / cnt) as f32;
    let avg_b = (sb / cnt) as f32;
    Rgba([
        (avg_r * 0.32).clamp(16.0, 96.0) as u8,
        (avg_g * 0.30).clamp(16.0, 96.0) as u8,
        (avg_b * 0.36).clamp(20.0, 110.0) as u8,
        255,
    ])
}

fn shift_color(c: Rgba<u8>, factor: f32) -> Rgba<u8> {
    Rgba([
        (c[0] as f32 * factor).clamp(0.0, 255.0) as u8,
        (c[1] as f32 * factor).clamp(0.0, 255.0) as u8,
        (c[2] as f32 * factor).clamp(0.0, 255.0) as u8,
        255,
    ])
}

fn derive_outline_color(base: &RgbaImage) -> Rgba<u8> {
    let mut darkest = Rgba([24, 24, 30, 255]);
    let mut best_lum = f32::MAX;
    for p in base.pixels() {
        if p[3] > 128 {
            let lum = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            if lum < best_lum {
                best_lum = lum;
                darkest = *p;
            }
        }
    }
    Rgba([
        (darkest[0] as f32 * 0.45).clamp(8.0, 64.0) as u8,
        (darkest[1] as f32 * 0.45).clamp(8.0, 64.0) as u8,
        (darkest[2] as f32 * 0.50).clamp(10.0, 72.0) as u8,
        255,
    ])
}

fn bayer4_threshold(x: u32, y: u32) -> f32 {
    const M: [[u8; 4]; 4] = [
        [0, 8, 2, 10],
        [12, 4, 14, 6],
        [3, 11, 1, 9],
        [15, 7, 13, 5],
    ];
    (M[(y & 3) as usize][(x & 3) as usize] as f32 + 0.5) / 16.0
}

fn organic_jitter(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 255) as f32 / 255.0
}

fn render_tile(
    base: &RgbaImage,
    underlay: Option<&RgbaImage>,
    layout: AutotileLayout,
    edge_mode: TerrainEdgeMode,
    raw_mask: u8,
    bg: Rgba<u8>,
    outline: Rgba<u8>,
) -> RgbaImage {
    let w = base.width();
    let h = base.height();
    let mut out = RgbaImage::from_fn(w, h, |x, y| {
        if let Some(u) = underlay {
            *u.get_pixel(x % u.width(), y % u.height())
        } else {
            bg
        }
    });

    let (n, ne, e, se, s, sw, w_dir, nw) = match layout {
        AutotileLayout::Cardinal16 => (
            (raw_mask & 1) != 0,
            true,
            (raw_mask & 2) != 0,
            true,
            (raw_mask & 4) != 0,
            true,
            (raw_mask & 8) != 0,
            true,
        ),
        AutotileLayout::Blob47 => {
            let m = normalize_blob_mask(raw_mask);
            (
                (m & 1) != 0,
                (m & 2) != 0,
                (m & 4) != 0,
                (m & 8) != 0,
                (m & 16) != 0,
                (m & 32) != 0,
                (m & 64) != 0,
                (m & 128) != 0,
            )
        }
    };

    if edge_mode == TerrainEdgeMode::FlatBlend {
        let blend_w = (w.min(h) / 4).max(3);
        for y in 0..h {
            for x in 0..w {
                let dx_left = x;
                let dx_right = w - 1 - x;
                let dy_top = y;
                let dy_bottom = h - 1 - y;

                let mut min_d = u32::MAX;
                if !n {
                    min_d = min_d.min(dy_top);
                }
                if !s {
                    min_d = min_d.min(dy_bottom);
                }
                if !w_dir {
                    min_d = min_d.min(dx_left);
                }
                if !e {
                    min_d = min_d.min(dx_right);
                }
                if !n && !w_dir {
                    min_d = min_d.min((dx_left + dy_top) / 2);
                }
                if !n && !e {
                    min_d = min_d.min((dx_right + dy_top) / 2);
                }
                if !s && !e {
                    min_d = min_d.min((dx_right + dy_bottom) / 2);
                }
                if !s && !w_dir {
                    min_d = min_d.min((dx_left + dy_bottom) / 2);
                }
                if n && w_dir && !nw {
                    min_d = min_d.min((dx_left + dy_top) / 2);
                }
                if n && e && !ne {
                    min_d = min_d.min((dx_right + dy_top) / 2);
                }
                if s && e && !se {
                    min_d = min_d.min((dx_right + dy_bottom) / 2);
                }
                if s && w_dir && !sw {
                    min_d = min_d.min((dx_left + dy_bottom) / 2);
                }

                if min_d >= blend_w {
                    out.put_pixel(x, y, *base.get_pixel(x, y));
                } else if min_d > 0 {
                    let keep_prob = min_d as f32 / blend_w as f32;
                    let thresh = 0.65 * bayer4_threshold(x, y) + 0.35 * organic_jitter(x, y);
                    if keep_prob > thresh {
                        out.put_pixel(x, y, *base.get_pixel(x, y));
                    }
                }
            }
        }
        return out;
    }

    let edge = (w.min(h) / 10).max(2);
    let corner_r = (w.min(h) / 6).max(3);
    let inner_r = (w.min(h) / 5).max(3);

    for y in 0..h {
        for x in 0..w {
            let dx_left = x;
            let dx_right = w - 1 - x;
            let dy_top = y;
            let dy_bottom = h - 1 - y;

            // Outer corner rounding when both adjacent cardinals are absent.
            let cut_nw = !n && !w_dir && (dx_left + dy_top) < corner_r;
            let cut_ne = !n && !e && (dx_right + dy_top) < corner_r;
            let cut_se = !s && !e && (dx_right + dy_bottom) < corner_r;
            let cut_sw = !s && !w_dir && (dx_left + dy_bottom) < corner_r;

            // Inner corner carving in Blob47 when both cardinals exist but diagonal is absent.
            let inner_nw = n && w_dir && !nw && (dx_left + dy_top) < inner_r;
            let inner_ne = n && e && !ne && (dx_right + dy_top) < inner_r;
            let inner_se = s && e && !se && (dx_right + dy_bottom) < inner_r;
            let inner_sw = s && w_dir && !sw && (dx_left + dy_bottom) < inner_r;

            if cut_nw || cut_ne || cut_se || cut_sw || inner_nw || inner_ne || inner_se || inner_sw
            {
                continue;
            }

            let src = *base.get_pixel(x, y);

            // Outer 1px outline along exposed cardinal edges or carved corners.
            let on_outer_edge = (!n && dy_top == 0)
                || (!s && dy_bottom == 0)
                || (!w_dir && dx_left == 0)
                || (!e && dx_right == 0);

            let on_outer_corner_rim = (!n && !w_dir && (dx_left + dy_top) == corner_r)
                || (!n && !e && (dx_right + dy_top) == corner_r)
                || (!s && !e && (dx_right + dy_bottom) == corner_r)
                || (!s && !w_dir && (dx_left + dy_bottom) == corner_r);

            let on_inner_corner_rim = (n && w_dir && !nw && (dx_left + dy_top) == inner_r)
                || (n && e && !ne && (dx_right + dy_top) == inner_r)
                || (s && e && !se && (dx_right + dy_bottom) == inner_r)
                || (s && w_dir && !sw && (dx_left + dy_bottom) == inner_r);

            if on_outer_edge || on_outer_corner_rim || on_inner_corner_rim {
                out.put_pixel(x, y, outline);
                continue;
            }

            // Palette-aware bevel inside exposed edges: highlight on N/W, shadow on S/E.
            let hi_bevel = (!n && dy_top > 0 && dy_top < edge)
                || (!w_dir && dx_left > 0 && dx_left < edge)
                || (s && e && !se && (dx_right + dy_bottom) == inner_r + 1);
            let lo_bevel = (!s && dy_bottom > 0 && dy_bottom < edge)
                || (!e && dx_right > 0 && dx_right < edge)
                || (n && w_dir && !nw && (dx_left + dy_top) == inner_r + 1);

            let px = if hi_bevel && !lo_bevel {
                shift_color(src, 1.24)
            } else if lo_bevel && !hi_bevel {
                shift_color(src, 0.72)
            } else {
                src
            };
            out.put_pixel(x, y, px);
        }
    }

    out
}

/// Builds a 9×7 sample terrain mini-map demonstrating outer corners, inner corners,
/// bridges, isolated pillars, and solid interiors.
fn build_minimap_preview(
    tiles: &[(u8, RgbaImage)],
    underlay: Option<&RgbaImage>,
    layout: AutotileLayout,
    tile_w: u32,
    tile_h: u32,
    bg: Rgba<u8>,
) -> RgbaImage {
    #[rustfmt::skip]
    const GRID: [[u8; 9]; 7] = [
        [0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 1, 1, 1, 0, 1, 1, 1, 0],
        [0, 1, 1, 1, 1, 1, 0, 1, 0],
        [0, 1, 1, 0, 0, 1, 1, 1, 0],
        [0, 1, 0, 0, 1, 1, 1, 0, 0],
        [0, 0, 0, 1, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0],
    ];

    let map_w = 9u32;
    let map_h = 7u32;
    let mut preview = RgbaImage::from_fn(map_w * tile_w, map_h * tile_h, |x, y| {
        if let Some(u) = underlay {
            *u.get_pixel(x % u.width(), y % u.height())
        } else {
            bg
        }
    });

    let at = |gx: i32, gy: i32| -> bool {
        if gx < 0 || gy < 0 || gx >= map_w as i32 || gy >= map_h as i32 {
            false
        } else {
            GRID[gy as usize][gx as usize] == 1
        }
    };

    for gy in 0..map_h as i32 {
        for gx in 0..map_w as i32 {
            if !at(gx, gy) {
                continue;
            }
            let mask = match layout {
                AutotileLayout::Cardinal16 => {
                    let mut m = 0u8;
                    if at(gx, gy - 1) {
                        m |= 1;
                    }
                    if at(gx + 1, gy) {
                        m |= 2;
                    }
                    if at(gx, gy + 1) {
                        m |= 4;
                    }
                    if at(gx - 1, gy) {
                        m |= 8;
                    }
                    m
                }
                AutotileLayout::Blob47 => {
                    let mut m = 0u8;
                    if at(gx, gy - 1) {
                        m |= 1;
                    }
                    if at(gx + 1, gy - 1) {
                        m |= 2;
                    }
                    if at(gx + 1, gy) {
                        m |= 4;
                    }
                    if at(gx + 1, gy + 1) {
                        m |= 8;
                    }
                    if at(gx, gy + 1) {
                        m |= 16;
                    }
                    if at(gx - 1, gy + 1) {
                        m |= 32;
                    }
                    if at(gx - 1, gy) {
                        m |= 64;
                    }
                    if at(gx - 1, gy - 1) {
                        m |= 128;
                    }
                    normalize_blob_mask(m)
                }
            };

            if let Some((_, tile)) = tiles.iter().find(|(m, _)| *m == mask) {
                image::imageops::overlay(
                    &mut preview,
                    tile,
                    (gx as u32 * tile_w) as i64,
                    (gy as u32 * tile_h) as i64,
                );
            }
        }
    }

    preview
}

#[allow(dead_code)]
pub fn synthesize_autotile(
    base_tile: &RgbaImage,
    layout: AutotileLayout,
    bg_spec: &str,
) -> Result<AutotileResult> {
    synthesize_autotile_with_options(
        base_tile,
        None,
        layout,
        TerrainEdgeMode::FlatBlend,
        bg_spec,
    )
}

pub fn synthesize_autotile_with_options(
    base_tile: &RgbaImage,
    underlay: Option<&RgbaImage>,
    layout: AutotileLayout,
    edge_mode: TerrainEdgeMode,
    bg_spec: &str,
) -> Result<AutotileResult> {
    let tile_w = base_tile.width();
    let tile_h = base_tile.height();
    if tile_w < 8 || tile_h < 8 {
        bail!("base tile must be at least 8x8 pixels");
    }

    let masks = match layout {
        AutotileLayout::Cardinal16 => canonical_16_masks(),
        AutotileLayout::Blob47 => canonical_47_masks(),
    };
    let (cols, rows) = match layout {
        AutotileLayout::Cardinal16 => (4u32, 4u32),
        AutotileLayout::Blob47 => (8u32, 6u32),
    };

    let bg = parse_bg_color(bg_spec, base_tile);
    let outline = derive_outline_color(base_tile);

    let mut sheet = RgbaImage::from_pixel(cols * tile_w, rows * tile_h, Rgba([0, 0, 0, 0]));
    let mut rendered = Vec::with_capacity(masks.len());
    let mut mask_map = Vec::with_capacity(masks.len());

    for (idx, mask) in masks.iter().copied().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let tile = render_tile(base_tile, underlay, layout, edge_mode, mask, bg, outline);
        image::imageops::overlay(
            &mut sheet,
            &tile,
            (col * tile_w) as i64,
            (row * tile_h) as i64,
        );
        rendered.push((mask, tile));
        mask_map.push(AutotileSlot {
            index: idx,
            col,
            row,
            mask,
        });
    }

    let preview = build_minimap_preview(&rendered, underlay, layout, tile_w, tile_h, bg);

    Ok(AutotileResult {
        sheet,
        preview,
        tile_size: tile_w,
        layout: layout.as_str(),
        edge_style: edge_mode.as_str(),
        cols,
        rows,
        tile_count: masks.len(),
        mask_map,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn sample_base_tile(size: u32) -> RgbaImage {
        RgbaImage::from_fn(size, size, |x, y| {
            let v = ((x + y) % 4) as u8 * 8;
            Rgba([88 + v, 148 + v, 76 + v, 255])
        })
    }

    #[test]
    fn canonical_mask_counts_and_lookup() {
        let m16 = canonical_16_masks();
        assert_eq!(m16.len(), 16);
        assert_eq!(m16.iter().collect::<HashSet<_>>().len(), 16);

        let m47 = canonical_47_masks();
        assert_eq!(m47.len(), 47);
        let set47: HashSet<u8> = m47.iter().copied().collect();
        assert_eq!(set47.len(), 47);

        for raw in 0u16..256 {
            let norm = normalize_blob_mask(raw as u8);
            assert!(
                set47.contains(&norm),
                "normalized mask {norm} missing from canonical 47 set"
            );
        }
    }

    #[test]
    fn synthesizes_16_and_47_sheets_and_minimap() {
        let base = sample_base_tile(32);

        let res16 = synthesize_autotile(&base, AutotileLayout::Cardinal16, "transparent").unwrap();
        assert_eq!(res16.sheet.dimensions(), (128, 128));
        assert_eq!(res16.preview.dimensions(), (288, 224));
        assert_eq!(res16.tile_count, 16);
        assert_eq!(res16.mask_map.len(), 16);
        // Isolated mask 0 has rounded corners that are transparent.
        assert_eq!(res16.sheet.get_pixel(0, 0)[3], 0);
        // Center of tile 0 is opaque terrain.
        assert_eq!(res16.sheet.get_pixel(16, 16)[3], 255);

        let res47 = synthesize_autotile(&base, AutotileLayout::Blob47, "ground").unwrap();
        assert_eq!(res47.sheet.dimensions(), (256, 192));
        assert_eq!(res47.preview.dimensions(), (288, 224));
        assert_eq!(res47.tile_count, 47);
        assert_eq!(res47.mask_map.len(), 47);
        // Ground background has full alpha on isolated tile corner.
        assert_eq!(res47.sheet.get_pixel(0, 0)[3], 255);
    }

    #[test]
    fn flat_blend_vs_raised_ledge_and_underlay() {
        let grass = RgbaImage::from_pixel(32, 32, Rgba([72, 168, 76, 255]));
        let dirt = RgbaImage::from_pixel(32, 32, Rgba([140, 98, 64, 255]));

        let flat = synthesize_autotile_with_options(
            &grass,
            None,
            AutotileLayout::Cardinal16,
            TerrainEdgeMode::FlatBlend,
            "transparent",
        )
        .unwrap();
        assert_eq!(flat.edge_style, "flat_blend");
        // No semi-transparent alpha pixels (strictly 0 or 255).
        assert!(flat.sheet.pixels().all(|p| p[3] == 0 || p[3] == 255));
        // Exposed top edge of tile 0 is blended away (transparent), no dark outline border.
        assert_eq!(flat.sheet.get_pixel(16, 0)[3], 0);

        let raised = synthesize_autotile_with_options(
            &grass,
            None,
            AutotileLayout::Cardinal16,
            TerrainEdgeMode::RaisedLedge,
            "transparent",
        )
        .unwrap();
        assert_eq!(raised.edge_style, "raised_ledge");
        // Raised ledge draws dark outline at exposed top edge (16, 0).
        let outline_px = raised.sheet.get_pixel(16, 0);
        assert_eq!(outline_px[3], 255);
        assert!(outline_px[1] < 80);

        // Two-texture underlay: exposed edge of grass tile samples dirt underlay.
        let path_blend = synthesize_autotile_with_options(
            &grass,
            Some(&dirt),
            AutotileLayout::Cardinal16,
            TerrainEdgeMode::FlatBlend,
            "transparent",
        )
        .unwrap();
        assert_eq!(*path_blend.sheet.get_pixel(16, 0), Rgba([140, 98, 64, 255]));
        assert_eq!(*path_blend.sheet.get_pixel(16, 16), Rgba([72, 168, 76, 255]));
    }
}
