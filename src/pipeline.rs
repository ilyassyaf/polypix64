use anyhow::Result;
use image::imageops::{self, FilterType};
use image::{DynamicImage, Rgba, RgbaImage};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::Cursor;

pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GridInfo {
    pub cell_w: u32,
    pub cell_h: u32,
    pub ox: u32,
    pub oy: u32,
    pub cols: u32,
    pub rows: u32,
    pub reliable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeamScore {
    pub horizontal: f64,
    pub vertical: f64,
    pub total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PixelMeta {
    pub grid: GridInfo,
    pub palette: Vec<String>,
    pub width: u32,
    pub height: u32,
}

pub fn decode(bytes: &[u8]) -> Result<RgbaImage> {
    let img = image::load_from_memory(bytes)?;
    Ok(img.to_rgba8())
}

pub fn encode(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let dyn_img = DynamicImage::ImageRgba8(img.clone());
    dyn_img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)?;
    Ok(buf)
}

pub fn hex_to_rgb(h: &str) -> Rgb {
    let s = h.trim().trim_start_matches('#');
    if s.len() != 6 {
        return [0, 0, 0];
    }
    let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(0);
    let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(0);
    let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(0);
    [r, g, b]
}

pub fn rgb_to_hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

#[inline]
fn srgb_to_linear(u: f32) -> f32 {
    let x = u / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

pub fn rgb_to_oklab(rgb: [f32; 3]) -> [f32; 3] {
    let r = srgb_to_linear(rgb[0]);
    let g = srgb_to_linear(rgb[1]);
    let b = srgb_to_linear(rgb[2]);

    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).max(0.0).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).max(0.0).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).max(0.0).cbrt();

    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

#[inline]
fn rgb_dist_sq(a: Rgb, b: Rgb) -> i32 {
    let dr = a[0] as i32 - b[0] as i32;
    let dg = a[1] as i32 - b[1] as i32;
    let db = a[2] as i32 - b[2] as i32;
    dr * dr + dg * dg + db * db
}

pub fn dominant_border_color(img: &RgbaImage) -> Rgb {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return [255, 255, 255];
    }
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    let mut push = |p: Rgba<u8>| {
        if p[3] >= 128 {
            let q = [p[0] >> 2, p[1] >> 2, p[2] >> 2];
            *counts.entry(q).or_insert(0) += 1;
        }
    };
    for x in 0..w {
        push(*img.get_pixel(x, 0));
        push(*img.get_pixel(x, h - 1));
    }
    for y in 0..h {
        push(*img.get_pixel(0, y));
        push(*img.get_pixel(w - 1, y));
    }
    if let Some((best, _)) = counts.into_iter().max_by_key(|(_, c)| *c) {
        [
            best[0].saturating_mul(4).saturating_add(2),
            best[1].saturating_mul(4).saturating_add(2),
            best[2].saturating_mul(4).saturating_add(2),
        ]
    } else {
        [255, 255, 255]
    }
}

pub fn remove_enclosed_bg(
    img: &RgbaImage,
    key: Rgb,
    inner_tol: i32,
    max_frac: f32,
) -> RgbaImage {
    let mut out = img.clone();
    let (w, h) = out.dimensions();
    if w < 3 || h < 3 {
        return out;
    }
    let tol_sq = inner_tol * inner_tol;
    let total = (w as usize) * (h as usize);
    let max_area = ((total as f32) * max_frac) as usize;
    let mut visited = vec![false; total];
    let mut is_key_cand = vec![false; total];
    for y in 0..h {
        for x in 0..w {
            let p = out.get_pixel(x, y);
            let idx = (y as usize) * (w as usize) + (x as usize);
            if p[3] > 0 {
                let rgb = [p[0], p[1], p[2]];
                let mx = rgb[0].max(rgb[1]).max(rgb[2]) as i32;
                let mn = rgb[0].min(rgb[1]).min(rgb[2]) as i32;
                let sat = mx - mn;
                if rgb_dist_sq(rgb, key) <= tol_sq && sat <= 30 {
                    is_key_cand[idx] = true;
                }
            }
        }
    }

    let mut q = VecDeque::new();
    for y in 0..h as usize {
        for x in 0..w as usize {
            let idx = y * (w as usize) + x;
            if visited[idx] || !is_key_cand[idx] {
                continue;
            }
            visited[idx] = true;
            q.push_back((x, y));
            let mut comp = Vec::new();
            let mut touches_edge = false;
            while let Some((cx, cy)) = q.pop_front() {
                comp.push((cx, cy));
                if cx == 0 || cy == 0 || cx + 1 == w as usize || cy + 1 == h as usize {
                    touches_edge = true;
                }
                for (nx, ny) in [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ] {
                    if nx < w as usize && ny < h as usize {
                        let nidx = ny * (w as usize) + nx;
                        if !visited[nidx] && is_key_cand[nidx] {
                            visited[nidx] = true;
                            q.push_back((nx, ny));
                        }
                    }
                }
            }
            if !touches_edge && comp.len() >= 4 && comp.len() <= max_area {
                for (px, py) in comp {
                    out.put_pixel(px as u32, py as u32, Rgba([0, 0, 0, 0]));
                }
            }
        }
    }
    out
}

pub fn chroma_key(
    img: &RgbaImage,
    key: Option<Rgb>,
    tolerance: u32,
    erode_px: u32,
    mode: &str,
) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return img.clone();
    }
    if key.is_none() {
        let mut border_total = 0usize;
        let mut border_trans = 0usize;
        for x in 0..w {
            for y in [0, h - 1] {
                border_total += 1;
                if img.get_pixel(x, y)[3] < 128 {
                    border_trans += 1;
                }
            }
        }
        for y in 0..h {
            for x in [0, w - 1] {
                border_total += 1;
                if img.get_pixel(x, y)[3] < 128 {
                    border_trans += 1;
                }
            }
        }
        if border_trans * 2 > border_total {
            return img.clone();
        }
    }
    let key_rgb = key.unwrap_or_else(|| dominant_border_color(img));
    let tol_sq = (tolerance as i32) * (tolerance as i32);
    let mut out = img.clone();

    if mode == "global" {
        for p in out.pixels_mut() {
            if rgb_dist_sq([p[0], p[1], p[2]], key_rgb) <= tol_sq {
                *p = Rgba([0, 0, 0, 0]);
            }
        }
        return if erode_px > 0 { erode_alpha(&out, erode_px) } else { out };
    }

    let total = (w as usize) * (h as usize);
    let mut visited = vec![false; total];
    let mut q = VecDeque::new();
    let matches = |p: &Rgba<u8>| -> bool {
        p[3] < 128 || rgb_dist_sq([p[0], p[1], p[2]], key_rgb) <= tol_sq
    };

    for x in 0..w as usize {
        for y in [0usize, h as usize - 1] {
            let idx = y * (w as usize) + x;
            if !visited[idx] && matches(out.get_pixel(x as u32, y as u32)) {
                visited[idx] = true;
                q.push_back((x, y));
            }
        }
    }
    for y in 0..h as usize {
        for x in [0usize, w as usize - 1] {
            let idx = y * (w as usize) + x;
            if !visited[idx] && matches(out.get_pixel(x as u32, y as u32)) {
                visited[idx] = true;
                q.push_back((x, y));
            }
        }
    }

    while let Some((cx, cy)) = q.pop_front() {
        out.put_pixel(cx as u32, cy as u32, Rgba([0, 0, 0, 0]));
        for (nx, ny) in [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ] {
            if nx < w as usize && ny < h as usize {
                let nidx = ny * (w as usize) + nx;
                if !visited[nidx] && matches(out.get_pixel(nx as u32, ny as u32)) {
                    visited[nidx] = true;
                    q.push_back((nx, ny));
                }
            }
        }
    }

    if mode == "smart" {
        let inner_tol = (tolerance as i32).min(36);
        out = remove_enclosed_bg(&out, key_rgb, inner_tol, 0.12);
    }
    if erode_px > 0 {
        out = erode_alpha(&out, erode_px);
    }
    out
}

pub fn erode_alpha(img: &RgbaImage, px: u32) -> RgbaImage {
    let mut cur = img.clone();
    let (w, h) = cur.dimensions();
    if w < 2 || h < 2 {
        return cur;
    }
    for _ in 0..px {
        let prev = cur.clone();
        for y in 0..h {
            for x in 0..w {
                if prev.get_pixel(x, y)[3] == 0 {
                    continue;
                }
                let mut border = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
                if !border {
                    for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                        if prev.get_pixel(nx, ny)[3] == 0 {
                            border = true;
                            break;
                        }
                    }
                }
                if border {
                    cur.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                }
            }
        }
    }
    cur
}

pub fn trim(img: &RgbaImage, pad: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut any = false;
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y)[3] > 0 {
                any = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !any {
        return img.clone();
    }
    let x0 = min_x.saturating_sub(pad);
    let y0 = min_y.saturating_sub(pad);
    let x1 = (max_x + 1 + pad).min(w);
    let y1 = (max_y + 1 + pad).min(h);
    imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image()
}

pub fn detect_grid(img: &RgbaImage, target_cells: Option<u32>) -> GridInfo {
    let (w, h) = img.dimensions();
    if let Some(tc) = target_cells {
        let cell = (w.max(h) / tc.max(1)).max(1);
        return GridInfo {
            cell_w: cell,
            cell_h: cell,
            ox: 0,
            oy: 0,
            cols: (w / cell).max(1),
            rows: (h / cell).max(1),
            reliable: cell > 1,
        };
    }
    let cell = (w.max(h) / 64).max(1);
    GridInfo {
        cell_w: cell,
        cell_h: cell,
        ox: 0,
        oy: 0,
        cols: (w / cell).max(1),
        rows: (h / cell).max(1),
        reliable: cell > 1,
    }
}

pub fn snap_to_grid(img: &RgbaImage, grid: &GridInfo, method: &str) -> RgbaImage {
    let cols = grid.cols.max(1);
    let rows = grid.rows.max(1);
    match method {
        "nearest" => imageops::resize(img, cols, rows, FilterType::Nearest),
        "box" => imageops::resize(img, cols, rows, FilterType::Triangle),
        "center" => {
            let mut out = RgbaImage::new(cols, rows);
            let (w, h) = img.dimensions();
            for ry in 0..rows {
                for rx in 0..cols {
                    let sx = (grid.ox + rx * grid.cell_w + grid.cell_w / 2).min(w.saturating_sub(1));
                    let sy = (grid.oy + ry * grid.cell_h + grid.cell_h / 2).min(h.saturating_sub(1));
                    let p = *img.get_pixel(sx, sy);
                    let a = if p[3] > 127 { 255 } else { 0 };
                    out.put_pixel(rx, ry, if a == 0 { Rgba([0, 0, 0, 0]) } else { Rgba([p[0], p[1], p[2], 255]) });
                }
            }
            out
        }
        "dominant" => {
            let mut out = RgbaImage::new(cols, rows);
            let (w, h) = img.dimensions();
            for ry in 0..rows {
                for rx in 0..cols {
                    let x0 = (grid.ox + rx * grid.cell_w).min(w);
                    let y0 = (grid.oy + ry * grid.cell_h).min(h);
                    let x1 = (x0 + grid.cell_w).min(w);
                    let y1 = (y0 + grid.cell_h).min(h);
                    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
                    let mut opaque = 0usize;
                    let mut total = 0usize;
                    for y in y0..y1 {
                        for x in x0..x1 {
                            total += 1;
                            let p = img.get_pixel(x, y);
                            if p[3] > 127 {
                                opaque += 1;
                                *counts.entry([p[0] >> 2, p[1] >> 2, p[2] >> 2]).or_insert(0) += 1;
                            }
                        }
                    }
                    if total == 0 || opaque * 2 < total {
                        out.put_pixel(rx, ry, Rgba([0, 0, 0, 0]));
                    } else if let Some((best, _)) = counts.into_iter().max_by_key(|(_, c)| *c) {
                        out.put_pixel(rx, ry, Rgba([best[0] * 4 + 2, best[1] * 4 + 2, best[2] * 4 + 2, 255]));
                    }
                }
            }
            out
        }
        _ => {
            let mut out = RgbaImage::new(cols, rows);
            let (w, h) = img.dimensions();
            for ry in 0..rows {
                for rx in 0..cols {
                    let x0 = (grid.ox + rx * grid.cell_w).min(w);
                    let y0 = (grid.oy + ry * grid.cell_h).min(h);
                    let x1 = (x0 + grid.cell_w).min(w);
                    let y1 = (y0 + grid.cell_h).min(h);
                    let (mut sr, mut sg, mut sb, mut opaque, mut total) = (0u64, 0u64, 0u64, 0u64, 0u64);
                    for y in y0..y1 {
                        for x in x0..x1 {
                            total += 1;
                            let p = img.get_pixel(x, y);
                            if p[3] > 127 {
                                sr += p[0] as u64;
                                sg += p[1] as u64;
                                sb += p[2] as u64;
                                opaque += 1;
                            }
                        }
                    }
                    if total == 0 || opaque * 2 < total {
                        out.put_pixel(rx, ry, Rgba([0, 0, 0, 0]));
                    } else {
                        out.put_pixel(
                            rx,
                            ry,
                            Rgba([(sr / opaque) as u8, (sg / opaque) as u8, (sb / opaque) as u8, 255]),
                        );
                    }
                }
            }
            out
        }
    }
}

pub fn opaque_pixels(img: &RgbaImage) -> Vec<Rgb> {
    img.pixels()
        .filter(|p| p[3] > 127)
        .map(|p| [p[0], p[1], p[2]])
        .collect()
}

pub fn kmeans_palette(pixels: &[Rgb], k: usize, iters: usize, seed: u64, color_space: &str) -> Vec<Rgb> {
    if pixels.is_empty() || k == 0 {
        return vec![];
    }
    let k = k.min(pixels.len());
    let use_oklab = color_space == "oklab";
    let to_feat = |rgb: Rgb| -> [f32; 3] {
        if use_oklab {
            rgb_to_oklab([rgb[0] as f32, rgb[1] as f32, rgb[2] as f32])
        } else {
            [rgb[0] as f32, rgb[1] as f32, rgb[2] as f32]
        }
    };
    let sample_step = (pixels.len() / 2048).max(1);
    let sample_rgb: Vec<Rgb> = pixels.iter().step_by(sample_step).copied().collect();
    let sample: Vec<[f32; 3]> = sample_rgb.iter().map(|&p| to_feat(p)).collect();

    let mut rng = StdRng::seed_from_u64(seed);
    let mut centers = Vec::with_capacity(k);
    centers.push(sample[rng.gen_range(0..sample.len())]);
    let mut d2 = vec![f32::MAX; sample.len()];

    for _ in 1..k {
        let last = *centers.last().unwrap();
        let mut sum = 0.0f64;
        for (i, s) in sample.iter().enumerate() {
            let dist = (s[0] - last[0]).powi(2) + (s[1] - last[1]).powi(2) + (s[2] - last[2]).powi(2);
            if dist < d2[i] {
                d2[i] = dist;
            }
            sum += d2[i] as f64;
        }
        if sum <= 0.0 {
            centers.push(sample[rng.gen_range(0..sample.len())]);
            continue;
        }
        let target = rng.gen::<f64>() * sum;
        let mut acc = 0.0;
        let mut picked = sample[0];
        for (i, &w) in d2.iter().enumerate() {
            acc += w as f64;
            if acc >= target {
                picked = sample[i];
                break;
            }
        }
        centers.push(picked);
    }

    let mut assigns = vec![0usize; sample.len()];
    for _ in 0..iters {
        for (i, s) in sample.iter().enumerate() {
            let mut best = 0;
            let mut best_d = f32::MAX;
            for (ci, c) in centers.iter().enumerate() {
                let d = (s[0] - c[0]).powi(2) + (s[1] - c[1]).powi(2) + (s[2] - c[2]).powi(2);
                if d < best_d {
                    best_d = d;
                    best = ci;
                }
            }
            assigns[i] = best;
        }
        let mut sums = vec![[0.0f64; 3]; k];
        let mut cnts = vec![0usize; k];
        for (i, &ci) in assigns.iter().enumerate() {
            sums[ci][0] += sample[i][0] as f64;
            sums[ci][1] += sample[i][1] as f64;
            sums[ci][2] += sample[i][2] as f64;
            cnts[ci] += 1;
        }
        for ci in 0..k {
            if cnts[ci] > 0 {
                let c = cnts[ci] as f64;
                centers[ci] = [
                    (sums[ci][0] / c) as f32,
                    (sums[ci][1] / c) as f32,
                    (sums[ci][2] / c) as f32,
                ];
            }
        }
    }

    // Snap each center back to nearest actual sample RGB so colours stay crisp
    let mut out = Vec::with_capacity(k);
    for c in centers {
        let mut best_rgb = sample_rgb[0];
        let mut best_d = f32::MAX;
        for (i, s) in sample.iter().enumerate() {
            let d = (s[0] - c[0]).powi(2) + (s[1] - c[1]).powi(2) + (s[2] - c[2]).powi(2);
            if d < best_d {
                best_d = d;
                best_rgb = sample_rgb[i];
            }
        }
        if !out.contains(&best_rgb) {
            out.push(best_rgb);
        }
    }
    out
}

fn nearest_palette_idx(rgb: [f32; 3], pal_rgb: &[Rgb], pal_feat: &[[f32; 3]], use_oklab: bool) -> usize {
    let f = if use_oklab {
        rgb_to_oklab([rgb[0].clamp(0.0, 255.0), rgb[1].clamp(0.0, 255.0), rgb[2].clamp(0.0, 255.0)])
    } else {
        rgb
    };
    let mut best = 0;
    let mut best_d = f32::MAX;
    for (i, pf) in pal_feat.iter().enumerate() {
        let d = (f[0] - pf[0]).powi(2) + (f[1] - pf[1]).powi(2) + (f[2] - pf[2]).powi(2);
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    let _ = pal_rgb;
    best
}

pub fn quantize(
    img: &RgbaImage,
    colors: usize,
    palette: Option<&[String]>,
    color_space: &str,
    dither_method: &str,
    dither_strength: f32,
) -> (RgbaImage, Vec<String>) {
    let (w, h) = img.dimensions();
    let pal_rgb: Vec<Rgb> = if let Some(p) = palette.filter(|p| !p.is_empty()) {
        p.iter().map(|hx| hex_to_rgb(hx)).collect()
    } else {
        let px = opaque_pixels(img);
        if px.is_empty() {
            return (img.clone(), vec![]);
        }
        kmeans_palette(&px, colors.max(2), 18, 7, color_space)
    };
    if pal_rgb.is_empty() {
        return (img.clone(), vec![]);
    }

    let use_oklab = color_space == "oklab";
    let pal_feat: Vec<[f32; 3]> = pal_rgb
        .iter()
        .map(|&c| {
            if use_oklab {
                rgb_to_oklab([c[0] as f32, c[1] as f32, c[2] as f32])
            } else {
                [c[0] as f32, c[1] as f32, c[2] as f32]
            }
        })
        .collect();

    let mut out = RgbaImage::new(w, h);
    let strength = dither_strength.clamp(0.0, 2.0);

    match dither_method {
        "bayer2" | "bayer4" | "bayer8" => {
            let (n, mat): (usize, &[f32]) = match dither_method {
                "bayer2" => (2, &[0.0, 2.0, 3.0, 1.0]),
                "bayer8" => (
                    8,
                    &[
                        0.0, 32.0, 8.0, 40.0, 2.0, 34.0, 10.0, 42.0,
                        48.0, 16.0, 56.0, 24.0, 50.0, 18.0, 58.0, 26.0,
                        12.0, 44.0, 4.0, 36.0, 14.0, 46.0, 6.0, 38.0,
                        60.0, 28.0, 52.0, 20.0, 62.0, 30.0, 54.0, 22.0,
                        3.0, 35.0, 11.0, 43.0, 1.0, 33.0, 9.0, 41.0,
                        51.0, 19.0, 59.0, 27.0, 49.0, 17.0, 57.0, 25.0,
                        15.0, 47.0, 7.0, 39.0, 13.0, 45.0, 5.0, 37.0,
                        63.0, 31.0, 55.0, 23.0, 61.0, 29.0, 53.0, 21.0,
                    ],
                ),
                _ => (
                    4,
                    &[
                        0.0, 8.0, 2.0, 10.0,
                        12.0, 4.0, 14.0, 6.0,
                        3.0, 11.0, 1.0, 9.0,
                        15.0, 7.0, 13.0, 5.0,
                    ],
                ),
            };
            let denom = (n * n) as f32;
            let amp = 32.0 * strength;
            for y in 0..h {
                for x in 0..w {
                    let p = img.get_pixel(x, y);
                    if p[3] <= 127 {
                        continue;
                    }
                    let b = mat[((y as usize) % n) * n + ((x as usize) % n)] / denom - 0.5;
                    let adj = [
                        (p[0] as f32 + b * amp).clamp(0.0, 255.0),
                        (p[1] as f32 + b * amp).clamp(0.0, 255.0),
                        (p[2] as f32 + b * amp).clamp(0.0, 255.0),
                    ];
                    let ci = nearest_palette_idx(adj, &pal_rgb, &pal_feat, use_oklab);
                    let c = pal_rgb[ci];
                    out.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
                }
            }
        }
        "floyd" | "atkinson" => {
            let mut buf: Vec<[f32; 3]> = img
                .pixels()
                .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
                .collect();
            let is_floyd = dither_method == "floyd";
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let idx = y * (w as usize) + x;
                    if img.get_pixel(x as u32, y as u32)[3] <= 127 {
                        continue;
                    }
                    let old = buf[idx];
                    let ci = nearest_palette_idx(old, &pal_rgb, &pal_feat, use_oklab);
                    let c = pal_rgb[ci];
                    out.put_pixel(x as u32, y as u32, Rgba([c[0], c[1], c[2], 255]));
                    let err = [
                        (old[0] - c[0] as f32) * strength,
                        (old[1] - c[1] as f32) * strength,
                        (old[2] - c[2] as f32) * strength,
                    ];
                    let taps: &[(isize, isize, f32)] = if is_floyd {
                        &[(1, 0, 7.0 / 16.0), (-1, 1, 3.0 / 16.0), (0, 1, 5.0 / 16.0), (1, 1, 1.0 / 16.0)]
                    } else {
                        &[(1, 0, 1.0 / 8.0), (2, 0, 1.0 / 8.0), (-1, 1, 1.0 / 8.0), (0, 1, 1.0 / 8.0), (1, 1, 1.0 / 8.0), (0, 2, 1.0 / 8.0)]
                    };
                    for &(dx, dy, wt) in taps {
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        if nx >= 0 && nx < w as isize && ny >= 0 && ny < h as isize {
                            let nidx = (ny as usize) * (w as usize) + (nx as usize);
                            if img.get_pixel(nx as u32, ny as u32)[3] > 127 {
                                buf[nidx][0] = (buf[nidx][0] + err[0] * wt).clamp(0.0, 255.0);
                                buf[nidx][1] = (buf[nidx][1] + err[1] * wt).clamp(0.0, 255.0);
                                buf[nidx][2] = (buf[nidx][2] + err[2] * wt).clamp(0.0, 255.0);
                            }
                        }
                    }
                }
            }
        }
        _ => {
            for y in 0..h {
                for x in 0..w {
                    let p = img.get_pixel(x, y);
                    if p[3] <= 127 {
                        continue;
                    }
                    let ci = nearest_palette_idx([p[0] as f32, p[1] as f32, p[2] as f32], &pal_rgb, &pal_feat, use_oklab);
                    let c = pal_rgb[ci];
                    out.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
                }
            }
        }
    }

    let hex_pal: Vec<String> = pal_rgb.iter().map(|&c| rgb_to_hex(c)).collect();
    (out, hex_pal)
}

pub fn majority_filter(img: &RgbaImage, passes: u32) -> RgbaImage {
    let mut cur = img.clone();
    let (w, h) = cur.dimensions();
    if w < 3 || h < 3 {
        return cur;
    }
    for _ in 0..passes {
        let prev = cur.clone();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                if prev.get_pixel(x, y)[3] == 0 {
                    continue;
                }
                let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let p = prev.get_pixel((x as i32 + dx) as u32, (y as i32 + dy) as u32);
                        if p[3] > 127 {
                            *counts.entry([p[0], p[1], p[2]]).or_insert(0) += 1;
                        }
                    }
                }
                if let Some((best, cnt)) = counts.into_iter().max_by_key(|(_, c)| *c) {
                    if cnt >= 5 {
                        cur.put_pixel(x, y, Rgba([best[0], best[1], best[2], 255]));
                    }
                }
            }
        }
    }
    cur
}

pub fn components(mask: &[bool], w: usize, h: usize) -> Vec<Vec<(usize, usize)>> {
    let mut visited = vec![false; w * h];
    let mut comps = Vec::new();
    let mut q = VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if visited[idx] || !mask[idx] {
                continue;
            }
            visited[idx] = true;
            q.push_back((x, y));
            let mut comp = Vec::new();
            while let Some((cx, cy)) = q.pop_front() {
                comp.push((cx, cy));
                for (nx, ny) in [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ] {
                    if nx < w && ny < h {
                        let nidx = ny * w + nx;
                        if !visited[nidx] && mask[nidx] {
                            visited[nidx] = true;
                            q.push_back((nx, ny));
                        }
                    }
                }
            }
            comps.push(comp);
        }
    }
    comps
}

pub fn drop_islands(img: &RgbaImage, min_frac: f32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mask: Vec<bool> = img.pixels().map(|p| p[3] > 0).collect();
    let comps = components(&mask, w as usize, h as usize);
    let min_area = (((w as usize) * (h as usize)) as f32 * min_frac).max(2.0) as usize;
    let mut out = img.clone();
    for c in comps {
        if c.len() < min_area {
            for (x, y) in c {
                out.put_pixel(x as u32, y as u32, Rgba([0, 0, 0, 0]));
            }
        }
    }
    out
}

pub fn fill_holes(img: &RgbaImage, max_frac: f32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mask: Vec<bool> = img.pixels().map(|p| p[3] == 0).collect();
    let comps = components(&mask, w as usize, h as usize);
    let max_area = (((w as usize) * (h as usize)) as f32 * max_frac) as usize;
    let mut out = img.clone();
    for c in comps {
        let touches = c
            .iter()
            .any(|&(x, y)| x == 0 || y == 0 || x + 1 == w as usize || y + 1 == h as usize);
        if !touches && c.len() <= max_area {
            for (x, y) in c {
                if let Some(nbr) = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)]
                    .into_iter()
                    .find_map(|(nx, ny)| {
                        if nx < w as usize && ny < h as usize {
                            let p = img.get_pixel(nx as u32, ny as u32);
                            if p[3] > 0 { Some(*p) } else { None }
                        } else {
                            None
                        }
                    })
                {
                    out.put_pixel(x as u32, y as u32, nbr);
                }
            }
        }
    }
    out
}

pub fn keep_main(img: &RgbaImage, min_ratio: f32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mask: Vec<bool> = img.pixels().map(|p| p[3] > 0).collect();
    let mut comps = components(&mask, w as usize, h as usize);
    if comps.len() <= 1 {
        return img.clone();
    }
    comps.sort_by_key(|c| std::cmp::Reverse(c.len()));
    let max_len = comps[0].len();
    let mut out = img.clone();
    for c in comps.into_iter().skip(1) {
        if (c.len() as f32) < (max_len as f32) * min_ratio {
            for (x, y) in c {
                out.put_pixel(x as u32, y as u32, Rgba([0, 0, 0, 0]));
            }
        }
    }
    out
}

pub fn despeckle(img: &RgbaImage, strength: u32) -> RgbaImage {
    let mut out = img.clone();
    if strength == 0 {
        return out;
    }
    let (w, h) = out.dimensions();
    if w < 3 || h < 3 {
        return out;
    }
    for _ in 0..strength {
        let prev = out.clone();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let c = *prev.get_pixel(x, y);
                if c[3] == 0 {
                    continue;
                }
                let nbrs = [
                    *prev.get_pixel(x - 1, y),
                    *prev.get_pixel(x + 1, y),
                    *prev.get_pixel(x, y - 1),
                    *prev.get_pixel(x, y + 1),
                ];
                let same = nbrs.iter().filter(|&&n| n == c).count();
                if same == 0 {
                    let mut counts: HashMap<Rgba<u8>, usize> = HashMap::new();
                    for n in nbrs {
                        if n[3] > 0 {
                            *counts.entry(n).or_insert(0) += 1;
                        }
                    }
                    if let Some((best, cnt)) = counts.into_iter().max_by_key(|(_, cnt)| *cnt) {
                        if cnt >= 2 {
                            out.put_pixel(x, y, best);
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn add_outline(img: &RgbaImage, color: &str, mode: &str, corners: bool) -> RgbaImage {
    if mode == "none" {
        return img.clone();
    }
    let (w, h) = img.dimensions();
    let mut out = img.clone();
    let col = hex_to_rgb(color);
    let dirs: &[(i32, i32)] = if corners {
        &[(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)]
    } else {
        &[(-1, 0), (1, 0), (0, -1), (0, 1)]
    };

    if mode == "inline" {
        for y in 0..h {
            for x in 0..w {
                if img.get_pixel(x, y)[3] == 0 {
                    continue;
                }
                let on_edge = dirs.iter().any(|&(dx, dy)| {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 || img.get_pixel(nx as u32, ny as u32)[3] == 0
                });
                if on_edge {
                    let p = img.get_pixel(x, y);
                    out.put_pixel(x, y, Rgba([p[0] / 3, p[1] / 3, p[2] / 3, 255]));
                }
            }
        }
        return out;
    }

    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y)[3] > 0 {
                continue;
            }
            let mut adj = None;
            for &(dx, dy) in dirs {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                    let p = img.get_pixel(nx as u32, ny as u32);
                    if p[3] > 0 {
                        adj = Some(*p);
                        break;
                    }
                }
            }
            if let Some(a) = adj {
                let px = if mode == "selective" {
                    Rgba([(a[0] as u16 * 35 / 100) as u8, (a[1] as u16 * 35 / 100) as u8, (a[2] as u16 * 35 / 100) as u8, 255])
                } else {
                    Rgba([col[0], col[1], col[2], 255])
                };
                out.put_pixel(x, y, px);
            }
        }
    }
    out
}

pub fn enforce_symmetry(img: &RgbaImage, mode: &str) -> RgbaImage {
    if mode == "none" {
        return img.clone();
    }
    let mut out = img.clone();
    let (w, h) = out.dimensions();
    if mode == "horizontal" || mode == "both" {
        for y in 0..h {
            for x in 0..w / 2 {
                let p = *out.get_pixel(x, y);
                out.put_pixel(w - 1 - x, y, p);
            }
        }
    }
    if mode == "vertical" || mode == "both" {
        for y in 0..h / 2 {
            for x in 0..w {
                let p = *out.get_pixel(x, y);
                out.put_pixel(x, h - 1 - y, p);
            }
        }
    }
    out
}

pub fn apply_mask(base: &RgbaImage, edited: &RgbaImage, mask: Option<&RgbaImage>) -> RgbaImage {
    let Some(m) = mask else {
        return edited.clone();
    };
    let (w, h) = base.dimensions();
    let ed = if edited.dimensions() == (w, h) {
        edited.clone()
    } else {
        imageops::resize(edited, w, h, FilterType::Nearest)
    };
    let mk = if m.dimensions() == (w, h) {
        m.clone()
    } else {
        imageops::resize(m, w, h, FilterType::Nearest)
    };
    let mut out = base.clone();
    for y in 0..h {
        for x in 0..w {
            let mp = mk.get_pixel(x, y);
            if mp[0] > 127 || mp[3] > 127 && mp[0] > 100 {
                out.put_pixel(x, y, *ed.get_pixel(x, y));
            }
        }
    }
    out
}

pub fn make_seamless(img: &RgbaImage, mode: &str, band: f32, palette: Option<&[String]>) -> RgbaImage {
    if mode == "none" {
        return img.clone();
    }
    let (w, h) = img.dimensions();
    let mut out = img.clone();
    if mode == "mirror" {
        let half_w = w / 2;
        let half_h = h / 2;
        for y in 0..half_h {
            for x in 0..half_w {
                let p = *img.get_pixel(x, y);
                out.put_pixel(w - 1 - x, y, p);
                out.put_pixel(x, h - 1 - y, p);
                out.put_pixel(w - 1 - x, h - 1 - y, p);
            }
        }
        return out;
    }

    let bx = ((w as f32 * band).round() as u32).clamp(1, (w / 2).max(1));
    let by = ((h as f32 * band).round() as u32).clamp(1, (h / 2).max(1));

    let lerp_rgba = |a: Rgba<u8>, b: Rgba<u8>, t: f32| -> Rgba<u8> {
        Rgba([
            (a[0] as f32 * (1.0 - t) + b[0] as f32 * t).round().clamp(0.0, 255.0) as u8,
            (a[1] as f32 * (1.0 - t) + b[1] as f32 * t).round().clamp(0.0, 255.0) as u8,
            (a[2] as f32 * (1.0 - t) + b[2] as f32 * t).round().clamp(0.0, 255.0) as u8,
            (a[3] as f32 * (1.0 - t) + b[3] as f32 * t).round().clamp(0.0, 255.0) as u8,
        ])
    };

    if mode == "offset_blend" {
        let mut shifted = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                shifted.put_pixel((x + w / 2) % w, (y + h / 2) % h, *img.get_pixel(x, y));
            }
        }
        out = shifted;
        let cx = w / 2;
        let cy = h / 2;
        let hx = bx.min(cx).max(1);
        let hy = by.min(cy).max(1);
        let src = out.clone();
        for y in 0..h {
            for d in 0..hx {
                let t = 0.5 * (1.0 - d as f32 / hx as f32);
                let xl = cx - 1 - d;
                let xr = (cx + d).min(w - 1);
                let a = *src.get_pixel(xl, y);
                let b = *src.get_pixel(xr, y);
                out.put_pixel(xl, y, lerp_rgba(a, b, t));
                out.put_pixel(xr, y, lerp_rgba(b, a, t));
            }
        }
        let src2 = out.clone();
        for d in 0..hy {
            let t = 0.5 * (1.0 - d as f32 / hy as f32);
            let yt = cy - 1 - d;
            let yb = (cy + d).min(h - 1);
            for x in 0..w {
                let a = *src2.get_pixel(x, yt);
                let b = *src2.get_pixel(x, yb);
                out.put_pixel(x, yt, lerp_rgba(a, b, t));
                out.put_pixel(x, yb, lerp_rgba(b, a, t));
            }
        }
    } else {
        let src = out.clone();
        for y in 0..h {
            for x in 0..bx {
                let t = 0.5 * (1.0 - x as f32 / bx as f32);
                let xr = w - 1 - x;
                let a = *src.get_pixel(x, y);
                let b = *src.get_pixel(xr, y);
                out.put_pixel(x, y, lerp_rgba(a, b, t));
                out.put_pixel(xr, y, lerp_rgba(b, a, t));
            }
        }
        let src2 = out.clone();
        for y in 0..by {
            let t = 0.5 * (1.0 - y as f32 / by as f32);
            let yb = h - 1 - y;
            for x in 0..w {
                let a = *src2.get_pixel(x, y);
                let b = *src2.get_pixel(x, yb);
                out.put_pixel(x, y, lerp_rgba(a, b, t));
                out.put_pixel(x, yb, lerp_rgba(b, a, t));
            }
        }
    }

    if let Some(pal) = palette.filter(|p| !p.is_empty()) {
        let (q, _) = quantize(&out, pal.len(), Some(pal), "oklab", "none", 1.0);
        return q;
    }
    out
}

pub fn seam_score(img: &RgbaImage) -> SeamScore {
    let (w, h) = img.dimensions();
    if w < 2 || h < 2 {
        return SeamScore { horizontal: 0.0, vertical: 0.0, total: 0.0 };
    }
    let mut hdiff = 0.0f64;
    for y in 0..h {
        let l = img.get_pixel(0, y);
        let r = img.get_pixel(w - 1, y);
        hdiff += ((l[0] as i32 - r[0] as i32).abs()
            + (l[1] as i32 - r[1] as i32).abs()
            + (l[2] as i32 - r[2] as i32).abs()) as f64
            / 3.0;
    }
    hdiff /= h as f64;

    let mut vdiff = 0.0f64;
    for x in 0..w {
        let t = img.get_pixel(x, 0);
        let b = img.get_pixel(x, h - 1);
        vdiff += ((t[0] as i32 - b[0] as i32).abs()
            + (t[1] as i32 - b[1] as i32).abs()
            + (t[2] as i32 - b[2] as i32).abs()) as f64
            / 3.0;
    }
    vdiff /= w as f64;

    let round2 = |v: f64| (v * 100.0).round() / 100.0;
    SeamScore {
        horizontal: round2(hdiff),
        vertical: round2(vdiff),
        total: round2((hdiff + vdiff) / 2.0),
    }
}

pub fn tile_preview(tile: &RgbaImage, repeat: u32, scale: u32, layout: &str) -> RgbaImage {
    let (tw, th) = tile.dimensions();
    let mut grid = RgbaImage::new(tw * repeat, th * repeat);
    for ry in 0..repeat {
        let x_off = if layout == "brick" && ry % 2 == 1 { tw / 2 } else { 0 };
        for rx in 0..repeat {
            for y in 0..th {
                for x in 0..tw {
                    let gx = (rx * tw + x + x_off) % (tw * repeat);
                    let gy = ry * th + y;
                    grid.put_pixel(gx, gy, *tile.get_pixel(x, y));
                }
            }
        }
    }
    if scale > 1 {
        imageops::resize(&grid, grid.width() * scale, grid.height() * scale, FilterType::Nearest)
    } else {
        grid
    }
}

pub fn fit_canvas(img: &RgbaImage, w: u32, h: u32, anchor: &str) -> RgbaImage {
    let (iw, ih) = img.dimensions();
    let fitted = if iw > w || ih > h {
        let r = (w as f32 / iw.max(1) as f32).min(h as f32 / ih.max(1) as f32);
        let nw = ((iw as f32 * r).round() as u32).max(1);
        let nh = ((ih as f32 * r).round() as u32).max(1);
        imageops::resize(img, nw, nh, FilterType::Nearest)
    } else {
        img.clone()
    };
    let (fw, fh) = fitted.dimensions();
    let x = ((w.saturating_sub(fw)) / 2) as i64;
    let y = match anchor {
        "center" => ((h.saturating_sub(fh)) / 2) as i64,
        "top_center" => 0,
        _ => h.saturating_sub(fh) as i64,
    };
    let mut canvas = RgbaImage::new(w, h);
    imageops::overlay(&mut canvas, &fitted, x, y);
    canvas
}

pub fn fit_canvas_common(frames: &[RgbaImage], w: u32, h: u32, anchor: &str) -> Vec<RgbaImage> {
    if frames.is_empty() {
        return vec![];
    }
    let mw = frames.iter().map(|f| f.width()).max().unwrap_or(1).max(1);
    let mh = frames.iter().map(|f| f.height()).max().unwrap_or(1).max(1);
    let scale = (w as f32 / mw as f32).min(h as f32 / mh as f32).min(1.0);
    frames
        .iter()
        .map(|f| {
            let scaled = if scale < 1.0 {
                let nw = ((f.width() as f32 * scale).round() as u32).max(1);
                let nh = ((f.height() as f32 * scale).round() as u32).max(1);
                imageops::resize(f, nw, nh, FilterType::Nearest)
            } else {
                f.clone()
            };
            fit_canvas(&scaled, w, h, anchor)
        })
        .collect()
}

pub fn checker_preview(img: &RgbaImage, scale: u32) -> RgbaImage {
    let up = if scale > 1 {
        imageops::resize(img, img.width() * scale, img.height() * scale, FilterType::Nearest)
    } else {
        img.clone()
    };
    let (w, h) = up.dimensions();
    let mut bg = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let dark = ((x / 8) + (y / 8)) % 2 == 0;
            let v = if dark { 34 } else { 46 };
            bg.put_pixel(x, y, Rgba([v, v, v + 8, 255]));
        }
    }
    imageops::overlay(&mut bg, &up, 0, 0);
    bg
}

pub fn frames_from_sheet(sheet: &RgbaImage, n: usize) -> Vec<RgbaImage> {
    let (w, h) = sheet.dimensions();
    if w == 0 || h == 0 || n == 0 {
        return vec![];
    }
    let mx = ((w as f32 * 0.04) as u32).max(2).min(w / 10);
    let my = ((h as f32 * 0.04) as u32).max(2).min(h / 10);
    let mut col_sum = vec![0usize; w as usize];
    let mut row_sum = vec![0usize; h as usize];
    for y in my..h.saturating_sub(my) {
        for x in mx..w.saturating_sub(mx) {
            if sheet.get_pixel(x, y)[3] > 20 {
                col_sum[x as usize] += 1;
                row_sum[y as usize] += 1;
            }
        }
    }

    // Detect row bands
    let mut y_bands = Vec::new();
    let mut in_band = false;
    let mut start = 0usize;
    for (y, &cnt) in row_sum.iter().enumerate() {
        if cnt > 0 && !in_band {
            in_band = true;
            start = y;
        } else if cnt == 0 && in_band {
            in_band = false;
            if y - start > 4 {
                y_bands.push((start as u32, y as u32));
            }
        }
    }
    if in_band && h as usize - start > 4 {
        y_bands.push((start as u32, h));
    }
    if y_bands.is_empty() {
        y_bands.push((0, h));
    }

    let mut pieces = Vec::new();
    for (y0, y1) in y_bands {
        let mut r_cols = vec![0usize; w as usize];
        for y in y0..y1 {
            for x in mx..w.saturating_sub(mx) {
                if sheet.get_pixel(x, y)[3] > 20 {
                    r_cols[x as usize] += 1;
                }
            }
        }
        let mut runs = Vec::new();
        let mut in_run = false;
        let mut xs = 0usize;
        for (x, &cnt) in r_cols.iter().enumerate() {
            if cnt > 0 && !in_run {
                in_run = true;
                xs = x;
            } else if cnt == 0 && in_run {
                in_run = false;
                if x - xs > 4 {
                    runs.push((xs, x));
                }
            }
        }
        if in_run && w as usize - xs > 4 {
            runs.push((xs, w as usize));
        }

        // If fewer runs than expected, split widest run at minimum column density valley
        while runs.len() < n && !runs.is_empty() {
            let (idx, &(rx0, rx1)) = runs
                .iter()
                .enumerate()
                .max_by_key(|(_, (a, b))| b - a)
                .unwrap();
            if rx1 - rx0 < 16 {
                break;
            }
            let margin = (rx1 - rx0) / 5;
            let search_lo = rx0 + margin;
            let search_hi = rx1 - margin;
            if search_lo >= search_hi {
                break;
            }
            let split_x = (search_lo..search_hi)
                .min_by_key(|&x| r_cols[x])
                .unwrap_or((rx0 + rx1) / 2);
            runs.splice(idx..=idx, [(rx0, split_x), (split_x + 1, rx1)]);
        }

        for (x0, x1) in runs {
            let crop = imageops::crop_imm(sheet, x0 as u32, y0, (x1 - x0) as u32, y1 - y0).to_image();
            pieces.push(trim(&crop, 0));
        }
    }

    if pieces.is_empty() {
        let cw = (w / n as u32).max(1);
        for i in 0..n as u32 {
            let crop = imageops::crop_imm(sheet, i * cw, 0, cw.min(w - i * cw), h).to_image();
            pieces.push(trim(&crop, 0));
        }
    }
    pieces.truncate(n);
    pieces
}

pub fn align_frames(frames: &[RgbaImage], pad: u32) -> Vec<RgbaImage> {
    if frames.is_empty() {
        return vec![];
    }
    let mw = frames.iter().map(|f| f.width()).max().unwrap_or(1) + 2 * pad;
    let mh = frames.iter().map(|f| f.height()).max().unwrap_or(1) + 2 * pad;
    frames
        .iter()
        .map(|f| {
            let mut canvas = RgbaImage::new(mw, mh);
            let x = ((mw - f.width()) / 2) as i64;
            let y = (mh - pad - f.height()) as i64;
            imageops::overlay(&mut canvas, f, x, y);
            canvas
        })
        .collect()
}

pub fn strip(frames: &[RgbaImage], pad: u32) -> RgbaImage {
    if frames.is_empty() {
        return RgbaImage::new(1, 1);
    }
    let fw = frames.iter().map(|f| f.width()).max().unwrap_or(1);
    let fh = frames.iter().map(|f| f.height()).max().unwrap_or(1);
    let w = frames.len() as u32 * fw + frames.len().saturating_sub(1) as u32 * pad;
    let mut out = RgbaImage::new(w.max(1), fh.max(1));
    for (i, f) in frames.iter().enumerate() {
        let x = (i as u32 * (fw + pad)) as i64;
        imageops::overlay(&mut out, f, x, 0);
    }
    out
}

pub fn make_gif(frames: &[RgbaImage], fps: u32, scale: u32) -> Result<Vec<u8>> {
    if frames.is_empty() {
        return Ok(vec![]);
    }
    let s = scale.max(1);
    let w = (frames[0].width() * s) as u16;
    let h = (frames[0].height() * s) as u16;
    let delay = ((100 / fps.max(1)).max(2)) as u16;
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, w, h, &[])?;
        encoder.set_repeat(gif::Repeat::Infinite)?;
        for f in frames {
            let scaled = if s > 1 {
                imageops::resize(f, w as u32, h as u32, FilterType::Nearest)
            } else {
                f.clone()
            };
            let mut raw = scaled.into_raw();
            let mut frame = gif::Frame::from_rgba_speed(w, h, &mut raw, 10);
            frame.delay = delay;
            frame.dispose = gif::DisposalMethod::Background;
            encoder.write_frame(&frame)?;
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn to_pixel_art(
    img: &RgbaImage,
    target_w: Option<u32>,
    target_h: Option<u32>,
    colors: usize,
    palette: Option<&[String]>,
    dither: bool,
    outline: bool,
    snap_mode: &str,
    color_space: &str,
    dither_method: Option<&str>,
    dither_strength: f32,
    outline_mode: Option<&str>,
    outline_color: &str,
    outline_corners: bool,
    majority_passes: u32,
    despeckle_strength: u32,
    symmetry: &str,
) -> (RgbaImage, PixelMeta) {
    let grid = detect_grid(img, target_w);
    let mut snapped = if let (Some(tw), Some(th)) = (target_w, target_h) {
        imageops::resize(img, tw, th, if snap_mode == "nearest" { FilterType::Nearest } else { FilterType::Triangle })
    } else if let Some(tw) = target_w {
        let th = ((img.height() as f32 * (tw as f32 / img.width().max(1) as f32)).round() as u32).max(1);
        let g = GridInfo {
            cell_w: (img.width() / tw.max(1)).max(1),
            cell_h: (img.height() / th.max(1)).max(1),
            ox: 0,
            oy: 0,
            cols: tw,
            rows: th,
            reliable: true,
        };
        snap_to_grid(img, &g, snap_mode)
    } else {
        snap_to_grid(img, &grid, snap_mode)
    };

    if majority_passes > 0 {
        snapped = majority_filter(&snapped, majority_passes);
    }

    let dm = dither_method.unwrap_or(if dither { "bayer4" } else { "none" });
    let (mut q, pal) = quantize(&snapped, colors, palette, color_space, dm, dither_strength);
    if despeckle_strength > 0 {
        q = despeckle(&q, despeckle_strength);
    }
    let omode = outline_mode.unwrap_or(if outline { "dark" } else { "none" });
    if omode != "none" {
        q = add_outline(&q, outline_color, omode, outline_corners);
    }
    if symmetry != "none" {
        q = enforce_symmetry(&q, symmetry);
    }
    let meta = PixelMeta {
        grid,
        palette: pal,
        width: q.width(),
        height: q.height(),
    };
    (q, meta)
}

#[allow(clippy::too_many_arguments)]
pub fn pixelate(
    img: &RgbaImage,
    width: u32,
    height: Option<u32>,
    colors: usize,
    palette: Option<&[String]>,
    dither: bool,
    outline: bool,
    color_space: &str,
    dither_method: Option<&str>,
    dither_strength: f32,
    outline_mode: Option<&str>,
    outline_color: &str,
    outline_corners: bool,
    snap_mode: &str,
    despeckle_strength: u32,
    symmetry: &str,
) -> (RgbaImage, PixelMeta) {
    let omode = outline_mode.unwrap_or(if outline { "dark" } else { "none" });
    let th = height.unwrap_or_else(|| {
        ((img.height() as f32 * (width as f32 / img.width().max(1) as f32)).round() as u32).max(1)
    });
    let margin = if omode != "none" && width >= 16 && th >= 16 { 1 } else { 0 };
    let inner_w = width.saturating_sub(2 * margin).max(1);
    let inner_h = th.saturating_sub(2 * margin).max(1);
    let (mut art, mut meta) = to_pixel_art(
        img,
        Some(inner_w),
        Some(inner_h),
        colors,
        palette,
        dither,
        false,
        snap_mode,
        color_space,
        dither_method,
        dither_strength,
        Some("none"),
        outline_color,
        outline_corners,
        0,
        despeckle_strength,
        symmetry,
    );
    if margin > 0 {
        let mut padded = RgbaImage::new(width, th);
        imageops::overlay(&mut padded, &art, margin as i64, margin as i64);
        art = padded;
    }
    if omode != "none" {
        art = add_outline(&art, outline_color, omode, outline_corners);
    }
    meta.width = art.width();
    meta.height = art.height();
    (art, meta)
}

#[allow(clippy::too_many_arguments)]
pub fn pixelate_seamless_tile(
    img: &RgbaImage,
    size: u32,
    colors: usize,
    palette: Option<&[String]>,
    dither: bool,
    color_space: &str,
    dither_method: Option<&str>,
    mode: &str,
    band: f32,
) -> (RgbaImage, PixelMeta, SeamScore) {
    let grid = detect_grid(img, Some(size));
    let downscaled = imageops::resize(img, size, size, FilterType::Triangle);
    let raw_seam = seam_score(&downscaled);
    let seamless_raw = make_seamless(&downscaled, mode, band, None);
    let dm = dither_method.unwrap_or(if dither { "bayer4" } else { "none" });
    let (mut q, pal) = quantize(&seamless_raw, colors, palette, color_space, dm, 1.0);
    q = despeckle(&q, 1);
    let meta = PixelMeta {
        grid,
        palette: pal,
        width: q.width(),
        height: q.height(),
    };
    (q, meta, raw_seam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_chroma_key_removes_enclosed_pocket() {
        let mut img = RgbaImage::from_pixel(32, 32, Rgba([255, 255, 255, 255]));
        for y in 6..26 {
            for x in 6..26 {
                img.put_pixel(x, y, Rgba([40, 80, 200, 255]));
            }
        }
        // Enclosed white pocket inside the blue square
        for y in 12..18 {
            for x in 12..18 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let keyed = chroma_key(&img, Some([255, 255, 255]), 40, 0, "smart");
        assert_eq!(keyed.get_pixel(0, 0)[3], 0);
        assert_eq!(keyed.get_pixel(8, 8)[3], 255);
        assert_eq!(keyed.get_pixel(14, 14)[3], 0);
    }

    #[test]
    fn oklab_quantize_and_dither_and_gif() {
        let mut img = RgbaImage::new(16, 16);
        for y in 0..16 {
            for x in 0..16 {
                img.put_pixel(x, y, Rgba([(x * 16) as u8, (y * 16) as u8, 128, 255]));
            }
        }
        let (q, pal) = quantize(&img, 4, None, "oklab", "bayer4", 1.0);
        assert!(!pal.is_empty());
        let gif_bytes = make_gif(&[q.clone(), q], 10, 2).unwrap();
        assert!(gif_bytes.starts_with(b"GIF89a"));
    }

    #[test]
    fn sheet_slicing_and_seamless_tile() {
        let mut sheet = RgbaImage::new(128, 32);
        for i in 0..4 {
            let x0 = i * 32 + 6;
            for y in 6..26 {
                for x in x0..x0 + 18 {
                    sheet.put_pixel(x, y, Rgba([200, 100, 50, 255]));
                }
            }
        }
        let frames = frames_from_sheet(&sheet, 4);
        assert_eq!(frames.len(), 4);

        let mut tile = RgbaImage::new(16, 16);
        for y in 0..16 {
            for x in 0..16 {
                tile.put_pixel(x, y, Rgba([(x * 16) as u8, (y * 16) as u8, 90, 255]));
            }
        }
        let seamless = make_seamless(&tile, "mirror", 0.22, None);
        assert_eq!(seam_score(&seamless).total, 0.0);
    }

    #[test]
    fn chroma_key_preserves_already_transparent_sprite() {
        let mut img = RgbaImage::new(16, 16);
        for y in 4..16 {
            for x in 5..11 {
                img.put_pixel(x, y, Rgba([20, 18, 30, 255]));
            }
        }
        let keyed = chroma_key(&img, None, 36, 1, "smart");
        assert_eq!(keyed.get_pixel(7, 10)[3], 255);
        assert_eq!(keyed.get_pixel(7, 15)[3], 255);
        assert_eq!(keyed.get_pixel(0, 0)[3], 0);
    }

    #[test]
    fn seamless_blend_and_offset_blend_reduce_seams() {
        let mut tile = RgbaImage::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                tile.put_pixel(
                    x,
                    y,
                    Rgba([(x * 7).min(255) as u8, (y * 7).min(255) as u8, 80, 255]),
                );
            }
        }
        let raw_score = seam_score(&tile).total;
        assert!(raw_score > 60.0);

        let blended = make_seamless(&tile, "blend", 0.25, None);
        assert!(seam_score(&blended).total < 2.0);

        let offset = make_seamless(&tile, "offset_blend", 0.25, None);
        assert!(seam_score(&offset).total < 20.0);

        let (px_tile, meta, pre_seam) = pixelate_seamless_tile(
            &tile,
            16,
            8,
            None,
            false,
            "oklab",
            Some("none"),
            "blend",
            0.25,
        );
        assert_eq!(px_tile.dimensions(), (16, 16));
        assert!(!meta.palette.is_empty());
        assert!(pre_seam.total > 50.0);
        assert!(seam_score(&px_tile).total < 15.0);
    }
}
