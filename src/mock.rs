use crate::pipeline::hex_to_rgb;
use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use sha2::{Digest, Sha256};

const PALETTES: &[&[&str]] = &[
    &["#1a1c2c", "#5d275d", "#b13e53", "#ef7d57", "#ffcd75", "#a7f070", "#38b764", "#257179", "#3b5dc9", "#41a6f6"],
    &["#0f0f1b", "#2b2b3d", "#5a5a7a", "#c0c0d8", "#e8b796", "#c28569", "#a22633", "#e43b44", "#feae34", "#63c74d"],
    &["#0b0b0f", "#22223a", "#3b3b58", "#6a6a8f", "#9b9bc0", "#2ce8f5", "#0099db", "#124e89", "#ffffff", "#f5c542"],
];

pub fn prompt_seed(prompt: &str) -> u64 {
    let mut h = Sha256::new();
    h.update(prompt.as_bytes());
    let d = h.finalize();
    u64::from_be_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]])
}

fn fill_rect(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, col: Rgba<u8>) {
    let (w, h) = img.dimensions();
    for y in y0.max(0)..=y1.min(h as i32 - 1) {
        for x in x0.max(0)..=x1.min(w as i32 - 1) {
            img.put_pixel(x as u32, y as u32, col);
        }
    }
}

fn fill_ellipse(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, col: Rgba<u8>) {
    let cx = (x0 + x1) as f32 / 2.0;
    let cy = (y0 + y1) as f32 / 2.0;
    let rx = ((x1 - x0) as f32 / 2.0).max(1.0);
    let ry = ((y1 - y0) as f32 / 2.0).max(1.0);
    let (w, h) = img.dimensions();
    for y in y0.max(0)..=y1.min(h as i32 - 1) {
        for x in x0.max(0)..=x1.min(w as i32 - 1) {
            let dx = (x as f32 - cx) / rx;
            let dy = (y as f32 - cy) / ry;
            if dx * dx + dy * dy <= 1.0 {
                img.put_pixel(x as u32, y as u32, col);
            }
        }
    }
}

fn to_rgba(hx: &str) -> Rgba<u8> {
    let rgb = hex_to_rgb(hx);
    Rgba([rgb[0], rgb[1], rgb[2], 255])
}

pub fn generate(prompt: &str, width: u32, height: u32, seed: Option<u64>) -> RgbaImage {
    let s = seed.unwrap_or_else(|| prompt_seed(prompt));
    let mut rng = StdRng::seed_from_u64(s);
    let pal = PALETTES[rng.gen_range(0..PALETTES.len())];
    let cell = 48i32;
    let mut small = RgbaImage::from_pixel(cell as u32, cell as u32, Rgba([255, 0, 255, 255]));
    let body = to_rgba(pal[rng.gen_range(3..pal.len())]);
    let dark = to_rgba(pal[0]);
    let skin = to_rgba(pal[rng.gen_range(1..pal.len())]);
    let leg = to_rgba(pal[1]);
    let prop = to_rgba(pal[5]);

    let cx = cell / 2;
    let cy = cell / 2;
    fill_rect(&mut small, cx - 8, cy - 6, cx + 7, cy + 12, body);
    fill_ellipse(&mut small, cx - 6, cy - 19, cx + 5, cy - 8, skin);
    small.put_pixel((cx - 2) as u32, (cy - 14) as u32, dark);
    small.put_pixel((cx + 2) as u32, (cy - 14) as u32, dark);
    fill_rect(&mut small, cx - 6, cy + 13, cx - 2, cy + 21, leg);
    fill_rect(&mut small, cx + 2, cy + 13, cx + 6, cy + 21, leg);
    fill_rect(&mut small, cx - 11, cy - 4, cx - 8, cy + 9, body);
    fill_rect(&mut small, cx + 8, cy - 4, cx + 11, cy + 9, body);
    if rng.gen::<f32>() < 0.7 {
        fill_rect(&mut small, cx + 11, cy - 16, cx + 13, cy + 8, prop);
    }
    for _ in 0..10 {
        let x = rng.gen_range(2..cell - 2);
        let y = rng.gen_range(2..cell - 2);
        let c = to_rgba(pal[rng.gen_range(0..pal.len())]);
        fill_rect(&mut small, x, y, x + 1, y + 1, c);
    }

    imageops::resize(&small, width.max(1), height.max(1), FilterType::Nearest)
}

pub fn generate_batch(prompt: &str, width: u32, height: u32, seed: Option<u64>, batch: u32) -> Vec<RgbaImage> {
    let base = seed.unwrap_or_else(|| prompt_seed(prompt));
    (0..batch.clamp(1, 4))
        .map(|i| generate(prompt, width, height, Some(base.wrapping_add(i as u64))))
        .collect()
}

pub fn generate_sheet(prompt: &str, frames: u32, width: u32, height: u32, seed: Option<u64>) -> RgbaImage {
    let n = frames.clamp(2, 12);
    let mut sheet = RgbaImage::from_pixel(width.max(n * 32), height.max(64), Rgba([255, 255, 255, 255]));
    let fw = sheet.width() / n;
    let fh = sheet.height();
    let base = seed.unwrap_or_else(|| prompt_seed(prompt));
    for i in 0..n {
        let mut sprite = generate(prompt, (fw * 3 / 4).max(16), (fh * 3 / 4).max(16), Some(base));
        // Subtle bob/shift per frame so frames differ
        let dy = ((i % 2) * 4) as i64;
        // Replace magenta bg with white
        for p in sprite.pixels_mut() {
            if p[0] == 255 && p[1] == 0 && p[2] == 255 {
                *p = Rgba([255, 255, 255, 255]);
            }
        }
        let x = (i * fw + (fw - sprite.width()) / 2) as i64;
        let y = ((fh - sprite.height()) / 2) as i64 - dy;
        imageops::overlay(&mut sheet, &sprite, x, y);
    }
    sheet
}

pub fn generate_grid_sheet(prompt: &str, cols: u32, rows: u32, width: u32, height: u32, seed: Option<u64>) -> RgbaImage {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let mut sheet = RgbaImage::from_pixel(width.max(cols * 32), height.max(rows * 32), Rgba([255, 0, 255, 255]));
    let cw = sheet.width() / cols;
    let ch = sheet.height() / rows;
    let base = seed.unwrap_or_else(|| prompt_seed(prompt));
    for r in 0..rows {
        for c in 0..cols {
            let idx = r * cols + c;
            let sprite = generate(
                prompt,
                (cw * 3 / 4).max(16),
                (ch * 3 / 4).max(16),
                Some(base.wrapping_add(idx as u64)),
            );
            let x = (c * cw + (cw - sprite.width()) / 2) as i64;
            let y = (r * ch + (ch - sprite.height()) / 2) as i64;
            imageops::overlay(&mut sheet, &sprite, x, y);
        }
    }
    sheet
}

pub fn generate_from_image(
    _prompt: &str,
    init: &RgbaImage,
    strength: f32,
    _seed: Option<u64>,
    size: u32,
    mask: Option<&RgbaImage>,
) -> RgbaImage {
    let r = (size as f32 / init.width().max(1) as f32).min(size as f32 / init.height().max(1) as f32);
    let nw = ((init.width() as f32 * r).round() as u32).max(1);
    let nh = ((init.height() as f32 * r).round() as u32).max(1);
    let small = imageops::resize(init, nw, nh, FilterType::Nearest);
    let mut canvas = RgbaImage::from_pixel(size, size, Rgba([255, 255, 255, 255]));
    let ox = ((size - nw) / 2) as i64;
    let oy = ((size - nh) / 2) as i64;
    imageops::overlay(&mut canvas, &small, ox, oy);

    let plate = mask.map(|m| {
        let m_res = imageops::resize(m, nw, nh, FilterType::Nearest);
        let mut p = RgbaImage::new(size, size);
        imageops::overlay(&mut p, &m_res, ox, oy);
        p
    });

    let shift = (40.0 * strength) as i32;
    for y in (0..size).step_by(2) {
        for x in (0..size).step_by(2) {
            if let Some(pl) = &plate {
                if pl.get_pixel(x, y)[0] <= 127 {
                    continue;
                }
            }
            let p = *canvas.get_pixel(x, y);
            let nr = (p[0] as i32 + shift).clamp(0, 255) as u8;
            let ng = (p[1] as i32 - shift / 2).clamp(0, 255) as u8;
            canvas.put_pixel(x, y, Rgba([nr, ng, p[2], p[3]]));
        }
    }
    canvas
}

pub fn generate_video(
    prompt: &str,
    width: u32,
    height: u32,
    length: u32,
    seed: Option<u64>,
    init: Option<&RgbaImage>,
) -> Vec<RgbaImage> {
    let base = init
        .cloned()
        .unwrap_or_else(|| generate(prompt, width / 2, height / 2, seed));
    let r = ((width as f32 * 0.65) / base.width().max(1) as f32)
        .min((height as f32 * 0.65) / base.height().max(1) as f32);
    let nw = ((base.width() as f32 * r).round() as u32).max(1);
    let nh = ((base.height() as f32 * r).round() as u32).max(1);
    let ref_img = imageops::resize(&base, nw, nh, FilterType::Nearest);

    let mut frames = Vec::with_capacity(length as usize);
    for i in 0..length {
        let phase = 2.0 * std::f32::consts::PI * (i as f32) / (length.saturating_sub(1).max(1) as f32);
        let drift = (width as f32 * 0.12 * phase.sin()).round() as i64;
        let mut plate = RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]));
        let x = ((width - nw) / 2) as i64 + drift;
        let y = (height - nh - height / 8) as i64;
        imageops::overlay(&mut plate, &ref_img, x, y);
        frames.push(plate);
    }
    frames
}
