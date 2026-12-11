//! Headless pixelfx VFX rendering.
//!
//! The Studio's VFX effects are ES modules that only draw into typed-array
//! pixel buffers (no DOM, no canvas). This module runs the very same embedded
//! `web/js/vfx` sources inside an embedded QuickJS engine, so the CLI and MCP
//! server can bake effects to frames, sprite sheets and GIFs with nothing else
//! installed. Output matches the Studio's `renderVfxFrames()`
//! because it *is* that function.

use anyhow::{anyhow, bail, Context as _, Result};
use image::RgbaImage;
use rquickjs::loader::{Loader, Resolver};
use rquickjs::{ArrayBuffer, Context, Ctx, Module, Runtime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const CORE_INDEX: &str = "web/js/vfx/core/index.js";
const RUNNER: &str = "web/js/vfx/runner.js";
const CUSTOM_PREFIX: &str = "custom/";
/// Hard cap on JS heap so a runaway custom script can't eat the machine.
const MEMORY_LIMIT: usize = 512 * 1024 * 1024;
/// Hard cap on wall-clock time per render.
const TIME_LIMIT_S: u64 = 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VfxRenderOpts {
    /// Frame count (1-120). Defaults to duration x fps.
    pub frames: Option<u32>,
    /// 1-60. Defaults to the effect's meta.fps.
    pub fps: Option<u32>,
    /// Output frame size. Defaults to the effect's meta.size.
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Integer-ish upscale of the effect inside the output frame.
    pub scale: Option<f32>,
    pub seed: Option<u64>,
    /// Hex colour ramp (dark to bright) to recolour the effect.
    pub palette: Option<Vec<String>>,
    /// "both" (default), "back" or "front".
    pub layer: Option<String>,
    /// Glow strength (default 1).
    pub light: Option<f32>,
    pub flip: Option<bool>,
    /// Degrees.
    pub angle: Option<f32>,
}

pub struct RenderedVfx {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration: f32,
    pub looped: bool,
    pub frames: Vec<RgbaImage>,
}

// ---------------------------------------------------------------------------
// Module resolution
// ---------------------------------------------------------------------------

/// Normalise "a/b/../c/./d.js" style paths.
fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

struct VfxResolver;

impl Resolver for VfxResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        // Bare "pixelfx" (what custom scripts import) and absolute Studio URLs map to the core.
        if name == "pixelfx" || name.starts_with("pixelfx/") {
            return Ok(CORE_INDEX.to_string());
        }
        if name.starts_with("web/js/vfx/") || name.starts_with(CUSTOM_PREFIX) {
            return Ok(normalize(name));
        }
        if let Some(rest) = name.strip_prefix('/') {
            return Ok(normalize(rest));
        }
        if name.starts_with('.') {
            // Custom scripts are written as if they live in fx/<category>/, like built-ins.
            let base = if let Some(id) = base.strip_prefix(CUSTOM_PREFIX) {
                format!("web/js/vfx/fx/custom/{id}")
            } else {
                base.to_string()
            };
            let dir = base.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
            return Ok(normalize(&format!("{dir}/{name}")));
        }
        Err(rquickjs::Error::new_resolving(base, name))
    }
}

struct VfxLoader {
    custom_dir: PathBuf,
}

impl Loader for VfxLoader {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, rquickjs::module::Declared>> {
        let source = if let Some(id) = name.strip_prefix(CUSTOM_PREFIX) {
            let id = id.trim_end_matches(".js");
            let clean = crate::vfx::validate_vfx_id(id).map_err(|_| rquickjs::Error::new_loading(name))?;
            std::fs::read(self.custom_dir.join(format!("{clean}.js"))).map_err(|_| rquickjs::Error::new_loading(name))?
        } else if name.starts_with("web/js/vfx/") && name.ends_with(".js") {
            let rel = name.trim_start_matches("web/");
            crate::server::get_web_asset(rel).ok_or_else(|| rquickjs::Error::new_loading(name))?
        } else {
            return Err(rquickjs::Error::new_loading(name));
        };
        Module::declare(ctx.clone(), name, source)
    }
}

/// Module name for an effect id: built-ins have a category ("fire/campfire"),
/// custom scripts are a single slug ("my-spark").
fn module_name_for(id: &str) -> Result<String> {
    let id = id.trim().trim_start_matches('/').trim_end_matches(".js");
    if id.contains('/') {
        let ok = id.split('/').all(|s| {
            !s.is_empty() && !s.starts_with('_') && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        });
        if !ok {
            bail!("invalid VFX id '{id}'");
        }
        let name = format!("web/js/vfx/fx/{id}.js");
        if crate::server::get_web_asset(name.trim_start_matches("web/")).is_none() {
            bail!("built-in VFX '{id}' not found (see `polypix64 vfx list`)");
        }
        Ok(name)
    } else {
        Ok(format!("{CUSTOM_PREFIX}{}.js", crate::vfx::validate_vfx_id(id)?))
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

/// Render an effect to RGBA frames using the embedded pixelfx runtime.
pub fn render(id: &str, custom_dir: &Path, opts: &VfxRenderOpts) -> Result<RenderedVfx> {
    let module_name = module_name_for(id)?;
    if let Some(rest) = module_name.strip_prefix(CUSTOM_PREFIX) {
        let p = custom_dir.join(rest);
        if !p.exists() {
            bail!("custom VFX script '{}' not found in {}", rest.trim_end_matches(".js"), custom_dir.display());
        }
    }
    if let Some(l) = &opts.layer {
        if !matches!(l.as_str(), "both" | "back" | "front") {
            bail!("layer must be both, back or front");
        }
    }
    if let Some(p) = &opts.palette {
        if p.len() < 2 || !p.iter().all(|c| is_hex_color(c)) {
            bail!("palette must be 2+ hex colours like #ff8800");
        }
    }

    let js_opts = json!({
        "frameCount": opts.frames.map(|v| v.clamp(1, 120)),
        "fps": opts.fps.map(|v| v.clamp(1, 60)),
        "width": opts.width.map(|v| v.clamp(8, 1024)),
        "height": opts.height.map(|v| v.clamp(8, 1024)),
        "scale": opts.scale.filter(|v| v.is_finite() && *v > 0.0).map(|v| v.min(16.0)),
        "seed": opts.seed,
        "palette": opts.palette,
        "layerMode": opts.layer.clone().unwrap_or_else(|| "both".into()),
        "light": opts.light.filter(|v| v.is_finite()),
        "flip": opts.flip.unwrap_or(false),
        "angle": opts.angle.filter(|v| v.is_finite()).unwrap_or(0.0),
    });

    let rt = Runtime::new().context("QuickJS runtime")?;
    rt.set_memory_limit(MEMORY_LIMIT);
    rt.set_max_stack_size(4 * 1024 * 1024);
    let started = std::time::Instant::now();
    rt.set_interrupt_handler(Some(Box::new(move || started.elapsed().as_secs() > TIME_LIMIT_S)));
    rt.set_loader(VfxResolver, VfxLoader { custom_dir: custom_dir.to_path_buf() });
    let ctx = Context::full(&rt).context("QuickJS context")?;

    let driver = format!(
        r#"import {{ renderVfxFrames }} from "{RUNNER}";
import * as fx from "{module_name}";
const res = renderVfxFrames(fx, JSON.parse({opts_json}));
const n = res.frames.length, px = res.width * res.height * 4;
const all = new Uint8Array(n * px);
for (let i = 0; i < n; i++) all.set(res.frames[i].mergedRgba, i * px);
globalThis.__pp64_vfx = {{ width: res.width, height: res.height, fps: res.fps, duration: res.duration, loop: res.loop, n, bytes: all.buffer }};
"#,
        opts_json = serde_json::to_string(&js_opts.to_string())?
    );

    ctx.with(|ctx| -> Result<RenderedVfx> {
        let promise = Module::evaluate(ctx.clone(), "pp64-render-driver.js", driver)
            .map_err(|e| js_error(&ctx, e))?;
        promise.finish::<()>().map_err(|e| js_error(&ctx, e))?;
        let out: rquickjs::Object = ctx.globals().get("__pp64_vfx").map_err(|e| js_error(&ctx, e))?;
        let width: u32 = out.get("width")?;
        let height: u32 = out.get("height")?;
        let fps: u32 = out.get("fps")?;
        let duration: f64 = out.get("duration")?;
        let looped: bool = out.get("loop")?;
        let n: usize = out.get("n")?;
        let buf: ArrayBuffer = out.get("bytes")?;
        // SAFETY: the slice is copied into an owned Vec before any more JS runs.
        let bytes: Vec<u8> = unsafe { buf.as_bytes() }
            .ok_or_else(|| anyhow!("VFX frame buffer was detached"))?
            .to_vec();
        if !(8..=1024).contains(&width) || !(8..=1024).contains(&height) {
            bail!("VFX output dimensions ({width}x{height}) must be within 8..=1024");
        }
        let px = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| anyhow!("VFX frame dimensions overflow"))?;
        let expected_len = n.checked_mul(px).ok_or_else(|| anyhow!("VFX frame buffer size overflow"))?;
        if bytes.len() != expected_len {
            bail!("VFX frame buffer has unexpected size");
        }
        let frames = (0..n)
            .map(|i| {
                RgbaImage::from_raw(width, height, bytes[i * px..(i + 1) * px].to_vec())
                    .ok_or_else(|| anyhow!("bad frame {i}"))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(RenderedVfx {
            id: id.trim().to_string(),
            width,
            height,
            fps,
            duration: duration as f32,
            looped,
            frames,
        })
    })
}

fn is_hex_color(s: &str) -> bool {
    let h = s.strip_prefix('#').unwrap_or("");
    matches!(h.len(), 3 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit())
}

/// Turn a QuickJS exception into a readable error (message + stack).
fn js_error(ctx: &Ctx<'_>, e: rquickjs::Error) -> anyhow::Error {
    if e.is_exception() {
        let exc = ctx.catch();
        if let Some(obj) = exc.as_object() {
            let msg: String = obj.get("message").unwrap_or_default();
            let stack: String = obj.get("stack").unwrap_or_default();
            if msg.contains("interrupted") {
                return anyhow!("VFX render exceeded {TIME_LIMIT_S}s and was stopped");
            }
            return anyhow!("VFX script error: {msg}\n{stack}");
        }
        if let Some(s) = exc.as_string().and_then(|s| s.to_string().ok()) {
            return anyhow!("VFX script error: {s}");
        }
        return anyhow!("VFX script threw an exception");
    }
    anyhow!("VFX runtime error: {e}")
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

/// Alpha below this becomes fully transparent in the GIF preview.
const GIF_ALPHA_CUTOFF: u8 = 128;

/// GIF can't do partial transparency: pixels under half alpha become clear and
/// the rest fully opaque, so glow halos fade out instead of becoming solid rings.
fn gif_safe_alpha(frame: &RgbaImage) -> RgbaImage {
    let mut out = frame.clone();
    for p in out.pixels_mut() {
        p.0[3] = if p.0[3] < GIF_ALPHA_CUTOFF { 0 } else { 255 };
        if p.0[3] == 0 {
            p.0 = [0, 0, 0, 0];
        }
    }
    out
}

/// Write `<stem>.png` (sheet), `<stem>.json` (Phaser-style atlas + meta),
/// `<stem>.webp` (preview with real alpha), `<stem>.gif` (preview, 1-bit alpha),
/// and optionally `<stem>_frames/NNN.png`.
pub fn export(r: &RenderedVfx, out: &Path, columns: u32, write_frames: bool) -> Result<Value> {
    let stem = out
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("vfx")
        .to_string();
    let dir = out.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    std::fs::create_dir_all(&dir)?;

    let cols = if columns == 0 { (r.frames.len() as f32).sqrt().ceil() as u32 } else { columns };
    let (sheet, rects) = crate::exporters::pack_sheet(&r.frames, cols, 0, 0, false)?;
    let sheet_name = format!("{stem}.png");
    let sheet_path = dir.join(&sheet_name);
    std::fs::write(&sheet_path, crate::pipeline::encode(&sheet)?)?;

    let tag = crate::exporters::AnimTag {
        name: stem.clone(),
        from: 0,
        to: r.frames.len().saturating_sub(1),
        direction: "forward".into(),
    };
    let mut atlas = crate::exporters::atlas_json(&stem, (&sheet_name, sheet.dimensions()), &rects, r.fps, "phaser", None, &[tag]);
    atlas["polypix64_vfx"] = json!({
        "id": r.id,
        "fps": r.fps,
        "loop": r.looped,
        "duration": r.duration,
        "frame_size": [r.width, r.height],
        "frames": r.frames.len(),
    });
    let atlas_path = dir.join(format!("{stem}.json"));
    std::fs::write(&atlas_path, serde_json::to_vec_pretty(&atlas)?)?;

    // Animated WebP keeps full 8-bit alpha, so soft glows look like the Studio.
    let timed = crate::pipeline::playback_frames(&r.frames, r.fps, None, false);
    let webp_path = dir.join(format!("{stem}.webp"));
    std::fs::write(&webp_path, crate::exporters::make_webp(&timed, 1, true)?)?;

    // GIF has 1-bit transparency: drop faint glow instead of turning it into solid rings.
    let gif_frames: Vec<RgbaImage> = r.frames.iter().map(gif_safe_alpha).collect();
    let gif_path = dir.join(format!("{stem}.gif"));
    std::fs::write(&gif_path, crate::pipeline::make_gif(&gif_frames, r.fps, 1)?)?;

    if write_frames {
        let fdir = dir.join(format!("{stem}_frames"));
        std::fs::create_dir_all(&fdir)?;
        for (i, f) in r.frames.iter().enumerate() {
            std::fs::write(fdir.join(format!("{i:03}.png")), crate::pipeline::encode(f)?)?;
        }
    }

    Ok(json!({
        "id": r.id,
        "sheet": sheet_path,
        "atlas": atlas_path,
        "webp": webp_path,
        "gif": gif_path,
        "frames_dir": if write_frames { Some(dir.join(format!("{stem}_frames"))) } else { None },
        "frame_count": r.frames.len(),
        "frame_size": [r.width, r.height],
        "fps": r.fps,
        "loop": r.looped,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opaque(frame: &RgbaImage) -> usize {
        frame.pixels().filter(|p| p.0[3] > 0).count()
    }

    #[test]
    fn every_builtin_effect_renders_headless() {
        let dir = tempfile::tempdir().unwrap();
        for fx in crate::vfx::BUILTIN_VFX {
            let r = render(
                fx.id,
                dir.path(),
                &VfxRenderOpts {
                    frames: Some(2),
                    width: Some(32),
                    height: Some(32),
                    ..Default::default()
                },
            )
            .unwrap_or_else(|e| panic!("{}: {e:#}", fx.id));
            assert_eq!(r.frames.len(), 2, "{}", fx.id);
            assert!(r.frames.iter().any(|f| opaque(f) > 0), "{} rendered nothing", fx.id);
        }
    }

    #[test]
    fn seed_is_deterministic_and_options_apply() {
        let dir = tempfile::tempdir().unwrap();
        let o = VfxRenderOpts { frames: Some(6), seed: Some(5), ..Default::default() };
        let a = render("impacts/hit-spark", dir.path(), &o).unwrap();
        let b = render("impacts/hit-spark", dir.path(), &o).unwrap();
        assert_eq!(a.frames, b.frames);
        let sized = render(
            "impacts/hit-spark",
            dir.path(),
            &VfxRenderOpts { frames: Some(3), width: Some(48), height: Some(40), fps: Some(12), ..Default::default() },
        )
        .unwrap();
        assert_eq!((sized.width, sized.height, sized.fps, sized.frames.len()), (48, 40, 12, 3));
        let blue = render(
            "fire/torch",
            dir.path(),
            &VfxRenderOpts { frames: Some(2), palette: Some(vec!["#001040".into(), "#2060ff".into(), "#c0e0ff".into()]), ..Default::default() },
        )
        .unwrap();
        let orange = render("fire/torch", dir.path(), &VfxRenderOpts { frames: Some(2), ..Default::default() }).unwrap();
        assert_ne!(blue.frames, orange.frames);
    }

    #[test]
    fn custom_scripts_render_and_errors_are_readable() {
        let dir = tempfile::tempdir().unwrap();
        let code = r##"import { hex } from "pixelfx";
export const meta = { name: "Test Dot", size: [16, 16], origin: [8, 8], duration: 0.5, loop: false, fps: 10, options: { palette: ["#ff0000", "#ffff00"] } };
export function draw(p, t, o) { p.disc(0, 0, 3, hex("#ff0000"), 1); }
"##;
        crate::vfx::save_custom_script(dir.path(), "test-dot", code).unwrap();
        let r = render("test-dot", dir.path(), &VfxRenderOpts::default()).unwrap();
        assert_eq!((r.width, r.height), (16, 16));
        assert!(opaque(&r.frames[0]) > 0);

        crate::vfx::save_custom_script(dir.path(), "boom", "export const meta = {}; export function draw(){ throw new Error('kaboom'); }").unwrap();
        let err = render("boom", dir.path(), &VfxRenderOpts::default()).err().unwrap().to_string();
        assert!(err.contains("kaboom"), "{err}");

        assert!(render("missing-fx", dir.path(), &VfxRenderOpts::default()).is_err());
        assert!(render("fire/../../etc", dir.path(), &VfxRenderOpts::default()).is_err());
        assert!(render("fire/nope", dir.path(), &VfxRenderOpts::default()).is_err());
        assert!(render("fire/torch", dir.path(), &VfxRenderOpts { palette: Some(vec!["red".into()]), ..Default::default() }).is_err());
    }

    #[test]
    fn export_writes_sheet_atlas_gif() {
        let dir = tempfile::tempdir().unwrap();
        let r = render("pickups/coin-spin", dir.path(), &VfxRenderOpts { frames: Some(8), ..Default::default() }).unwrap();
        let info = export(&r, &dir.path().join("out/coin.png"), 4, true).unwrap();
        assert!(dir.path().join("out/coin.png").exists());
        assert!(dir.path().join("out/coin.gif").exists());
        assert!(dir.path().join("out/coin.webp").exists());
        assert!(dir.path().join("out/coin_frames/007.png").exists());
        let atlas: Value = serde_json::from_slice(&std::fs::read(dir.path().join("out/coin.json")).unwrap()).unwrap();
        assert_eq!(atlas["polypix64_vfx"]["frames"], 8);
        assert_eq!(info["frame_count"], 8);
        let sheet = image::open(dir.path().join("out/coin.png")).unwrap();
        assert_eq!(sheet.width(), r.width * 4);
        assert_eq!(sheet.height(), r.height * 2);
    }

    #[test]
    fn gif_preview_has_no_half_transparent_pixels() {
        let mut f = RgbaImage::new(3, 1);
        f.put_pixel(0, 0, image::Rgba([90, 120, 255, 20]));
        f.put_pixel(1, 0, image::Rgba([90, 120, 255, 200]));
        let g = gif_safe_alpha(&f);
        assert_eq!(g.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(g.get_pixel(1, 0).0, [90, 120, 255, 255]);
        assert_eq!(g.get_pixel(2, 0).0[3], 0);
    }

    #[test]
    fn resolver_normalizes_paths() {
        assert_eq!(normalize("web/js/vfx/fx/fire/../../core/index.js"), "web/js/vfx/core/index.js");
        assert_eq!(normalize("a/./b//c"), "a/b/c");
    }

    #[test]
    fn custom_script_oversized_meta_size_is_clamped() {
        let dir = tempfile::tempdir().unwrap();
        let code = r##"import { hex } from "pixelfx";
export const meta = { name: "Huge", size: [4096, 4096], origin: [512, 512], duration: 0.2, loop: false, fps: 10 };
export function draw(p, t, o) { p.disc(0, 0, 2, hex("#ffffff"), 1); }
"##;
        crate::vfx::save_custom_script(dir.path(), "huge-box", code).unwrap();
        let r = render("huge-box", dir.path(), &VfxRenderOpts { frames: Some(1), ..Default::default() }).unwrap();
        assert_eq!((r.width, r.height), (1024, 1024));
    }
}
