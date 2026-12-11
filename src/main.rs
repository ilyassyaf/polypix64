mod asset_paths;
mod autotile;
mod cloud;
mod comfy;
mod config;
mod downloader;
mod exporters;
mod manifest;
mod mcp;
mod meta;
mod mock;
mod palettes;
mod pipeline;
mod poses;
mod pp64;
mod prompt;
mod server;
mod studio;
mod sfx;
mod vfx;
mod vfx_render;

use crate::comfy::ComfyManager;
use crate::config::{resolve_config_path, AppConfig, ConnectionMode};
use crate::mcp::{run_stdio, McpContext};
use crate::server::{build_router, AppState};
use crate::studio::{
    AnimateReq, BiomeReq, EditReq, ExportReq, GenerateReq, PixelateReq, StudioService, TileReq,
};
use clap::{Args, Parser, Subcommand};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(
    name = "polypix64",
    version = "1.11.1",
    about = "PolyPix64 — 9999-in-1 Local AI Pixel Cartridge"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Start the PolyPix64 web studio and API server (default)
    Serve(ServeArgs),
    /// Generate a single pixel-art sprite
    Generate(GenerateArgs),
    /// Animate a sprite sheet + GIF
    Animate(AnimateArgs),
    /// Edit an existing sprite from an instruction
    Edit(EditArgs),
    /// Generate a seamless game tile
    Tileset(TileArgs),
    /// Convert an image into grid-aligned pixel art
    Pixelate(PixelateArgs),
    /// Re-quantize a sprite onto a target palette
    Repalette(RepaletteArgs),
    /// Export frame PNGs into gif/webp/apng/ase/rpgmaker_mv/rpgmaker_vxace/zip/sheet
    Export(ExportArgs),
    /// Re-process a saved raw asset with updated pixel/key settings (zero GPU)
    Reprocess(ReprocessArgs),
    /// List available palettes
    Palettes,
    /// List available sprite styles
    Styles,
    /// List discovered ComfyUI models and samplers
    Models,
    /// View or update persistent settings
    Settings(SettingsArgs),
    /// List recent generated assets
    Gallery(GalleryArgs),
    /// Check ComfyUI connection health
    Health,
    /// Manage built-in and custom procedural VFX scripts
    Vfx(VfxArgs),
    /// Generate zero-GPU procedural retro sound effects (WAV)
    Sfx(SfxArgs),
    /// Build every asset listed in a game.yaml manifest (cached, with frame-bound SFX/VFX)
    Build(BuildArgs),
    /// One-prompt full character pack: neutral anchor + turnaround + idle/walk/attack + index.json & zip
    CharacterPack(CharacterPackArgs),
    /// Start the stdio MCP JSON-RPC server (33 tools + polypix64://guide)
    Mcp(McpArgs),
}

#[derive(Args, Debug, Default, Clone)]
struct ServeArgs {
    #[arg(long)]
    host: Option<String>,
    #[arg(long)]
    port: Option<u16>,
    #[arg(long)]
    web_dir: Option<PathBuf>,
    #[arg(long)]
    no_browser: bool,
    #[arg(long)]
    mock: bool,
    /// Game manifest the Studio opens (default: ./game.yaml)
    #[arg(long)]
    game: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct GenerateArgs {
    prompt: String,
    #[arg(long, default_value = "character")]
    style: String,
    #[arg(long, default_value = "side")]
    view: String,
    #[arg(long, default_value_t = 64)]
    size: u32,
    #[arg(long)]
    height: Option<u32>,
    #[arg(long, default_value_t = 24)]
    colors: usize,
    #[arg(long, default_value = "auto")]
    palette: String,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(long, default_value = "16bit")]
    era: String,
    #[arg(long, default_value_t = 1)]
    count: u32,
    #[arg(long)]
    neutral_pose: bool,
    #[arg(long)]
    grid_guide: bool,
    /// Image model: z_image or krea2 (default follows settings)
    #[arg(long)]
    image_model: Option<String>,
    #[arg(long)]
    mock: bool,
    #[arg(short = 'o', long = "out")]
    out: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct AnimateArgs {
    prompt: String,
    #[arg(long, default_value = "walking")]
    motion: String,
    #[arg(long, default_value_t = 6)]
    frames: u32,
    #[arg(long, default_value_t = 10)]
    fps: u32,
    #[arg(long, default_value_t = 64)]
    size: u32,
    #[arg(long, default_value_t = 24)]
    colors: usize,
    #[arg(long, default_value = "auto")]
    palette: String,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(long)]
    original_resolution: bool,
    #[arg(long, default_value = "auto")]
    anchor: String,
    #[arg(long)]
    no_impact: bool,
    #[arg(long)]
    no_stabilize: bool,
    #[arg(long)]
    video: bool,
    #[arg(long)]
    loop_lock: bool,
    #[arg(long, default_value_t = 0.0)]
    anti_boil: f32,
    #[arg(long)]
    non_humanoid: bool,
    #[arg(long, default_value_t = 1)]
    count: u32,
    #[arg(long)]
    pack_dirs: Option<u32>,
    #[arg(long)]
    per_dir: bool,
    #[arg(long)]
    layout_guide: bool,
    /// Key-pose animation template: slash, thrust, overhead, cast, hurt
    #[arg(long)]
    pose_template: Option<String>,
    /// Key-pose generation: strip (one pass) or per_pose
    #[arg(long, default_value = "strip")]
    keypose_mode: String,
    /// Key poses from written cues only (no skeleton / ControlNet)
    #[arg(long)]
    prompt_only: bool,
    /// Image model for --prompt-only key poses: z_image or krea2
    #[arg(long)]
    image_model: Option<String>,
    /// side or front (used by key-pose skeletons)
    #[arg(long, default_value = "side")]
    view: String,
    /// --video: start from this asset id (e.g. a character pack anchor)
    #[arg(long)]
    source: Option<String>,
    /// --video: start from this image file
    #[arg(long)]
    init_image: Option<PathBuf>,
    /// --video: use this exact Wan prompt instead of the built one
    #[arg(long)]
    video_prompt: Option<String>,
    /// --video: negative prompt override
    #[arg(long)]
    video_negative: Option<String>,
    /// --video: play once (attacks) instead of looping
    #[arg(long)]
    no_loop: bool,
    /// --video: pin frame 0's figure to this height in px (one scale per character)
    #[arg(long)]
    body_px: Option<u32>,
    /// --video: draw this pose first (crouch|run) and let Wan animate from it
    #[arg(long)]
    pose_start: Option<String>,
    /// --video --pose-start: only make the posed still (tuning), no clip
    #[arg(long)]
    pose_only: bool,
    #[arg(long)]
    mock: bool,
    #[arg(short = 'o', long = "out")]
    out: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct BuildArgs {
    /// Path to the game manifest
    #[arg(default_value = "game.yaml")]
    manifest: PathBuf,
    /// Output folder (default: game.out_dir from the manifest, relative to it)
    #[arg(long)]
    out: Option<PathBuf>,
    /// Rebuild everything, ignoring the cache
    #[arg(long)]
    force: bool,
    /// Comma-separated ids to (re)build; the rest are reused from the cache
    #[arg(long)]
    only: Option<String>,
    /// Validate the manifest without generating anything
    #[arg(long)]
    check: bool,
    /// Write a commented starter manifest to the given path and exit
    #[arg(long)]
    init: bool,
    /// Use the offline demo chip instead of ComfyUI/cloud
    #[arg(long)]
    mock: bool,
}

#[derive(Args, Debug)]
struct CharacterPackArgs {
    prompt: String,
    #[arg(long, default_value = "")]
    attack_prompt: String,
    #[arg(long, default_value = "idle,walk,attack")]
    actions: String,
    #[arg(long, default_value_t = 4)]
    dirs: u32,
    #[arg(long)]
    iso: bool,
    #[arg(long)]
    flip_east: bool,
    #[arg(long, default_value_t = 64)]
    size: u32,
    #[arg(long, default_value_t = 24)]
    colors: usize,
    #[arg(long, default_value = "auto")]
    palette: String,
    #[arg(long, default_value = "character")]
    style: String,
    #[arg(long, default_value = "front")]
    view: String,
    #[arg(long, default_value = "16bit")]
    era: String,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(long)]
    no_video_walk: bool,
    /// Attack/cast/hurt animation: keyposes (skeleton + ControlNet), prompt
    /// (same key poses from written cues, drawn by the anchor model), video
    /// (Wan 2.2 image-to-video from the anchor) or sheet
    #[arg(long, default_value = "video")]
    attack_mode: String,
    /// Image model for the neutral anchor: z_image or krea2
    #[arg(long)]
    image_model: Option<String>,
    #[arg(long)]
    no_layout_guide: bool,
    #[arg(long)]
    no_grid_guide: bool,
    #[arg(long)]
    non_humanoid: bool,
    #[arg(long)]
    mock: bool,
    #[arg(short = 'o', long = "out")]
    out: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct EditArgs {
    image: PathBuf,
    instruction: String,
    #[arg(long, default_value_t = 0.55)]
    strength: f32,
    #[arg(long)]
    size: Option<u32>,
    #[arg(long, default_value_t = 24)]
    colors: usize,
    #[arg(long, default_value = "auto")]
    palette: String,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(long)]
    mock: bool,
    #[arg(short = 'o', long = "out")]
    out: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct TileArgs {
    prompt: String,
    #[arg(long, default_value_t = 32)]
    size: u32,
    #[arg(long, default_value_t = 16)]
    colors: usize,
    #[arg(long, default_value = "auto")]
    palette: String,
    #[arg(long, default_value = "mirror")]
    mode: String,
    #[arg(long, default_value_t = 0.22)]
    band: f32,
    #[arg(long)]
    biome: bool,
    #[arg(long)]
    iso: bool,
    #[arg(long, default_value_t = 16)]
    thickness: u32,
    #[arg(long, default_value = "")]
    path_prompt: String,
    #[arg(long, default_value = "")]
    props_prompt: String,
    #[arg(long, default_value = "16")]
    layout: String,
    #[arg(long, default_value = "flat_blend")]
    edge_style: String,
    #[arg(long, default_value_t = 2)]
    variants: u32,
    #[arg(long, default_value_t = 3)]
    props: u32,
    #[arg(long)]
    power_of_two: bool,
    #[arg(long)]
    seed: Option<u64>,
    /// Image model: z_image or krea2 (default follows settings)
    #[arg(long)]
    image_model: Option<String>,
    #[arg(long)]
    mock: bool,
    #[arg(short = 'o', long = "out")]
    out: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct PixelateArgs {
    #[arg(required = true)]
    inputs: Vec<String>,
    #[arg(long, alias = "size", default_value_t = 64)]
    width: u32,
    #[arg(long)]
    height: Option<u32>,
    #[arg(long, default_value_t = 24)]
    colors: usize,
    #[arg(long, default_value = "auto")]
    palette: String,
    #[arg(long)]
    dither: bool,
    #[arg(long)]
    dither_method: Option<String>,
    #[arg(long)]
    color_space: Option<String>,
    #[arg(long)]
    outline: bool,
    #[arg(long)]
    outline_mode: Option<String>,
    #[arg(long)]
    outline_color: Option<String>,
    #[arg(long)]
    remove_bg: bool,
    #[arg(long)]
    recursive: bool,
    #[arg(long)]
    out_dir: Option<PathBuf>,
    #[arg(long, default_value = "")]
    suffix: String,
    #[arg(short = 'o', long = "out")]
    out: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct RepaletteArgs {
    image: PathBuf,
    #[arg(long, default_value = "pico8")]
    palette: String,
    #[arg(long, default_value_t = 24)]
    colors: usize,
    #[arg(short = 'o', long = "out")]
    out: PathBuf,
}

#[derive(Args, Debug)]
struct ReprocessArgs {
    asset_id: String,
    /// Reject if the gallery has changed since this revision was read.
    #[arg(long)]
    base_rev: Option<u64>,
    #[arg(long)]
    size: Option<u32>,
    #[arg(long)]
    colors: Option<usize>,
    #[arg(long)]
    palette: Option<String>,
    #[arg(long)]
    key_mode: Option<String>,
    #[arg(long)]
    key_color: Option<String>,
    #[arg(long)]
    key_tol: Option<u32>,
    #[arg(long)]
    erode: Option<u32>,
    #[arg(long)]
    anti_boil: Option<f32>,
    #[arg(long)]
    matte_mask: Option<PathBuf>,
    #[arg(long)]
    clear_matte: bool,
    #[arg(long)]
    label: Option<String>,
}

#[derive(Args, Debug)]
struct ExportArgs {
    frames: Vec<PathBuf>,
    #[arg(long, default_value = "gif")]
    format: String,
    #[arg(long, default_value_t = 10)]
    fps: u32,
    #[arg(long, default_value_t = 1)]
    scale: u32,
    #[arg(long, default_value_t = 0)]
    columns: u32,
    #[arg(long, default_value_t = 0)]
    padding: u32,
    #[arg(long, default_value_t = 0)]
    spacing: u32,
    #[arg(long, default_value = "sprite")]
    name: String,
    #[arg(long)]
    sync_dir: Option<PathBuf>,
    #[arg(short = 'o', long = "out")]
    out: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct SettingsArgs {
    #[arg(long = "set", value_name = "KEY=VAL")]
    set_kv: Vec<String>,
    #[arg(long)]
    reset: bool,
}

#[derive(Args, Debug)]
struct GalleryArgs {
    #[arg(long, default_value_t = 10)]
    limit: usize,
}

#[derive(Args, Debug)]
struct McpArgs {
    #[arg(long)]
    mock: bool,
}

#[derive(Args, Debug)]
struct VfxArgs {
    #[command(subcommand)]
    action: VfxAction,
}

#[derive(Subcommand, Debug)]
enum VfxAction {
    /// List all built-in and custom procedural VFX scripts
    List,
    /// Save a custom procedural VFX JS script into data/vfx/<id>.js
    Save {
        id: String,
        #[arg(long)]
        file: PathBuf,
    },
    /// Delete a custom procedural VFX script
    Delete {
        id: String,
    },
    /// Render a built-in or custom VFX headlessly to a sprite sheet + atlas JSON + WebP & GIF previews
    Render {
        /// Effect id, e.g. "fire/campfire" or a custom script id
        id: String,
        /// Output sheet path (.png); the .json atlas, .webp and .gif previews go beside it
        #[arg(short, long)]
        out: PathBuf,
        /// Frame count (1-120); defaults to duration x fps
        #[arg(long)]
        frames: Option<u32>,
        #[arg(long)]
        fps: Option<u32>,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        /// Upscale the effect inside the frame
        #[arg(long)]
        scale: Option<f32>,
        #[arg(long)]
        seed: Option<u64>,
        /// Comma-separated hex ramp, dark to bright, e.g. "#102040,#3080ff,#e0f0ff"
        #[arg(long)]
        palette: Option<String>,
        /// both, back or front
        #[arg(long)]
        layer: Option<String>,
        /// Glow strength (default 1)
        #[arg(long)]
        light: Option<f32>,
        #[arg(long)]
        flip: bool,
        /// Rotation in degrees
        #[arg(long)]
        angle: Option<f32>,
        /// Sheet columns (0 = square-ish)
        #[arg(long, default_value_t = 0)]
        columns: u32,
        /// Also write individual frame PNGs
        #[arg(long)]
        split: bool,
    },
}

#[derive(Args, Debug)]
struct SfxArgs {
    #[command(subcommand)]
    action: SfxAction,
}

#[derive(Subcommand, Debug)]
enum SfxAction {
    /// List built-in SFX presets
    Presets,
    /// List sound effects saved in data/sfx/
    List,
    /// Generate a sound effect from a prompt, a preset, or a params JSON file
    Gen {
        /// Free-text description, e.g. "deep 8-bit explosion"
        prompt: Option<String>,
        /// Preset id (see `polypix64 sfx presets`); overrides prompt matching
        #[arg(long)]
        preset: Option<String>,
        /// Seed for reproducible output (random if omitted)
        #[arg(long)]
        seed: Option<u64>,
        /// Number of variants (consecutive seeds), 1-16
        #[arg(long, default_value_t = 1)]
        variants: u32,
        /// How far variants stray from the preset, 0-1
        #[arg(long)]
        variation: Option<f32>,
        /// 11025, 22050, 32000, 44100 or 48000
        #[arg(long)]
        sample_rate: Option<u32>,
        /// JSON file with SfxParams fields to override
        #[arg(long)]
        params: Option<PathBuf>,
        /// Output .wav path (variants get _1, _2, ...). Omit to save into data/sfx/
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Id to save under in data/sfx/ (defaults to a slug of the prompt or preset)
        #[arg(long)]
        id: Option<String>,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Route logs to stderr so stdout remains clean for CLI JSON and MCP stdio.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let cfg_path = resolve_config_path();
    let cfg = AppConfig::load_or_default(&cfg_path);

    match cli.command.unwrap_or_else(|| Commands::Serve(ServeArgs::default())) {
        Commands::Serve(args) => run_serve(cfg_path, cfg, args).await,
        Commands::Mcp(args) => {
            let mut c = cfg;
            if args.mock {
                c.comfy.mode = ConnectionMode::Mock;
            }
            let shared = Arc::new(RwLock::new(c));
            let comfy = ComfyManager::new(shared.clone());
            let studio = StudioService::new(shared.clone(), comfy.clone());
            run_stdio(McpContext {
                config: shared,
                config_path: cfg_path,
                comfy,
                studio,
            })
            .await
        }
        Commands::Palettes => {
            for p in palettes::list_palettes(&cfg.data_dir_path()) {
                println!("{:<16} {:<20} {:>2} colours  [{}]", p.id, p.name, p.colors.len(), p.category);
            }
            Ok(())
        }
        Commands::Styles => {
            for s in prompt::STYLES {
                println!("{:<12} {:<20} {}", s.id, s.name, s.blurb);
            }
            Ok(())
        }
        Commands::Models => {
            let shared = Arc::new(RwLock::new(cfg));
            let comfy = ComfyManager::new(shared);
            println!("{}", serde_json::to_string_pretty(&comfy.probe_models(None).await)?);
            Ok(())
        }
        Commands::Vfx(args) => {
            let vfx_dir = cfg.vfx_dir_path();
            match args.action {
                VfxAction::List => {
                    println!("Built-in procedural VFX ({}):", vfx::BUILTIN_VFX.len());
                    for fx in vfx::BUILTIN_VFX {
                        let kind = if fx.loop_fx { "loop" } else { "one-shot" };
                        println!("  {:<28} [{:<10} {:<8}] {}", fx.id, fx.category, kind, fx.desc);
                    }
                    let custom = vfx::list_custom_scripts(&vfx_dir);
                    println!("\nCustom VFX scripts ({}):", custom.len());
                    for item in custom {
                        println!(
                            "  {:<28} {}",
                            item["id"].as_str().unwrap_or(""),
                            item["name"].as_str().unwrap_or("")
                        );
                    }
                    Ok(())
                }
                VfxAction::Save { id, file } => {
                    let code = std::fs::read_to_string(&file)?;
                    let saved = vfx::save_custom_script(&vfx_dir, &id, &code)?;
                    println!("{}", serde_json::to_string_pretty(&saved)?);
                    Ok(())
                }
                VfxAction::Delete { id } => {
                    let ok = vfx::delete_custom_script(&vfx_dir, &id)?;
                    println!("{}", json!({ "ok": ok, "id": id }));
                    Ok(())
                }
                VfxAction::Render {
                    id, out, frames, fps, width, height, scale, seed, palette, layer, light, flip, angle, columns, split,
                } => {
                    let opts = vfx_render::VfxRenderOpts {
                        frames,
                        fps,
                        width,
                        height,
                        scale,
                        seed,
                        palette: palette.map(|p| p.split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect()),
                        layer,
                        light,
                        flip: Some(flip),
                        angle,
                    };
                    let rendered = vfx_render::render(&id, &vfx_dir, &opts)?;
                    let info = vfx_render::export(&rendered, &out, columns, split)?;
                    println!("{}", serde_json::to_string_pretty(&info)?);
                    Ok(())
                }
            }
        }
        Commands::Sfx(args) => {
            let sfx_dir = cfg.data_dir_path().join("sfx");
            match args.action {
                SfxAction::Presets => {
                    println!("Built-in SFX presets ({}):", sfx::PRESETS.len());
                    for p in sfx::PRESETS {
                        println!("  {:<10} [{:<11}] {}", p.id, p.category, p.desc);
                    }
                    Ok(())
                }
                SfxAction::List => {
                    let items = sfx::list_saved(&sfx_dir);
                    println!("Saved SFX in {} ({}):", sfx_dir.display(), items.len());
                    for it in items {
                        println!(
                            "  {:<32} [{:<10}] {:.2}s",
                            it["id"].as_str().unwrap_or(""),
                            it["preset"].as_str().unwrap_or(""),
                            it["duration_s"].as_f64().unwrap_or(0.0)
                        );
                    }
                    Ok(())
                }
                SfxAction::Gen { prompt, preset, seed, variants, variation, sample_rate, params, out, id } => {
                    let params = match params {
                        Some(path) => {
                            let val = serde_json::from_slice::<Value>(&std::fs::read(&path)?)?;
                            Some(val.get("params").filter(|p| p.is_object()).cloned().unwrap_or(val))
                        }
                        None => None,
                    };
                    if out.is_none() {
                        if let Some(explicit) = id.as_deref() {
                            sfx::validate_variant_ids(
                                explicit,
                                variants.clamp(1, sfx::MAX_VARIANTS) as usize,
                            )?;
                        }
                    }
                    let req = sfx::SfxRequest {
                        prompt: prompt.clone(),
                        preset: preset.clone(),
                        seed,
                        variants: Some(variants),
                        variation,
                        sample_rate,
                        params,
                    };
                    let results = sfx::generate(&req)?;
                    let many = results.len() > 1;
                    let save_ids = if out.is_none() {
                        let base = id.clone().unwrap_or_else(|| {
                            sfx::slug_from(prompt.as_deref().unwrap_or(&results[0].preset))
                        });
                        Some(sfx::validate_variant_ids(&base, results.len())?)
                    } else {
                        None
                    };
                    for (i, r) in results.iter().enumerate() {
                        let suffix = if many { format!("_{}", i + 1) } else { String::new() };
                        let written = match &out {
                            Some(path) => {
                                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("sfx");
                                let target = path.with_file_name(format!("{stem}{suffix}.wav"));
                                if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
                                    std::fs::create_dir_all(parent)?;
                                }
                                std::fs::write(&target, &r.wav)?;
                                std::fs::write(target.with_extension("json"), serde_json::to_vec_pretty(&r.params)?)?;
                                target.display().to_string()
                            }
                            None => {
                                let sid = &save_ids.as_ref().unwrap()[i];
                                let saved = sfx::save_sfx(&sfx_dir, sid, r, prompt.as_deref())?;
                                saved["wav"].as_str().unwrap_or_default().to_string()
                            }
                        };
                        println!(
                            "{written}  preset={} seed={} {:.2}s{}",
                            r.preset,
                            r.params.seed,
                            r.duration_s,
                            if r.modifiers.is_empty() { String::new() } else { format!(" [{}]", r.modifiers.join(", ")) }
                        );
                    }
                    Ok(())
                }
            }
        }
        Commands::Health => {
            let shared = Arc::new(RwLock::new(cfg));
            let comfy = ComfyManager::new(shared);
            println!("{}", serde_json::to_string_pretty(&comfy.probe_health(None).await)?);
            Ok(())
        }
        Commands::Settings(args) => {
            let mut c = cfg;
            if args.reset {
                c.reset_pipeline_defaults(&cfg_path)?;
            } else if !args.set_kv.is_empty() {
                let mut map = Map::new();
                for kv in args.set_kv {
                    let (k, v) = kv
                        .split_once('=')
                        .ok_or_else(|| anyhow::anyhow!("expected KEY=VAL, got {kv}"))?;
                    let val = if let Ok(i) = v.parse::<i64>() {
                        json!(i)
                    } else if let Ok(f) = v.parse::<f64>() {
                        json!(f)
                    } else if v == "true" || v == "false" {
                        json!(v == "true")
                    } else {
                        json!(v)
                    };
                    map.insert(k.to_string(), val);
                }
                c.apply_patch(&Value::Object(map), &cfg_path)?;
            }
            println!("{}", serde_json::to_string_pretty(&c.to_api_settings_json(&cfg_path))?);
            Ok(())
        }
        Commands::Gallery(args) => {
            let shared = Arc::new(RwLock::new(cfg.clone()));
            let comfy = ComfyManager::new(shared.clone());
            let studio = StudioService::new(shared, comfy);
            for it in studio.list_assets(args.limit, None).await {
                println!(
                    "{}  {:<10} {}x{}  {}",
                    it["id"].as_str().unwrap_or(""),
                    it["kind"].as_str().unwrap_or(""),
                    it["width"],
                    it["height"],
                    cfg.assets_dir_path().join(it["id"].as_str().unwrap_or("")).display()
                );
            }
            Ok(())
        }
        Commands::Generate(args) => {
            let (studio, assets_dir) = make_studio(cfg, args.mock);
            let rec = studio
                .generate_sprite(GenerateReq {
                    prompt: args.prompt,
                    style: args.style,
                    view: args.view,
                    size: args.size,
                    height: args.height,
                    colors: args.colors,
                    palette: Some(args.palette),
                    seed: args.seed,
                    era: args.era,
                    count: args.count,
                    neutral_pose: args.neutral_pose,
                    grid_guide: args.grid_guide,
                    image_model: args.image_model.clone(),
                    ..Default::default()
                })
                .await?;
            finish_file_op(&rec, &assets_dir, "sprite.png", args.out.as_deref())
        }
        Commands::Animate(args) => {
            let (studio, assets_dir) = make_studio(cfg, args.mock);
            let rec = if let Some(dirs) = args.pack_dirs {
                studio
                    .animate_directional_pack(crate::studio::DirectionalPackReq {
                        prompt: args.prompt,
                        motion: args.motion,
                        directions: dirs,
                        frames_per_dir: args.frames,
                        fps: args.fps,
                        size: args.size,
                        colors: args.colors,
                        palette: Some(args.palette),
                        seed: args.seed,
                        original_resolution: args.original_resolution,
                        anchor: args.anchor,
                        impact: !args.no_impact,
                        stabilize: !args.no_stabilize,
                        use_video: args.video,
                        loop_lock: args.loop_lock,
                        anti_boil: args.anti_boil,
                        non_humanoid: args.non_humanoid,
                        grid_mode: !args.per_dir,
                        ..Default::default()
                    })
                    .await?
            } else if args.video {
                studio
                    .animate_video(crate::studio::VideoReq {
                        prompt: args.prompt,
                        motion: args.motion,
                        frames: args.frames,
                        fps: args.fps,
                        size: args.size,
                        colors: args.colors,
                        palette: Some(args.palette),
                        seed: args.seed,
                        original_resolution: args.original_resolution,
                        anchor: args.anchor,
                        impact: !args.no_impact,
                        stabilize: !args.no_stabilize,
                        loop_lock: args.loop_lock && !args.no_loop,
                        loop_anim: !args.no_loop,
                        anti_boil: args.anti_boil,
                        non_humanoid: args.non_humanoid,
                        count: args.count,
                        view: args.view.clone(),
                        source_asset_id: args.source.clone(),
                        init_bytes: match args.init_image.as_ref() {
                            Some(p) => Some(std::fs::read(p)?),
                            None => None,
                        },
                        custom_prompt: args.video_prompt.clone().unwrap_or_default(),
                        negative_prompt: args.video_negative.clone(),
                        body_px: args.body_px,
                        pose_start: args.pose_start.clone(),
                        image_model: args.image_model.clone(),
                        pose_only: args.pose_only,
                        ..Default::default()
                    })
                    .await?
            } else {
                studio
                    .animate(AnimateReq {
                        prompt: args.prompt,
                        motion: args.motion,
                        frames: args.frames,
                        fps: args.fps,
                        size: args.size,
                        colors: args.colors,
                        palette: Some(args.palette),
                        seed: args.seed,
                        original_resolution: args.original_resolution,
                        anchor: args.anchor,
                        impact: !args.no_impact,
                        stabilize: !args.no_stabilize,
                        anti_boil: args.anti_boil,
                        non_humanoid: args.non_humanoid,
                        layout_guide: args.layout_guide,
                        count: args.count,
                        view: args.view,
                        pose_template: args.pose_template.unwrap_or_default(),
                        keypose_mode: args.keypose_mode,
                        pose_control: args.prompt_only.then_some(false),
                        image_model: args.image_model,
                        ..Default::default()
                    })
                    .await?
            };
            let is_png = args
                .out
                .as_ref()
                .and_then(|p| p.extension())
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("png"))
                .unwrap_or(false);
            finish_file_op(
                &rec,
                &assets_dir,
                if is_png { "sheet.png" } else { "anim.gif" },
                args.out.as_deref(),
            )
        }
        Commands::Build(args) => {
            if args.init {
                if args.manifest.exists() {
                    anyhow::bail!("{} already exists; not overwriting", args.manifest.display());
                }
                std::fs::write(&args.manifest, manifest::TEMPLATE)?;
                println!("Wrote starter manifest to {}", args.manifest.display());
                return Ok(());
            }
            let m = manifest::load(&args.manifest)?;
            if args.check {
                println!(
                    "{} is valid: {} characters, {} sprites, {} tilesets, {} vfx, {} sfx",
                    args.manifest.display(),
                    m.characters.len(),
                    m.sprites.len(),
                    m.tilesets.len(),
                    m.vfx.len(),
                    m.sfx.len()
                );
                return Ok(());
            }
            let vfx_dir = cfg.vfx_dir_path();
            let (studio, assets_dir) = make_studio(cfg, args.mock);
            let manifest_dir = args
                .manifest
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            let env = manifest::BuildEnv { studio: &studio, assets_dir, vfx_dir };
            let opts = manifest::BuildOpts {
                force: args.force,
                only: args.only.map(|o| o.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()),
                out_dir: args.out,
            };
            let report = manifest::build(&m, &manifest_dir, &env, &opts).await?;
            println!(
                "Built {} · cached {} · skipped {}\nIndex: {}",
                report.built.len(),
                report.cached.len(),
                report.skipped.len(),
                report.index.display()
            );
            for k in &report.built {
                println!("  built   {k}");
            }
            Ok(())
        }
        Commands::CharacterPack(args) => {
            let (studio, assets_dir) = make_studio(cfg, args.mock);
            let actions: Vec<String> = args
                .actions
                .split(',')
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            let rec = studio
                .generate_character_pack(crate::studio::CharacterPackReq {
                    prompt: args.prompt,
                    attack_prompt: args.attack_prompt,
                    actions,
                    directions: args.dirs,
                    iso_diagonals: args.iso,
                    flip_east: args.flip_east,
                    size: args.size,
                    colors: args.colors,
                    palette: Some(args.palette),
                    style: args.style,
                    view: args.view,
                    era: args.era,
                    seed: args.seed,
                    use_video_for_walk: !args.no_video_walk,
                    layout_guide: !args.no_layout_guide,
                    grid_guide: !args.no_grid_guide,
                    non_humanoid: args.non_humanoid,
                    attack_mode: args.attack_mode,
                    image_model: args.image_model,
                    ..Default::default()
                })
                .await?;
            finish_file_op(&rec, &assets_dir, "character_pack.zip", args.out.as_deref())
        }
        Commands::Edit(args) => {
            let (studio, assets_dir) = make_studio(cfg, args.mock);
            let image_bytes = std::fs::read(&args.image)?;
            let rec = studio
                .edit_sprite(EditReq {
                    image_bytes,
                    instruction: args.instruction,
                    strength: args.strength,
                    size: args.size,
                    colors: args.colors,
                    palette: Some(args.palette),
                    seed: args.seed,
                    keep_palette: true,
                    blend_palette: false,
                    raw_prompt: false,
                    custom_prompt: String::new(),
                    mask_bytes: None,
                    outline: false,
                    outline_mode: None,
                    outline_color: None,
                    color_space: None,
                    dither_method: None,
                    key_tolerance: None,
                    era: "16bit".into(),
                    negative_prompt: None,
                    steps: None,
                    cfg: None,
                    lora_strength: None,
                })
                .await?;
            finish_file_op(&rec, &assets_dir, "sprite.png", args.out.as_deref())
        }
        Commands::Tileset(args) => {
            let (studio, assets_dir) = make_studio(cfg, args.mock);
            if args.iso {
                let rec = studio
                    .make_iso_tile(crate::studio::IsoTileReq {
                        prompt: args.prompt,
                        side_prompt: args.path_prompt,
                        size: args.size,
                        thickness: args.thickness,
                        colors: args.colors,
                        palette: Some(args.palette),
                        mode: args.mode,
                        band: args.band,
                        seed: args.seed,
                        ..Default::default()
                    })
                    .await?;
                finish_file_op(&rec, &assets_dir, "tile.png", args.out.as_deref())
            } else if args.biome {
                let rec = studio
                    .biome_tileset(BiomeReq {
                        prompt: args.prompt,
                        path_prompt: args.path_prompt,
                        props_prompt: args.props_prompt,
                        size: args.size,
                        colors: args.colors,
                        palette: Some(args.palette),
                        mode: args.mode,
                        band: args.band,
                        layout: args.layout,
                        edge_style: args.edge_style,
                        variants: args.variants,
                        props: args.props,
                        power_of_two: args.power_of_two,
                        seed: args.seed,
                        ..Default::default()
                    })
                    .await?;
                finish_file_op(&rec, &assets_dir, "tileset.png", args.out.as_deref())
            } else {
                let rec = studio
                    .tileset(TileReq {
                        prompt: args.prompt,
                        size: args.size,
                        colors: args.colors,
                        palette: Some(args.palette),
                        mode: args.mode,
                        band: args.band,
                        seed: args.seed,
                        image_model: args.image_model.clone(),
                        ..Default::default()
                    })
                    .await?;
                finish_file_op(&rec, &assets_dir, "tile.png", args.out.as_deref())
            }
        }
        Commands::Pixelate(args) => {
            let (studio, assets_dir) = make_studio(cfg, false);
            let paths = expand_input_paths(&args.inputs, args.recursive)?;
            if paths.is_empty() {
                anyhow::bail!("no matching image files found");
            }
            if paths.len() == 1 && args.out_dir.is_none() {
                let image_bytes = std::fs::read(&paths[0])?;
                let rec = studio
                    .pixelate(PixelateReq {
                        image_bytes,
                        width: args.width,
                        height: args.height,
                        colors: args.colors,
                        palette: Some(args.palette),
                        dither: args.dither,
                        outline: args.outline,
                        remove_bg: args.remove_bg,
                        background: None,
                        color_space: args.color_space,
                        dither_method: args.dither_method,
                        dither_strength: 1.0,
                        outline_mode: args.outline_mode,
                        outline_color: args.outline_color,
                        outline_corners: false,
                        key_tolerance: None,
                        erode_px: None,
                        key_mode: "smart".into(),
                        snap_mode: "box".into(),
                        despeckle_strength: 1,
                        symmetry: "none".into(),
                        ai_mask_b64: None,
                    })
                    .await?;
                return finish_file_op(&rec, &assets_dir, "sprite.png", args.out.as_deref());
            }

            let out_dir = args.out_dir.unwrap_or_else(|| PathBuf::from("pixelated"));
            std::fs::create_dir_all(&out_dir)?;
            let mut items = Vec::with_capacity(paths.len());
            for path in &paths {
                let image_bytes = std::fs::read(path)?;
                let rec = studio
                    .pixelate(PixelateReq {
                        image_bytes,
                        width: args.width,
                        height: args.height,
                        colors: args.colors,
                        palette: Some(args.palette.clone()),
                        dither: args.dither,
                        outline: args.outline,
                        remove_bg: args.remove_bg,
                        background: None,
                        color_space: args.color_space.clone(),
                        dither_method: args.dither_method.clone(),
                        dither_strength: 1.0,
                        outline_mode: args.outline_mode.clone(),
                        outline_color: args.outline_color.clone(),
                        outline_corners: false,
                        key_tolerance: None,
                        erode_px: None,
                        key_mode: "smart".into(),
                        snap_mode: "box".into(),
                        despeckle_strength: 1,
                        symmetry: "none".into(),
                        ai_mask_b64: None,
                    })
                    .await?;
                let aid = rec["id"].as_str().unwrap_or("");
                let src = studio::revision_view::resolve_file(&assets_dir, aid, "sprite.png", Some(studio::revisions::active(&rec)))?;
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("sprite");
                let dest = out_dir.join(format!("{stem}{}.png", args.suffix));
                std::fs::copy(&src, &dest)?;
                items.push(serde_json::json!({
                    "input": path.display().to_string(),
                    "output": dest.display().to_string(),
                    "width": rec["width"],
                    "height": rec["height"],
                    "id": aid,
                }));
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "processed": items.len(),
                    "out_dir": out_dir.display().to_string(),
                    "items": items,
                }))?
            );
            Ok(())
        }
        Commands::Repalette(args) => {
            let (studio, _) = make_studio(cfg, false);
            let bytes = std::fs::read(&args.image)?;
            let (png, _) = studio
                .repalette(&bytes, Some(&args.palette), args.colors, None, None, 1.0)
                .await?;
            if let Some(parent) = args.out.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            std::fs::write(&args.out, png)?;
            println!("Saved {}", args.out.display());
            Ok(())
        }
        Commands::Reprocess(args) => {
            let (studio, _) = make_studio(cfg, false);
            let matte_mask_b64 = match args.matte_mask {
                Some(p) => Some(base64::Engine::encode(&base64::engine::general_purpose::STANDARD, std::fs::read(p)?)),
                None => None,
            };
            let rec = studio
                .reprocess_asset(
                    &args.asset_id,
                    crate::studio::ReprocessReq {
                        base_rev: args.base_rev,
                        size: args.size,
                        colors: args.colors,
                        palette: args.palette,
                        key_mode: args.key_mode,
                        key_color: args.key_color,
                        key_tolerance: args.key_tol,
                        erode_px: args.erode,
                        anti_boil: args.anti_boil,
                        matte_mask_b64,
                        clear_matte_mask: if args.clear_matte { Some(true) } else { None },
                        label: args.label,
                        ..Default::default()
                    },
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&rec)?);
            Ok(())
        }
        Commands::Export(args) => {
            let (studio, assets_dir) = make_studio(cfg, false);
            let mut frames = Vec::with_capacity(args.frames.len());
            for f in &args.frames {
                frames.push(std::fs::read(f)?);
            }
            let fmt = args.format;
            let rec = studio
                .export_animation(ExportReq {
                    frames,
                    fps: args.fps,
                    scale: args.scale,
                    format: fmt.clone(),
                    columns: args.columns,
                    padding: args.padding,
                    spacing: args.spacing,
                    power_of_two: false,
                    ping_pong: false,
                    atlas_format: "generic".into(),
                    name: args.name,
                    palette: None,
                    frame_durations: None,
                    tags: vec![],
                    rpgmaker_poses: None,
                    sync_dir: args.sync_dir.map(|p| p.display().to_string()),
                })
                .await?;
            let url_key = match fmt.as_str() {
                "ase" => "ase_url",
                "godot" => "godot_url",
                "zip" => "zip_url",
                "webp" => "webp_url",
                "apng" => "apng_url",
                "sheet" => "sheet_url",
                _ => "gif_url",
            };
            let id = rec["id"].as_str().ok_or_else(|| anyhow::anyhow!("missing export id"))?;
            let prefix = format!("/files/{id}/");
            let url = rec[url_key].as_str().filter(|url| url.starts_with(&prefix))
                .ok_or_else(|| anyhow::anyhow!("missing local {url_key} on export"))?;
            // This is a media URL, not a disk filename: it may specify a pinned
            // version and percent-encoded characters in the leaf.
            finish_output(&rec, args.out.as_deref(), || studio::revision_view::resolve_url(&assets_dir, url))
        }
    }
}

fn make_studio(mut cfg: AppConfig, mock: bool) -> (StudioService, PathBuf) {
    if mock {
        cfg.comfy.mode = ConnectionMode::Mock;
    }
    let assets_dir = cfg.assets_dir_path();
    let shared = Arc::new(RwLock::new(cfg));
    let comfy = ComfyManager::new(shared.clone());
    (StudioService::new(shared, comfy), assets_dir)
}

fn finish_file_op(rec: &Value, assets_dir: &Path, default_file: &str, out: Option<&Path>) -> anyhow::Result<()> {
    let aid = rec["id"].as_str().unwrap_or("");
    finish_output(rec, out, || studio::revision_view::resolve_file(assets_dir, aid, default_file, Some(studio::revisions::active(rec))))
}

fn finish_output(rec: &Value, out: Option<&Path>, resolve: impl FnOnce() -> anyhow::Result<PathBuf>) -> anyhow::Result<()> {
    if let Some(dest) = out {
        let src = resolve()?;
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::copy(&src, dest)?;
        println!("Saved {}", dest.display());
    } else {
        println!("{}", serde_json::to_string_pretty(rec)?);
    }
    Ok(())
}

async fn run_serve(cfg_path: PathBuf, mut cfg: AppConfig, args: ServeArgs) -> anyhow::Result<()> {
    if let Some(h) = args.host {
        cfg.host = h;
    }
    if let Some(p) = args.port {
        cfg.port = p;
    }
    if args.mock {
        cfg.comfy.mode = ConnectionMode::Mock;
    }

    let host = cfg.host.clone();
    let port = cfg.port;
    let mode_label = cfg.comfy.mode.as_str().to_string();

    let shared_cfg = Arc::new(RwLock::new(cfg));
    let comfy = ComfyManager::new(shared_cfg.clone());
    let studio = StudioService::new(shared_cfg.clone(), comfy.clone());
    let state = AppState {
        config: shared_cfg,
        config_path: cfg_path.clone(),
        comfy: comfy.clone(),
        studio,
        downloads: crate::downloader::DownloadManager::new(),
        web_dir: args.web_dir,
        game: crate::server::game::GameSlot::new(args.game.unwrap_or_else(|| PathBuf::from("game.yaml"))),
    };

    let router = build_router(state);
    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    let url = format!("http://{addr}/");
    println!("PolyPix64 9999-in-1 · {url}  (mode: {mode_label}, config: {})", cfg_path.display());

    if !args.no_browser {
        let open_url = url.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            let _ = open::that(open_url);
        });
    }

    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            comfy.shutdown().await;
        })
        .await?;

    Ok(())
}

fn is_supported_image(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    )
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = if cfg!(windows) {
        pattern.to_ascii_lowercase().chars().collect()
    } else {
        pattern.chars().collect()
    };
    let t: Vec<char> = if cfg!(windows) {
        text.to_ascii_lowercase().chars().collect()
    } else {
        text.chars().collect()
    };
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut match_ti) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            match_ti = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            match_ti += 1;
            ti = match_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn collect_dir_images(dir: &Path, pattern: Option<&str>, recursive: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if recursive {
                collect_dir_images(&p, pattern, recursive, out);
            }
        } else if p.is_file() && is_supported_image(&p) {
            if let Some(pat) = pattern {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if wildcard_match(pat, name) {
                    out.push(p);
                }
            } else {
                out.push(p);
            }
        }
    }
}

fn expand_input_paths(inputs: &[String], recursive: bool) -> anyhow::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for raw in inputs {
        if raw.contains('*') || raw.contains('?') {
            let p = Path::new(raw);
            let dir = match p.parent() {
                Some(d) if !d.as_os_str().is_empty() => d,
                _ => Path::new("."),
            };
            let pat = p.file_name().and_then(|n| n.to_str()).unwrap_or("*");
            collect_dir_images(dir, Some(pat), recursive, &mut out);
        } else {
            let p = PathBuf::from(raw);
            if p.is_dir() {
                collect_dir_images(&p, None, recursive, &mut out);
            } else if p.is_file() {
                out.push(p);
            } else {
                anyhow::bail!("input path not found: {}", p.display());
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn wildcard_match_cases() {
        assert!(wildcard_match("*.png", "hero.png"));
        assert!(wildcard_match("slime_?.png", "slime_1.png"));
        assert!(!wildcard_match("slime_?.png", "slime_12.png"));
        assert!(!wildcard_match("*.jpg", "hero.png"));
    }

    #[test]
    fn expand_input_paths_glob_and_dir() {
        let dir = tempdir().unwrap();
        let sub = dir.path().join("nested");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.path().join("a.png"), b"png").unwrap();
        std::fs::write(dir.path().join("b.webp"), b"webp").unwrap();
        std::fs::write(dir.path().join("ignore.txt"), b"txt").unwrap();
        std::fs::write(sub.join("c.png"), b"png").unwrap();

        let glob = dir.path().join("*.png").to_string_lossy().to_string();
        let res_glob = expand_input_paths(&[glob], false).unwrap();
        assert_eq!(res_glob.len(), 1);
        assert!(res_glob[0].ends_with("a.png"));

        let dir_str = dir.path().to_string_lossy().to_string();
        let res_rec = expand_input_paths(&[dir_str], true).unwrap();
        assert_eq!(res_rec.len(), 3);
    }
}
