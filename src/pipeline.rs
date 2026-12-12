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

/// Loose "still looks like the plate" test for saturated chroma plates, used
/// only on regions the border flood can't reach (gaps between legs, under an
/// arm). Wan mixes the plate with nearby colours there, e.g. magenta plate +
/// green elf gave (219, 90, 138), which the strict key rule rejects.
fn chroma_tinted(px: Rgb, key: Rgb) -> bool {
    let (r, g, b) = (px[0] as i32, px[1] as i32, px[2] as i32);
    let (kr, kg, kb) = (key[0] as i32, key[1] as i32, key[2] as i32);
    if kg > kr.max(kb) + 60 {
        // green plate
        g >= 90 && g - r.max(b) >= 40
    } else if kr.min(kb) > kg + 60 {
        // magenta plate
        r.min(b) >= 90 && r.min(b) - g >= 40 && (r - b).abs() <= 95
    } else if kg.min(kb) > kr + 60 {
        // cyan / blue plate
        b >= 110 && g.min(b) - r >= 50
    } else {
        false
    }
}

/// Greys pale pixels that carry the plate's hue: dust, smoke and
/// highlights that Wan mixed with the plate keep a pale key tint after
/// keying (pale cyan dust on a landing, GPU round 7). Only pale pixels
/// (luma >= 140) are touched, so the figure's saturated colours stay; the
/// key is picked to contrast with the figure.
pub fn despill_pale(img: &mut RgbaImage, key: Rgb) {
    let (kr, kg, kb) = (key[0] as i32, key[1] as i32, key[2] as i32);
    for p in img.pixels_mut() {
        if p[3] == 0 {
            continue;
        }
        let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
        if 299 * r + 587 * g + 114 * b < 140_000 {
            continue;
        }
        if kg > kr.max(kb) + 60 {
            if g - r.max(b) >= 25 {
                p[1] = r.max(b) as u8;
            }
        } else if kr.min(kb) > kg + 60 {
            if r.min(b) - g >= 25 {
                p[0] = r.min(g) as u8;
                p[2] = b.min(g) as u8;
            }
        } else if kg.min(kb) > kr + 60 && g.min(b) - r >= 25 {
            p[1] = g.min(r) as u8;
            p[2] = b.min(r) as u8;
        }
    }
}

/// Removes enclosed opaque components that are tinted like a saturated
/// chroma plate. Components touching the image edge are left alone (the
/// border flood already handled what it could), as are huge ones.
pub fn remove_enclosed_chroma(img: &RgbaImage, key: Rgb, max_frac: f32) -> RgbaImage {
    let mut out = img.clone();
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w < 3 || h < 3 {
        return out;
    }
    let total = w * h;
    let max_area = ((total as f32) * max_frac) as usize;
    let cand: Vec<bool> = img
        .pixels()
        .map(|p| p[3] > 0 && chroma_tinted([p[0], p[1], p[2]], key))
        .collect();
    if !cand.iter().any(|&c| c) {
        return out;
    }
    let mut visited = vec![false; total];
    let mut q = VecDeque::new();
    for start in 0..total {
        if visited[start] || !cand[start] {
            continue;
        }
        visited[start] = true;
        q.push_back(start);
        let mut comp = Vec::new();
        let mut touches_edge = false;
        while let Some(i) = q.pop_front() {
            comp.push(i);
            let (x, y) = (i % w, i / w);
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                touches_edge = true;
            }
            let mut push = |j: usize| {
                if !visited[j] && cand[j] {
                    visited[j] = true;
                    q.push_back(j);
                }
            };
            if x > 0 { push(i - 1); }
            if x + 1 < w { push(i + 1); }
            if y > 0 { push(i - w); }
            if y + 1 < h { push(i + w); }
        }
        if !touches_edge && comp.len() >= 4 && comp.len() <= max_area {
            for i in comp {
                out.put_pixel((i % w) as u32, (i / w) as u32, Rgba([0, 0, 0, 0]));
            }
        }
    }
    out
}

#[allow(dead_code)]
fn box_morph(mask: &[bool], w: usize, h: usize, r: usize, dilate: bool) -> Vec<bool> {
    // Separable square min (erode) / max (dilate).
    let pass = |src: &[bool], horizontal: bool| -> Vec<bool> {
        let mut out = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                let (lo, hi, fixed) = if horizontal { (x.saturating_sub(r), (x + r).min(w - 1), y) } else { (y.saturating_sub(r), (y + r).min(h - 1), x) };
                let mut acc = !dilate;
                for t in lo..=hi {
                    let v = if horizontal { src[fixed * w + t] } else { src[t * w + fixed] };
                    if dilate && v {
                        acc = true;
                        break;
                    }
                    if !dilate && !v {
                        acc = false;
                        break;
                    }
                }
                out[y * w + x] = acc;
            }
        }
        out
    };
    let a = pass(mask, true);
    pass(&a, false)
}

/// Blade of a figure in one frame: the largest bright patch outside the
/// clip's body core (pixels opaque in most frames), so the cape, plume, hat
/// and backpack never count. The earlier "farthest pixel from the shoulder"
/// tip hit those on 13 of 32 frames, and a feet box hid low strikes (GPU
/// round 6). Returns (hilt, tip, colour): the hilt is the patch point
/// nearest the core's centre, so it follows the hands; the tip is the patch
/// point farthest from the hilt.
fn blade_segment(
    frame: &RgbaImage,
    m: &[bool],
    core: &[bool],
    core_c: (f32, f32),
    w: usize,
    min_len: f32,
) -> Option<((f32, f32), (f32, f32), [f32; 3])> {
    let luma = |p: &Rgba<u8>| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
    let mut ls: Vec<f32> = frame.pixels().zip(m).filter(|(_, &v)| v).map(|(p, _)| luma(p)).collect();
    if ls.is_empty() {
        return None;
    }
    ls.sort_by(|a, b| a.total_cmp(b));
    let med = ls[ls.len() / 2];
    let h = m.len() / w;
    let cand: Vec<bool> = frame
        .pixels()
        .enumerate()
        .map(|(k, p)| m[k] && !core[k] && luma(p) >= med)
        .collect();
    let mut seen = vec![false; cand.len()];
    let mut best: Option<(usize, (f32, f32), (f32, f32), [f32; 3])> = None;
    for s in 0..cand.len() {
        if !cand[s] || seen[s] {
            continue;
        }
        seen[s] = true;
        let mut comp = vec![s];
        let mut i = 0;
        while i < comp.len() {
            let (cx, cy) = ((comp[i] % w) as i64, (comp[i] / w) as i64);
            i += 1;
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    let (nx, ny) = (cx + dx, cy + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let n = ny as usize * w + nx as usize;
                    if cand[n] && !seen[n] {
                        seen[n] = true;
                        comp.push(n);
                    }
                }
            }
        }
        if comp.len() < 6 || best.as_ref().is_some_and(|b| b.0 >= comp.len()) {
            continue;
        }
        let pt = |k: usize| ((k % w) as f32, (k / w) as f32);
        let d2 = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2);
        let hilt = comp.iter().map(|&k| pt(k)).min_by(|a, b| d2(*a, core_c).total_cmp(&d2(*b, core_c)))?;
        let tip = comp.iter().map(|&k| pt(k)).max_by(|a, b| d2(*a, hilt).total_cmp(&d2(*b, hilt)))?;
        if d2(hilt, tip).sqrt() < min_len {
            continue;
        }
        let mut col = [0f32; 3];
        for &k in &comp {
            let p = frame.get_pixel((k % w) as u32, (k / w) as u32);
            for c in 0..3 {
                col[c] += p[c] as f32 / comp.len() as f32;
            }
        }
        best = Some((comp.len(), hilt, tip, col));
    }
    best.map(|(_, a, b, c)| (a, b, c))
}

/// Pixel-art swing smear on the strike frame: the picked frame where the
/// blade goes from raised (or behind) to level/low in front, swinging
/// clockwise (down and forward) as seen facing right. Draws a hollow tapered
/// crescent around the hilt from the previous blade angle to the current
/// one, only on transparent pixels, in a light tint of the blade with a
/// darker rim. `facing`: +1 right, -1 left, `None` infers it from the
/// strike. Returns the smeared frame index.
pub fn add_swing_arc(frames: &mut [RgbaImage], facing: Option<f32>) -> Option<usize> {
    let n = frames.len();
    if n < 3 {
        return None;
    }
    let (w, h) = (frames[0].width() as usize, frames[0].height() as usize);
    if w < 8 || h < 8 || frames.iter().any(|f| f.width() as usize != w || f.height() as usize != h) {
        return None;
    }
    let masks: Vec<Vec<bool>> = frames.iter().map(|f| f.pixels().map(|p| p[3] > 127).collect()).collect();
    // Standing height from the first frame (the anchor's ready stance).
    let body_h = {
        let rows: Vec<usize> = masks[0].iter().enumerate().filter(|(_, &v)| v).map(|(k, _)| k / w).collect();
        match (rows.iter().min(), rows.iter().max()) {
            (Some(&t), Some(&b)) => (b - t + 1) as f32,
            _ => return None,
        }
    };
    if body_h < 8.0 {
        return None;
    }
    // Body core: opaque in over 70% of the frames.
    let mut core = vec![false; w * h];
    let (mut sx, mut sy, mut cn) = (0f32, 0f32, 0f32);
    for (k, c) in core.iter_mut().enumerate() {
        let cnt = masks.iter().filter(|m| m[k]).count();
        if cnt * 10 > n * 7 {
            *c = true;
            sx += (k % w) as f32;
            sy += (k / w) as f32;
            cn += 1.0;
        }
    }
    if cn == 0.0 {
        return None;
    }
    let core_c = (sx / cn, sy / cn);
    let segs: Vec<_> = frames
        .iter()
        .zip(&masks)
        .map(|(f, m)| blade_segment(f, m, &core, core_c, w, body_h * 0.15))
        .collect();
    let mut pick: Option<(usize, f32, f32, f32)> = None; // (frame, a0 screen, sweep screen, score)
    for i in 1..n {
        let (Some((h0, t0, _)), Some((h1, t1, _))) = (segs[i - 1], segs[i]) else { continue };
        let f = facing.unwrap_or(if t1.0 >= h1.0 { 1.0 } else { -1.0 });
        // "Facing right" angles: 0 forward, -90 up, +90 down.
        let (b0, b1) = ((t0.1 - h0.1).atan2((t0.0 - h0.0) * f), (t1.1 - h1.1).atan2((t1.0 - h1.0) * f));
        let raised_or_behind = b0.sin() < -0.3 || b0.cos() < 0.0;
        let low_in_front = b1 >= (-30f32).to_radians() && b1 <= 75f32.to_radians();
        // Clockwise sweep; the windup and recovery go the other way.
        let sweep = (b1 - b0).rem_euclid(std::f32::consts::TAU);
        if !(raised_or_behind && low_in_front && (40f32.to_radians()..=240f32.to_radians()).contains(&sweep)) {
            continue;
        }
        let len = ((t1.0 - h1.0).powi(2) + (t1.1 - h1.1).powi(2)).sqrt();
        let score = sweep * len;
        if pick.is_none_or(|p| score > p.3) {
            let a0 = (t0.1 - h0.1).atan2(t0.0 - h0.0);
            pick = Some((i, a0, sweep * f, score));
        }
    }
    let (idx, a0, sweep, _) = pick?;
    let (pivot, tip, col) = segs[idx]?;
    // Draw at least a 120 degree swoosh ending at the blade: the previous
    // pick often already has the blade raised forward, and the true 55-70
    // degree step read as a hook hanging off the tip (GPU round 7).
    let min_sweep = 120f32.to_radians();
    let (a0, sweep) = if sweep.abs() < min_sweep {
        let s = min_sweep * sweep.signum();
        (a0 + sweep - s, s)
    } else {
        (a0, sweep)
    };
    let r_out = ((tip.0 - pivot.0).powi(2) + (tip.1 - pivot.1).powi(2)).sqrt() + 1.0;
    let thick = r_out * 0.35;
    let toward = |t: f32| -> Rgba<u8> {
        let m = |v: f32| (v * (1.0 - t) + 255.0 * t).round().clamp(0.0, 255.0) as u8;
        Rgba([m(col[0]), m(col[1]), m(col[2]), 255])
    };
    let (fill, rim) = (toward(0.6), toward(0.15));
    let rim_w = (r_out * 0.07).max(2.0);
    let solid = &masks[idx];
    let f = &mut frames[idx];
    let (x0, x1) = ((pivot.0 - r_out).max(0.0) as usize, ((pivot.0 + r_out) as usize).min(w - 1));
    let (y0, y1) = ((pivot.1 - r_out).max(0.0) as usize, ((pivot.1 + r_out) as usize).min(h - 1));
    for y in y0..=y1 {
        for x in x0..=x1 {
            if solid[y * w + x] {
                continue;
            }
            let (dx, dy) = (x as f32 - pivot.0, y as f32 - pivot.1);
            let d = (dx * dx + dy * dy).sqrt();
            if d > r_out {
                continue;
            }
            let mut rel = dy.atan2(dx) - a0;
            while rel - sweep / 2.0 > std::f32::consts::PI {
                rel -= std::f32::consts::TAU;
            }
            while rel - sweep / 2.0 < -std::f32::consts::PI {
                rel += std::f32::consts::TAU;
            }
            let t = rel / sweep; // 0 at the previous blade angle, 1 at the current one
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            // Hollow, tapered: thin where the swing starts, thickest at the blade.
            if d < r_out - thick * t {
                continue;
            }
            f.put_pixel(x as u32, y as u32, if d > r_out - rim_w { rim } else { fill });
        }
    }
    Some(idx)
}

pub fn remove_enclosed_pure_bg(img: &RgbaImage, key: Rgb, tol: i32) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w < 4 || h < 4 {
        return img.clone();
    }
    let total = (w as usize) * (h as usize);
    let max_area = (total / 4).max(12);
    let tol_sq = tol.max(1) * tol.max(1);
    let fringe_skip_sq = (tol.max(1) * 2) * (tol.max(1) * 2);
    let halo_clear_sq = (tol.max(1) * 4) * (tol.max(1) * 4);
    let mut is_cand = vec![false; total];
    let mut total_opaque = 0usize;
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            if p[3] > 127 {
                total_opaque += 1;
            }
            if p[3] > 0 && rgb_dist_sq([p[0], p[1], p[2]], key) <= tol_sq {
                is_cand[(y as usize) * (w as usize) + (x as usize)] = true;
            }
        }
    }

    let mut visited = vec![false; total];
    let mut out = img.clone();
    let mut q = VecDeque::new();
    for y in 0..h as usize {
        for x in 0..w as usize {
            let idx = y * (w as usize) + x;
            if visited[idx] || !is_cand[idx] {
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
                        if !visited[nidx] && is_cand[nidx] {
                            visited[nidx] = true;
                            q.push_back((nx, ny));
                        }
                    }
                }
            }
            if touches_edge || comp.len() < 12 || comp.len() > max_area {
                continue;
            }
            let mut in_comp = vec![false; total];
            for &(px, py) in &comp {
                in_comp[py * (w as usize) + px] = true;
            }
            let mut dark_neighbors = 0usize;
            let mut total_neighbors = 0usize;
            let mut seen_ring = vec![false; total];
            for &(cx, cy) in &comp {
                let is_boundary = [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ]
                .into_iter()
                .any(|(nx, ny)| nx < w as usize && ny < h as usize && !in_comp[ny * (w as usize) + nx]);
                if !is_boundary {
                    continue;
                }
                for dy in -3i32..=3 {
                    for dx in -3i32..=3 {
                        let nx = cx as i32 + dx;
                        let ny = cy as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                            continue;
                        }
                        let (nxu, nyu) = (nx as usize, ny as usize);
                        let nidx = nyu * (w as usize) + nxu;
                        if in_comp[nidx] || seen_ring[nidx] {
                            continue;
                        }
                        seen_ring[nidx] = true;
                        let np = img.get_pixel(nxu as u32, nyu as u32);
                        if np[3] > 127 && rgb_dist_sq([np[0], np[1], np[2]], key) > fringe_skip_sq {
                            let luma = (299 * (np[0] as u64) + 587 * (np[1] as u64) + 114 * (np[2] as u64)) / 1000;
                            total_neighbors += 1;
                            if luma < 110 {
                                dark_neighbors += 1;
                            }
                        }
                    }
                }
            }
            if total_neighbors > 0 {
                let dark_frac = dark_neighbors as f32 / total_neighbors as f32;
                let large_pocket = comp.len() * 100 >= total_opaque.max(1) * 4 && dark_frac >= 0.30;
                if large_pocket {
                    for &(px, py) in &comp {
                        out.put_pixel(px as u32, py as u32, Rgba([0, 0, 0, 0]));
                    }
                    // Clear 1-2px anti-aliased inner rim adjacent to the erased pocket
                    for &(cx, cy) in &comp {
                        for dy in -2i32..=2 {
                            for dx in -2i32..=2 {
                                let nx = cx as i32 + dx;
                                let ny = cy as i32 + dy;
                                if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                                    let (nxu, nyu) = (nx as u32, ny as u32);
                                    let np = *out.get_pixel(nxu, nyu);
                                    if np[3] > 0 && rgb_dist_sq([np[0], np[1], np[2]], key) <= halo_clear_sq {
                                        out.put_pixel(nxu, nyu, Rgba([0, 0, 0, 0]));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

fn detect_chroma_kind(key: Rgb) -> Option<&'static str> {
    let (r, g, b) = (key[0] as i32, key[1] as i32, key[2] as i32);
    let max_rb = r.max(b);
    let min_rb = r.min(b);
    if g >= 110 && (g - max_rb) >= 45 && g * 100 >= max_rb * 145 {
        Some("green")
    } else if min_rb >= 110 && (min_rb - g) >= 45 && min_rb * 100 >= g * 145 && (r - b).abs() <= 55 {
        Some("magenta")
    } else {
        None
    }
}

fn is_chroma_match(px: Rgb, key_rgb: Rgb, tol_sq: i32, chroma_kind: Option<&str>) -> bool {
    if rgb_dist_sq(px, key_rgb) <= tol_sq {
        return true;
    }
    let (r, g, b) = (px[0] as i32, px[1] as i32, px[2] as i32);
    match chroma_kind {
        Some("green") => {
            let max_rb = r.max(b);
            g >= 34 && (g - max_rb) >= 24 && g * 100 >= max_rb * 135
        }
        Some("magenta") => {
            let min_rb = r.min(b);
            min_rb >= 34 && (min_rb - g) >= 28 && min_rb * 100 >= g * 135 && (r - b).abs() <= 55
        }
        _ => false,
    }
}

/// Returns true when more than half of the image's outer border pixels are transparent.
pub fn has_transparent_border(img: &RgbaImage) -> bool {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return false;
    }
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
    border_trans * 2 > border_total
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
    if key.is_none() && has_transparent_border(img) {
        return img.clone();
    }
    let key_rgb = key.unwrap_or_else(|| dominant_border_color(img));
    let tol_sq = (tolerance as i32) * (tolerance as i32);
    let chroma_kind = detect_chroma_kind(key_rgb);
    let mut out = img.clone();

    if mode == "global" {
        for p in out.pixels_mut() {
            if is_chroma_match([p[0], p[1], p[2]], key_rgb, tol_sq, chroma_kind) {
                *p = Rgba([0, 0, 0, 0]);
            }
        }
        return if erode_px > 0 { erode_alpha(&out, erode_px) } else { out };
    }

    let total = (w as usize) * (h as usize);
    let mut visited = vec![false; total];
    let mut q = VecDeque::new();
    let matches = |p: &Rgba<u8>| -> bool {
        p[3] < 128 || is_chroma_match([p[0], p[1], p[2]], key_rgb, tol_sq, chroma_kind)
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

/// Applies user-painted raw matte overrides (`green` = force keep from raw, `red` = force erase).
pub fn apply_matte_overrides(raw: &RgbaImage, keyed: &mut RgbaImage, matte_mask: &RgbaImage) {
    let (w, h) = keyed.dimensions();
    if w == 0 || h == 0 {
        return;
    }
    let resized_mask;
    let mask_ref = if matte_mask.dimensions() == (w, h) {
        matte_mask
    } else {
        resized_mask = imageops::resize(matte_mask, w, h, FilterType::Nearest);
        &resized_mask
    };
    let (rw, rh) = raw.dimensions();
    for y in 0..h {
        let ry = ((y as u64 * rh as u64) / h as u64).min(rh.saturating_sub(1) as u64) as u32;
        for x in 0..w {
            let m = mask_ref.get_pixel(x, y);
            if m[3] < 128 {
                continue;
            }
            if m[1] > 160 && m[0] < 90 {
                let rx = ((x as u64 * rw as u64) / w as u64).min(rw.saturating_sub(1) as u64) as u32;
                let rp = raw.get_pixel(rx, ry);
                keyed.put_pixel(x, y, Rgba([rp[0], rp[1], rp[2], 255]));
            } else if m[0] > 160 && m[1] < 90 {
                keyed.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            }
        }
    }
}

/// Maps UI tolerance (`10..120`, default `52`) to an 8-bit AI alpha matte threshold (`30..220`).
pub fn tol_to_ai_alpha_threshold(tol: u32) -> u8 {
    ((tol.clamp(10, 120) as f32 / 120.0) * 190.0 + 30.0).round() as u8
}

/// Applies an AI alpha matte (e.g. BEN3 `[0..1]` matte) cleanly onto `raw` with optional erosion & defringe.
pub fn apply_ai_alpha_matte(
    raw: &RgbaImage,
    alpha_mask: &RgbaImage,
    threshold: u8,
    erode_px: u32,
) -> RgbaImage {
    let (w, h) = raw.dimensions();
    if w == 0 || h == 0 {
        return raw.clone();
    }
    let resized_mask;
    let mask_ref = if alpha_mask.dimensions() == (w, h) {
        alpha_mask
    } else {
        resized_mask = imageops::resize(alpha_mask, w, h, FilterType::Triangle);
        &resized_mask
    };
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let rp = raw.get_pixel(x, y);
            let mp = mask_ref.get_pixel(x, y);
            let val = if mp[0] == 0 && mp[1] == 0 && mp[2] == 0 && mp[3] < 255 {
                mp[3]
            } else {
                ((299 * mp[0] as u32 + 587 * mp[1] as u32 + 114 * mp[2] as u32) / 1000) as u8
            };
            if val >= threshold {
                out.put_pixel(x, y, Rgba([rp[0], rp[1], rp[2], 255]));
            } else {
                out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            }
        }
    }
    if erode_px > 0 {
        out = erode_alpha(&out, erode_px);
    }
    defringe_matte(&out, dominant_border_color(raw), 0.75)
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

pub fn defringe_matte(img: &RgbaImage, key: Rgb, strength: f32) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w < 2 || h < 2 {
        return img.clone();
    }
    let str_clamped = strength.clamp(0.0, 1.0);
    let mut is_boundary = vec![false; (w as usize) * (h as usize)];
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y)[3] == 0 {
                continue;
            }
            let on_edge = x == 0
                || y == 0
                || x + 1 == w
                || y + 1 == h
                || img.get_pixel(x - 1, y)[3] == 0
                || img.get_pixel(x + 1, y)[3] == 0
                || img.get_pixel(x, y - 1)[3] == 0
                || img.get_pixel(x, y + 1)[3] == 0;
            if on_edge {
                is_boundary[(y as usize) * (w as usize) + (x as usize)] = true;
            }
        }
    }

    let mut out = img.clone();
    for y in 0..h {
        for x in 0..w {
            if !is_boundary[(y as usize) * (w as usize) + (x as usize)] {
                continue;
            }
            let p = *img.get_pixel(x, y);
            let self_rgb = [p[0], p[1], p[2]];
            let d_self = (rgb_dist_sq(self_rgb, key) as f32).sqrt();

            let mut n4 = 0u32;
            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx < w && ny < h && img.get_pixel(nx, ny)[3] > 0 {
                    n4 += 1;
                }
            }
            if n4 <= 1 && d_self < 55.0 {
                out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                continue;
            }

            let mut inner_sum = [0u32; 3];
            let mut inner_cnt = 0u32;
            let mut fallback_sum = [0u32; 3];
            let mut fallback_cnt = 0u32;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let np = *img.get_pixel(nx as u32, ny as u32);
                    if np[3] == 0 {
                        continue;
                    }
                    let nidx = (ny as usize) * (w as usize) + (nx as usize);
                    if !is_boundary[nidx] {
                        inner_sum[0] += np[0] as u32;
                        inner_sum[1] += np[1] as u32;
                        inner_sum[2] += np[2] as u32;
                        inner_cnt += 1;
                    } else {
                        let d_n = (rgb_dist_sq([np[0], np[1], np[2]], key) as f32).sqrt();
                        if d_n > d_self + 10.0 {
                            fallback_sum[0] += np[0] as u32;
                            fallback_sum[1] += np[1] as u32;
                            fallback_sum[2] += np[2] as u32;
                            fallback_cnt += 1;
                        }
                    }
                }
            }

            let (sum, cnt) = if inner_cnt > 0 {
                (inner_sum, inner_cnt)
            } else {
                (fallback_sum, fallback_cnt)
            };
            if cnt == 0 {
                continue;
            }
            let inner_rgb = [
                (sum[0] / cnt) as u8,
                (sum[1] / cnt) as u8,
                (sum[2] / cnt) as u8,
            ];
            let d_inner = (rgb_dist_sq(inner_rgb, key) as f32).sqrt();
            let key_sat = key[0].max(key[1]).max(key[2]).saturating_sub(key[0].min(key[1]).min(key[2]));
            let (t_strong, t_soft, g_strong, g_soft) = if key_sat >= 120 {
                (95.0, 175.0, 15.0, 25.0)
            } else {
                (65.0, 130.0, 20.0, 35.0)
            };
            let blend = if d_self < t_strong && d_inner > d_self + g_strong {
                str_clamped
            } else if d_self < t_soft && d_inner > d_self + g_soft {
                (str_clamped * 0.78).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if blend > 0.0 {
                let mut nr = (p[0] as f32 * (1.0 - blend) + inner_rgb[0] as f32 * blend)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let mut ng = (p[1] as f32 * (1.0 - blend) + inner_rgb[1] as f32 * blend)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let mut nb = (p[2] as f32 * (1.0 - blend) + inner_rgb[2] as f32 * blend)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                match detect_chroma_kind(key) {
                    Some("green") if ng > nr.max(nb) => {
                        let cap = nr.max(nb) as f32;
                        ng = (ng as f32 * (1.0 - str_clamped) + cap * str_clamped)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                    }
                    Some("magenta") if nr.min(nb) > ng && (nr as i32 - nb as i32).abs() <= 50 => {
                        let cap = (ng.max(inner_rgb[0].min(inner_rgb[2]))) as f32;
                        nr = (nr as f32 * (1.0 - str_clamped) + cap * str_clamped).round().clamp(0.0, 255.0) as u8;
                        nb = (nb as f32 * (1.0 - str_clamped) + cap * str_clamped).round().clamp(0.0, 255.0) as u8;
                    }
                    _ => {}
                }
                out.put_pixel(x, y, Rgba([nr, ng, nb, p[3]]));
            } else {
                match detect_chroma_kind(key) {
                    Some("green") if p[1] > p[0].max(p[2]) => {
                        let cap = p[0].max(p[2]) as f32;
                        let ng = (p[1] as f32 * (1.0 - str_clamped) + cap * str_clamped).round().clamp(0.0, 255.0) as u8;
                        out.put_pixel(x, y, Rgba([p[0], ng, p[2], p[3]]));
                    }
                    Some("magenta") if p[0].min(p[2]) > p[1] && (p[0] as i32 - p[2] as i32).abs() <= 50 => {
                        let cap = p[1] as f32;
                        let nr = (p[0] as f32 * (1.0 - str_clamped) + cap * str_clamped).round().clamp(0.0, 255.0) as u8;
                        let nb = (p[2] as f32 * (1.0 - str_clamped) + cap * str_clamped).round().clamp(0.0, 255.0) as u8;
                        out.put_pixel(x, y, Rgba([nr, p[1], nb, p[3]]));
                    }
                    _ => {}
                }
            }
        }
    }
    out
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
    let (w, h) = img.dimensions();
    let full_extent = grid.ox == 0 && grid.oy == 0 && w > 0 && h > 0;
    let x_bounds = |rx: u32| -> (u32, u32) {
        if full_extent {
            let x0 = ((rx as u64 * w as u64) / cols as u64) as u32;
            let x1 = (((rx as u64 + 1) * w as u64) / cols as u64) as u32;
            (x0.min(w), x1.max(x0 + 1).min(w))
        } else {
            let x0 = (grid.ox + rx * grid.cell_w).min(w);
            (x0, (x0 + grid.cell_w).min(w))
        }
    };
    let y_bounds = |ry: u32| -> (u32, u32) {
        if full_extent {
            let y0 = ((ry as u64 * h as u64) / rows as u64) as u32;
            let y1 = (((ry as u64 + 1) * h as u64) / rows as u64) as u32;
            (y0.min(h), y1.max(y0 + 1).min(h))
        } else {
            let y0 = (grid.oy + ry * grid.cell_h).min(h);
            (y0, (y0 + grid.cell_h).min(h))
        }
    };
    match method {
        "nearest" => imageops::resize(img, cols, rows, FilterType::Nearest),
        "box" => imageops::resize(img, cols, rows, FilterType::Triangle),
        "center" => {
            let mut out = RgbaImage::new(cols, rows);
            for ry in 0..rows {
                for rx in 0..cols {
                    let sx = if full_extent {
                        (((rx as u64 * 2 + 1) * w as u64) / (cols as u64 * 2)).min(w.saturating_sub(1) as u64) as u32
                    } else {
                        (grid.ox + rx * grid.cell_w + grid.cell_w / 2).min(w.saturating_sub(1))
                    };
                    let sy = if full_extent {
                        (((ry as u64 * 2 + 1) * h as u64) / (rows as u64 * 2)).min(h.saturating_sub(1) as u64) as u32
                    } else {
                        (grid.oy + ry * grid.cell_h + grid.cell_h / 2).min(h.saturating_sub(1))
                    };
                    let p = *img.get_pixel(sx, sy);
                    let a = if p[3] > 127 { 255 } else { 0 };
                    out.put_pixel(rx, ry, if a == 0 { Rgba([0, 0, 0, 0]) } else { Rgba([p[0], p[1], p[2], 255]) });
                }
            }
            out
        }
        "dominant" => {
            let mut out = RgbaImage::new(cols, rows);
            for ry in 0..rows {
                let (y0, y1) = y_bounds(ry);
                for rx in 0..cols {
                    let (x0, x1) = x_bounds(rx);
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
            for ry in 0..rows {
                let (y0, y1) = y_bounds(ry);
                for rx in 0..cols {
                    let (x0, x1) = x_bounds(rx);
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

/// `keep_main` for video frames: also keeps pieces of at least
/// `near_ratio` of the main body that lie within 5% of its height (3 px at
/// least), and bridges the gap with the raw frame's pixels that are not
/// plate by colour distance. The magenta key's hue rule takes Wan's dark
/// violet hilt and crossguard, leaving a raised pale blade 4-14 px off the
/// hand (5-7% of the body), which `keep_main` then dropped (GPU rounds
/// 19-20). Debris near the body was at most 0.8% of it.
pub fn reattach_near(raw: &RgbaImage, keyed: &RgbaImage, key: Rgb, tol: u32, min_ratio: f32, near_ratio: f32) -> RgbaImage {
    let (w, h) = keyed.dimensions();
    let (wu, hu) = (w as usize, h as usize);
    let mask: Vec<bool> = keyed.pixels().map(|p| p[3] > 0).collect();
    let mut comps = components(&mask, wu, hu);
    if comps.len() <= 1 {
        return keyed.clone();
    }
    comps.sort_by_key(|c| std::cmp::Reverse(c.len()));
    let max_len = comps[0].len();
    let (top, bot) = comps[0].iter().fold((usize::MAX, 0), |(t, b), &(_, y)| (t.min(y), b.max(y)));
    let r = ((bot.saturating_sub(top) + 1) as f32 * 0.05).round().max(3.0) as u16;
    // Chessboard distance from a set of pixels, up to r.
    let dist_from = |seed: &[(usize, usize)]| {
        let mut d = vec![u16::MAX; wu * hu];
        let mut q = VecDeque::new();
        for &(x, y) in seed {
            d[y * wu + x] = 0;
            q.push_back((x, y));
        }
        while let Some((x, y)) = q.pop_front() {
            let dv = d[y * wu + x];
            if dv >= r {
                continue;
            }
            for ny in y.saturating_sub(1)..(y + 2).min(hu) {
                for nx in x.saturating_sub(1)..(x + 2).min(wu) {
                    let k = ny * wu + nx;
                    if d[k] == u16::MAX {
                        d[k] = dv + 1;
                        q.push_back((nx, ny));
                    }
                }
            }
        }
        d
    };
    let d_main = dist_from(&comps[0]);
    let same_size = raw.dimensions() == keyed.dimensions();
    let tol_sq = (tol * tol) as i32;
    let mut out = keyed.clone();
    let touches_main = |c: &[(usize, usize)]| c.iter().any(|&(x, y)| d_main[y * wu + x] <= r);
    // Pieces to re-join: at least near_ratio of the body and by it.
    let near: Vec<&Vec<(usize, usize)>> = comps[1..]
        .iter()
        .filter(|c| (c.len() as f32) < max_len as f32 * min_ratio && c.len() as f32 >= max_len as f32 * near_ratio && touches_main(c))
        .collect();
    let near_px: Vec<(usize, usize)> = near.iter().flat_map(|c| c.iter().copied()).collect();
    let d_near = dist_from(&near_px);
    // Drop the rest first, except a small piece lying between the body and a
    // re-joined piece: the elf's gold crossguard keys out as its own 170-260
    // px piece, and dropping it after the bridge ran through it opened the
    // gap again (round 24).
    for c in comps.iter().skip(1) {
        let big = c.len() as f32 >= max_len as f32 * min_ratio;
        let is_near = near.iter().any(|n| std::ptr::eq(*n, c));
        let between = c.iter().any(|&(x, y)| d_main[y * wu + x] <= r && d_near[y * wu + x] <= r);
        if !big && !is_near && !between {
            for &(x, y) in c {
                out.put_pixel(x as u32, y as u32, Rgba([0, 0, 0, 0]));
            }
        }
    }
    for c in near {
        if !same_size {
            continue;
        }
        let d_piece = dist_from(c);
        for k in 0..wu * hu {
            if !mask[k] && d_main[k] <= r && d_piece[k] <= r {
                let (x, y) = ((k % wu) as u32, (k / wu) as u32);
                let p = raw.get_pixel(x, y);
                if rgb_dist_sq([p[0], p[1], p[2]], key) > tol_sq {
                    out.put_pixel(x, y, Rgba([p[0], p[1], p[2], 255]));
                }
            }
        }
        // Still apart (the gap was plate-coloured: a 2 px gap stayed in 4 of
        // 96 elf frames, round 23): run the blade into the hand along the
        // shortest way down the distance field, 2 px wide, in its own colour.
        let opaque = |o: &RgbaImage, k: usize| o.get_pixel((k % wu) as u32, (k / wu) as u32)[3] > 0;
        let mut seen = vec![false; wu * hu];
        let mut q: VecDeque<usize> = c.iter().map(|&(x, y)| y * wu + x).collect();
        for &k in &q {
            seen[k] = true;
        }
        let mut joined = false;
        while let Some(k) = q.pop_front() {
            if d_main[k] == 0 {
                joined = true;
                break;
            }
            let (x, y) = (k % wu, k / wu);
            for ny in y.saturating_sub(1)..(y + 2).min(hu) {
                for nx in x.saturating_sub(1)..(x + 2).min(wu) {
                    let nk = ny * wu + nx;
                    if !seen[nk] && d_main[nk] <= r && opaque(&out, nk) {
                        seen[nk] = true;
                        q.push_back(nk);
                    }
                }
            }
        }
        if joined {
            continue;
        }
        let Some(&(sx, sy)) = c.iter().min_by_key(|&&(x, y)| d_main[y * wu + x]) else { continue };
        let col = *keyed.get_pixel(sx as u32, sy as u32);
        let (mut x, mut y) = (sx, sy);
        while d_main[y * wu + x] > 0 {
            let mut next = (x, y);
            for ny in y.saturating_sub(1)..(y + 2).min(hu) {
                for nx in x.saturating_sub(1)..(x + 2).min(wu) {
                    if d_main[ny * wu + nx] < d_main[next.1 * wu + next.0] {
                        next = (nx, ny);
                    }
                }
            }
            if next == (x, y) {
                break;
            }
            (x, y) = next;
            for (px, py) in [(x, y), (x + 1, y), (x, y + 1)] {
                if px < wu && py < hu && !opaque(&out, py * wu + px) {
                    out.put_pixel(px as u32, py as u32, col);
                }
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
                let mut sm = imageops::resize(f, nw, nh, FilterType::Triangle);
                for px in sm.pixels_mut() {
                    if px[3] > 127 {
                        px[3] = 255;
                    } else {
                        *px = Rgba([0, 0, 0, 0]);
                    }
                }
                sm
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
    frames_from_sheet_positioned(sheet, n)
        .into_iter()
        .map(|(img, _)| img)
        .collect()
}

pub fn strip_floor_line(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w < 16 || h < 16 {
        return img.clone();
    }
    let y_start = (h as f32 * 0.60).floor() as u32;
    let min_cov = ((w as f32 * 0.65).ceil() as u32).max(1);
    let max_bar_h = (h / 20).max(8);

    let mut is_bar_row = vec![false; h as usize];
    for y in y_start..h {
        let mut opaque = 0u32;
        let mut dark_mono = 0u32;
        for x in 0..w {
            let p = img.get_pixel(x, y);
            if p[3] > 20 {
                opaque += 1;
                let luma = (299 * (p[0] as u32) + 587 * (p[1] as u32) + 114 * (p[2] as u32)) / 1000;
                let sat = p[0].max(p[1]).max(p[2]).saturating_sub(p[0].min(p[1]).min(p[2]));
                if luma < 70 && sat < 40 {
                    dark_mono += 1;
                }
            }
        }
        if opaque >= min_cov && dark_mono * 100 >= opaque * 80 {
            is_bar_row[y as usize] = true;
        }
    }

    let mut out = img.clone();
    let mut y = y_start as usize;
    while y < h as usize {
        if !is_bar_row[y] {
            y += 1;
            continue;
        }
        let ys = y;
        while y < h as usize && is_bar_row[y] {
            y += 1;
        }
        let band_h = (y - ys) as u32;
        if band_h <= max_bar_h {
            for ry in ys..y {
                for x in 0..w {
                    out.put_pixel(x, ry as u32, Rgba([0, 0, 0, 0]));
                }
            }
        }
    }
    out
}

pub fn frames_from_sheet_positioned(sheet: &RgbaImage, n: usize) -> Vec<(RgbaImage, u32)> {
    let (w, h) = sheet.dimensions();
    if w == 0 || h == 0 || n == 0 {
        return vec![];
    }
    let mx = ((w as f32 * 0.04) as u32).max(2).min(w / 10);
    let my = ((h as f32 * 0.04) as u32).max(2).min(h / 10);
    let mut row_sum = vec![0usize; h as usize];
    for y in my..h.saturating_sub(my) {
        for x in mx..w.saturating_sub(mx) {
            if sheet.get_pixel(x, y)[3] > 20 {
                row_sum[y as usize] += 1;
            }
        }
    }

    // Detect row bands with noise-band filtering
    let mut raw_bands: Vec<(u32, u32, usize)> = Vec::new();
    let mut in_band = false;
    let mut start = 0usize;
    for (y, &cnt) in row_sum.iter().enumerate() {
        if cnt > 0 && !in_band {
            in_band = true;
            start = y;
        } else if cnt == 0 && in_band {
            in_band = false;
            if y - start > 4 {
                let mass: usize = row_sum[start..y].iter().sum();
                raw_bands.push((start as u32, y as u32, mass));
            }
        }
    }
    if in_band && h as usize - start > 4 {
        let mass: usize = row_sum[start..h as usize].iter().sum();
        raw_bands.push((start as u32, h, mass));
    }

    let min_bh = (h / 12).max(5);
    let max_mass = raw_bands.iter().map(|b| b.2).max().unwrap_or(0);
    let mut y_bands: Vec<(u32, u32)> = raw_bands
        .iter()
        .filter(|&&(y0, y1, mass)| (y1 - y0) >= min_bh && mass * 10 >= max_mass)
        .map(|&(y0, y1, _)| (y0, y1))
        .collect();
    if y_bands.is_empty() {
        if let Some(&(y0, y1, _)) = raw_bands.iter().max_by_key(|b| b.2) {
            y_bands.push((y0, y1));
        } else {
            y_bands.push((0, h));
        }
    } else if y_bands.len() > 1 {
        // Distinguish a single-row sheet with vertical split (e.g. jump apex vs grounded pose at different X)
        // from a true multi-row grid (rows stacked at overlapping X columns).
        let band_cols: Vec<Vec<bool>> = y_bands
            .iter()
            .map(|&(y0, y1)| {
                let mut cols = vec![false; w as usize];
                for x in mx..w.saturating_sub(mx) {
                    if (y0..y1).any(|y| sheet.get_pixel(x, y)[3] > 20) {
                        cols[x as usize] = true;
                    }
                }
                cols
            })
            .collect();
        let mut high_x_overlap = false;
        for i in 0..band_cols.len().saturating_sub(1) {
            let c0 = band_cols[i].iter().filter(|&&b| b).count();
            let c1 = band_cols[i + 1].iter().filter(|&&b| b).count();
            let min_cols = c0.min(c1).max(1);
            let overlap = band_cols[i]
                .iter()
                .zip(band_cols[i + 1].iter())
                .filter(|(&a, &b)| a && b)
                .count();
            if overlap * 100 >= min_cols * 35 {
                high_x_overlap = true;
                break;
            }
        }
        if !high_x_overlap {
            let min_y0 = y_bands.iter().map(|b| b.0).min().unwrap_or(0);
            let max_y1 = y_bands.iter().map(|b| b.1).max().unwrap_or(h);
            y_bands = vec![(min_y0, max_y1)];
        } else {
            // If the first row alone already holds >= n distinct poses, slice only row 0 for consistency.
            let (r0_y0, r0_y1) = y_bands[0];
            let mut r0_runs = 0usize;
            let mut in_r = false;
            let mut r_start = 0u32;
            for x in mx..w.saturating_sub(mx) {
                let any = (r0_y0..r0_y1).any(|y| sheet.get_pixel(x, y)[3] > 20);
                if any && !in_r {
                    in_r = true;
                    r_start = x;
                } else if !any && in_r {
                    in_r = false;
                    if x - r_start > 4 {
                        r0_runs += 1;
                    }
                }
            }
            if in_r && w.saturating_sub(mx) - r_start > 4 {
                r0_runs += 1;
            }
            if r0_runs >= n {
                y_bands = vec![(r0_y0, r0_y1)];
            }
        }
    }

    let band_count = y_bands.len().max(1);
    let max_gap = (w as usize / (n.max(1) * 12)).max(2);
    let mut pieces = Vec::new();

    for (bi, &(y0, y1)) in y_bands.iter().enumerate() {
        let target_for_band = if band_count == 1 {
            n
        } else {
            let rem = n.saturating_sub(pieces.len());
            if bi + 1 == band_count {
                rem.max(1)
            } else {
                (n / band_count).max(1)
            }
        };

        let band_img = if band_count > 1 {
            strip_floor_line(&imageops::crop_imm(sheet, 0, y0, w, y1 - y0).to_image())
        } else {
            imageops::crop_imm(sheet, 0, y0, w, y1 - y0).to_image()
        };
        let bh = band_img.height();

        let mut r_cols = vec![0usize; w as usize];
        for y in 0..bh {
            for x in mx..w.saturating_sub(mx) {
                if band_img.get_pixel(x, y)[3] > 20 {
                    r_cols[x as usize] += 1;
                }
            }
        }
        let mut runs: Vec<(usize, usize, usize)> = Vec::new();
        let mut in_run = false;
        let mut xs = 0usize;
        for (x, &cnt) in r_cols.iter().enumerate() {
            if cnt > 0 && !in_run {
                in_run = true;
                xs = x;
            } else if cnt == 0 && in_run {
                in_run = false;
                if x - xs > 2 {
                    let mass: usize = r_cols[xs..x].iter().sum();
                    runs.push((xs, x, mass));
                }
            }
        }
        if in_run && w as usize - xs > 2 {
            let mass: usize = r_cols[xs..w as usize].iter().sum();
            runs.push((xs, w as usize, mass));
        }

        // Merge tiny adjacent satellite runs (e.g., detached weapon tips/sparks) into nearest neighbor
        let mut merged = true;
        while merged && runs.len() > 1 {
            merged = false;
            for i in 0..runs.len() {
                let (a0, a1, am) = runs[i];
                let mut best_nbr: Option<(usize, usize)> = None; // (nbr_idx, gap)
                if i > 0 {
                    let gap = a0.saturating_sub(runs[i - 1].1);
                    if gap <= max_gap {
                        best_nbr = Some((i - 1, gap));
                    }
                }
                if i + 1 < runs.len() {
                    let gap = runs[i + 1].0.saturating_sub(a1);
                    if gap <= max_gap && best_nbr.is_none_or(|(_, bg)| gap < bg) {
                        best_nbr = Some((i + 1, gap));
                    }
                }
                if let Some((ni, _)) = best_nbr {
                    let (b0, b1, bm) = runs[ni];
                    let small = am.min(bm);
                    let large = am.max(bm).max(1);
                    if small * 100 < large * 15 {
                        let lo = i.min(ni);
                        let hi = i.max(ni);
                        runs[lo] = (a0.min(b0), a1.max(b1), am + bm);
                        runs.remove(hi);
                        merged = true;
                        break;
                    }
                }
            }
        }

        // Drop isolated tiny noise runs as long as at least 1 run remains
        if runs.len() > 1 {
            let max_run_mass = runs.iter().map(|r| r.2).max().unwrap_or(0);
            let filtered: Vec<(usize, usize, usize)> = runs
                .iter()
                .copied()
                .filter(|&(rx0, rx1, mass)| (rx1 - rx0) > 4 && mass * 100 >= max_run_mass * 8)
                .collect();
            if !filtered.is_empty() {
                runs = filtered;
            }
        }

        // If more runs than target_for_band: first merge only small satellite fragments, then evenly subsample
        if runs.len() > target_for_band && runs.len() > 1 {
            let mut masses: Vec<usize> = runs.iter().map(|r| r.2).collect();
            masses.sort_unstable();
            let median_mass = masses[masses.len() / 2].max(1);
            let mut merged_sat = true;
            while runs.len() > target_for_band && runs.len() > 1 && merged_sat {
                merged_sat = false;
                let mut best: Option<(usize, usize, usize)> = None; // (small_idx, nbr_idx, gap)
                for i in 0..runs.len() {
                    if runs[i].2 * 100 >= median_mass * 35 {
                        continue;
                    }
                    if i > 0 {
                        let gap = runs[i].0.saturating_sub(runs[i - 1].1);
                        if gap <= max_gap * 2 && best.is_none_or(|(_, _, bg)| gap < bg) {
                            best = Some((i, i - 1, gap));
                        }
                    }
                    if i + 1 < runs.len() {
                        let gap = runs[i + 1].0.saturating_sub(runs[i].1);
                        if gap <= max_gap * 2 && best.is_none_or(|(_, _, bg)| gap < bg) {
                            best = Some((i, i + 1, gap));
                        }
                    }
                }
                if let Some((si, ni, _)) = best {
                    let lo = si.min(ni);
                    let hi = si.max(ni);
                    let a = runs[lo];
                    let b = runs[hi];
                    runs[lo] = (a.0.min(b.0), a.1.max(b.1), a.2 + b.2);
                    runs.remove(hi);
                    merged_sat = true;
                }
            }
            if runs.len() > target_for_band {
                let total_r = runs.len();
                let sampled: Vec<(usize, usize, usize)> = (0..target_for_band)
                    .map(|i| {
                        let idx = if target_for_band <= 1 {
                            0
                        } else {
                            ((i as f32 * (total_r - 1) as f32) / (target_for_band - 1) as f32).round() as usize
                        };
                        runs[idx.min(total_r - 1)]
                    })
                    .collect();
                runs = sampled;
            }
        }

        // If fewer runs than expected, only split a run that is genuinely multi-pose (>= 1.65x median width)
        while runs.len() < target_for_band && !runs.is_empty() {
            let mut widths: Vec<usize> = runs.iter().map(|&(a, b, _)| b - a).collect();
            widths.sort_unstable();
            let ref_w = if widths.len() == 2 {
                widths[0].max(1) as f32
            } else if widths.len() % 2 == 0 && widths.len() >= 2 {
                ((widths[widths.len() / 2 - 1] + widths[widths.len() / 2]) as f32 * 0.5).max(1.0)
            } else {
                widths[widths.len() / 2].max(1) as f32
            };
            let (idx, &(rx0, rx1, _)) = runs
                .iter()
                .enumerate()
                .max_by_key(|(_, (a, b, _))| b - a)
                .unwrap();
            let rw = rx1 - rx0;
            if rw < 16 || (runs.len() > 1 && (rw as f32) < ref_w * 1.65) {
                break;
            }
            let margin = rw / 5;
            let search_lo = rx0 + margin;
            let search_hi = rx1 - margin;
            if search_lo >= search_hi {
                break;
            }
            let split_x = (search_lo..search_hi)
                .min_by_key(|&x| r_cols[x])
                .unwrap_or((rx0 + rx1) / 2);
            let m0: usize = r_cols[rx0..split_x].iter().sum();
            let m1: usize = r_cols[split_x + 1..rx1].iter().sum();
            runs.splice(idx..=idx, [(rx0, split_x, m0), (split_x + 1, rx1, m1)]);
        }

        // Find lowest opaque pixel in this band as the band floor baseline
        let mut band_bottom = 0u32;
        for y in (0..bh).rev() {
            let any = (mx..w.saturating_sub(mx)).any(|x| band_img.get_pixel(x, y)[3] > 20);
            if any {
                band_bottom = y;
                break;
            }
        }

        for (x0, x1, _) in runs {
            let mut crop = imageops::crop_imm(&band_img, x0 as u32, 0, (x1 - x0) as u32, bh).to_image();
            let (cw, ch) = crop.dimensions();
            if cw >= 5 && ch >= 2 {
                let mask: Vec<bool> = crop.pixels().map(|p| p[3] > 20).collect();
                let comps = components(&mask, cw as usize, ch as usize);
                if comps.len() > 1 {
                    let max_area = comps.iter().map(|c| c.len()).max().unwrap_or(0);
                    let mid_lo = (cw as usize) / 5;
                    let mid_hi = (cw as usize).saturating_sub(mid_lo);
                    for comp in comps {
                        if comp.len() * 100 < max_area * 15 {
                            let touches_cut = comp.iter().any(|&(x, _)| x == 0 || x + 1 == cw as usize);
                            let enters_mid = comp.iter().any(|&(x, _)| x >= mid_lo && x < mid_hi);
                            if touches_cut && !enters_mid {
                                for (px, py) in comp {
                                    crop.put_pixel(px as u32, py as u32, Rgba([0, 0, 0, 0]));
                                }
                            }
                        }
                    }
                }
            }
            let mut max_oy = 0u32;
            let mut any_op = false;
            for py in 0..crop.height() {
                for px in 0..crop.width() {
                    if crop.get_pixel(px, py)[3] > 0 {
                        any_op = true;
                        max_oy = max_oy.max(py);
                    }
                }
            }
            let elev = if any_op {
                band_bottom.saturating_sub(max_oy)
            } else {
                0
            };
            pieces.push((trim(&crop, 0), elev));
        }
    }

    if pieces.is_empty() {
        let cw = (w / n as u32).max(1);
        for i in 0..n as u32 {
            let crop = imageops::crop_imm(sheet, i * cw, 0, cw.min(w - i * cw), h).to_image();
            pieces.push((trim(&crop, 0), 0));
        }
    }
    pieces.truncate(n);
    pieces
}

pub fn stabilize_frames(
    frames: &[RgbaImage],
    normalize_height: bool,
    anchor: &str,
    pad: u32,
) -> Vec<RgbaImage> {
    let pairs: Vec<(RgbaImage, u32)> = frames.iter().map(|f| (f.clone(), 0)).collect();
    stabilize_frames_with_elevations(&pairs, normalize_height, anchor, false, pad)
}

pub fn stabilize_frames_with_elevations(
    frames: &[(RgbaImage, u32)],
    normalize_height: bool,
    anchor: &str,
    preserve_elevation: bool,
    pad: u32,
) -> Vec<RgbaImage> {
    if frames.is_empty() {
        return vec![];
    }
    let mut trimmed: Vec<RgbaImage> = frames.iter().map(|(f, _)| trim(f, 0)).collect();
    let elevs: Vec<u32> = frames.iter().map(|(_, e)| *e).collect();

    if normalize_height && !preserve_elevation && trimmed.len() >= 2 {
        let mut heights: Vec<u32> = trimmed
            .iter()
            .filter(|f| f.pixels().any(|p| p[3] > 127))
            .map(|f| f.height())
            .filter(|&h| h > 0)
            .collect();
        if heights.len() >= 2 {
            heights.sort_unstable();
            let mid = heights.len() / 2;
            let median_h = if heights.len() % 2 == 1 {
                heights[mid] as f32
            } else {
                (heights[mid - 1] as f32 + heights[mid] as f32) * 0.5
            };
            for f in &mut trimmed {
                let (fw, fh) = f.dimensions();
                if fh == 0 || fw == 0 {
                    continue;
                }
                let s = (median_h / fh as f32).clamp(0.82, 1.22);
                if (s - 1.0).abs() > 0.03 {
                    let nw = ((fw as f32 * s).round() as u32).max(1);
                    let nh = ((fh as f32 * s).round() as u32).max(1);
                    let filter = if s < 1.0 { FilterType::Lanczos3 } else { FilterType::Triangle };
                    let mut rs = imageops::resize(f, nw, nh, filter);
                    for px in rs.pixels_mut() {
                        if px[3] > 127 {
                            px[3] = 255;
                        } else {
                            *px = Rgba([0, 0, 0, 0]);
                        }
                    }
                    *f = trim(&rs, 0);
                }
            }
        }
    }

    // Horizontal center-of-mass (column-squared-weighted torso centroid)
    let mut cx_list = Vec::with_capacity(trimmed.len());
    let mut max_left = 1u32;
    let mut max_right = 1u32;
    for f in &trimmed {
        let (fw, fh) = f.dimensions();
        let mut wsum = 0.0f64;
        let mut xwsum = 0.0f64;
        for x in 0..fw {
            let mut col_cnt = 0usize;
            for y in 0..fh {
                if f.get_pixel(x, y)[3] > 127 {
                    col_cnt += 1;
                }
            }
            if col_cnt > 0 {
                let wt = (col_cnt as f64) * (col_cnt as f64);
                wsum += wt;
                xwsum += (x as f64) * wt;
            }
        }
        let cx = if wsum > 0.0 {
            xwsum / wsum
        } else {
            fw as f64 * 0.5
        };
        let left_ext = (cx.ceil() as u32).max(1);
        let right_ext = ((fw as f64 - cx).ceil().max(0.0) as u32).max(1);
        max_left = max_left.max(left_ext);
        max_right = max_right.max(right_ext);
        cx_list.push(cx);
    }
    let mw = (max_left + max_right).max(1) + 2 * pad;

    // Vertical anchoring
    let mut y_offsets = Vec::with_capacity(trimmed.len());
    let mh = if preserve_elevation {
        let max_total = trimmed
            .iter()
            .zip(elevs.iter())
            .map(|(f, &e)| f.height().saturating_add(e))
            .max()
            .unwrap_or(1)
            .max(1);
        let mh = max_total + 2 * pad;
        for (f, &e) in trimmed.iter().zip(elevs.iter()) {
            let yi = mh.saturating_sub(pad + f.height() + e);
            y_offsets.push(yi);
        }
        mh
    } else {
        match anchor {
            "center" => {
                let mut cy_list = Vec::with_capacity(trimmed.len());
                let mut max_top = 1u32;
                let mut max_bot = 1u32;
                for f in &trimmed {
                    let (fw, fh) = f.dimensions();
                    let mut wsum = 0.0f64;
                    let mut ywsum = 0.0f64;
                    for y in 0..fh {
                        let mut row_cnt = 0usize;
                        for x in 0..fw {
                            if f.get_pixel(x, y)[3] > 127 {
                                row_cnt += 1;
                            }
                        }
                        if row_cnt > 0 {
                            let wt = row_cnt as f64;
                            wsum += wt;
                            ywsum += (y as f64) * wt;
                        }
                    }
                    let cy = if wsum > 0.0 { ywsum / wsum } else { fh as f64 * 0.5 };
                    let top_ext = (cy.ceil() as u32).max(1);
                    let bot_ext = ((fh as f64 - cy).ceil().max(0.0) as u32).max(1);
                    max_top = max_top.max(top_ext);
                    max_bot = max_bot.max(bot_ext);
                    cy_list.push(cy);
                }
                let mh = (max_top + max_bot).max(1) + 2 * pad;
                for (i, f) in trimmed.iter().enumerate() {
                    let yi = (pad + max_top)
                        .saturating_sub(cy_list[i].round() as u32)
                        .min(mh.saturating_sub(f.height()));
                    y_offsets.push(yi);
                }
                mh
            }
            "top_center" => {
                let mh = trimmed.iter().map(|f| f.height()).max().unwrap_or(1) + 2 * pad;
                y_offsets.resize(trimmed.len(), pad);
                mh
            }
            _ => {
                let mut above_list = Vec::with_capacity(trimmed.len());
                let mut max_above = 1u32;
                let mut max_below = 0u32;
                for f in &trimmed {
                    let (fw, fh) = f.dimensions();
                    let mut row_counts = vec![0usize; fh as usize];
                    let mut total_opaque = 0usize;
                    for y in 0..fh {
                        let mut rc = 0usize;
                        for x in 0..fw {
                            if f.get_pixel(x, y)[3] > 127 {
                                rc += 1;
                            }
                        }
                        row_counts[y as usize] = rc;
                        total_opaque += rc;
                    }
                    let foot_y = if total_opaque == 0 {
                        fh.saturating_sub(1)
                    } else {
                        let thresh = ((total_opaque as f32 * 0.015).round() as usize).max(2);
                        let mut cum = 0usize;
                        let mut found = fh.saturating_sub(1);
                        for y in (0..fh).rev() {
                            cum += row_counts[y as usize];
                            if cum >= thresh {
                                found = y;
                                break;
                            }
                        }
                        found.max(fh.saturating_sub(5))
                    };
                    let above = (foot_y + 1).min(fh);
                    let below = fh.saturating_sub(above);
                    max_above = max_above.max(above);
                    max_below = max_below.max(below);
                    above_list.push(above);
                }
                let mh = (max_above + max_below).max(1) + 2 * pad;
                for (i, f) in trimmed.iter().enumerate() {
                    let yi = (pad + max_above)
                        .saturating_sub(above_list[i])
                        .min(mh.saturating_sub(f.height()));
                    y_offsets.push(yi);
                }
                mh
            }
        }
    };

    trimmed
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut canvas = RgbaImage::new(mw, mh);
            let xi = (pad + max_left)
                .saturating_sub(cx_list[i].round() as u32)
                .min(mw.saturating_sub(f.width()));
            let yi = y_offsets[i];
            imageops::overlay(&mut canvas, f, xi as i64, yi as i64);
            canvas
        })
        .collect()
}

/// Locks static/near-static pixels across consecutive quantized frames to eliminate
/// palette "boiling" shimmer while preserving genuine motion (large Oklab deltas).
pub fn stabilize_temporal_pixels(frames: &mut [RgbaImage], strength: f32) {
    if frames.len() < 2 || strength <= 0.0 {
        return;
    }
    let s = strength.clamp(0.0, 1.0);
    let max_de = s * 0.22;
    let max_de_sq = max_de * max_de;

    for t in 1..frames.len() {
        let (prev_slice, cur_slice) = frames.split_at_mut(t);
        let prev = &prev_slice[t - 1];
        let cur = &mut cur_slice[0];
        let (w, h) = cur.dimensions();
        if prev.dimensions() != (w, h) {
            continue;
        }
        for y in 0..h {
            for x in 0..w {
                let p_px = prev.get_pixel(x, y);
                let c_px = *cur.get_pixel(x, y);
                if p_px[3] <= 127 || c_px[3] <= 127 {
                    continue;
                }
                if p_px[0] == c_px[0] && p_px[1] == c_px[1] && p_px[2] == c_px[2] {
                    continue;
                }
                let p_lab = rgb_to_oklab([
                    p_px[0] as f32,
                    p_px[1] as f32,
                    p_px[2] as f32,
                ]);
                let c_lab = rgb_to_oklab([
                    c_px[0] as f32,
                    c_px[1] as f32,
                    c_px[2] as f32,
                ]);
                let dl = p_lab[0] - c_lab[0];
                let da = p_lab[1] - c_lab[1];
                let db = p_lab[2] - c_lab[2];
                if dl * dl + da * da + db * db <= max_de_sq {
                    cur.put_pixel(x, y, Rgba([p_px[0], p_px[1], p_px[2], c_px[3]]));
                }
            }
        }
    }
}

#[allow(dead_code)]
pub fn align_frames(frames: &[RgbaImage], pad: u32) -> Vec<RgbaImage> {
    stabilize_frames(frames, false, "bottom_center", pad)
}

pub fn pick_contrasting_key_color(sprite: &RgbaImage) -> Rgb {
    let candidates: [Rgb; 3] = [[0, 230, 64], [240, 0, 240], [0, 180, 255]];
    let (w, h) = sprite.dimensions();
    let total = (w as usize) * (h as usize);
    let step = (total / 4000).max(1);
    let samples: Vec<Rgb> = sprite
        .pixels()
        .step_by(step)
        .filter(|p| p[3] > 127)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    if samples.is_empty() {
        return candidates[0];
    }
    let p5_idx = (samples.len() / 20).min(samples.len() - 1);
    let mut best = candidates[0];
    let mut best_score = 0u64;
    for cand in candidates {
        let mut dists: Vec<i32> = samples.iter().map(|&px| rgb_dist_sq(px, cand)).collect();
        dists.sort_unstable();
        let score = (dists[p5_idx] as u64) * 3 + (dists[0] as u64);
        if score > best_score {
            best_score = score;
            best = cand;
        }
    }
    best
}

pub fn prepare_wan_start_plate_with_bg(
    sprite: &RgbaImage,
    video_size: u32,
    anchor: &str,
    bg: Rgb,
    fill_ratio: f32,
) -> RgbaImage {
    let sz = video_size.max(64);
    let mut plate = RgbaImage::from_pixel(sz, sz, Rgba([bg[0], bg[1], bg[2], 255]));
    let clean = trim(sprite, 0);
    if clean.width() == 0 || clean.height() == 0 {
        return plate;
    }
    let pl = wan_plate_placement(clean.width(), clean.height(), sz, anchor, fill_ratio);
    let filter = if pl.scale < 1.0 { FilterType::Lanczos3 } else { FilterType::Nearest };
    let resized = imageops::resize(&clean, pl.w, pl.h, filter);
    imageops::overlay(&mut plate, &resized, pl.x, pl.y);
    plate
}

/// Where `prepare_wan_start_plate_with_bg` puts a trimmed `w x h` sprite on
/// an `sz` plate: scaled size, top-left corner and the scale (whole numbers
/// when enlarging, so pixel art stays crisp).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlatePlacement {
    pub w: u32,
    pub h: u32,
    pub x: i64,
    pub y: i64,
    pub scale: f32,
}

pub fn wan_plate_placement(w: u32, h: u32, sz: u32, anchor: &str, fill_ratio: f32) -> PlatePlacement {
    let ratio = fill_ratio.clamp(0.25, 0.90);
    let target = (sz as f32 * ratio).round().max(16.0);
    let raw = (target / w.max(1) as f32).min(target / h.max(1) as f32);
    let scale = if raw < 1.0 { raw } else { raw.floor().max(1.0) };
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    let x = ((sz.saturating_sub(nw)) / 2) as i64;
    let y = if anchor == "center" {
        ((sz.saturating_sub(nh)) / 2) as i64
    } else if anchor == "top_center" {
        ((sz as f32 * 0.14).round() as i64).min(sz.saturating_sub(nh) as i64)
    } else {
        let floor_y = (sz as f32 * 0.86).round() as i64;
        (floor_y - nh as i64).max(0)
    };
    PlatePlacement { w: nw, h: nh, x, y, scale }
}

/// Puts a generated posed figure (keyed, any resolution) on a clean plate
/// at the anchor's pixel scale: `fig` is resized by `fig_scale` to plate
/// pixels, snapped to the anchor's pixel grid (`px` plate pixels per sprite
/// pixel) so it reads like the upscaled anchor, feet centred at
/// (`cx`, `ground`).
pub fn place_pose_on_plate(fig: &RgbaImage, fig_scale: f32, px: u32, sz: u32, cx: f32, ground: f32, bg: Rgb) -> RgbaImage {
    let mut plate = RgbaImage::from_pixel(sz, sz, Rgba([bg[0], bg[1], bg[2], 255]));
    let clean = trim(fig, 0);
    if clean.width() == 0 || clean.height() == 0 {
        return plate;
    }
    let px = px.max(1);
    let gw = (((clean.width() as f32 * fig_scale) / px as f32).round() as u32).max(1);
    let gh = (((clean.height() as f32 * fig_scale) / px as f32).round() as u32).max(1);
    let mut small = imageops::resize(&clean, gw, gh, FilterType::Lanczos3);
    for p in small.pixels_mut() {
        if p[3] > 127 {
            p[3] = 255;
        } else {
            *p = Rgba([0, 0, 0, 0]);
        }
    }
    let big = imageops::resize(&small, gw * px, gh * px, FilterType::Nearest);
    let x = (cx - big.width() as f32 / 2.0).round() as i64;
    let y = (ground - big.height() as f32).round() as i64;
    imageops::overlay(&mut plate, &big, x, y);
    plate
}

pub fn prepare_wan_start_plate(sprite: &RgbaImage, video_size: u32, anchor: &str) -> RgbaImage {
    prepare_wan_start_plate_with_bg(sprite, video_size, anchor, [255, 255, 255], 0.56)
}

#[allow(dead_code)]
pub fn pick_video_keyframes(raw_frames: &[RgbaImage], target_n: usize, loop_anim: bool) -> Vec<RgbaImage> {
    pick_video_keyframes_ex(raw_frames, target_n, loop_anim, false)
}

pub fn pick_video_keyframes_ex(
    raw_frames: &[RgbaImage],
    target_n: usize,
    loop_anim: bool,
    cyclic: bool,
) -> Vec<RgbaImage> {
    pick_video_keyframe_indices(raw_frames, target_n, loop_anim, cyclic)
        .into_iter()
        .map(|idx| raw_frames[idx].clone())
        .collect()
}

/// Evenly sample one revolution, excluding the repeated endpoint. The caller supplies
/// one turn's frame count, not the length of an extended orbit.
pub fn orbit_direction_indices(turn_frames: usize, directions: usize) -> anyhow::Result<Vec<usize>> {
    anyhow::ensure!(directions > 0 && turn_frames >= directions, "Not enough orbit samples for one revolution");
    if turn_frames == directions { return Ok((0..directions).collect()); }
    Ok((0..directions).map(|slot| (slot * (turn_frames - 1) + directions / 2) / directions).collect())
}

pub fn pick_video_keyframe_indices(
    raw_frames: &[RgbaImage],
    target_n: usize,
    loop_anim: bool,
    cyclic: bool,
) -> Vec<usize> {
    if raw_frames.is_empty() || target_n == 0 {
        return vec![];
    }
    let n = target_n.min(raw_frames.len());
    if n == 1 {
        return vec![0];
    }

    let l1_region = |a: &RgbaImage, b: &RgbaImage, y_start_frac: f32| -> f64 {
        let (aw, ah) = a.dimensions();
        let (bw, bh) = b.dimensions();
        if aw != bw || ah != bh || aw == 0 || ah == 0 {
            return f64::MAX;
        }
        let step_x = (aw / 48).max(1);
        let step_y = (ah / 48).max(1);
        let y0 = ((ah as f32 * y_start_frac).floor() as u32).min(ah.saturating_sub(1));
        let mut sum = 0u64;
        let mut cnt = 0u64;
        for y in (y0..ah).step_by(step_y as usize) {
            for x in (0..aw).step_by(step_x as usize) {
                let pa = a.get_pixel(x, y);
                let pb = b.get_pixel(x, y);
                sum += (pa[0] as i32 - pb[0] as i32).unsigned_abs() as u64
                    + (pa[1] as i32 - pb[1] as i32).unsigned_abs() as u64
                    + (pa[2] as i32 - pb[2] as i32).unsigned_abs() as u64;
                cnt += 3;
            }
        }
        sum as f64 / cnt.max(1) as f64
    };
    let l1_dist = |a: &RgbaImage, b: &RgbaImage| -> f64 { l1_region(a, b, 0.0) };

    let m = raw_frames.len();
    if cyclic && loop_anim && m >= n + 4 {
        let cycle_dist = |a: &RgbaImage, b: &RgbaImage| -> f64 {
            0.4 * l1_region(a, b, 0.0) + 0.6 * l1_region(a, b, 0.5)
        };
        let mut d0 = Vec::with_capacity(m);
        for f in raw_frames {
            let d = cycle_dist(&raw_frames[0], f);
            d0.push(if d.is_finite() { d } else { 0.0 });
        }
        let peak_d0 = d0.iter().skip(1).copied().fold(0.0f64, f64::max);
        let min_peak_t = (n / 2).max(3).min(m - 1);
        let mut peak_t = min_peak_t;
        if peak_d0 > 0.0 {
            for t in min_peak_t..m {
                if d0[t] >= peak_d0 * 0.70 {
                    let next_drop = t + 1 == m || d0[t] >= d0[t + 1];
                    if next_drop {
                        peak_t = t;
                        break;
                    }
                }
            }
        }
        let scan_start = (peak_t + 3).max(n).min(m - 1);
        let mut period_t = None;
        if peak_d0 > 0.0 {
            for t in scan_start..m {
                let is_min = d0[t] <= d0[t - 1] && (t + 1 == m || d0[t] <= d0[t + 1]);
                if is_min && d0[t] <= peak_d0 * 0.72 {
                    period_t = Some(t);
                    break;
                }
            }
        }
        let t_end = period_t.unwrap_or_else(|| {
            let fallback_hi = (n * 3).max(16).min(m - 1);
            let mut best_t = scan_start;
            let mut best_v = f64::MAX;
            for t in scan_start..=fallback_hi {
                if d0[t] < best_v {
                    best_v = d0[t];
                    best_t = t;
                }
            }
            best_t
        }).max(n);

        let mut cum = vec![0.0f64; t_end + 1];
        let mut step_sum = 0.0f64;
        let mut steps = Vec::with_capacity(t_end);
        for k in 1..=t_end {
            let d = l1_dist(&raw_frames[k - 1], &raw_frames[k]);
            let v = if d.is_finite() { d } else { 0.0 };
            steps.push(v);
            step_sum += v;
        }
        let floor_d = ((step_sum / t_end.max(1) as f64) * 0.05).max(1e-6);
        for k in 1..=t_end {
            cum[k] = cum[k - 1] + steps[k - 1].max(floor_d);
        }
        let total_arc = cum[t_end].max(1e-6);

        let mut indices = Vec::with_capacity(n);
        indices.push(0usize);
        for i in 1..n {
            let target_arc = (i as f64 / n as f64) * total_arc;
            let prev = *indices.last().unwrap();
            let lo = prev + 1;
            let hi = (t_end - 1) - (n - 1 - i);
            let mut best_k = lo.min(t_end - 1);
            let mut best_err = f64::MAX;
            for k in lo..=hi.max(lo).min(t_end - 1) {
                let err = (cum[k] - target_arc).abs();
                if err < best_err {
                    best_err = err;
                    best_k = k;
                }
            }
            indices.push(best_k);
        }
        return indices;
    }
    let mut delta = vec![0.0f64; m];
    for k in 1..m {
        let d = l1_dist(&raw_frames[k - 1], &raw_frames[k]);
        delta[k] = if d.is_finite() { d } else { 0.0 };
    }

    let (peak_idx, &peak_delta) = delta
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or((0, &0.0));

    let mut end_idx = m - 1;
    if peak_delta > 0.0 {
        let thresh = peak_delta * 0.12;
        while end_idx > peak_idx.max(n - 1) && delta[end_idx] < thresh {
            end_idx -= 1;
        }
    }

    if loop_anim && end_idx >= 8 {
        let search_start = ((end_idx as f32 * 0.65).floor() as usize)
            .max(n - 1)
            .min(end_idx);
        let mut best_i = end_idx;
        let mut best_d = f64::MAX;
        for i in search_start..=end_idx {
            let d = l1_dist(&raw_frames[0], &raw_frames[i]);
            if d < best_d {
                best_d = d;
                best_i = i;
            }
        }
        if best_d < l1_dist(&raw_frames[0], &raw_frames[end_idx]) * 0.92 {
            end_idx = best_i;
        }
    }

    let active_len = end_idx + 1;
    if active_len <= n {
        return (0..active_len).collect();
    }

    let mean_delta = delta[1..=end_idx].iter().sum::<f64>() / (end_idx.max(1) as f64);
    let floor_d = (mean_delta * 0.05).max(1e-6);
    let mut cum = vec![0.0f64; active_len];
    for k in 1..active_len {
        cum[k] = cum[k - 1] + delta[k].max(floor_d);
    }
    let total_arc = cum[end_idx].max(1e-6);

    let mut indices = Vec::with_capacity(n);
    indices.push(0usize);
    for i in 1..(n - 1) {
        let target_arc = (i as f64 / (n - 1) as f64) * total_arc;
        let prev = *indices.last().unwrap();
        let lo = prev + 1;
        let hi = end_idx - (n - 1 - i);
        let mut best_k = lo;
        let mut best_err = f64::MAX;
        for k in lo..=hi {
            let err = (cum[k] - target_arc).abs();
            if err < best_err {
                best_err = err;
                best_k = k;
            }
        }
        indices.push(best_k);
    }
    indices.push(end_idx);

    indices
}

/// Deepens a shallow crouch: Wan keeps a chibi body and only bends the
/// knees a little (82-88% of standing height, GPU rounds 6-9), while a
/// long-legged character drops to 69%. When the deepest frame dips less
/// than 25%, the lower body (below the chin: rows past 55% of the standing
/// height)
/// of every lowered frame is squashed toward the feet so the deepest
/// reaches a 30% dip. Squashing the whole figure flattened the head, helmet
/// and face (GPU round 14). Frame 0 is the standing anchor. Pieces are
/// trimmed frames with their elevations.
pub fn deepen_crouch(pieces: &mut [(RgbaImage, u32)]) {
    deepen_crouch_to(pieces, 0.30);
}

/// `deepen_crouch` with the deepest frame lowered by `target` of the
/// standing height (a dodge ducks less than a crouch). Runs when the
/// deepest dip is 3% to `target` - 5%.
pub fn deepen_crouch_to(pieces: &mut [(RgbaImage, u32)], target: f32) {
    let Some(h0) = pieces.first().map(|p| body_height(&p.0) as f32) else { return };
    if h0 < 8.0 {
        return;
    }
    let dip = |h: u32| 1.0 - h as f32 / h0;
    let dmax = pieces.iter().map(|p| dip(body_height(&p.0))).fold(0f32, f32::max);
    if !(0.03..target - 0.05).contains(&dmax) {
        return;
    }
    let gain = (target / dmax).min(4.0);
    for (img, _) in pieces.iter_mut() {
        let d = dip(body_height(img));
        if d <= 0.01 || img.width() == 0 {
            continue;
        }
        squash_lower(img, h0, (h0 * (1.0 - gain * d)).round() as u32);
    }
}

/// First row of the body proper: the first row at least a quarter as wide
/// as the median row. A sword raised above the head (a few px a row) is not
/// body; counting it made a dodge frame read as standing tall and squashed
/// its legs to a kneel (GPU round 21). A quarter of the widest row skipped
/// the hood and helmet, since a level sword is the widest row (round 22).
fn body_top(img: &RgbaImage) -> u32 {
    let (w, h) = img.dimensions();
    let widths: Vec<u32> = (0..h).map(|y| (0..w).filter(|&x| img.get_pixel(x, y)[3] > 127).count() as u32).collect();
    let mut nz: Vec<u32> = widths.iter().copied().filter(|&c| c > 0).collect();
    nz.sort_unstable();
    let med = nz.get(nz.len() / 2).copied().unwrap_or(0);
    widths.iter().position(|&c| c > 0 && c * 4 >= med).unwrap_or(0) as u32
}

/// Body height without a raised weapon (see `body_top`).
fn body_height(img: &RgbaImage) -> u32 {
    img.height().saturating_sub(body_top(img))
}

/// Lowers a frame's body to `target` rows by squashing only the part below
/// the chin, measured from the standing body height `h0`: the head keeps its
/// rows from the top while the body lowers. 40% and 50% of the lowered
/// frame cut into the elf's jaw (GPU rounds 15-16; its chin sits at 51% of
/// standing height). Rows above the body (a raised sword) stay as they are.
fn squash_lower(img: &mut RgbaImage, h0: f32, target: u32) {
    let (w, h) = img.dimensions();
    let bt = body_top(img);
    if w == 0 || target >= h - bt {
        return;
    }
    let top_h = (bt + (h0 * 0.55).round() as u32).min(h.saturating_sub(2));
    let bot_h = h - top_h;
    let new_bot = (bt + target).saturating_sub(top_h).max((bot_h as f32 * 0.3).round() as u32).max(1);
    let top = imageops::crop_imm(img, 0, 0, w, top_h).to_image();
    let bot = imageops::crop_imm(img, 0, top_h, w, bot_h).to_image();
    let bot = imageops::resize(&bot, w, new_bot, FilterType::Nearest);
    let mut out = RgbaImage::new(w, top_h + new_bot);
    imageops::overlay(&mut out, &top, 0, 0);
    imageops::overlay(&mut out, &bot, 0, top_h as i64);
    *img = out;
}

/// Duck for a dodge: the deepest frame goes down to `target` of frame 0's
/// height. Wan ducks only 3-8% and sometimes not at all (round 20, seed
/// 505 at 3% read as standing), so below a 6% dip the duck follows a sine
/// over the clip instead of Wan's own dip. Frames already lower stay.
pub fn duck_dodge(pieces: &mut [(RgbaImage, u32)], target: f32) {
    let n = pieces.len();
    let Some(h0) = pieces.first().map(|p| body_height(&p.0) as f32) else { return };
    if n < 3 || h0 < 8.0 {
        return;
    }
    let dips: Vec<f32> = pieces.iter().map(|p| (1.0 - body_height(&p.0) as f32 / h0).max(0.0)).collect();
    let dmax = dips.iter().copied().fold(0f32, f32::max);
    if dmax >= target {
        return;
    }
    let weights: Vec<f32> = if dmax >= 0.06 {
        dips.iter().map(|d| d / dmax).collect()
    } else {
        (0..n).map(|i| (std::f32::consts::PI * i as f32 / (n - 1) as f32).sin()).collect()
    };
    for ((img, _), wt) in pieces.iter_mut().zip(weights) {
        if wt > 0.05 {
            squash_lower(img, h0, (h0 * (1.0 - target * wt)).round() as u32);
        }
    }
}

/// Duck-back dodge: leans each frame back, away from `facing` (+1 right,
/// -1 left), toward 15 degrees on the deepest frame and none on the start
/// stance. The weight follows the dip from frame 0's height, or a sine over
/// the clip when Wan barely ducks. Only adds what the frame's own lean
/// (head band vs hip band) lacks, and never leans a frame forward.
pub fn lean_dodge(pieces: &mut [(RgbaImage, u32)], facing: Option<f32>) {
    let Some(f) = facing else { return };
    let n = pieces.len();
    let Some(h0) = pieces.first().map(|p| body_height(&p.0) as f32) else { return };
    if n < 3 || h0 < 8.0 {
        return;
    }
    let dips: Vec<f32> = pieces.iter().map(|p| (1.0 - body_height(&p.0) as f32 / h0).max(0.0)).collect();
    let dmax = dips.iter().copied().fold(0f32, f32::max);
    let weights: Vec<f32> = if dmax >= 0.03 {
        dips.iter().map(|d| d / dmax).collect()
    } else {
        (0..n).map(|i| (std::f32::consts::PI * i as f32 / (n - 1) as f32).sin()).collect()
    };
    let band_mx = |img: &RgbaImage, y0: u32, y1: u32| -> Option<f32> {
        let mut xs: Vec<u32> = Vec::new();
        for y in y0..y1.min(img.height()) {
            for x in 0..img.width() {
                if img.get_pixel(x, y)[3] > 127 {
                    xs.push(x);
                }
            }
        }
        xs.sort_unstable();
        xs.get(xs.len() / 2).map(|&x| x as f32)
    };
    for ((img, _), wt) in pieces.iter_mut().zip(weights) {
        let (w, h) = img.dimensions();
        let lean = match (
            band_mx(img, (h as f32 * 0.06) as u32, (h as f32 * 0.24) as u32),
            band_mx(img, (h as f32 * 0.5) as u32, (h as f32 * 0.65) as u32),
        ) {
            (Some(head), Some(hip)) => ((head - hip) * f).atan2(h as f32 * 0.42).to_degrees(),
            _ => 0.0,
        };
        // Degrees to add backward.
        let add = (15.0 * wt + lean).clamp(0.0, 20.0);
        if add < 2.0 {
            continue;
        }
        let t = add.to_radians().tan();
        let extra = ((h.saturating_sub(1)) as f32 * t).ceil() as u32;
        let mut out = RgbaImage::new(w + extra, h);
        for y in 0..h {
            // Rows above the feet move away from the facing side.
            let up = ((h - 1 - y) as f32 * t).round() as u32;
            let shift = if f > 0.0 { extra - up.min(extra) } else { up };
            for x in 0..w {
                let p = *img.get_pixel(x, y);
                if p[3] > 0 {
                    out.put_pixel(x + shift, y, p);
                }
            }
        }
        *img = out;
    }
}

/// Run that Wan plays as an upright jog on chibi characters (GPU rounds
/// 6-9): leans the figure forward to about 12 degrees with a shear when its
/// head sits less than 9 degrees ahead of its hips, and bounces it twice a
/// cycle. `facing` is +1 right / -1 left; without it (front/back views)
/// only the bounce is added. Returns true when it set elevations, so the
/// caller keeps them (heights are evened here, since the caller then skips
/// its own height normalisation).
pub fn exaggerate_run(pieces: &mut [(RgbaImage, u32)], facing: Option<f32>) -> bool {
    let n = pieces.len();
    if n < 4 {
        return false;
    }
    let mut hs: Vec<u32> = pieces.iter().map(|p| p.0.height()).collect();
    hs.sort_unstable();
    let h0 = hs[n / 2] as f32;
    if h0 < 8.0 {
        return false;
    }
    let opaque = |img: &RgbaImage, x: u32, y: u32| img.get_pixel(x, y)[3] > 127;
    // Median x of a band of rows: a sword held out front or a trailing cape
    // pulled the mean and read an upright knight as leaning 14 deg (round 14).
    let band_mx = |img: &RgbaImage, y0: u32, y1: u32| -> Option<f32> {
        let mut xs: Vec<u32> = Vec::new();
        for y in y0..y1.min(img.height()) {
            for x in 0..img.width() {
                if opaque(img, x, y) {
                    xs.push(x);
                }
            }
        }
        xs.sort_unstable();
        xs.get(xs.len() / 2).map(|&x| x as f32)
    };
    if let Some(f) = facing {
        let mut leans: Vec<f32> = pieces
            .iter()
            .filter_map(|(img, _)| {
                let h = img.height();
                // Skip the top rows: a plume or hat tail curling back read
                // as a backward lean (GPU round 15).
                let head = band_mx(img, (h as f32 * 0.06) as u32, (h as f32 * 0.24) as u32)?;
                let hip = band_mx(img, (h as f32 * 0.5) as u32, (h as f32 * 0.65) as u32)?;
                Some(((head - hip) * f).atan2(h as f32 * 0.42).to_degrees())
            })
            .collect();
        leans.sort_by(|a, b| a.total_cmp(b));
        let lean = leans.get(leans.len() / 2).copied().unwrap_or(0.0);
        if lean < 9.0 {
            let t = (12.0 - lean).min(18.0).to_radians().tan();
            for (img, _) in pieces.iter_mut() {
                let (w, h) = img.dimensions();
                let extra = ((h.saturating_sub(1)) as f32 * t).ceil() as u32;
                let mut out = RgbaImage::new(w + extra, h);
                for y in 0..h {
                    // Rows above the feet move toward the facing side.
                    let up = ((h - 1 - y) as f32 * t).round() as u32;
                    let shift = if f > 0.0 { up } else { extra - up.min(extra) };
                    for x in 0..w {
                        let p = *img.get_pixel(x, y);
                        if p[3] > 0 {
                            out.put_pixel(x + shift, y, p);
                        }
                    }
                }
                *img = out;
            }
        }
    }
    // Already airborne (a real flight phase, over 5% of the height): keep Wan's motion.
    if pieces.iter().any(|p| p.1 as f32 > h0 * 0.05) {
        return false;
    }
    // Even out heights first (the caller skips its normalisation when it
    // keeps elevations; heights jumped 100-110% in round 14).
    for (img, _) in pieces.iter_mut() {
        let (w, h) = img.dimensions();
        let s = (h0 / h.max(1) as f32).clamp(0.9, 1.1);
        if (s - 1.0).abs() > 0.03 {
            let nw = ((w as f32 * s).round() as u32).max(1);
            let nh = ((h as f32 * s).round() as u32).max(1);
            *img = imageops::resize(img, nw, nh, FilterType::Nearest);
        }
    }
    // Two bounces per cycle on a regular beat: each half-cycle lifts its
    // middle frames. The phase follows the leg spread (narrow = passing =
    // up); lifting "every narrow frame" gave 0 4 4 4 0 0 0 4 (round 14).
    let strides: Vec<f32> = pieces
        .iter()
        .map(|(img, _)| {
            let h = img.height();
            let (mut lo, mut hi) = (u32::MAX, 0u32);
            for y in (h as f32 * 0.8) as u32..h {
                for x in 0..img.width() {
                    if opaque(img, x, y) {
                        lo = lo.min(x);
                        hi = hi.max(x);
                    }
                }
            }
            hi.saturating_sub(lo) as f32
        })
        .collect();
    let mean = strides.iter().sum::<f32>() / n as f32;
    let half = (n / 2).max(2);
    let lifted = |phase: usize, i: usize| {
        let k = (i + phase) % half;
        k >= half / 4 && k < half / 4 + half.div_ceil(2)
    };
    let best_phase = (0..half)
        .max_by(|&a, &b| {
            let score = |p: usize| (0..n).map(|i| if lifted(p, i) { mean - strides[i] } else { strides[i] - mean }).sum::<f32>();
            score(a).total_cmp(&score(b))
        })
        .unwrap_or(0);
    let lift = (h0 * 0.05).round().max(1.0) as u32;
    for (i, (_, e)) in pieces.iter_mut().enumerate() {
        *e = if lifted(best_phase, i) { lift } else { 0 };
    }
    true
}

pub fn compute_frame_elevations(keyed_frames: &[RgbaImage]) -> Vec<u32> {
    if keyed_frames.is_empty() {
        return vec![];
    }
    let mut bottoms = Vec::with_capacity(keyed_frames.len());
    let mut global_floor_y = 0u32;
    for f in keyed_frames {
        let (w, h) = f.dimensions();
        let mut bot = None;
        'outer: for y in (0..h).rev() {
            for x in 0..w {
                if f.get_pixel(x, y)[3] > 20 {
                    bot = Some(y);
                    break 'outer;
                }
            }
        }
        if let Some(by) = bot {
            global_floor_y = global_floor_y.max(by);
        }
        bottoms.push(bot);
    }
    bottoms
        .into_iter()
        .map(|b| b.map(|by| global_floor_y.saturating_sub(by)).unwrap_or(0))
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

#[derive(Clone, Copy)]
pub(crate) enum FrameDelay {
    Nominal(u32),
    Authored(u32),
}

impl FrameDelay {
    pub(crate) fn nominal(fps: u32) -> Self {
        Self::Nominal(1000 / fps.max(1))
    }

    pub(crate) fn for_frame(fps: u32, durations_ms: Option<&[u32]>, index: usize) -> Self {
        match durations_ms.and_then(|d| d.get(index)) {
            Some(&ms) if ms > 0 => Self::Authored(ms),
            _ => Self::nominal(fps),
        }
    }

    pub(crate) fn ms(self) -> u32 {
        let (Self::Nominal(ms) | Self::Authored(ms)) = self;
        ms.max(20)
    }

    fn gif_centiseconds(self) -> u16 {
        // Legacy FPS playback truncates; only an explicit hold rounds to the nearest tick.
        let ticks = match self {
            Self::Nominal(_) => self.ms() / 10,
            Self::Authored(_) => self.ms().saturating_add(5) / 10,
        };
        ticks.min(u32::from(u16::MAX)) as u16
    }
}

/// Pair each original frame with its own delay before adding the return leg.
pub(crate) fn playback_frames<'a>(
    frames: &'a [RgbaImage], fps: u32, durations_ms: Option<&[u32]>, ping_pong: bool,
) -> Vec<(&'a RgbaImage, FrameDelay)> {
    let mut seq: Vec<_> = frames.iter().enumerate()
        .map(|(i, img)| (img, FrameDelay::for_frame(fps, durations_ms, i)))
        .collect();
    if ping_pong && frames.len() > 2 {
        for i in (1..frames.len() - 1).rev() { seq.push(seq[i]); }
    }
    seq
}

pub fn make_gif_with_durations(
    frames: &[RgbaImage], fps: u32, durations_ms: Option<&[u32]>, scale: u32,
) -> Result<Vec<u8>> {
    encode_timed_gif(&playback_frames(frames, fps, durations_ms, false), scale)
}

pub(crate) fn encode_timed_gif(frames: &[(&RgbaImage, FrameDelay)], scale: u32) -> Result<Vec<u8>> {
    let Some((first, _)) = frames.first() else { return Ok(vec![]); };
    let s = scale.max(1);
    let w = u16::try_from(first.width().saturating_mul(s))?;
    let h = u16::try_from(first.height().saturating_mul(s))?;
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, w, h, &[])?;
        encoder.set_repeat(gif::Repeat::Infinite)?;
        for &(f, delay) in frames {
            let scaled = if s > 1 {
                imageops::resize(f, u32::from(w), u32::from(h), FilterType::Nearest)
            } else {
                f.clone()
            };
            let mut raw = scaled.into_raw();
            let mut frame = gif::Frame::from_rgba_speed(w, h, &mut raw, 10);
            frame.delay = delay.gif_centiseconds();
            frame.dispose = gif::DisposalMethod::Background;
            encoder.write_frame(&frame)?;
        }
    }
    Ok(out)
}

pub fn make_gif(frames: &[RgbaImage], fps: u32, scale: u32) -> Result<Vec<u8>> {
    make_gif_with_durations(frames, fps, None, scale)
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
        let g = GridInfo {
            cell_w: (img.width() / tw.max(1)).max(1),
            cell_h: (img.height() / th.max(1)).max(1),
            ox: 0,
            oy: 0,
            cols: tw.max(1),
            rows: th.max(1),
            reliable: true,
        };
        snap_to_grid(img, &g, snap_mode)
    } else if let Some(tw) = target_w {
        let th = ((img.height() as f32 * (tw as f32 / img.width().max(1) as f32)).round() as u32).max(1);
        let g = GridInfo {
            cell_w: (img.width() / tw.max(1)).max(1),
            cell_h: (img.height() / th.max(1)).max(1),
            ox: 0,
            oy: 0,
            cols: tw.max(1),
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
        if omode != "inline" {
            let (qw, qh) = q.dimensions();
            let touches_border = (0..qw).any(|x| q.get_pixel(x, 0)[3] > 0 || q.get_pixel(x, qh.saturating_sub(1))[3] > 0)
                || (0..qh).any(|y| q.get_pixel(0, y)[3] > 0 || q.get_pixel(qw.saturating_sub(1), y)[3] > 0);
            if touches_border && qw > 0 && qh > 0 {
                let mut padded = RgbaImage::new(qw + 2, qh + 2);
                imageops::overlay(&mut padded, &q, 1, 1);
                q = padded;
            }
        }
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

pub fn make_iso_diamond_tile(
    top_tex: &RgbaImage,
    side_tex: Option<&RgbaImage>,
    tile_w: u32,
    thickness_px: u32,
    outline_mode: &str,
    outline_color: &str,
) -> RgbaImage {
    let tw_out = (tile_w.clamp(16, 256) / 2).max(8) * 2;
    let th_out = tw_out / 2;
    let thick = thickness_px.min(64);
    let full_h = th_out + thick;
    let mut out = RgbaImage::new(tw_out, full_h);

    let (sw, sh) = top_tex.dimensions();
    if sw == 0 || sh == 0 {
        return out;
    }
    let half_w = tw_out as f32 * 0.5;
    let half_h = th_out as f32 * 0.5;
    let mut bottom_y: Vec<Option<u32>> = vec![None; tw_out as usize];

    for y in 0..th_out {
        for x in 0..tw_out {
            let dx = (x as f32 + 0.5) - half_w;
            let dy = (y as f32 + 0.5) - half_h;
            if (dx.abs() / half_w) + (dy.abs() / half_h) <= 1.0005 {
                let u = ((dx / half_w + dy / half_h) * 0.5).rem_euclid(1.0);
                let v = ((dy / half_h - dx / half_w) * 0.5).rem_euclid(1.0);
                let sx = ((u * sw as f32) as u32).min(sw - 1);
                let sy = ((v * sh as f32) as u32).min(sh - 1);
                let mut p = *top_tex.get_pixel(sx, sy);
                p[3] = 255;
                out.put_pixel(x, y, p);
                bottom_y[x as usize] = Some(y);
            }
        }
    }

    if thick > 0 {
        // Sample a darkened earthy base color from top_tex when no side_tex is supplied
        let mut avg = [0f32; 3];
        let mut cnt = 0f32;
        for p in top_tex.pixels().step_by(4) {
            if p[3] > 127 {
                avg[0] += p[0] as f32;
                avg[1] += p[1] as f32;
                avg[2] += p[2] as f32;
                cnt += 1.0;
            }
        }
        let base_earth = if cnt > 0.0 {
            [
                (avg[0] / cnt * 0.62 + 28.0).clamp(0.0, 255.0) as u8,
                (avg[1] / cnt * 0.52 + 22.0).clamp(0.0, 255.0) as u8,
                (avg[2] / cnt * 0.44 + 18.0).clamp(0.0, 255.0) as u8,
            ]
        } else {
            [92, 72, 58]
        };

        for x in 0..tw_out {
            let Some(by) = bottom_y[x as usize] else {
                continue;
            };
            // Subtle front-rim bevel highlight on top diamond's front edge
            let top_p = out.get_pixel_mut(x, by);
            top_p[0] = (top_p[0] as u16 + 18).min(255) as u8;
            top_p[1] = (top_p[1] as u16 + 18).min(255) as u8;
            top_p[2] = (top_p[2] as u16 + 18).min(255) as u8;

            let is_left = x < (tw_out / 2);
            let shade = if is_left { 0.84 } else { 0.64 };
            let u_side = if is_left {
                x as f32 / (tw_out as f32 * 0.5).max(1.0)
            } else {
                (x - tw_out / 2) as f32 / (tw_out as f32 * 0.5).max(1.0)
            };

            for dz in 1..=thick {
                let yy = by + dz;
                if yy >= full_h {
                    break;
                }
                let raw_col = if let Some(st) = side_tex {
                    let (stw, sth) = st.dimensions();
                    if stw > 0 && sth > 0 {
                        let sx = ((u_side * stw as f32) as u32).min(stw - 1);
                        let sy = (((dz - 1) as f32 / thick.max(1) as f32) * sth as f32) as u32;
                        let p = st.get_pixel(sx, sy.min(sth - 1));
                        [p[0], p[1], p[2]]
                    } else {
                        base_earth
                    }
                } else {
                    // Grass/top overhang for first 2px, then stratified earth/stone bands
                    if dz <= 2 {
                        let tp = *out.get_pixel(x, by);
                        [
                            (tp[0] as f32 * 0.85) as u8,
                            (tp[1] as f32 * 0.85) as u8,
                            (tp[2] as f32 * 0.85) as u8,
                        ]
                    } else {
                        let band = if ((x / 4 + dz / 3) % 3) == 0 { 0.90 } else { 1.0 };
                        [
                            (base_earth[0] as f32 * band) as u8,
                            (base_earth[1] as f32 * band) as u8,
                            (base_earth[2] as f32 * band) as u8,
                        ]
                    }
                };
                out.put_pixel(
                    x,
                    yy,
                    Rgba([
                        (raw_col[0] as f32 * shade).clamp(0.0, 255.0) as u8,
                        (raw_col[1] as f32 * shade).clamp(0.0, 255.0) as u8,
                        (raw_col[2] as f32 * shade).clamp(0.0, 255.0) as u8,
                        255,
                    ]),
                );
            }
        }
    }

    if outline_mode != "none" {
        out = add_outline(&out, outline_color, outline_mode, false);
    }
    out
}

pub fn iso_tile_preview(
    tile: &RgbaImage,
    tile_w: u32,
    tile_h: u32,
    cols: u32,
    rows: u32,
) -> RgbaImage {
    let cols = cols.clamp(2, 9);
    let rows = rows.clamp(2, 9);
    let (tw, th) = (tile_w.max(2), tile_h.max(2));
    let full_h = tile.height().max(th);
    let pad = 12i64;
    let total_w = ((cols + rows) * (tw / 2)) as i64 + pad * 2;
    let total_h = ((cols + rows) * (th / 2)) as i64 + (full_h - th) as i64 + pad * 2;
    let mut canvas = RgbaImage::from_fn(total_w.max(32) as u32, total_h.max(32) as u32, |x, y| {
        if ((x / 8) + (y / 8)) & 1 == 0 {
            Rgba([29, 27, 43, 255])
        } else {
            Rgba([37, 34, 54, 255])
        }
    });
    let origin_x = ((rows - 1) * (tw / 2)) as i64 + pad;

    // Back-to-front painter's order for clean isometric block overlap
    for depth in 0..=(cols + rows - 2) {
        for r in 0..rows {
            for c in 0..cols {
                if r + c != depth {
                    continue;
                }
                let px = (c as i64 - r as i64) * (tw as i64 / 2) + origin_x;
                let py = (c as i64 + r as i64) * (th as i64 / 2) + pad;
                imageops::overlay(&mut canvas, tile, px, py);
            }
        }
    }
    canvas
}

/// Deterministically slice a `cols x rows` sprite-sheet grid into `cols * rows` cells
/// in row-major order (top-left to bottom-right).
pub fn slice_grid_cells(img: &RgbaImage, cols: u32, rows: u32) -> Vec<RgbaImage> {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let cw = img.width().max(cols);
    let ch = img.height().max(rows);
    let mut out = Vec::with_capacity((cols * rows) as usize);
    for r in 0..rows {
        let y0 = (r * ch) / rows;
        let y1 = ((r + 1) * ch) / rows;
        for c in 0..cols {
            let x0 = (c * cw) / cols;
            let x1 = ((c + 1) * cw) / cols;
            let w = (x1 - x0).max(1);
            let h = (y1 - y0).max(1);
            out.push(imageops::crop_imm(img, x0, y0, w, h).to_image());
        }
    }
    out
}

/// Pull the poses out of a keyed layout sheet by finding the figures themselves rather than
/// trusting the `cols x rows` grid. Image models often ignore the cell grid (one row instead of
/// two, poses straddling a cell edge), and fixed grid slicing then puts two figures in one frame
/// or leaves a frame empty. Detached bits such as a sword tip or a cape edge are joined to their
/// figure by a small dilation before labelling. Figures come back in reading order (rows top to
/// bottom, then left to right), capped at `frames`. Falls back to plain grid cells when fewer
/// than two figures are found.
pub fn extract_layout_figures(img: &RgbaImage, cols: u32, rows: u32, frames: usize) -> Vec<RgbaImage> {
    let grid = || slice_grid_cells(img, cols, rows).into_iter().take(frames).collect::<Vec<_>>();
    let (w, h) = img.dimensions();
    if w < 8 || h < 8 || frames == 0 {
        return grid();
    }
    let (wu, hu) = (w as usize, h as usize);
    let solid: Vec<bool> = img.pixels().map(|p| p[3] > 20).collect();
    let cell = (w / cols.max(1)).min(h / rows.max(1)).max(1);
    let r = (cell / 40).clamp(2, 8) as usize;
    // Separable box dilation: horizontal, then vertical.
    let mut horiz = vec![false; wu * hu];
    for y in 0..hu {
        let row = &solid[y * wu..(y + 1) * wu];
        if !row.iter().any(|&b| b) {
            continue;
        }
        let mut count = 0usize;
        for x in 0..wu + r {
            if x < wu && row[x] {
                count += 1;
            }
            if x > 2 * r && row[x - 2 * r - 1] {
                count -= 1;
            }
            if x >= r && x - r < wu {
                horiz[y * wu + x - r] = count > 0;
            }
        }
    }
    let mut grown = vec![false; wu * hu];
    for x in 0..wu {
        let mut count = 0usize;
        for y in 0..hu + r {
            if y < hu && horiz[y * wu + x] {
                count += 1;
            }
            if y > 2 * r && horiz[(y - 2 * r - 1) * wu + x] {
                count -= 1;
            }
            if y >= r && y - r < hu {
                grown[(y - r) * wu + x] = count > 0;
            }
        }
    }
    let comps = components(&grown, wu, hu);
    // Label map so each crop keeps only its own figure's pixels.
    let mut label = vec![usize::MAX; wu * hu];
    struct Fig {
        id: usize,
        mass: usize,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
    }
    let mut figs: Vec<Fig> = Vec::new();
    for (id, c) in comps.iter().enumerate() {
        let (mut x0, mut y0, mut x1, mut y1, mut mass) = (usize::MAX, usize::MAX, 0, 0, 0);
        for &(x, y) in c {
            label[y * wu + x] = id;
            if solid[y * wu + x] {
                mass += 1;
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
        if mass > 0 {
            figs.push(Fig { id, mass, x0, y0, x1, y1 });
        }
    }
    let max_mass = figs.iter().map(|f| f.mass).max().unwrap_or(0);
    figs.retain(|f| f.mass * 100 >= max_mass * 15);
    if figs.len() < 2 {
        return grid();
    }
    // Reading order: cluster into rows by vertical centre, then sort each row by x.
    let mut heights: Vec<usize> = figs.iter().map(|f| f.y1 - f.y0 + 1).collect();
    heights.sort_unstable();
    let row_gap = (heights[heights.len() / 2] / 2).max(1);
    figs.sort_by_key(|f| (f.y0 + f.y1) / 2);
    let mut rows_of: Vec<Vec<Fig>> = Vec::new();
    for f in figs {
        let cy = (f.y0 + f.y1) / 2;
        match rows_of.last_mut() {
            Some(row) if cy.saturating_sub((row[0].y0 + row[0].y1) / 2) <= row_gap => row.push(f),
            _ => rows_of.push(vec![f]),
        }
    }
    let mut out = Vec::new();
    for mut row in rows_of {
        row.sort_by_key(|f| f.x0 + f.x1);
        for f in row {
            if out.len() >= frames {
                break;
            }
            let (fw, fh) = ((f.x1 - f.x0 + 1) as u32, (f.y1 - f.y0 + 1) as u32);
            let mut crop = RgbaImage::new(fw, fh);
            for y in f.y0..=f.y1 {
                for x in f.x0..=f.x1 {
                    if label[y * wu + x] == f.id {
                        crop.put_pixel((x - f.x0) as u32, (y - f.y0) as u32, *img.get_pixel(x as u32, y as u32));
                    }
                }
            }
            out.push(crop);
        }
    }
    out
}

fn place_sprite_in_slot(
    canvas: &mut RgbaImage,
    sprite: &RgbaImage,
    slot_x: u32,
    slot_y: u32,
    slot_w: u32,
    slot_h: u32,
    fill: f32,
    anchor: &str,
) {
    let trimmed = trim(sprite, 0);
    let src = if trimmed.width() >= 2 && trimmed.height() >= 2 { &trimmed } else { sprite };
    let sw = src.width().max(1) as f32;
    let sh = src.height().max(1) as f32;
    let target_w = (slot_w as f32 * fill).max(1.0);
    let target_h = (slot_h as f32 * fill).max(1.0);
    let scale = (target_w / sw).min(target_h / sh);
    let (nw, nh) = if scale >= 1.5 {
        let k = scale.floor().max(1.0) as u32;
        ((src.width() * k).min(slot_w.max(1)), (src.height() * k).min(slot_h.max(1)))
    } else {
        (((sw * scale).round() as u32).max(1).min(slot_w), ((sh * scale).round() as u32).max(1).min(slot_h))
    };
    let filter = if scale >= 1.5 { FilterType::Nearest } else { FilterType::Lanczos3 };
    let scaled = imageops::resize(src, nw, nh, filter);
    let ox = slot_x + (slot_w.saturating_sub(nw)) / 2;
    let oy = if anchor == "center" {
        slot_y + (slot_h.saturating_sub(nh)) / 2
    } else {
        let margin_b = ((slot_h as f32) * 0.08).round() as u32;
        slot_y + slot_h.saturating_sub(nh + margin_b)
    };
    imageops::overlay(canvas, &scaled, ox as i64, oy as i64);
}

/// Generate an alternating B&W checkerboard pixel-grid guide (`width × height`) to help image models
/// snap shapes onto uniform pixel blocks without mixels.
pub fn make_pixel_grid_guide(width: u32, height: u32, cell_px: u32) -> RgbaImage {
    let w = width.max(16);
    let h = height.max(16);
    let cell = cell_px.clamp(4, 32);
    let light = Rgba([255, 255, 255, 255]);
    let dark = Rgba([216, 216, 216, 255]);
    let mut img = RgbaImage::new(w, h);
    for y in 0..h {
        let cy = y / cell;
        for x in 0..w {
            let cx = x / cell;
            img.put_pixel(x, y, if (cx + cy) % 2 == 0 { light } else { dark });
        }
    }
    img
}

/// Generate a `(cols * cell_w) × (rows * cell_h)` layout canvas guide with subtle 1px corner
/// registration ticks per cell and an optional `anchor` sprite placed in every cell. With the
/// anchor only in cell `(0, 0)` the model was free to redraw the sheet at any scale and layout
/// (tiny figures, one row instead of two); a copy per cell pins one full-size pose to each cell
/// while the img2img denoise still leaves room for the motion.
pub fn make_sheet_layout_guide(
    cols: u32,
    rows: u32,
    cell_w: u32,
    cell_h: u32,
    anchor: Option<&RgbaImage>,
    bg: Rgba<u8>,
) -> RgbaImage {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let cw = cell_w.max(32);
    let ch = cell_h.max(32);
    let total_w = cols * cw;
    let total_h = rows * ch;
    let mut canvas = RgbaImage::from_pixel(total_w, total_h, bg);
    let tick_col = Rgba([
        bg[0].saturating_sub(32),
        bg[1].saturating_sub(32),
        bg[2].saturating_sub(32),
        255,
    ]);
    let tick = (cw.min(ch) / 24).clamp(4, 10);
    for r in 0..rows {
        for c in 0..cols {
            let x0 = c * cw;
            let y0 = r * ch;
            let x1 = x0 + cw - 1;
            let y1 = y0 + ch - 1;
            for d in 0..tick {
                canvas.put_pixel(x0 + d, y0, tick_col);
                canvas.put_pixel(x0, y0 + d, tick_col);
                canvas.put_pixel(x1 - d, y0, tick_col);
                canvas.put_pixel(x1, y0 + d, tick_col);
                canvas.put_pixel(x0 + d, y1, tick_col);
                canvas.put_pixel(x0, y1 - d, tick_col);
                canvas.put_pixel(x1 - d, y1, tick_col);
                canvas.put_pixel(x1, y1 - d, tick_col);
            }
        }
    }
    if let Some(a) = anchor {
        for r in 0..rows {
            for c in 0..cols {
                place_sprite_in_slot(&mut canvas, a, c * cw, r * ch, cw, ch, 0.72, "bottom_center");
            }
        }
    }
    canvas
}

/// Compose `cells` into a uniform `cols x rows` plate of size `(out_w, out_h)` on solid `bg`.
pub fn compose_grid_plate(
    cells: &[RgbaImage],
    cols: u32,
    rows: u32,
    out_w: u32,
    out_h: u32,
    bg: [u8; 3],
    fill: f32,
    anchor: &str,
) -> RgbaImage {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let mut canvas = RgbaImage::from_pixel(out_w.max(cols), out_h.max(rows), Rgba([bg[0], bg[1], bg[2], 255]));
    for (idx, cell) in cells.iter().take((cols * rows) as usize).enumerate() {
        let r = (idx as u32) / cols;
        let c = (idx as u32) % cols;
        let x0 = (c * canvas.width()) / cols;
        let x1 = ((c + 1) * canvas.width()) / cols;
        let y0 = (r * canvas.height()) / rows;
        let y1 = ((r + 1) * canvas.height()) / rows;
        place_sprite_in_slot(&mut canvas, cell, x0, y0, (x1 - x0).max(1), (y1 - y0).max(1), fill, anchor);
    }
    canvas
}

/// Build an init plate + inpaint mask for a `cols x rows` turnaround reference lock:
/// Cell (0, 0) holds `ref_img` and is masked black (`0`, keep/locked, inset 8px),
/// while all other cells are empty `bg` and masked white (`255`, generate from scratch)
/// so front-facing features never bleed into back/side cells.
pub fn compose_turnaround_ref_and_mask(
    ref_img: &RgbaImage,
    cols: u32,
    rows: u32,
    cw: u32,
    ch: u32,
    bg: [u8; 3],
    anchor: &str,
) -> (RgbaImage, RgbaImage) {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let cw = cw.max(cols);
    let ch = ch.max(rows);
    let mut plate = RgbaImage::from_pixel(cw, ch, Rgba([bg[0], bg[1], bg[2], 255]));
    let cell_w = cw / cols;
    let cell_h = ch / rows;
    place_sprite_in_slot(&mut plate, ref_img, 0, 0, cell_w.max(1), cell_h.max(1), 0.74, anchor);

    let mut mask = RgbaImage::from_pixel(cw, ch, Rgba([255, 255, 255, 255]));
    let inset = 8u32.min(cell_w / 4).min(cell_h / 4);
    for y in inset..cell_h.saturating_sub(inset) {
        for x in inset..cell_w.saturating_sub(inset) {
            mask.put_pixel(x, y, Rgba([0, 0, 0, 255]));
        }
    }
    (plate, mask)
}

/// Silhouette checks for one-shot moves that Wan gets wrong on some seeds,
/// run on the raw clip before packing. Frame 0 is the start stance and the
/// camera is fixed, so reaches are measured against it. Returns why the
/// clip fails, or `None` when it passes or the move has no check.
///
/// Dodge (side view only, `facing` +1 right / -1 left): the elf came out
/// stepping forward and kicking. Fails when the shins and feet reach
/// forward more than 15% of the standing height past where they started, or
/// the body's centre moves forward more than 10%.
pub fn move_check(raw: &[RgbaImage], motion: &str, facing: Option<f32>) -> Option<String> {
    let m = motion.to_ascii_lowercase();
    let is_dodge = m
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| matches!(w, "dodge" | "dodging" | "evade" | "evading" | "backstep"));
    let dir = facing?;
    if !is_dodge || raw.len() < 4 {
        return None;
    }
    let masks: Vec<(Vec<bool>, usize, usize)> = raw
        .iter()
        .map(|f| {
            let bg = dominant_border_color(f);
            let k = keep_main(&chroma_key(f, Some(bg), 68, 0, "global"), 0.12);
            (k.pixels().map(|p| p[3] > 127).collect(), k.width() as usize, k.height() as usize)
        })
        .collect();
    let (m0, w, h) = &masks[0];
    let (w, h) = (*w, *h);
    let rows: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| m0[y * w + x])).collect();
    let (&top, &bot) = (rows.first()?, rows.last()?);
    let h0 = (bot - top + 1) as f32;
    if h0 < 16.0 {
        return None;
    }
    // Forward is +x when facing right; flip x for a left-facing clip.
    let fx = |x: usize| if dir < 0.0 { (w - 1 - x) as f32 } else { x as f32 };
    // Shins and feet only: at 45% a sword held at the hip was the front
    // edge, hiding real kicks and flagging the blade as one (round 18).
    let band = (bot as f32 - 0.30 * h0).max(0.0) as usize;
    let front = |mk: &[bool]| {
        (band..h)
            .flat_map(|y| (0..w).filter(move |&x| mk[y * w + x]))
            .map(fx)
            .fold(f32::NAN, f32::max)
    };
    let centre = |mk: &[bool]| {
        let (mut sx, mut n) = (0f32, 0f32);
        for (k, _) in mk.iter().enumerate().filter(|(_, &v)| v) {
            sx += fx(k % w);
            n += 1.0;
        }
        (n > 0.0).then(|| sx / n)
    };
    let (f0, c0) = (front(m0), centre(m0)?);
    let mut reach = 0f32;
    let mut ahead = 0f32;
    for (mk, mw, mh) in &masks[1..] {
        if *mw != w || *mh != h {
            continue;
        }
        let f = front(mk);
        if f.is_finite() && f0.is_finite() {
            reach = reach.max((f - f0) / h0);
        }
        if let Some(c) = centre(mk) {
            ahead = ahead.max((c - c0) / h0);
        }
    }
    if reach > 0.15 {
        Some(format!("dodge kicks forward ({:.0}% of height)", reach * 100.0))
    } else if ahead > 0.10 {
        Some(format!("dodge steps forward ({:.0}% of height)", ahead * 100.0))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reattach_near_bridges_a_cut_off_blade_but_drops_far_debris() {
        let key = [238u8, 10, 234];
        let mut raw = RgbaImage::from_pixel(100, 100, Rgba([key[0], key[1], key[2], 255]));
        let red = Rgba([180, 40, 40, 255]);
        let hilt = Rgba([94, 0, 121, 255]); // dark violet, taken by the hue rule
        for y in 30..90 {
            for x in 30..60 {
                raw.put_pixel(x, y, red); // body, 1800 px
            }
        }
        // 60 rows tall: reach is 3 px.
        for x in 60..62 {
            for y in 40..44 {
                raw.put_pixel(x, y, hilt);
            }
        }
        for x in 62..84 {
            for y in 40..43 {
                raw.put_pixel(x, y, Rgba([150, 185, 195, 255])); // pale blade, 60 px
            }
        }
        for y in 0..10 {
            for x in 85..95 {
                raw.put_pixel(x, y, red); // far debris, 100 px
            }
        }
        let mut keyed = raw.clone();
        for p in keyed.pixels_mut() {
            if *p == Rgba([key[0], key[1], key[2], 255]) || *p == hilt {
                *p = Rgba([0, 0, 0, 0]);
            }
        }
        let k = reattach_near(&raw, &keyed, key, 68, 0.12, 0.02);
        assert!(k.get_pixel(70, 41)[3] > 0, "blade kept");
        assert_eq!(*k.get_pixel(61, 41), hilt, "hilt bridged");
        assert_eq!(k.get_pixel(61, 50)[3], 0, "plate stays keyed");
        assert_eq!(k.get_pixel(90, 5)[3], 0, "debris dropped");
        let m = components(&k.pixels().map(|p| p[3] > 0).collect::<Vec<_>>(), 100, 100);
        assert_eq!(m.len(), 1);
        assert_eq!(keep_main(&keyed, 0.12).get_pixel(70, 41)[3], 0);
        // A plate-coloured gap: the blade is run into the hand.
        let mut gap = keyed.clone();
        for x in 60..62 {
            for y in 40..44 {
                gap.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            }
        }
        let mut raw2 = raw.clone();
        for x in 60..62 {
            for y in 40..44 {
                raw2.put_pixel(x, y, Rgba([key[0], key[1], key[2], 255]));
            }
        }
        let g = reattach_near(&raw2, &gap, key, 68, 0.12, 0.02);
        assert!(g.get_pixel(70, 41)[3] > 0);
        assert_eq!(*g.get_pixel(61, 40), Rgba([150, 185, 195, 255]), "joined in the blade's colour");
        let gm = components(&g.pixels().map(|p| p[3] > 0).collect::<Vec<_>>(), 100, 100);
        assert_eq!(gm.len(), 1);
        // A small crossguard piece touching hand and blade is kept, not
        // dropped as debris after the join check ran through it.
        let mut cg = gap.clone();
        let gold = Rgba([200, 160, 40, 255]);
        let mut raw3 = raw2.clone();
        for (x, y) in [(60, 41), (61, 41), (60, 42), (61, 42)] {
            cg.put_pixel(x, y, gold);
            raw3.put_pixel(x, y, gold);
        }
        let k3 = reattach_near(&raw3, &cg, key, 68, 0.12, 0.02);
        assert_eq!(*k3.get_pixel(61, 41), gold);
        let m3 = components(&k3.pixels().map(|p| p[3] > 0).collect::<Vec<_>>(), 100, 100);
        assert_eq!(m3.len(), 1);
    }

    #[test]
    fn dodge_ducks_and_leans_back_away_from_facing() {
        // Upright 20x100 column; the middle frame ducks 10%.
        let col = |h: u32| (RgbaImage::from_pixel(20, h, Rgba([180, 40, 40, 255])), 0u32);
        let mut p = vec![col(100), col(95), col(90), col(95), col(100)];
        duck_dodge(&mut p, 0.18);
        assert_eq!(p[2].0.height(), 82);
        assert_eq!(p[1].0.height(), 91);
        // A sword raised above the head is not body height: Wan's 10% duck
        // is deepened from the body, and the blade rows keep their shape.
        let raised = |h: u32| {
            let mut f = RgbaImage::new(20, h + 30);
            for y in 0..30 {
                f.put_pixel(10, y, Rgba([200, 220, 230, 255]));
            }
            image::imageops::overlay(&mut f, &col(h).0, 0, 30);
            (f, 0u32)
        };
        // A level sword is the widest row; a narrow hood on top is still body.
        let mut hooded = RgbaImage::new(60, 100);
        for y in 0..100 {
            let (x0, x1) = if y < 12 { (25, 31) } else if y == 50 { (0, 60) } else { (20, 40) };
            for x in x0..x1 {
                hooded.put_pixel(x, y, Rgba([180, 40, 40, 255]));
            }
        }
        assert_eq!(body_top(&hooded), 0);
        let mut sw = vec![col(100), raised(95), raised(90), col(100)];
        duck_dodge(&mut sw, 0.18);
        assert_eq!(body_height(&sw[2].0), 82);
        assert_eq!(sw[2].0.height(), 112);
        // Wan barely ducks: a sine duck over the clip.
        let mut flat = vec![col(100), col(100), col(99), col(100), col(100)];
        duck_dodge(&mut flat, 0.18);
        let hs: Vec<u32> = flat.iter().map(|q| q.0.height()).collect();
        assert_eq!(hs, vec![100, 87, 82, 87, 100]);
        assert_eq!(p[0].0.height(), 100);
        lean_dodge(&mut p, Some(1.0));
        // Start stance untouched; the deepest frame leans back ~15 degrees.
        assert_eq!(p[0].0.width(), 20);
        let (w, h) = p[2].0.dimensions();
        assert!(w > 20 + 15, "{w}");
        let first_x = |img: &RgbaImage, y: u32| (0..img.width()).find(|&x| img.get_pixel(x, y)[3] > 0).unwrap();
        // Facing right: the top sits left of the feet.
        assert!(first_x(&p[2].0, 0) + 15 < first_x(&p[2].0, h - 1));
        // Facing left mirrors it; a figure already leaning back is left alone.
        let mut q = vec![col(100), col(80), col(100)];
        lean_dodge(&mut q, Some(-1.0));
        let (_, qh) = q[1].0.dimensions();
        assert!(first_x(&q[1].0, 0) > first_x(&q[1].0, qh - 1) + 15);
        let mut r = vec![col(100), q[1].clone(), col(100)];
        lean_dodge(&mut r, Some(-1.0));
        assert_eq!(r[1].0.dimensions(), q[1].0.dimensions());
    }

    #[test]
    fn dodge_check_flags_kicks_and_forward_steps() {
        // Green plate, red figure 20 wide x 60 tall with feet at y=70.
        let frame = |dx: i32, kick: bool| {
            let mut f = RgbaImage::from_pixel(100, 80, Rgba([0, 230, 64, 255]));
            for y in 10..70 {
                for x in 40..60 {
                    f.put_pixel((x + dx) as u32, y, Rgba([180, 40, 40, 255]));
                }
            }
            if kick {
                for y in 55..62 {
                    for x in 60..75 {
                        f.put_pixel((x + dx) as u32, y, Rgba([180, 40, 40, 255]));
                    }
                }
            }
            f
        };
        let back: Vec<_> = [0, -4, -8, -6, -2, 0].iter().map(|&d| frame(d, false)).collect();
        assert_eq!(move_check(&back, "dodge", Some(1.0)), None);
        let kick: Vec<_> = (0..6).map(|i| frame(0, i == 3)).collect();
        assert!(move_check(&kick, "dodge", Some(1.0)).unwrap().contains("kicks"));
        let fwd: Vec<_> = [0, 4, 8, 8, 4, 0].iter().map(|&d| frame(d, false)).collect();
        assert!(move_check(&fwd, "dodge", Some(1.0)).unwrap().contains("steps forward"));
        // Facing left, moving right is backward.
        assert_eq!(move_check(&fwd, "dodge", Some(-1.0)), None);
        // No side view or another move: no check.
        assert_eq!(move_check(&kick, "dodge", None), None);
        assert_eq!(move_check(&kick, "slash", Some(1.0)), None);
    }

    use super::*;

    #[test]
    fn swing_arc_draws_one_crescent_on_the_strike_frame() {
        // Body column (with a "cape" flap that moves) plus a blade line from
        // the shoulder at `deg` (0 = right, -90 = up).
        let frame = |deg: f32, jitter: u32| {
            let mut f = RgbaImage::new(160, 160);
            for y in 40..150 {
                for x in (70 + jitter)..(84 + jitter) {
                    f.put_pixel(x, y, Rgba([150, 30, 30, 255]));
                }
            }
            let (px, py) = (77.0f32, 73.0f32);
            for s in 0..70 {
                for o in -2i32..=2 {
                    let a = deg.to_radians();
                    let x = px + a.cos() * s as f32 - a.sin() * o as f32;
                    let y = py + a.sin() * s as f32 + a.cos() * o as f32;
                    if (0.0..160.0).contains(&x) && (0.0..160.0).contains(&y) {
                        f.put_pixel(x as u32, y as u32, Rgba([230, 200, 60, 255]));
                    }
                }
            }
            f
        };
        let tinted = |f: &RgbaImage, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>| {
            let mut c = 0;
            for y in ys {
                for x in xs.clone() {
                    let p = f.get_pixel(x, y);
                    if p[3] == 255 && p[2] > 150 {
                        c += 1;
                    }
                }
            }
            c
        };
        // ready (blade resting low-front), windup (up), strike (forward-low), recover
        let mut frames = vec![frame(70.0, 0), frame(-100.0, 0), frame(35.0, 0), frame(35.0, 1)];
        let before = frames[2].clone();
        let idx = add_swing_arc(&mut frames, Some(1.0));
        assert_eq!(idx, Some(2));
        // Light crescent above and in front of the body, between up and the blade.
        assert!(tinted(&frames[2], 90..150, 10..70) > 80, "crescent in front-up");
        assert_eq!(tinted(&before, 0..160, 0..160), 0);
        // Hollow near the hands, nothing behind the back, recover untouched.
        assert_eq!(frames[2].get_pixel(92, 62)[3], 0, "hollow near the hilt");
        assert_eq!(tinted(&frames[2], 0..68, 0..160), 0, "nothing behind the back");
        assert_eq!(frames[3], frame(35.0, 1));
        // Elf case: behind the head (-150) -> raised (-60) is not a strike;
        // raised -> forward-low is.
        let mut elf = vec![frame(70.0, 0), frame(-150.0, 0), frame(-60.0, 0), frame(35.0, 0)];
        assert_eq!(add_swing_arc(&mut elf, Some(1.0)), Some(3));
        // Knight case: windup to behind-low (160) is not the strike; the strike is last.
        let mut knight = vec![frame(70.0, 0), frame(-60.0, 0), frame(160.0, 0), frame(-100.0, 0), frame(35.0, 0)];
        assert_eq!(add_swing_arc(&mut knight, Some(1.0)), Some(4));
        // Recovery (low -> raised) swings the other way: the strike wins.
        let mut rec = vec![frame(70.0, 0), frame(-100.0, 0), frame(20.0, 0), frame(45.0, 0), frame(-60.0, 0)];
        assert_eq!(add_swing_arc(&mut rec, Some(1.0)), Some(2));
        // Left-facing: mirrored frames, same pick.
        let mut left: Vec<RgbaImage> = vec![frame(70.0, 0), frame(-100.0, 0), frame(20.0, 0), frame(45.0, 0), frame(-60.0, 0)]
            .iter()
            .map(image::imageops::flip_horizontal)
            .collect();
        assert_eq!(add_swing_arc(&mut left, Some(-1.0)), Some(2));
        // A long bright plume behind the head that is always there is core,
        // not the blade: the strike is still found.
        let plume = |deg: f32| {
            let mut f = frame(deg, 0);
            for y in 20..40 {
                for x in 50..70 {
                    f.put_pixel(x, y, Rgba([240, 240, 240, 255]));
                }
            }
            f
        };
        let mut pl = vec![plume(70.0), plume(-100.0), plume(35.0), plume(35.0)];
        assert_eq!(add_swing_arc(&mut pl, Some(1.0)), Some(2));
        // Small moves: no arc.
        let mut still = vec![frame(30.0, 0), frame(35.0, 1), frame(32.0, 0)];
        assert_eq!(add_swing_arc(&mut still, Some(1.0)), None);
        // Short step (raised forward -50 -> forward-low 35): the swoosh is
        // still drawn over 120 degrees, reaching up above the hands.
        let mut short = vec![frame(70.0, 0), frame(-50.0, 0), frame(35.0, 0), frame(35.0, 1)];
        let got = add_swing_arc(&mut short, Some(1.0));
        assert_eq!(got, Some(2));
        let opaque = |f: &RgbaImage| (90..112).flat_map(|x| (20..40).map(move |y| (x, y))).filter(|&(x, y)| f.get_pixel(x, y)[3] == 255).count();
        assert!(opaque(&short[2]) > 15, "swoosh reaches up");
        assert_eq!(opaque(&frame(35.0, 0)), 0);
    }

    #[test]
    fn shallow_crouch_deepens_and_jog_leans_and_bounces() {
        let block = |w: u32, h: u32| RgbaImage::from_pixel(w, h, Rgba([180, 40, 40, 255]));
        // Chibi crouch: 100 -> 90 (10% dip) becomes a 30% dip; standing stays.
        let mut c = vec![(block(40, 100), 0), (block(40, 95), 0), (block(42, 90), 0), (block(40, 100), 0)];
        deepen_crouch(&mut c);
        assert_eq!(c[0].0.dimensions(), (40, 100));
        assert_eq!(c[2].0.height(), 70);
        assert_eq!(c[1].0.height(), 85);
        // Only the lower body is squashed: the head rows keep their shape.
        let mut head = vec![(block(40, 100), 0), (block(40, 90), 0)];
        for y in 0..10 {
            for x in 0..40 {
                head[1].0.put_pixel(x, y, Rgba([250, 220, 0, 255]));
            }
        }
        deepen_crouch(&mut head);
        assert_eq!(head[1].0.width(), 40);
        assert!((0..10).all(|y| head[1].0.get_pixel(5, y)[0] == 250));
        assert_eq!(head[1].0.get_pixel(5, 10)[0], 180);
        // A real deep squat (31% dip) is left alone.
        let mut deep = vec![(block(40, 100), 0), (block(40, 69), 0)];
        deepen_crouch(&mut deep);
        assert_eq!(deep[1].0.height(), 69);
        // Upright jog: torso column with legs, alternating wide/narrow stride.
        let runner = |spread: u32| {
            let mut f = RgbaImage::new(40, 100);
            for y in 0..70 {
                for x in 15..25 {
                    f.put_pixel(x, y, Rgba([180, 40, 40, 255]));
                }
            }
            for y in 70..100 {
                for x in [20 - spread / 2, 20 + spread / 2] {
                    for dx in 0..3 {
                        f.put_pixel((x + dx).min(39), y, Rgba([40, 40, 180, 255]));
                    }
                }
            }
            trim(&f, 0)
        };
        let mut r: Vec<(RgbaImage, u32)> = [30, 6, 30, 6].iter().map(|&s| (runner(s), 0)).collect();
        assert!(exaggerate_run(&mut r, Some(1.0)));
        assert_eq!(r.iter().map(|p| p.1).collect::<Vec<_>>(), vec![0, 5, 0, 5]);
        // Leans right: the top row sits right of the bottom of the torso.
        let img = &r[1].0;
        let row_min = |y: u32| (0..img.width()).find(|&x| img.get_pixel(x, y)[3] > 127).unwrap();
        assert!(row_min(0) >= row_min(69) + 10, "{} vs {}", row_min(0), row_min(69));
        // Already airborne: no bounce added.
        let mut air: Vec<(RgbaImage, u32)> = [30, 6, 30, 6].iter().enumerate().map(|(i, &s)| (runner(s), i as u32 * 3)).collect();
        assert!(!exaggerate_run(&mut air, None));
    }

    #[test]
    fn enclosed_plate_tint_is_keyed_but_figure_colours_stay() {
        // Magenta plate, green figure ring with a pink (plate-blended) hole and a red gem.
        let mut img = RgbaImage::from_pixel(40, 40, Rgba([240, 0, 240, 255]));
        for y in 8..32 {
            for x in 8..32 {
                img.put_pixel(x, y, Rgba([40, 150, 60, 255]));
            }
        }
        for y in 14..20 {
            for x in 14..20 {
                img.put_pixel(x, y, Rgba([219, 90, 138, 255]));
            }
        }
        for y in 24..28 {
            for x in 24..28 {
                img.put_pixel(x, y, Rgba([200, 30, 30, 255]));
            }
        }
        let keyed = chroma_key(&img, Some([240, 0, 240]), 52, 0, "smart");
        assert_eq!(keyed.get_pixel(0, 0)[3], 0);
        assert_eq!(keyed.get_pixel(16, 16)[3], 255, "strict key leaves the blended hole");
        let fixed = remove_enclosed_chroma(&keyed, [240, 0, 240], 0.12);
        assert_eq!(fixed.get_pixel(16, 16)[3], 0);
        assert_eq!(fixed.get_pixel(10, 10)[3], 255);
        assert_eq!(fixed.get_pixel(25, 25)[3], 255);
        // Cyan plate: a cyan-blended hole goes, a blue-grey armour patch stays.
        let mut c = RgbaImage::from_pixel(30, 30, Rgba([200, 40, 40, 255]));
        for y in 10..16 {
            for x in 10..16 {
                c.put_pixel(x, y, Rgba([60, 170, 220, 255]));
            }
        }
        for y in 20..24 {
            for x in 20..24 {
                c.put_pixel(x, y, Rgba([110, 120, 140, 255]));
            }
        }
        let fixed = remove_enclosed_chroma(&c, [0, 180, 255], 0.12);
        assert_eq!(fixed.get_pixel(12, 12)[3], 0);
        assert_eq!(fixed.get_pixel(21, 21)[3], 255);
        // Pale cyan dust goes grey; a saturated figure colour and a dark
        // blue-grey stay.
        let mut d = RgbaImage::from_pixel(3, 1, Rgba([170, 225, 240, 200]));
        d.put_pixel(1, 0, Rgba([40, 150, 60, 255]));
        d.put_pixel(2, 0, Rgba([60, 90, 140, 255]));
        despill_pale(&mut d, [0, 180, 255]);
        assert_eq!(*d.get_pixel(0, 0), Rgba([170, 170, 170, 200]));
        assert_eq!(*d.get_pixel(1, 0), Rgba([40, 150, 60, 255]));
        assert_eq!(*d.get_pixel(2, 0), Rgba([60, 90, 140, 255]));
    }

    #[test]
    fn grid_slice_compose_and_turnaround_ref_mask_geometry() {
        let mut c0 = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
        for y in 4..12 {
            for x in 4..12 {
                c0.put_pixel(x, y, Rgba([220, 40, 40, 255]));
            }
        }
        let mut c1 = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
        for y in 4..12 {
            for x in 4..12 {
                c1.put_pixel(x, y, Rgba([40, 220, 40, 255]));
            }
        }
        let plate = compose_grid_plate(&[c0.clone(), c1.clone(), c0.clone(), c1.clone()], 2, 2, 128, 128, [255, 0, 255], 0.72, "bottom_center");
        assert_eq!((plate.width(), plate.height()), (128, 128));
        let cells = slice_grid_cells(&plate, 2, 2);
        assert_eq!(cells.len(), 4);
        assert_eq!((cells[0].width(), cells[0].height()), (64, 64));
        // Cell 0 center is red, Cell 1 center is green
        assert_eq!(cells[0].get_pixel(32, 32)[0], 220);
        assert_eq!(cells[1].get_pixel(32, 32)[1], 220);

        let (ref_plate, mask) = compose_turnaround_ref_and_mask(&c0, 4, 2, 256, 128, [255, 0, 255], "bottom_center");
        assert_eq!((ref_plate.width(), ref_plate.height()), (256, 128));
        // Cell (0,0) center has sprite and black (0) mask; cell (3,1) is magenta and white (255) mask
        assert_eq!(ref_plate.get_pixel(32, 32)[0], 220);
        assert_eq!(mask.get_pixel(32, 32)[0], 0);
        assert_eq!(ref_plate.get_pixel(224, 96).0, [255, 0, 255, 255]);
        assert_eq!(mask.get_pixel(224, 96)[0], 255);
    }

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

    #[test]
    fn defringe_matte_cleans_white_fringe_preserves_outline() {
        let mut img = RgbaImage::new(10, 10);
        // Dark outline at x=2..8, y=2..8; blue interior at x=3..7, y=3..7
        for y in 2..8 {
            for x in 2..8 {
                let is_border = x == 2 || x == 7 || y == 2 || y == 7;
                img.put_pixel(
                    x,
                    y,
                    if is_border {
                        Rgba([20, 18, 30, 255])
                    } else {
                        Rgba([40, 110, 220, 255])
                    },
                );
            }
        }
        // 1px off-white matte spur at (1, 5)
        img.put_pixel(1, 5, Rgba([242, 240, 244, 255]));
        // White-ish fringe pixel adjacent to interior at (8, 5)
        img.put_pixel(8, 5, Rgba([225, 225, 232, 255]));
        // Also an off-white fringe next to blue at (8, 4)
        img.put_pixel(8, 4, Rgba([225, 225, 232, 255]));

        let out = defringe_matte(&img, [255, 255, 255], 0.85);
        // Dark outline untouched
        assert_eq!(*out.get_pixel(2, 2), Rgba([20, 18, 30, 255]));
        // 1px matte spur cleared
        assert_eq!(out.get_pixel(1, 5)[3], 0);
        // Fringe darkened toward neighbor
        assert!(out.get_pixel(8, 5)[0] < 200);
    }

    #[test]
    fn frames_from_sheet_ignores_noise_band_and_cut_limb() {
        let mut sheet = RgbaImage::new(160, 80);
        // Stray 2px noise band near top
        for x in 20..30 {
            sheet.put_pixel(x, 6, Rgba([200, 50, 50, 255]));
            sheet.put_pixel(x, 7, Rgba([200, 50, 50, 255]));
        }
        // Two real frames in main row band y=16..64
        for f in 0..2 {
            let x0 = 20 + f * 70;
            for y in 16..64 {
                for x in x0..x0 + 24 {
                    sheet.put_pixel(x, y, Rgba([60, 140, 220, 255]));
                }
            }
        }
        // Small severed edge fragment right next to frame 0's cut border (connected at x=45..47)
        for y in 30..34 {
            for x in 46..48 {
                sheet.put_pixel(x, y, Rgba([220, 80, 80, 255]));
            }
        }
        let frames = frames_from_sheet(&sheet, 2);
        assert_eq!(frames.len(), 2);
        assert!(frames[0].height() >= 40);
        assert!(frames[1].height() >= 40);
    }

    #[test]
    fn stabilize_frames_normalizes_height_and_locks_centroid() {
        // Frame 0: 12x40 torso centered at x=6
        let mut f0 = RgbaImage::new(12, 40);
        for y in 0..40 {
            for x in 2..10 {
                f0.put_pixel(x, y, Rgba([50, 120, 220, 255]));
            }
        }
        // Frame 1: 28x50 torso at x=2..10 with a 1px-tall protruding sword blade out to x=27
        let mut f1 = RgbaImage::new(28, 50);
        for y in 0..50 {
            for x in 2..10 {
                f1.put_pixel(x, y, Rgba([50, 120, 220, 255]));
            }
        }
        for x in 10..28 {
            f1.put_pixel(x, 22, Rgba([220, 220, 240, 255]));
            f1.put_pixel(x, 23, Rgba([220, 220, 240, 255]));
        }

        let stab = stabilize_frames(&[f0, f1], true, "bottom_center", 2);
        assert_eq!(stab.len(), 2);
        assert_eq!(stab[0].dimensions(), stab[1].dimensions());

        // Check torso center column in both stabilized frames is within 2px of each other
        let torso_cx = |im: &RgbaImage| -> f64 {
            let mut ws = 0.0;
            let mut xws = 0.0;
            for x in 0..im.width() {
                let c = (0..im.height()).filter(|&y| im.get_pixel(x, y)[3] > 127).count();
                if c > 0 {
                    let w = (c as f64) * (c as f64);
                    ws += w;
                    xws += (x as f64) * w;
                }
            }
            xws / ws
        };
        assert!((torso_cx(&stab[0]) - torso_cx(&stab[1])).abs() <= 2.0);
        let gif = make_gif_with_durations(&stab, 10, Some(&[120, 60]), 1).unwrap();
        assert!(gif.starts_with(b"GIF89a"));
    }

    #[test]
    fn frames_from_sheet_does_not_shear_single_pose_sword() {
        let mut sheet = RgbaImage::new(320, 64);
        // 4 poses of width 24
        for i in 0..4 {
            let x0 = 20 + i * 56;
            for y in 12..52 {
                for x in x0..x0 + 24 {
                    sheet.put_pixel(x, y, Rgba([60, 140, 220, 255]));
                }
            }
        }
        // Pose 5: width 32 (~1.33x median width) due to extended sword
        let x4 = 20 + 4 * 56;
        for y in 12..52 {
            for x in x4..x4 + 22 {
                sheet.put_pixel(x, y, Rgba([60, 140, 220, 255]));
            }
        }
        for x in x4 + 22..x4 + 32 {
            sheet.put_pixel(x, 28, Rgba([220, 220, 240, 255]));
        }
        let frames = frames_from_sheet(&sheet, 6);
        assert_eq!(frames.len(), 5);
        assert!(frames[4].width() >= 30);
    }

    #[test]
    fn frames_from_sheet_subsamples_extra_poses_without_fusing() {
        let mut sheet = RgbaImage::new(360, 64);
        for i in 0..9 {
            let x0 = 18 + i * 36;
            for y in 12..52 {
                for x in x0..x0 + 18 {
                    sheet.put_pixel(x, y, Rgba([200, 70, 90, 255]));
                }
            }
        }
        let frames = frames_from_sheet(&sheet, 6);
        assert_eq!(frames.len(), 6);
        for f in &frames {
            assert!(f.width() <= 20, "expected single pose width, got {}", f.width());
        }
    }

    #[test]
    fn strip_floor_line_removes_spanning_bar_preserves_feet() {
        let mut sheet = RgbaImage::new(200, 64);
        // Two sprites standing on a 2px continuous black floor bar at y=50..52
        for s in 0..2 {
            let x0 = 30 + s * 100;
            for y in 20..50 {
                for x in x0..x0 + 20 {
                    sheet.put_pixel(x, y, Rgba([60, 120, 220, 255]));
                }
            }
        }
        for y in 50..52 {
            for x in 0..200 {
                sheet.put_pixel(x, y, Rgba([10, 10, 15, 255]));
            }
        }
        let cleaned = strip_floor_line(&sheet);
        assert_eq!(cleaned.get_pixel(90, 50)[3], 0);
        assert_eq!(cleaned.get_pixel(35, 49)[3], 255);
        assert_eq!(frames_from_sheet(&cleaned, 2).len(), 2);
    }

    #[test]
    fn stabilize_frames_with_elevations_preserves_jump_height() {
        let f_ground = RgbaImage::from_pixel(16, 20, Rgba([50, 150, 220, 255]));
        let f_air = RgbaImage::from_pixel(16, 20, Rgba([50, 150, 220, 255]));
        let stab = stabilize_frames_with_elevations(&[(f_ground, 0), (f_air, 24)], false, "bottom_center", true, 2);
        assert_eq!(stab.len(), 2);
        assert_eq!(stab[0].dimensions(), stab[1].dimensions());
        let top_opaque = |im: &RgbaImage| -> u32 {
            (0..im.height()).find(|&y| (0..im.width()).any(|x| im.get_pixel(x, y)[3] > 127)).unwrap_or(999)
        };
        assert!(top_opaque(&stab[1]) + 20 <= top_opaque(&stab[0]));
    }

    #[test]
    fn prepare_wan_start_plate_pads_on_white_with_margin() {
        let sprite = RgbaImage::from_pixel(32, 32, Rgba([40, 180, 240, 255]));
        let plate = prepare_wan_start_plate(&sprite, 256, "bottom_center");
        assert_eq!(plate.dimensions(), (256, 256));
        assert_eq!(*plate.get_pixel(0, 0), Rgba([255, 255, 255, 255]));
        assert_eq!(*plate.get_pixel(128, 160), Rgba([40, 180, 240, 255]));
    }

    #[test]
    fn prepare_wan_start_plate_uses_integer_nearest_upscale_and_lanczos_downscale() {
        // 128px sprite into 512px * 0.68 = 348.16 -> scale 2.72 -> snaps to 2x (256x256)
        let spr128 = RgbaImage::from_pixel(128, 128, Rgba([20, 140, 220, 255]));
        let plate_up = prepare_wan_start_plate_with_bg(&spr128, 512, "bottom_center", [0, 255, 0], 0.68);
        assert_eq!(plate_up.dimensions(), (512, 512));
        let non_bg = plate_up.pixels().filter(|p| **p != Rgba([0, 255, 0, 255])).count();
        assert_eq!(non_bg, 256 * 256);

        // 1024px high-res source downscaled onto 512px plate -> uses Lanczos3 smoothly
        let hr = RgbaImage::from_pixel(1024, 1024, Rgba([200, 60, 40, 255]));
        let plate_down = prepare_wan_start_plate_with_bg(&hr, 512, "bottom_center", [0, 255, 0], 0.68);
        assert_eq!(plate_down.dimensions(), (512, 512));
        assert_eq!(*plate_down.get_pixel(256, 256), Rgba([200, 60, 40, 255]));
    }

    #[test]
    fn pick_video_keyframes_captures_full_arc_and_loop_end() {
        let mut raw = Vec::new();
        for i in 0..17 {
            let v = if i <= 8 { (i * 25) as u8 } else { ((16 - i) * 25) as u8 };
            raw.push(RgbaImage::from_pixel(16, 16, Rgba([v, v, v, 255])));
        }
        let picked = pick_video_keyframes(&raw, 6, true);
        assert_eq!(picked.len(), 6);
        assert_eq!(picked[0].get_pixel(0, 0)[0], 0);
        assert_eq!(picked[5].get_pixel(0, 0)[0], 0);
    }

    #[test]
    fn compute_frame_elevations_detects_jump_height() {
        let mut f0 = RgbaImage::new(32, 64);
        let mut f1 = RgbaImage::new(32, 64);
        for y in 40..60 {
            for x in 10..20 {
                f0.put_pixel(x, y, Rgba([200, 100, 50, 255]));
            }
        }
        for y in 16..36 {
            for x in 10..20 {
                f1.put_pixel(x, y, Rgba([200, 100, 50, 255]));
            }
        }
        let elevs = compute_frame_elevations(&[f0, f1]);
        assert_eq!(elevs, vec![0, 24]);
    }

    #[test]
    fn pick_video_keyframes_skips_frozen_stretch_and_captures_motion_peak() {
        let mut raw = Vec::new();
        // Frames 0..10: frozen at value 0
        for _ in 0..11 {
            raw.push(RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 255])));
        }
        // Frames 11..20: rapid motion ramp 25..250
        for j in 1..=10 {
            let v = (j * 25).min(250) as u8;
            raw.push(RgbaImage::from_pixel(16, 16, Rgba([v, v, v, 255])));
        }
        let picked = pick_video_keyframes(&raw, 6, false);
        assert_eq!(picked.len(), 6);
        assert_eq!(picked[0].get_pixel(0, 0)[0], 0);
        // Most interior frames (indices 1..4) must come from the moving stretch (> 0), not all frozen at 0
        let moving_count = picked[1..5].iter().filter(|im| im.get_pixel(0, 0)[0] > 0).count();
        assert!(moving_count >= 3, "expected >= 3 moving keyframes, got {moving_count}");
        assert_eq!(picked[5].get_pixel(0, 0)[0], 250);
    }

    #[test]
    fn contrasting_key_color_avoids_sprite_palette() {
        let green_slime = RgbaImage::from_pixel(16, 16, Rgba([10, 225, 60, 255]));
        assert_ne!(pick_contrasting_key_color(&green_slime), [0, 230, 64]);

        let crimson_mage = RgbaImage::from_pixel(16, 16, Rgba([200, 25, 45, 255]));
        assert_ne!(pick_contrasting_key_color(&crimson_mage), [240, 0, 240]);

        let plate = prepare_wan_start_plate_with_bg(&crimson_mage, 256, "bottom_center", [0, 230, 64], 0.68);
        assert_eq!(*plate.get_pixel(0, 0), Rgba([0, 230, 64, 255]));
        assert_eq!(*plate.get_pixel(128, 150), Rgba([200, 25, 45, 255]));
    }

    #[test]
    fn remove_enclosed_pure_bg_clears_leg_pocket_preserves_armor_highlight() {
        let mut img = RgbaImage::from_pixel(32, 32, Rgba([120, 125, 135, 255]));
        // Dark-outlined white pocket with 1px AA light-gray fringe (simulating trapped white bg between legs)
        for y in 18..29 {
            for x in 9..20 {
                let is_outline = y == 18 || y == 28 || x == 9 || x == 19;
                let is_aa = y == 19 || y == 27 || x == 10 || x == 18;
                if is_outline {
                    img.put_pixel(x, y, Rgba([10, 10, 14, 255]));
                } else if is_aa {
                    img.put_pixel(x, y, Rgba([205, 205, 205, 255]));
                } else {
                    img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
                }
            }
        }
        // Bright armor highlight inside mid-gray armor (< 2% of opaque area, must NOT be erased even next to dark outline)
        for y in 6..8 {
            for x in 11..13 {
                img.put_pixel(x, y, Rgba([252, 252, 255, 255]));
            }
        }
        let cleaned = remove_enclosed_pure_bg(&img, [255, 255, 255], 22);
        assert_eq!(cleaned.get_pixel(14, 23)[3], 0, "large leg pocket (>= 4% area) should be erased");
        assert_eq!(cleaned.get_pixel(10, 23)[3], 0, "AA fringe inside leg pocket should be erased");
        assert_eq!(cleaned.get_pixel(11, 6)[3], 255, "small armor highlight must stay opaque");
    }

    #[test]
    fn pick_video_keyframes_ex_cyclic_locks_first_period_without_seam_duplicate() {
        // 33 frames with 2 cycles (period T = 15):
        // Upper body constant, lower half encodes leg phase with half-cycle dip at t=9 (0.85 * peak)
        // and true full-cycle return at t=15 and t=30 (0.30 * peak).
        let vals = [
            0u8, 40, 80, 120, 160, 200, 190, 175, 165, 160, 170, 185, 150, 100, 50,
            25, 60, 100, 140, 180, 200, 185, 170, 160, 175, 190, 145, 95, 50, 25,
            25, 70, 120,
        ];
        let mut raw = Vec::new();
        for &v in &vals {
            let mut im = RgbaImage::from_pixel(16, 16, Rgba([80, 80, 80, 255]));
            for y in 8..16 {
                for x in 0..16 {
                    im.put_pixel(x, y, Rgba([v, v, v, 255]));
                }
            }
            raw.push(im);
        }
        let picked = pick_video_keyframes_ex(&raw, 6, true, true);
        assert_eq!(picked.len(), 6);
        assert_eq!(picked[0].get_pixel(0, 12)[0], 0);
        // Must lock onto Cycle 1 [0..15) so last frame is from recovery before t=15 (not t=0/t=30 duplicate and not t=25+ cycle 2)
        assert_ne!(picked[5].get_pixel(0, 12)[0], 0);
        assert!(picked[5].get_pixel(0, 12)[0] == 50 || picked[5].get_pixel(0, 12)[0] == 100);
    }

    #[test]
    fn chroma_key_removes_dark_green_shadow_preserves_sprite() {
        let mut img = RgbaImage::from_pixel(16, 16, Rgba([0, 255, 0, 255]));
        for x in 4..12 {
            img.put_pixel(x, 13, Rgba([10, 80, 24, 255])); // #0A5018 dark green cast shadow
        }
        for y in 4..12 {
            for x in 5..11 {
                img.put_pixel(x, y, Rgba([190, 60, 60, 255])); // red armor
            }
        }
        img.put_pixel(7, 7, Rgba([210, 215, 225, 255])); // silver highlight
        let keyed = chroma_key(&img, Some([0, 255, 0]), 64, 0, "global");
        assert_eq!(keyed.get_pixel(0, 0)[3], 0);
        assert_eq!(keyed.get_pixel(6, 13)[3], 0, "dark-green shadow should be keyed");
        assert_eq!(keyed.get_pixel(7, 7)[3], 255, "silver highlight must stay opaque");
        assert_eq!(keyed.get_pixel(6, 6)[3], 255, "red pixel must stay opaque");
    }

    #[test]
    fn strip_floor_line_keeps_colorful_rubble_strips_dark_bar() {
        let mut img = RgbaImage::new(20, 20);
        // Wide colorful rubble band at y=14 (must NOT be stripped)
        for x in 1..19 {
            img.put_pixel(x, 14, Rgba([220, 130, 60, 255]));
        }
        // Solid dark floor bar at y=18 (MUST be stripped)
        for x in 1..19 {
            img.put_pixel(x, 18, Rgba([12, 12, 16, 255]));
        }
        let cleaned = strip_floor_line(&img);
        assert_eq!(cleaned.get_pixel(10, 14)[3], 255, "colorful rubble must stay");
        assert_eq!(cleaned.get_pixel(10, 18)[3], 0, "dark floor bar must be stripped");
    }

    #[test]
    fn snap_to_grid_preserves_bottom_and_right_edges() {
        let mut img = RgbaImage::new(700, 685);
        for y in 670..685 {
            for x in 100..600 {
                img.put_pixel(x, y, Rgba([200, 40, 40, 255]));
            }
        }
        for y in 100..600 {
            for x in 685..700 {
                img.put_pixel(x, y, Rgba([40, 80, 220, 255]));
            }
        }
        let g = GridInfo {
            cell_w: 700 / 64,
            cell_h: 685 / 62,
            ox: 0,
            oy: 0,
            cols: 64,
            rows: 62,
            reliable: true,
        };
        let snapped = snap_to_grid(&img, &g, "auto");
        assert_eq!(snapped.get_pixel(30, 61)[3], 255, "bottom boot row must be preserved");
        assert_eq!(snapped.get_pixel(63, 30)[3], 255, "right edge col must be preserved");
    }

    #[test]
    fn stabilize_temporal_pixels_locks_minor_shimmer_preserves_motion() {
        let mut f0 = RgbaImage::from_pixel(4, 4, Rgba([100, 120, 140, 255]));
        let mut f1 = RgbaImage::from_pixel(4, 4, Rgba([104, 123, 143, 255])); // subtle shimmer
        f0.put_pixel(2, 2, Rgba([20, 20, 20, 255]));
        f1.put_pixel(2, 2, Rgba([240, 60, 40, 255])); // real motion / color change
        let mut frames = vec![f0, f1];
        stabilize_temporal_pixels(&mut frames, 0.5);
        assert_eq!(frames[1].get_pixel(0, 0).0, [100, 120, 140, 255], "minor shimmer should snap to frame 0");
        assert_eq!(frames[1].get_pixel(2, 2).0, [240, 60, 40, 255], "real color change must be preserved");
    }

    #[test]
    fn has_transparent_border_detects_transparent_and_opaque_sprites() {
        let mut trans = RgbaImage::new(16, 16);
        for y in 4..12 {
            for x in 4..12 {
                trans.put_pixel(x, y, Rgba([40, 60, 90, 255]));
            }
        }
        assert!(has_transparent_border(&trans));

        let opaque = RgbaImage::from_pixel(16, 16, Rgba([255, 255, 255, 255]));
        assert!(!has_transparent_border(&opaque));
    }

    #[test]
    fn frames_from_sheet_splits_true_multirow_grid_without_stacking() {
        let mut sheet = RgbaImage::new(160, 120);
        // 2 rows x 4 columns of 16x24 sprites at overlapping X positions
        for row in 0..2u32 {
            let ry = 16 + row * 50;
            for col in 0..4u32 {
                let rx = 18 + col * 34;
                for y in ry..(ry + 24) {
                    for x in rx..(rx + 16) {
                        sheet.put_pixel(x, y, Rgba([90, 140, 200, 255]));
                    }
                }
            }
        }
        let frames = frames_from_sheet(&sheet, 4);
        assert_eq!(frames.len(), 4);
        for f in &frames {
            assert!(
                f.height() <= 26,
                "expected single-row character height (~24), got {}",
                f.height()
            );
        }
    }

    #[test]
    fn apply_matte_overrides_keeps_and_erases_pixels() {
        let raw = RgbaImage::from_pixel(4, 4, Rgba([50, 220, 80, 255]));
        let mut keyed = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 0]));
        keyed.put_pixel(2, 2, Rgba([180, 180, 180, 255]));
        let mut mask = RgbaImage::new(4, 4);
        mask.put_pixel(0, 0, Rgba([0, 255, 64, 255])); // force keep
        mask.put_pixel(2, 2, Rgba([255, 32, 64, 255])); // force erase

        apply_matte_overrides(&raw, &mut keyed, &mask);
        assert_eq!(keyed.get_pixel(0, 0).0, [50, 220, 80, 255]);
        assert_eq!(keyed.get_pixel(2, 2).0, [0, 0, 0, 0]);
    }

    #[test]
    fn apply_ai_alpha_matte_thresholds_and_erodes_cleanly() {
        let raw = RgbaImage::from_pixel(6, 6, Rgba([120, 180, 240, 255]));
        let mut mask = RgbaImage::from_pixel(6, 6, Rgba([0, 0, 0, 255]));
        for y in 1..5 {
            for x in 1..5 {
                mask.put_pixel(x, y, Rgba([240, 240, 240, 255]));
            }
        }
        let out = apply_ai_alpha_matte(&raw, &mask, tol_to_ai_alpha_threshold(52), 0);
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(out.get_pixel(2, 2)[3], 255);

        let eroded = apply_ai_alpha_matte(&raw, &mask, 128, 1);
        assert_eq!(eroded.get_pixel(1, 1)[3], 0);
        assert_eq!(eroded.get_pixel(2, 2)[3], 255);
    }

    #[test]
    fn iso_diamond_tile_and_block_geometry_and_preview() {
        let mut top = RgbaImage::from_pixel(32, 32, Rgba([60, 180, 90, 255]));
        top.put_pixel(16, 16, Rgba([120, 220, 120, 255]));
        let side = RgbaImage::from_pixel(32, 16, Rgba([110, 82, 62, 255]));

        let flat = make_iso_diamond_tile(&top, None, 64, 0, "none", "#14121f");
        assert_eq!(flat.dimensions(), (64, 32));
        assert_eq!(flat.get_pixel(0, 0)[3], 0);
        assert_eq!(flat.get_pixel(32, 16)[3], 255);

        let block = make_iso_diamond_tile(&top, Some(&side), 64, 16, "dark", "#14121f");
        assert_eq!(block.dimensions(), (64, 48));
        assert_eq!(block.get_pixel(32, 40)[3], 255);

        let prev = iso_tile_preview(&block, 64, 32, 5, 5);
        assert!(prev.width() >= 320 && prev.height() >= 170);
    }

    #[test]
    fn pixel_grid_and_sheet_layout_guides() {
        let grid = make_pixel_grid_guide(64, 64, 8);
        assert_eq!(grid.dimensions(), (64, 64));
        assert_ne!(grid.get_pixel(0, 0), grid.get_pixel(8, 0));
        assert_eq!(grid.get_pixel(0, 0), grid.get_pixel(8, 8));

        let mut anchor = RgbaImage::new(16, 16);
        anchor.put_pixel(8, 8, Rgba([220, 40, 40, 255]));
        let sheet = make_sheet_layout_guide(5, 2, 64, 64, Some(&anchor), Rgba([255, 255, 255, 255]));
        assert_eq!(sheet.dimensions(), (320, 128));
        let has_red = |x0: u32, y0: u32| {
            (y0..y0 + 64).any(|y| (x0..x0 + 64).any(|x| {
                let p = sheet.get_pixel(x, y);
                p[0] > 180 && p[1] < 80
            }))
        };
        for (cx, cy) in [(0, 0), (4, 0), (0, 1), (4, 1)] {
            assert!(has_red(cx * 64, cy * 64), "anchor should be placed inside cell ({cx}, {cy})");
        }
    }

    fn blob(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32, c: [u8; 3]) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                img.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
            }
        }
    }

    #[test]
    fn layout_figures_follow_the_figures_not_the_grid() {
        // 3x2 grid of 100px cells, but the model drew 5 poses in one row across the middle,
        // straddling cell edges. Grid slicing would give split and empty frames.
        let mut sheet = RgbaImage::new(300, 200);
        for i in 0..5u32 {
            blob(&mut sheet, 10 + i * 58, 80, 20, 40, [200, 40 + i as u8 * 30, 40]);
        }
        // A detached sword tip next to the second pose belongs to it, and a speck of noise is dropped.
        blob(&mut sheet, 10 + 58 + 22, 85, 3, 6, [250, 250, 0]);
        sheet.put_pixel(150, 10, Rgba([0, 0, 0, 255]));
        let figs = extract_layout_figures(&sheet, 3, 2, 6);
        assert_eq!(figs.len(), 5);
        for (i, f) in figs.iter().enumerate() {
            assert_eq!(f.height(), 40, "pose {i} is one whole figure");
            let g = 40 + i as u8 * 30;
            assert!(f.pixels().any(|p| p[3] > 0 && p[1] == g), "pose {i} is in reading order");
        }
        assert_eq!(figs[1].width(), 25, "detached sword tip joins its figure");

        // Two rows: reading order is row by row, left to right, even when row 2 sits slightly higher at the right.
        let mut two = RgbaImage::new(300, 200);
        for (i, (x, y)) in [(20, 20), (120, 24), (220, 18), (20, 120), (120, 118), (220, 122)].into_iter().enumerate() {
            blob(&mut two, x, y, 30, 50, [10 * i as u8 + 100, 0, 0]);
        }
        let figs = extract_layout_figures(&two, 3, 2, 6);
        assert_eq!(figs.len(), 6);
        for (i, f) in figs.iter().enumerate() {
            assert!(f.pixels().any(|p| p[3] > 0 && p[0] == 10 * i as u8 + 100), "pose {i} out of order");
        }

        // Nothing usable: fall back to the grid cells.
        assert_eq!(extract_layout_figures(&RgbaImage::new(300, 200), 3, 2, 6).len(), 6);
    }
}
