use crate::comfy::ComfyManager;
use crate::config::AppConfig;
use crate::palettes;
use crate::prompt;
use crate::studio::revision_view::resolve_url as abs_path;
use crate::studio::{
    AnimateReq, AutotileReq, BiomeReq, EditReq, ExportReq, GenerateReq, PixelateReq, StudioService,
    TileReq, TurnaroundReq, VideoReq,
};
use anyhow::Result;
use base64::Engine;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct McpContext {
    pub config: Arc<RwLock<AppConfig>>,
    pub config_path: PathBuf,
    pub comfy: ComfyManager,
    pub studio: StudioService,
}

const GUIDE_TEXT: &str = "\
# PolyPix64 Sprite Prompting & Configuration\n\
- Say what it is, then what it holds: \"a knight in silver armour holding a round shield\".\n\
- Pick an era (16bit, 8bit, 32bit, gb, 1bit, indie, hd2d, chibi, dark_fantasy, scifi) and shading (cel, dithered, hue_shifted) to steer style.\n\
- Use color_space='oklab' for perceptual palette matching; selective outlines for soft reads.\n\
- Use count=2..4 to generate variants in one batch.\n\
- Export with export_asset(..., format='ase'|'zip'|'webp'|'apng'|'sheet').\n\
\n\
# Procedural VFX Authoring (MIT pixelfx)\n\
- Import helpers with `import { Particles, Lights, Rng, fit, ... } from \"pixelfx\";`\n\
- Export `export const meta = { name, desc, size: [w, h], origin: [ox, oy], duration, loop, fps, options: { palette: [...], seed: 1 } };`\n\
- Pure loops export `draw(p, t, o)` (and optional `drawBack(p, t, o)`); simulated one-shots export `create(o)` returning `{ update(dt), draw(p), drawBack?(p) }`.\n\
- Paint onto color + additive `p.glow(...)` light buffers; always use seeded `Rng` from `o.seed` (never `Math.random()`).\n";

pub async fn run_stdio(ctx: McpContext) -> Result<()> {
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut reader = BufReader::new(stdin).lines();

    while let Some(line) = reader.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            let err = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": "Parse error" }
            });
            stdout.write_all(err.to_string().as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
            continue;
        };
        let ctx_c = ctx.clone();
        if let Some(resp) = tokio::spawn(async move { handle_rpc(req, &ctx_c).await }).await? {
            stdout.write_all(resp.to_string().as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

pub async fn handle_rpc(req: Value, ctx: &McpContext) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications carry no `id` (or method starts with `notifications/`)
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap();

    let result = match method {
        "initialize" => {
            let pv = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-03-26");
            Ok(json!({
                "protocolVersion": pv,
                "capabilities": {
                    "tools": {},
                    "resources": {}
                },
                "serverInfo": {
                    "name": "polypix64",
                    "version": "1.12.1"
                },
                "instructions": "PolyPix64 local AI pixel-art cartridge studio. generate_sprite creates a game-ready sprite on a real pixel grid with a fixed palette and transparent background. edit_sprite repaints an existing sprite from an instruction. animate_sprite returns a sprite sheet plus per-frame PNGs and a GIF. Use list_presets, list_models, get_settings, update_settings, and export_asset for full configuration and game-engine export (.ase, .webp, .apng, .zip, atlas JSON)."
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_schemas() })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match Box::pin(call_tool(name, args, ctx)).await {
                Ok(content) => Ok(json!({ "content": content, "isError": false })),
                Err(e) if e.is::<crate::studio::revisions::RevisionConflict>() => {
                    let c = e.downcast_ref::<crate::studio::revisions::RevisionConflict>().unwrap();
                    Ok(json!({"content":[text_block(c.to_string())], "isError":true,
                        "structuredContent":{"code":"revision_conflict","expected_rev":c.expected,"actual_rev":c.actual}}))
                }
                Err(e) => Ok(json!({
                    "content": [{ "type": "text", "text": e.to_string() }],
                    "isError": true
                })),
            }
        }
        "resources/list" => Ok(json!({
            "resources": [{
                "uri": "polypix64://guide",
                "name": "PolyPix64 Sprite Guide",
                "description": "Prompting and configuration rules that produce usable game sprites.",
                "mimeType": "text/markdown"
            }]
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(|v| v.as_str()).unwrap_or("");
            if uri == "polypix64://guide" {
                Ok(json!({
                    "contents": [{
                        "uri": "polypix64://guide",
                        "mimeType": "text/markdown",
                        "text": GUIDE_TEXT
                    }]
                }))
            } else {
                Err((-32602, format!("Unknown resource: {uri}")))
            }
        }
        _ => Err((-32601, format!("Method not found: {method}"))),
    };

    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err((code, msg)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": msg }
        }),
    })
}

fn img_block(bytes: &[u8]) -> Value {
    json!({
        "type": "image",
        "data": base64::engine::general_purpose::STANDARD.encode(bytes),
        "mimeType": "image/png"
    })
}

fn text_block(text: impl Into<String>) -> Value {
    json!({ "type": "text", "text": text.into() })
}

fn s_opt(args: &Value, k: &str) -> Option<String> {
    args.get(k).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn u_opt(args: &Value, k: &str) -> Option<u32> {
    args.get(k).and_then(|v| v.as_u64()).map(|n| n as u32)
}

fn f_opt(args: &Value, k: &str) -> Option<f64> {
    args.get(k).and_then(|v| v.as_f64())
}

fn b_opt(args: &Value, k: &str) -> Option<bool> {
    args.get(k).and_then(|v| v.as_bool())
}

async fn call_tool(name: &str, args: Value, ctx: &McpContext) -> anyhow::Result<Vec<Value>> {
    let assets_dir = ctx.config.read().await.assets_dir_path();
    let data_dir = ctx.config.read().await.data_dir_path();

    match name {
        "generate_sprite" => {
            let prompt = s_opt(&args, "prompt").ok_or_else(|| anyhow::anyhow!("missing prompt"))?;
            let req = GenerateReq {
                prompt,
                style: s_opt(&args, "style").unwrap_or_else(|| "character".into()),
                view: s_opt(&args, "view").unwrap_or_else(|| "side".into()),
                size: u_opt(&args, "size").unwrap_or(64),
                height: u_opt(&args, "height"),
                colors: u_opt(&args, "colors").unwrap_or(24) as usize,
                palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                seed: args.get("seed").and_then(|v| v.as_u64()),
                outline: b_opt(&args, "outline"),
                dither: b_opt(&args, "dither").unwrap_or(false),
                era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                shading: s_opt(&args, "shading").unwrap_or_else(|| "auto".into()),
                lighting: s_opt(&args, "lighting").unwrap_or_else(|| "auto".into()),
                facing: s_opt(&args, "facing").unwrap_or_else(|| "auto".into()),
                color_space: s_opt(&args, "color_space"),
                dither_method: s_opt(&args, "dither_method"),
                outline_mode: s_opt(&args, "outline_mode"),
                outline_color: s_opt(&args, "outline_color"),
                symmetry: s_opt(&args, "symmetry").unwrap_or_else(|| "none".into()),
                anchor: s_opt(&args, "anchor").unwrap_or_else(|| "bottom_center".into()),
                count: u_opt(&args, "count").unwrap_or(1),
                negative_prompt: s_opt(&args, "negative_prompt"),
                neutral_pose: b_opt(&args, "neutral_pose").unwrap_or(false),
                grid_guide: b_opt(&args, "grid_guide").unwrap_or(false),
                image_model: s_opt(&args, "image_model"),
                ..Default::default()
            };
            let rec = ctx.studio.generate_sprite(req).await?;
            let preview = std::fs::read(abs_path(&assets_dir, rec["preview_url"].as_str().unwrap_or(""))?)?;
            let sprite = std::fs::read(abs_path(&assets_dir, rec["url"].as_str().unwrap_or(""))?)?;
            let summary = json!({
                "id": rec["id"],
                "width": rec["width"],
                "height": rec["height"],
                "palette": rec["palette"],
                "file": abs_path(&assets_dir, rec["url"].as_str().unwrap_or(""))?,
                "elapsed": rec["elapsed"],
            });
            Ok(vec![
                img_block(&preview),
                img_block(&sprite),
                text_block(format!("Sprite generated.\n{}", serde_json::to_string_pretty(&summary)?)),
            ])
        }
        "make_tileset" => {
            let prompt = s_opt(&args, "prompt").ok_or_else(|| anyhow::anyhow!("missing prompt"))?;
            let req = TileReq {
                prompt,
                size: u_opt(&args, "size").unwrap_or(32),
                colors: u_opt(&args, "colors").unwrap_or(16) as usize,
                palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                mode: s_opt(&args, "mode").unwrap_or_else(|| "mirror".into()),
                band: f_opt(&args, "band").unwrap_or(0.22) as f32,
                era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                seed: args.get("seed").and_then(|v| v.as_u64()),
                image_model: s_opt(&args, "image_model"),
                ..Default::default()
            };
            let rec = ctx.studio.tileset(req).await?;
            let preview = std::fs::read(abs_path(&assets_dir, rec["preview_url"].as_str().unwrap_or(""))?)?;
            let tile = std::fs::read(abs_path(&assets_dir, rec["url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&preview),
                img_block(&tile),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "generate_autotile" => {
            let prompt = s_opt(&args, "prompt").unwrap_or_default();
            let image_bytes = match s_opt(&args, "image_path") {
                Some(p) if !p.trim().is_empty() => Some(std::fs::read(p)?),
                _ => None,
            };
            let req = AutotileReq {
                prompt,
                size: u_opt(&args, "size").unwrap_or(32),
                colors: u_opt(&args, "colors").unwrap_or(16) as usize,
                palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                layout: s_opt(&args, "layout").unwrap_or_else(|| "16".into()),
                edge_style: s_opt(&args, "edge_style").unwrap_or_else(|| "flat_blend".into()),
                bg: s_opt(&args, "bg").unwrap_or_else(|| "transparent".into()),
                mode: s_opt(&args, "mode").unwrap_or_else(|| "mirror".into()),
                band: f_opt(&args, "band").unwrap_or(0.25) as f32,
                era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                seed: args.get("seed").and_then(|v| v.as_u64()),
                image_bytes,
                ..Default::default()
            };
            let rec = ctx.studio.autotile(req).await?;
            let preview = std::fs::read(abs_path(&assets_dir, rec["preview_url"].as_str().unwrap_or(""))?)?;
            let sheet = std::fs::read(abs_path(&assets_dir, rec["tileset_url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&preview),
                img_block(&sheet),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "make_biome_tileset" => {
            let prompt = s_opt(&args, "prompt").ok_or_else(|| anyhow::anyhow!("missing prompt"))?;
            let req = BiomeReq {
                prompt,
                path_prompt: s_opt(&args, "path_prompt").unwrap_or_default(),
                props_prompt: s_opt(&args, "props_prompt").unwrap_or_default(),
                size: u_opt(&args, "size").unwrap_or(32),
                colors: u_opt(&args, "colors").unwrap_or(16) as usize,
                palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                layout: s_opt(&args, "layout").unwrap_or_else(|| "16".into()),
                edge_style: s_opt(&args, "edge_style").unwrap_or_else(|| "flat_blend".into()),
                variants: u_opt(&args, "variants").unwrap_or(2),
                props: u_opt(&args, "props").unwrap_or(3),
                power_of_two: b_opt(&args, "power_of_two").unwrap_or(false),
                era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                seed: args.get("seed").and_then(|v| v.as_u64()),
                ..Default::default()
            };
            let rec = ctx.studio.biome_tileset(req).await?;
            let preview = std::fs::read(abs_path(&assets_dir, rec["preview_url"].as_str().unwrap_or(""))?)?;
            let sheet = std::fs::read(abs_path(&assets_dir, rec["tileset_url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&preview),
                img_block(&sheet),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "make_isometric_tile" => {
            let prompt = s_opt(&args, "prompt").ok_or_else(|| anyhow::anyhow!("missing prompt"))?;
            let req = crate::studio::IsoTileReq {
                prompt,
                side_prompt: s_opt(&args, "side_prompt").unwrap_or_default(),
                size: u_opt(&args, "size").unwrap_or(64),
                thickness: u_opt(&args, "thickness").unwrap_or(16),
                colors: u_opt(&args, "colors").unwrap_or(16) as usize,
                palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                outline: b_opt(&args, "outline").unwrap_or(true),
                outline_mode: s_opt(&args, "outline_mode"),
                seed: args.get("seed").and_then(|v| v.as_u64()),
                ..Default::default()
            };
            let rec = ctx.studio.make_iso_tile(req).await?;
            let preview = std::fs::read(abs_path(&assets_dir, rec["preview_url"].as_str().unwrap_or(""))?)?;
            let tile = std::fs::read(abs_path(
                &assets_dir,
                rec["tile_url"]
                    .as_str()
                    .or_else(|| rec["url"].as_str())
                    .unwrap_or(""),
            )?)?;
            Ok(vec![
                img_block(&preview),
                img_block(&tile),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "animate_sprite" => {
            let prompt = s_opt(&args, "prompt").ok_or_else(|| anyhow::anyhow!("missing prompt"))?;
            let req = AnimateReq {
                prompt,
                motion: s_opt(&args, "motion").unwrap_or_else(|| "walking".into()),
                frames: u_opt(&args, "frames").unwrap_or(6),
                fps: u_opt(&args, "fps").unwrap_or(10),
                style: s_opt(&args, "style").unwrap_or_else(|| "character".into()),
                view: s_opt(&args, "view").unwrap_or_else(|| "side".into()),
                size: u_opt(&args, "size").unwrap_or(64),
                colors: u_opt(&args, "colors").unwrap_or(24) as usize,
                palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                seed: args.get("seed").and_then(|v| v.as_u64()),
                original_resolution: b_opt(&args, "original_resolution").unwrap_or(false),
                anchor: s_opt(&args, "anchor").unwrap_or_else(|| "auto".into()),
                stabilize: b_opt(&args, "stabilize").unwrap_or(true),
                impact: b_opt(&args, "impact").unwrap_or(true),
                key_tolerance: u_opt(&args, "key_tolerance"),
                erode_px: u_opt(&args, "erode_px"),
                keep_palette: b_opt(&args, "keep_palette").unwrap_or(false),
                count: u_opt(&args, "count").unwrap_or(1),
                anti_boil: f_opt(&args, "anti_boil").unwrap_or(0.0) as f32,
                non_humanoid: b_opt(&args, "non_humanoid").unwrap_or(false),
                layout_guide: b_opt(&args, "layout_guide").unwrap_or(false),
                pose_template: s_opt(&args, "pose_template").unwrap_or_default(),
                keypose_mode: s_opt(&args, "keypose_mode").unwrap_or_else(|| "strip".into()),
                weapon_guide: b_opt(&args, "weapon_guide"),
                reference_cell: b_opt(&args, "reference_cell"),
                refine_model: s_opt(&args, "refine_model"),
                pose_control: b_opt(&args, "pose_control"),
                image_model: s_opt(&args, "image_model"),
                ..Default::default()
            };
            let rec = ctx.studio.animate(req).await?;
            let sheet = std::fs::read(abs_path(&assets_dir, rec["sheet_url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&sheet),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "generate_character_pack" => {
            let prompt = s_opt(&args, "prompt").unwrap_or_default();
            let image_bytes = match s_opt(&args, "image_path") {
                Some(p) if !p.trim().is_empty() => Some(std::fs::read(p)?),
                _ => None,
            };
            if prompt.trim().is_empty() && image_bytes.is_none() {
                anyhow::bail!("missing prompt or image_path");
            }
            let actions: Vec<String> = args
                .get("actions")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_else(|| vec!["idle".into(), "walk".into(), "attack".into()]);
            let rec = Box::pin(ctx.studio.generate_character_pack(crate::studio::CharacterPackReq {
                prompt,
                attack_prompt: s_opt(&args, "attack_prompt").unwrap_or_default(),
                actions,
                directions: u_opt(&args, "directions").unwrap_or(4),
                iso_diagonals: b_opt(&args, "iso_diagonals").unwrap_or(false),
                flip_east: b_opt(&args, "flip_east").unwrap_or(false),
                frames_idle: u_opt(&args, "frames_idle").unwrap_or(6),
                frames_walk: u_opt(&args, "frames_walk").unwrap_or(8),
                frames_attack: u_opt(&args, "frames_attack").unwrap_or(6),
                fps: u_opt(&args, "fps").unwrap_or(10),
                size: u_opt(&args, "size").unwrap_or(64),
                colors: u_opt(&args, "colors").unwrap_or(24) as usize,
                palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                style: s_opt(&args, "style").unwrap_or_else(|| "character".into()),
                view: s_opt(&args, "view").unwrap_or_else(|| "front".into()),
                era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                seed: args.get("seed").and_then(|v| v.as_u64()),
                use_video_for_walk: b_opt(&args, "use_video_for_walk").unwrap_or(true),
                layout_guide: b_opt(&args, "layout_guide").unwrap_or(true),
                grid_guide: b_opt(&args, "grid_guide").unwrap_or(true),
                attack_mode: s_opt(&args, "attack_mode").unwrap_or_else(|| "video".into()),
                keypose_mode: s_opt(&args, "keypose_mode").unwrap_or_else(|| "strip".into()),
                image_model: s_opt(&args, "image_model"),
                source_asset_id: s_opt(&args, "source_asset_id"),
                image_bytes,
                non_humanoid: b_opt(&args, "non_humanoid").unwrap_or(false),
                anti_boil: f_opt(&args, "anti_boil").unwrap_or(0.25) as f32,
            }))
            .await?;
            let preview = std::fs::read(abs_path(&assets_dir, rec["preview_url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&preview),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "generate_turnaround" => {
            let prompt = s_opt(&args, "prompt").unwrap_or_default();
            let image_bytes = match s_opt(&args, "image_path") {
                Some(p) if !p.trim().is_empty() => Some(std::fs::read(p)?),
                _ => None,
            };
            let rec = ctx
                .studio
                .turnaround(TurnaroundReq {
                    prompt,
                    directions: u_opt(&args, "directions").unwrap_or(4),
                    size: u_opt(&args, "size").unwrap_or(64),
                    colors: u_opt(&args, "colors").unwrap_or(24) as usize,
                    palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                    seed: args.get("seed").and_then(|v| v.as_u64()),
                    style: s_opt(&args, "style").unwrap_or_else(|| "character".into()),
                    era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                    shading: s_opt(&args, "shading").unwrap_or_else(|| "auto".into()),
                    color_space: s_opt(&args, "color_space"),
                    dither_method: s_opt(&args, "dither_method"),
                    outline: b_opt(&args, "outline").unwrap_or(false),
                    outline_mode: s_opt(&args, "outline_mode"),
                    outline_color: s_opt(&args, "outline_color"),
                    image_bytes,
                    strength: f_opt(&args, "strength").unwrap_or(0.65) as f32,
                    keep_palette: b_opt(&args, "keep_palette").unwrap_or(true),
                    raw_prompt: false,
                    custom_prompt: String::new(),
                    negative_prompt: s_opt(&args, "negative_prompt"),
                    original_resolution: b_opt(&args, "original_resolution").unwrap_or(false),
                    anchor: s_opt(&args, "anchor").unwrap_or_else(|| "bottom_center".into()),
                    stabilize: b_opt(&args, "stabilize").unwrap_or(true),
                    key_tolerance: u_opt(&args, "key_tolerance"),
                    erode_px: u_opt(&args, "erode_px"),
                    non_humanoid: b_opt(&args, "non_humanoid").unwrap_or(false),
                    source_asset_id: None,
                    iso_diagonals: b_opt(&args, "iso_diagonals").unwrap_or(false),
                    mode: s_opt(&args, "mode").unwrap_or_else(|| "auto".into()),
                    video_size: u_opt(&args, "video_size").unwrap_or(512),
                })
                .await?;
            let sheet = std::fs::read(abs_path(&assets_dir, rec["sheet_url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&sheet),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "animate_with_video" => {
            let prompt = s_opt(&args, "prompt").ok_or_else(|| anyhow::anyhow!("missing prompt"))?;
            let init_bytes = match s_opt(&args, "image_path") {
                Some(p) if !p.trim().is_empty() => Some(std::fs::read(p)?),
                _ => None,
            };
            let req = VideoReq {
                prompt,
                motion: s_opt(&args, "motion").unwrap_or_else(|| "walking to the right".into()),
                frames: u_opt(&args, "frames").unwrap_or(12),
                fps: u_opt(&args, "fps").unwrap_or(10),
                style: s_opt(&args, "style").unwrap_or_else(|| "character".into()),
                view: s_opt(&args, "view").unwrap_or_else(|| "side".into()),
                size: u_opt(&args, "size").unwrap_or(64),
                colors: u_opt(&args, "colors").unwrap_or(24) as usize,
                palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                seed: args.get("seed").and_then(|v| v.as_u64()),
                video_size: u_opt(&args, "video_size").unwrap_or(480),
                steps: u_opt(&args, "steps"),
                init_bytes,
                loop_anim: b_opt(&args, "loop").unwrap_or(true),
                motion_gain: f_opt(&args, "motion_gain").unwrap_or(1.8) as f32,
                era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                color_space: s_opt(&args, "color_space"),
                dither_method: s_opt(&args, "dither_method"),
                outline: b_opt(&args, "outline").unwrap_or(false),
                outline_mode: s_opt(&args, "outline_mode"),
                outline_color: s_opt(&args, "outline_color"),
                video_cfg: f_opt(&args, "video_cfg"),
                negative_prompt: s_opt(&args, "negative_prompt"),
                raw_prompt: false,
                custom_prompt: String::new(),
                original_resolution: b_opt(&args, "original_resolution").unwrap_or(false),
                anchor: s_opt(&args, "anchor").unwrap_or_else(|| "auto".into()),
                stabilize: b_opt(&args, "stabilize").unwrap_or(true),
                impact: b_opt(&args, "impact").unwrap_or(true),
                key_tolerance: u_opt(&args, "key_tolerance"),
                erode_px: u_opt(&args, "erode_px"),
                keep_palette: b_opt(&args, "keep_palette").unwrap_or(false),
                count: u_opt(&args, "count").unwrap_or(1),
                loop_lock: b_opt(&args, "loop_lock").unwrap_or(true),
                anti_boil: f_opt(&args, "anti_boil").unwrap_or(0.0) as f32,
                non_humanoid: b_opt(&args, "non_humanoid").unwrap_or(false),
                source_asset_id: None,
                iso_diagonals: false,
                body_px: None,
                pose_start: s_opt(&args, "pose_start"),
                image_model: s_opt(&args, "image_model"),
                pose_only: false,
            };
            let rec = ctx.studio.animate_video(req).await?;
            let sheet = std::fs::read(abs_path(&assets_dir, rec["sheet_url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&sheet),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "animate_directional_pack" => {
            let prompt = s_opt(&args, "prompt").unwrap_or_default();
            let init_bytes = match s_opt(&args, "image_path") {
                Some(p) if !p.trim().is_empty() => Some(std::fs::read(p)?),
                _ => None,
            };
            let req = crate::studio::DirectionalPackReq {
                prompt,
                motion: s_opt(&args, "motion").unwrap_or_else(|| "walk".into()),
                directions: u_opt(&args, "directions").unwrap_or(4),
                frames_per_dir: u_opt(&args, "frames_per_dir").unwrap_or(6),
                fps: u_opt(&args, "fps").unwrap_or(10),
                style: s_opt(&args, "style").unwrap_or_else(|| "character".into()),
                size: u_opt(&args, "size").unwrap_or(64),
                colors: u_opt(&args, "colors").unwrap_or(24) as usize,
                palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                seed: args.get("seed").and_then(|v| v.as_u64()),
                era: s_opt(&args, "era").unwrap_or_else(|| "16bit_snes".into()),
                use_video: b_opt(&args, "use_video").unwrap_or(true),
                loop_lock: b_opt(&args, "loop_lock").unwrap_or(true),
                non_humanoid: b_opt(&args, "non_humanoid").unwrap_or(false),
                anti_boil: f_opt(&args, "anti_boil").unwrap_or(0.0) as f32,
                init_bytes,
                iso_diagonals: b_opt(&args, "iso_diagonals").unwrap_or(false),
                grid_mode: b_opt(&args, "grid_mode").unwrap_or(true),
                ..Default::default()
            };
            let rec = ctx.studio.animate_directional_pack(req).await?;
            let sheet = std::fs::read(abs_path(&assets_dir, rec["sheet_url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&sheet),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "enhance_motion" => {
            let prompt = s_opt(&args, "prompt").unwrap_or_else(|| "character".into());
            let motion = s_opt(&args, "motion").unwrap_or_else(|| "walk".into());
            let style = s_opt(&args, "style").unwrap_or_else(|| "character".into());
            let view = s_opt(&args, "view").unwrap_or_else(|| "side".into());
            let loop_anim = b_opt(&args, "loop").unwrap_or(true);
            let enhanced = crate::prompt::expand_motion_description(&prompt, &motion, &style, &view, loop_anim);
            Ok(vec![text_block(serde_json::to_string_pretty(&json!({ "motion": enhanced }))?)])
        }
        "reprocess_asset" => {
            let aid = s_opt(&args, "asset_id").ok_or_else(|| anyhow::anyhow!("missing asset_id"))?;
            let matte_mask_b64 = match s_opt(&args, "matte_mask_path") {
                Some(p) if !p.trim().is_empty() => Some(base64::engine::general_purpose::STANDARD.encode(std::fs::read(p)?)),
                _ => None,
            };
            let req = crate::studio::ReprocessReq {
                base_rev: args.get("base_rev").map(|v| v.as_u64().filter(|n| *n > 0)
                    .ok_or_else(|| anyhow::anyhow!("base_rev must be a positive integer"))).transpose()?,
                size: u_opt(&args, "size"),
                height: u_opt(&args, "height"),
                colors: u_opt(&args, "colors").map(|v| v as usize),
                palette: s_opt(&args, "palette"),
                key_mode: s_opt(&args, "key_mode"),
                key_color: s_opt(&args, "key_color"),
                key_tolerance: u_opt(&args, "key_tolerance"),
                erode_px: u_opt(&args, "erode_px"),
                anti_boil: f_opt(&args, "anti_boil").map(|v| v as f32),
                outline_mode: s_opt(&args, "outline_mode"),
                dither_method: s_opt(&args, "dither_method"),
                matte_mask_b64,
                clear_matte_mask: b_opt(&args, "clear_matte_mask"),
                label: s_opt(&args, "label"),
                ..Default::default()
            };
            let rec = ctx.studio.reprocess_asset(&aid, req).await?;
            Ok(vec![text_block(serde_json::to_string_pretty(&rec)?)])
        }
        "edit_sprite" => {
            let path = s_opt(&args, "image_path").ok_or_else(|| anyhow::anyhow!("missing image_path"))?;
            let instruction = s_opt(&args, "instruction").ok_or_else(|| anyhow::anyhow!("missing instruction"))?;
            let image_bytes = std::fs::read(path)?;
            let mask_bytes = match s_opt(&args, "mask_path") {
                Some(p) if !p.trim().is_empty() => Some(std::fs::read(p)?),
                _ => None,
            };
            let rec = ctx
                .studio
                .edit_sprite(EditReq {
                    image_bytes,
                    instruction,
                    strength: f_opt(&args, "strength").unwrap_or(0.55) as f32,
                    size: u_opt(&args, "size"),
                    colors: u_opt(&args, "colors").unwrap_or(24) as usize,
                    palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                    seed: args.get("seed").and_then(|v| v.as_u64()),
                    keep_palette: b_opt(&args, "keep_palette").unwrap_or(true),
                    blend_palette: b_opt(&args, "blend_palette").unwrap_or(false),
                    raw_prompt: false,
                    custom_prompt: String::new(),
                    mask_bytes,
                    outline: b_opt(&args, "outline").unwrap_or(false),
                    outline_mode: s_opt(&args, "outline_mode"),
                    outline_color: s_opt(&args, "outline_color"),
                    color_space: s_opt(&args, "color_space"),
                    dither_method: s_opt(&args, "dither_method"),
                    key_tolerance: u_opt(&args, "key_tolerance"),
                    era: s_opt(&args, "era").unwrap_or_else(|| "16bit".into()),
                    negative_prompt: s_opt(&args, "negative_prompt"),
                    steps: u_opt(&args, "steps"),
                    cfg: f_opt(&args, "cfg"),
                    lora_strength: f_opt(&args, "lora_strength"),
                })
                .await?;
            let sprite = std::fs::read(abs_path(&assets_dir, rec["url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&sprite),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "pixelate_image" => {
            let path = s_opt(&args, "image_path").ok_or_else(|| anyhow::anyhow!("missing image_path"))?;
            let image_bytes = std::fs::read(path)?;
            let rec = ctx
                .studio
                .pixelate(PixelateReq {
                    image_bytes,
                    width: u_opt(&args, "width").unwrap_or(64),
                    height: u_opt(&args, "height"),
                    colors: u_opt(&args, "colors").unwrap_or(24) as usize,
                    palette: Some(s_opt(&args, "palette").unwrap_or_else(|| "auto".into())),
                    dither: b_opt(&args, "dither").unwrap_or(false),
                    outline: b_opt(&args, "outline").unwrap_or(false),
                    remove_bg: b_opt(&args, "remove_bg").unwrap_or(false),
                    background: None,
                    color_space: s_opt(&args, "color_space"),
                    dither_method: s_opt(&args, "dither_method"),
                    dither_strength: 1.0,
                    outline_mode: s_opt(&args, "outline_mode"),
                    outline_color: s_opt(&args, "outline_color"),
                    outline_corners: false,
                    key_tolerance: None,
                    erode_px: None,
                    key_mode: "smart".into(),
                    snap_mode: s_opt(&args, "snap_mode").unwrap_or_else(|| "box".into()),
                    despeckle_strength: 1,
                    symmetry: "none".into(),
                    ai_mask_b64: None,
                })
                .await?;
            let sprite = std::fs::read(abs_path(&assets_dir, rec["url"].as_str().unwrap_or(""))?)?;
            Ok(vec![
                img_block(&sprite),
                text_block(serde_json::to_string_pretty(&rec)?),
            ])
        }
        "recolour" => {
            let path = s_opt(&args, "image_path").ok_or_else(|| anyhow::anyhow!("missing image_path"))?;
            let bytes = std::fs::read(path)?;
            let (png, pal) = ctx
                .studio
                .repalette(
                    &bytes,
                    s_opt(&args, "palette").as_deref().or(Some("pico8")),
                    u_opt(&args, "colors").unwrap_or(24) as usize,
                    s_opt(&args, "color_space").as_deref(),
                    s_opt(&args, "dither_method").as_deref(),
                    1.0,
                )
                .await?;
            Ok(vec![
                img_block(&png),
                text_block(serde_json::to_string_pretty(&json!({ "palette": pal }))?),
            ])
        }
        "export_asset" => {
            let paths: Vec<String> = args
                .get("frame_paths")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if paths.is_empty() {
                anyhow::bail!("missing frame_paths");
            }
            let mut frames = Vec::with_capacity(paths.len());
            for p in paths {
                frames.push(std::fs::read(p)?);
            }
            let rec = ctx
                .studio
                .export_animation(ExportReq {
                    frames,
                    fps: u_opt(&args, "fps").unwrap_or(10),
                    scale: u_opt(&args, "scale").unwrap_or(1),
                    format: s_opt(&args, "format").unwrap_or_else(|| "all".into()),
                    columns: u_opt(&args, "columns").unwrap_or(0),
                    padding: u_opt(&args, "padding").unwrap_or(0),
                    spacing: u_opt(&args, "spacing").unwrap_or(0),
                    power_of_two: b_opt(&args, "power_of_two").unwrap_or(false),
                    ping_pong: b_opt(&args, "ping_pong").unwrap_or(false),
                    atlas_format: s_opt(&args, "atlas_format").unwrap_or_else(|| "generic".into()),
                    name: s_opt(&args, "name").unwrap_or_else(|| "sprite".into()),
                    palette: None,
                    frame_durations: None,
                    tags: vec![],
                    rpgmaker_poses: None,
                    sync_dir: s_opt(&args, "sync_dir"),
                })
                .await?;
            Ok(vec![text_block(serde_json::to_string_pretty(&rec)?)])
        }
        "save_palette" => {
            let pname = s_opt(&args, "name").ok_or_else(|| anyhow::anyhow!("missing name"))?;
            let colors: Vec<String> = args
                .get("colors")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let saved = palettes::save_custom_palette(&data_dir, &pname, &colors, None)?;
            Ok(vec![text_block(serde_json::to_string_pretty(&saved)?)])
        }
        "list_palettes" => {
            let list = palettes::list_palettes(&data_dir);
            Ok(vec![text_block(serde_json::to_string_pretty(&list)?)])
        }
        "list_styles" => Ok(vec![text_block(serde_json::to_string_pretty(&prompt::styles_json())?)]),
        "list_presets" => {
            let presets = json!({
                "eras": prompt::eras_json(),
                "views": prompt::views_json(),
                "shadings": prompt::shadings_json(),
                "lightings": prompt::lightings_json(),
                "facings": prompt::facings_json(),
                "motion_presets": prompt::motion_presets_json(),
                "negative_presets": prompt::negative_presets_json(),
            });
            Ok(vec![text_block(serde_json::to_string_pretty(&presets)?)])
        }
        "list_models" => {
            let models = ctx.comfy.probe_models(None).await;
            Ok(vec![text_block(serde_json::to_string_pretty(&models)?)])
        }
        "get_settings" => {
            let cfg = ctx.config.read().await;
            Ok(vec![text_block(serde_json::to_string_pretty(
                &cfg.to_api_settings_json(&ctx.config_path),
            )?)])
        }
        "update_settings" => {
            let patch = args.get("patch").cloned().unwrap_or(args);
            let mut cfg = ctx.config.write().await;
            cfg.apply_patch(&patch, &ctx.config_path)?;
            Ok(vec![text_block(serde_json::to_string_pretty(
                &cfg.to_api_settings_json(&ctx.config_path),
            )?)])
        }
        "recent_work" => {
            let limit = u_opt(&args, "limit").unwrap_or(12) as usize;
            let items = ctx.studio.list_assets(limit, None).await;
            Ok(vec![text_block(serde_json::to_string_pretty(&items)?)])
        }
        "engine_status" => {
            let h = ctx.comfy.probe_health(None).await;
            let cfg = ctx.config.read().await;
            let payload = json!({
                "provider": cfg.comfy.mode.as_str(),
                "engine": h,
            });
            Ok(vec![text_block(serde_json::to_string_pretty(&payload)?)])
        }
        "list_vfx_scripts" => {
            let vfx_dir = ctx.config.read().await.vfx_dir_path();
            let payload = json!({
                "builtin": crate::vfx::builtin_catalog_json(),
                "custom": crate::vfx::list_custom_scripts(&vfx_dir),
            });
            Ok(vec![text_block(serde_json::to_string_pretty(&payload)?)])
        }
        "get_vfx_script" => {
            let id = s_opt(&args, "id").ok_or_else(|| anyhow::anyhow!("missing id"))?;
            if id.contains('/') {
                let rel = format!("js/vfx/fx/{}.js", id.trim().trim_start_matches('/'));
                let bytes = crate::server::get_web_asset(&rel)
                    .ok_or_else(|| anyhow::anyhow!("Built-in VFX script '{id}' not found"))?;
                let code = String::from_utf8_lossy(&bytes).into_owned();
                let meta = crate::vfx::extract_js_meta(&code);
                let payload = json!({
                    "id": id,
                    "code": code,
                    "meta": meta,
                    "builtin": true,
                });
                Ok(vec![text_block(serde_json::to_string_pretty(&payload)?)])
            } else {
                let vfx_dir = ctx.config.read().await.vfx_dir_path();
                let payload = crate::vfx::get_custom_script(&vfx_dir, &id)?;
                Ok(vec![text_block(serde_json::to_string_pretty(&payload)?)])
            }
        }
        "save_vfx_script" => {
            let id = s_opt(&args, "id").ok_or_else(|| anyhow::anyhow!("missing id"))?;
            let code = s_opt(&args, "code").ok_or_else(|| anyhow::anyhow!("missing code"))?;
            let vfx_dir = ctx.config.read().await.vfx_dir_path();
            let saved = crate::vfx::save_custom_script(&vfx_dir, &id, &code)?;
            Ok(vec![text_block(format!(
                "Custom VFX script saved.\n{}\nOpen the VFX tab in PolyPix64 Studio to preview, lint, or bake onto sprites.",
                serde_json::to_string_pretty(&saved)?
            ))])
        }
        "delete_vfx_script" => {
            let id = s_opt(&args, "id").ok_or_else(|| anyhow::anyhow!("missing id"))?;
            let vfx_dir = ctx.config.read().await.vfx_dir_path();
            let deleted = crate::vfx::delete_custom_script(&vfx_dir, &id)?;
            Ok(vec![text_block(serde_json::to_string_pretty(&json!({
                "ok": deleted,
                "id": id,
            }))?)])
        }
        "render_vfx" => {
            let id = s_opt(&args, "id").ok_or_else(|| anyhow::anyhow!("missing id"))?;
            let opts: crate::vfx_render::VfxRenderOpts = serde_json::from_value(args.clone())
                .map_err(|e| anyhow::anyhow!("invalid render_vfx arguments: {e}"))?;
            let (vfx_dir, data_dir) = {
                let cfg = ctx.config.read().await;
                (cfg.vfx_dir_path(), cfg.data_dir_path())
            };
            let raw_name = s_opt(&args, "name").unwrap_or_else(|| {
                id.trim()
                    .trim_start_matches('/')
                    .trim_end_matches(".js")
                    .replace('/', "-")
            });
            let name = crate::vfx::validate_vfx_id(&raw_name)?;
            let out = data_dir.join("vfx_renders").join(&name).join(format!("{name}.png"));
            let columns = u_opt(&args, "columns").unwrap_or(0);
            let split = b_opt(&args, "split_frames").unwrap_or(false);
            let info = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
                let rendered = crate::vfx_render::render(&id, &vfx_dir, &opts)?;
                crate::vfx_render::export(&rendered, &out, columns, split)
            })
            .await??;
            Ok(vec![text_block(format!("VFX rendered.\n{}", serde_json::to_string_pretty(&info)?))])
        }
        "build_game" => {
            let (vfx_dir, assets_dir, data_dir) = {
                let cfg = ctx.config.read().await;
                (cfg.vfx_dir_path(), cfg.assets_dir_path(), cfg.data_dir_path())
            };
            let (m, manifest_dir) = match (s_opt(&args, "manifest_path"), s_opt(&args, "manifest_yaml")) {
                (Some(p), _) => {
                    let p = std::path::PathBuf::from(p);
                    let dir = p.parent().map(|d| d.to_path_buf()).unwrap_or_default();
                    (crate::manifest::load(&p)?, dir)
                }
                (None, Some(text)) => {
                    let m = crate::manifest::parse(&text)?;
                    let slug = crate::sfx::slug_from(&m.game.name);
                    (m, data_dir.join("games").join(slug))
                }
                (None, None) => anyhow::bail!("provide manifest_path or manifest_yaml"),
            };
            if b_opt(&args, "check").unwrap_or(false) {
                return Ok(vec![text_block(format!(
                    "Manifest is valid: {} characters, {} sprites, {} tilesets, {} vfx, {} sfx.",
                    m.characters.len(), m.sprites.len(), m.tilesets.len(), m.vfx.len(), m.sfx.len()
                ))]);
            }
            let opts = crate::manifest::BuildOpts {
                force: b_opt(&args, "force").unwrap_or(false),
                only: args["only"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()),
                out_dir: s_opt(&args, "out_dir").map(std::path::PathBuf::from),
            };
            let env = crate::manifest::BuildEnv { studio: &ctx.studio, assets_dir, vfx_dir };
            let report = crate::manifest::build(&m, &manifest_dir, &env, &opts).await?;
            Ok(vec![text_block(format!(
                "Game assets built.\n{}",
                serde_json::to_string_pretty(&report)?
            ))])
        }
        "list_sfx_presets" => {
            let sfx_dir = ctx.config.read().await.data_dir_path().join("sfx");
            let payload = json!({
                "presets": crate::sfx::preset_catalog_json(),
                "saved": crate::sfx::list_saved(&sfx_dir),
            });
            Ok(vec![text_block(serde_json::to_string_pretty(&payload)?)])
        }
        "generate_sfx" => {
            let req: crate::sfx::SfxRequest = serde_json::from_value(args.clone())
                .map_err(|e| anyhow::anyhow!("invalid generate_sfx arguments: {e}"))?;
            let id = s_opt(&args, "id");
            let prompt_opt = s_opt(&args, "prompt");
            let variants_n = req.variants.unwrap_or(1).clamp(1, crate::sfx::MAX_VARIANTS) as usize;
            if let Some(explicit) = id.as_deref() {
                crate::sfx::validate_variant_ids(explicit, variants_n)?;
            }
            let sfx_dir = ctx.config.read().await.data_dir_path().join("sfx");
            let (many, saved) = tokio::task::spawn_blocking(move || -> anyhow::Result<(bool, Vec<Value>)> {
                let results = crate::sfx::generate(&req)?;
                let base = id.unwrap_or_else(|| {
                    crate::sfx::slug_from(prompt_opt.as_deref().unwrap_or(&results[0].preset))
                });
                let save_ids = crate::sfx::validate_variant_ids(&base, results.len())?;
                let many = results.len() > 1;
                let mut saved = Vec::with_capacity(results.len());
                for (r, sid) in results.iter().zip(save_ids.iter()) {
                    let mut info = crate::sfx::save_sfx(&sfx_dir, sid, r, prompt_opt.as_deref())?;
                    info["seed"] = json!(r.params.seed);
                    info["modifiers"] = json!(r.modifiers);
                    info["params"] = serde_json::to_value(&r.params)?;
                    saved.push(info);
                }
                Ok((many, saved))
            })
            .await??;
            Ok(vec![text_block(format!(
                "Sound effect{} generated.\n{}",
                if many { "s" } else { "" },
                serde_json::to_string_pretty(&saved)?
            ))])
        }
        _ => anyhow::bail!("unknown tool: {name}"),
    }
}

fn tool_annotations(read_only: bool, destructive: bool, idempotent: bool, open_world: bool) -> Value {
    json!({
        "readOnlyHint": read_only,
        "destructiveHint": destructive,
        "idempotentHint": idempotent,
        "openWorldHint": open_world,
    })
}

fn tool_schemas() -> Value {
    let tools = [
        ("generate_sprite", "Generate a game-ready pixel-art sprite on a real pixel grid.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "image_model": { "type": "string", "enum": ["z_image", "krea2"], "description": "Image model; default follows settings (pipeline.krea_kinds)" },
                "style": { "type": "string" },
                "view": { "type": "string" },
                "size": { "type": "integer" },
                "height": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "era": { "type": "string" },
                "count": { "type": "integer" },
                "seed": { "type": "integer" },
                "neutral_pose": { "type": "boolean" },
                "grid_guide": { "type": "boolean" }
            },
            "required": ["prompt"]
        }), tool_annotations(false, false, false, true)),
        ("make_tileset", "Generate a seamless pixel-art terrain tile.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "image_model": { "type": "string", "enum": ["z_image", "krea2"], "description": "Image model; default follows settings (pipeline.krea_kinds)" },
                "size": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "mode": { "type": "string" },
                "band": { "type": "number" }
            },
            "required": ["prompt"]
        }), tool_annotations(false, false, false, true)),
        ("generate_autotile", "Generate a 16-tile (4-bit cardinal) or 47-tile (8-bit Blob) RPG autotile sheet with bitmask JSON and 9x7 sample mini-map preview.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "layout": { "type": "string", "enum": ["16", "47"] },
                "edge_style": { "type": "string", "enum": ["flat_blend", "raised_ledge"] },
                "bg": { "type": "string" },
                "size": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "mode": { "type": "string" },
                "band": { "type": "number" },
                "era": { "type": "string" },
                "seed": { "type": "integer" },
                "image_path": { "type": "string" }
            }
        }), tool_annotations(false, false, false, true)),
        ("make_biome_tileset", "Generate a cohesive multi-tile Biome Sheet (base ground, variants, path autotile transitions, and scatter props) with biome.json, Tiled .tsx, and Godot 4 TileSet .tres.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "path_prompt": { "type": "string" },
                "props_prompt": { "type": "string" },
                "size": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "layout": { "type": "string", "enum": ["16", "47"] },
                "edge_style": { "type": "string", "enum": ["flat_blend", "raised_ledge"] },
                "variants": { "type": "integer" },
                "props": { "type": "integer" },
                "power_of_two": { "type": "boolean" },
                "era": { "type": "string" },
                "seed": { "type": "integer" }
            },
            "required": ["prompt"]
        }), tool_annotations(false, false, false, true)),
        ("make_isometric_tile", "Generate a true 2:1 isometric diamond tile or extruded terrain block with staggered 5x5 preview, Tiled isometric .tsx, and Godot 4 isometric TileSet .tres.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "side_prompt": { "type": "string" },
                "size": { "type": "integer" },
                "thickness": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "era": { "type": "string" },
                "outline": { "type": "boolean" },
                "outline_mode": { "type": "string" },
                "seed": { "type": "integer" }
            },
            "required": ["prompt"]
        }), tool_annotations(false, false, false, true)),
        ("animate_with_video", "Animate a sprite or scene using Wan 2.2 I2V-14B MoE (or configured custom video workflow).", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "motion": { "type": "string" },
                "frames": { "type": "integer" },
                "fps": { "type": "integer" },
                "size": { "type": "integer" },
                "image_path": { "type": "string" }
            },
            "required": ["prompt"]
        }), tool_annotations(false, false, false, true)),
        ("animate_sprite", "Generate an animated sprite sheet + GIF + per-frame PNGs.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "motion": { "type": "string" },
                "frames": { "type": "integer" },
                "fps": { "type": "integer" },
                "size": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "original_resolution": { "type": "boolean" },
                "anchor": { "type": "string", "enum": ["auto", "bottom_center", "center"] },
                "impact": { "type": "boolean" },
                "stabilize": { "type": "boolean" },
                "anti_boil": { "type": "number" },
                "non_humanoid": { "type": "boolean" },
                "layout_guide": { "type": "boolean" },
                "count": { "type": "integer" },
                "view": { "type": "string", "enum": ["side", "front"] },
                "pose_start": { "type": "string", "enum": ["crouch", "run"], "description": "Video mode: draw this pose with the key-pose ControlNet first; crouch goes from the anchor down into it and back up, run loops on it (deeper crouch and a leaning run on chibi characters)" },
                "pose_template": { "type": "string", "enum": ["slash", "thrust", "overhead", "cast", "hurt"], "description": "Key-pose animation: authored skeletons drive the Z-Image Fun ControlNet (needs the controlnet patch); frames = key poses, holds set timing" },
                "keypose_mode": { "type": "string", "enum": ["strip", "per_pose"] },
                "weapon_guide": { "type": "boolean" },
                "reference_cell": { "type": "boolean", "description": "Key poses with a source sprite: experimental, lock the sprite in a first cell beside the poses (default false)" },
                "refine_model": { "type": "string", "enum": ["krea2"], "description": "Key poses: light img2img pass with this model so the frames take a Krea anchor's look (strength = settings krea_refine_denoise)" },
                "pose_control": { "type": "boolean", "description": "Key poses: false = prompt-only (no skeleton), each key drawn from its written cue by image_model" },
                "image_model": { "type": "string", "enum": ["z_image", "krea2"], "description": "Image model for prompt-only key poses" }
            },
            "required": ["prompt"]
        }), tool_annotations(false, false, false, true)),
        ("animate_directional_pack", "Generate a 2x2 (4-dir) or 4x2 (8-dir) turnaround-seeded animation pack (1-pass grid Wan 2.2 by default, or per-dir HD) with direction tags and shared palette.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "motion": { "type": "string" },
                "directions": { "type": "integer", "enum": [4, 8] },
                "iso_diagonals": { "type": "boolean" },
                "grid_mode": { "type": "boolean" },
                "frames_per_dir": { "type": "integer" },
                "size": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "style": { "type": "string" },
                "era": { "type": "string" },
                "use_video": { "type": "boolean" },
                "loop_lock": { "type": "boolean" },
                "non_humanoid": { "type": "boolean" },
                "anti_boil": { "type": "number" },
                "image_path": { "type": "string" },
                "seed": { "type": "integer" }
            },
            "required": ["prompt"]
        }), tool_annotations(false, false, false, true)),
        ("enhance_motion", "Expand a short action word into a detailed 12-principles pixel-art motion prompt.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "motion": { "type": "string" },
                "style": { "type": "string" },
                "view": { "type": "string" },
                "loop": { "type": "boolean" }
            },
            "required": ["motion"]
        }), tool_annotations(true, false, true, false)),
        ("reprocess_asset", "Zero-GPU re-process a saved raw asset with updated size, palette, chroma key, matte mask, or anti-boil.", json!({
            "type": "object",
            "properties": {
                "asset_id": { "type": "string" },
                "base_rev": { "type": "integer", "minimum": 1 },
                "size": { "type": "integer" },
                "height": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "key_mode": { "type": "string", "enum": ["smart", "flood", "global"] },
                "key_color": { "type": "string" },
                "key_tolerance": { "type": "integer" },
                "erode_px": { "type": "integer" },
                "anti_boil": { "type": "number" },
                "outline_mode": { "type": "string" },
                "dither_method": { "type": "string" },
                "matte_mask_path": { "type": "string" },
                "clear_matte_mask": { "type": "boolean" },
                "label": { "type": "string" }
            },
            "required": ["asset_id"]
        }), tool_annotations(false, false, false, false)),
        ("generate_turnaround", "Generate a 4-direction, 4-dir isometric, or 8-direction turnaround sheet (360° Wan 2.2 video orbit or 2x2/4x2 image grid) for characters, creatures, buildings, props, items, weapons, or vehicles.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "directions": { "type": "integer", "enum": [4, 8] },
                "iso_diagonals": { "type": "boolean" },
                "mode": { "type": "string", "enum": ["auto", "video_360", "image_grid"] },
                "style": { "type": "string" },
                "era": { "type": "string" },
                "size": { "type": "integer" },
                "video_size": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "image_path": { "type": "string" },
                "strength": { "type": "number" },
                "non_humanoid": { "type": "boolean" }
            },
            "required": ["prompt"]
        }), tool_annotations(false, false, false, true)),
        ("edit_sprite", "Repaint an existing sprite from an instruction (optional mask).", json!({
            "type": "object",
            "properties": {
                "image_path": { "type": "string" },
                "instruction": { "type": "string" },
                "strength": { "type": "number" },
                "mask_path": { "type": "string" }
            },
            "required": ["image_path", "instruction"]
        }), tool_annotations(false, false, false, true)),
        ("pixelate_image", "Convert an image file into grid-aligned pixel art.", json!({
            "type": "object",
            "properties": {
                "image_path": { "type": "string" },
                "width": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "remove_bg": { "type": "boolean" }
            },
            "required": ["image_path"]
        }), tool_annotations(false, false, false, false)),
        ("recolour", "Re-quantize an image onto a target palette.", json!({
            "type": "object",
            "properties": {
                "image_path": { "type": "string" },
                "palette": { "type": "string" },
                "colors": { "type": "integer" }
            },
            "required": ["image_path"]
        }), tool_annotations(false, false, false, false)),
        ("export_asset", "Export frames to .ase, .webp, .apng, .zip, rpgmaker_mv, rpgmaker_vxace, sheet, and atlas JSON.", json!({
            "type": "object",
            "properties": {
                "frame_paths": { "type": "array", "items": { "type": "string" } },
                "format": { "type": "string" },
                "fps": { "type": "integer" },
                "scale": { "type": "integer" },
                "name": { "type": "string" },
                "sync_dir": { "type": "string" }
            },
            "required": ["frame_paths"]
        }), tool_annotations(false, false, false, false)),
        ("save_palette", "Save a custom #rrggbb palette.", json!({
            "type": "object",
            "properties": {
                "name": { "type": "string" },
                "colors": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["name", "colors"]
        }), tool_annotations(false, false, true, false)),
        ("list_palettes", "List all built-in and custom palettes.", json!({ "type": "object", "properties": {} }), tool_annotations(true, false, true, false)),
        ("list_styles", "List sprite style presets.", json!({ "type": "object", "properties": {} }), tool_annotations(true, false, true, false)),
        ("list_presets", "List eras, views, shadings, lightings, motion, and negative presets.", json!({ "type": "object", "properties": {} }), tool_annotations(true, false, true, false)),
        ("list_models", "List discovered ComfyUI checkpoints, UNets, LoRAs, samplers, and schedulers.", json!({ "type": "object", "properties": {} }), tool_annotations(true, false, true, true)),
        ("get_settings", "Get current PolyPix64 configuration and pipeline defaults.", json!({ "type": "object", "properties": {} }), tool_annotations(true, false, true, false)),
        ("update_settings", "Update PolyPix64 configuration and pipeline defaults.", json!({
            "type": "object",
            "properties": { "patch": { "type": "object" } }
        }), tool_annotations(false, true, true, false)),
        ("recent_work", "List recent generated/edited/exported assets.", json!({
            "type": "object",
            "properties": { "limit": { "type": "integer" } }
        }), tool_annotations(true, false, true, false)),
        ("engine_status", "Check ComfyUI connection, GPU, and VRAM status.", json!({ "type": "object", "properties": {} }), tool_annotations(true, false, true, true)),
        ("list_vfx_scripts", "List built-in and custom procedural pixelfx VFX scripts.", json!({ "type": "object", "properties": {} }), tool_annotations(true, false, true, false)),
        ("get_vfx_script", "Read a built-in (e.g. 'fire/campfire') or custom (e.g. 'my-spark') VFX JS script.", json!({
            "type": "object",
            "properties": { "id": { "type": "string" } },
            "required": ["id"]
        }), tool_annotations(true, false, true, false)),
        ("save_vfx_script", "Save or update a custom procedural pixelfx JS script in data/vfx/<id>.js.", json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "Slug id (lowercase, digits, '-', '_')" },
                "code": { "type": "string", "description": "ES module source importing from \"pixelfx\" and exporting meta + draw/create" }
            },
            "required": ["id", "code"]
        }), tool_annotations(false, false, true, false)),
        ("delete_vfx_script", "Delete a custom procedural VFX script from data/vfx/<id>.js.", json!({
            "type": "object",
            "properties": { "id": { "type": "string" } },
            "required": ["id"]
        }), tool_annotations(false, true, true, false)),
        ("render_vfx", "Render a built-in (e.g. 'impacts/hit-spark') or custom pixelfx VFX headlessly (no browser, no GPU) to a sprite sheet PNG + Phaser atlas JSON + WebP & GIF previews in data/vfx_renders/NAME/.", json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "Effect id from list_vfx_scripts" },
                "name": { "type": "string", "description": "Output folder/file slug (default: id with '/' replaced by '-')" },
                "frames": { "type": "integer", "description": "1-120; default duration x fps" },
                "fps": { "type": "integer" },
                "width": { "type": "integer" },
                "height": { "type": "integer" },
                "scale": { "type": "number" },
                "seed": { "type": "integer" },
                "palette": { "type": "array", "items": { "type": "string" }, "description": "Hex ramp dark to bright to recolour the effect" },
                "layer": { "type": "string", "enum": ["both", "back", "front"] },
                "light": { "type": "number", "description": "Glow strength, default 1" },
                "flip": { "type": "boolean" },
                "angle": { "type": "number", "description": "Degrees" },
                "columns": { "type": "integer", "description": "Sheet columns, 0 = square-ish" },
                "split_frames": { "type": "boolean", "description": "Also write per-frame PNGs" }
            },
            "required": ["id"]
        }), tool_annotations(false, false, true, false)),
        ("build_game", "Build every asset in a game manifest (YAML: game defaults + characters, sprites, tilesets, vfx, sfx, and per-frame events binding vfx/sfx to animations). Unchanged entries are reused from cache. Writes game_index.json for engines.", json!({
            "type": "object",
            "properties": {
                "manifest_path": { "type": "string", "description": "Path to game.yaml" },
                "manifest_yaml": { "type": "string", "description": "Inline manifest text (used if no path); output goes to data/games/<name>/" },
                "out_dir": { "type": "string" },
                "force": { "type": "boolean" },
                "only": { "type": "array", "items": { "type": "string" }, "description": "Ids to rebuild; others reused from cache" },
                "check": { "type": "boolean", "description": "Validate only" }
            }
        }), tool_annotations(false, true, true, true)),
        ("list_sfx_presets", "List zero-GPU procedural SFX presets and sound effects saved in data/sfx/.", json!({ "type": "object", "properties": {} }), tool_annotations(true, false, true, false)),
        ("generate_sfx", "Generate zero-GPU procedural retro sound effects (16-bit WAV) from a prompt or preset and save them to data/sfx/<id>.wav with a params .json. Reuse params + seed to reproduce or tweak a sound.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string", "description": "e.g. 'deep 8-bit explosion', 'quick coin pickup', 'soft footstep'" },
                "preset": { "type": "string", "description": "Preset id from list_sfx_presets; overrides prompt matching" },
                "seed": { "type": "integer" },
                "variants": { "type": "integer", "description": "1-16 variants on consecutive seeds" },
                "variation": { "type": "number", "description": "0-1, how far variants stray from the preset (default 0.5)" },
                "sample_rate": { "type": "integer", "description": "11025, 22050, 32000, 44100 or 48000" },
                "params": { "type": "object", "description": "SfxParams fields to override (wave, base_freq, freq_slide, duty, attack, sustain, punch, decay, lpf, hpf, bitcrush, ...)" },
                "id": { "type": "string", "description": "Save id (lowercase slug); defaults to a slug of the prompt" }
            }
        }), tool_annotations(false, false, false, false)),
        ("generate_character_pack", "One-prompt full character pack: neutral anchor + directional turnaround + hybrid idle/walk/attack animations + index.json & zip.", json!({
            "type": "object",
            "properties": {
                "prompt": { "type": "string" },
                "attack_prompt": { "type": "string" },
                "actions": { "type": "array", "items": { "type": "string" } },
                "directions": { "type": "integer" },
                "iso_diagonals": { "type": "boolean" },
                "flip_east": { "type": "boolean" },
                "frames_idle": { "type": "integer" },
                "frames_walk": { "type": "integer" },
                "frames_attack": { "type": "integer" },
                "fps": { "type": "integer" },
                "size": { "type": "integer" },
                "colors": { "type": "integer" },
                "palette": { "type": "string" },
                "style": { "type": "string" },
                "view": { "type": "string" },
                "era": { "type": "string" },
                "seed": { "type": "integer" },
                "use_video_for_walk": { "type": "boolean" },
                "layout_guide": { "type": "boolean" },
                "grid_guide": { "type": "boolean" },
                "image_path": { "type": "string" },
                "non_humanoid": { "type": "boolean" },
                "attack_mode": { "type": "string", "enum": ["keyposes", "prompt", "video", "sheet"], "description": "video (default): Wan 2.2 image-to-video from the anchor with a timed-steps attack prompt; keyposes: authored key-pose skeletons drive the ControlNet for attack/cast/hurt; prompt: the same key poses from written cues only, drawn by the anchor's model (Krea with image_model krea2);; sheet: legacy layout-guide sheet" },
                "keypose_mode": { "type": "string", "enum": ["strip", "per_pose"] },
                "image_model": { "type": "string", "enum": ["z_image", "krea2"], "description": "Image model for the neutral anchor; default follows settings" }
            },
            "required": ["prompt"]
        }), tool_annotations(false, false, false, true)),
    ];

    Value::Array(
        tools
            .into_iter()
            .map(|(name, desc, schema, annotations)| json!({
                "name": name,
                "description": desc,
                "inputSchema": schema,
                "annotations": annotations,
            }))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConnectionMode;
    use tempfile::tempdir;

    fn test_ctx() -> (McpContext, tempfile::TempDir) {
        let dir = tempdir().unwrap();
        let cfg_path = dir.path().join("polypix64.json");
        let mut cfg = AppConfig::default();
        cfg.comfy.mode = ConnectionMode::Mock;
        cfg.data_dir = Some(dir.path().join("data").display().to_string());
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared.clone(), comfy.clone());
        (
            McpContext {
                config: shared,
                config_path: cfg_path,
                comfy,
                studio,
            },
            dir,
        )
    }

    #[tokio::test]
    async fn stale_revision_is_a_typed_mcp_tool_error() {
        let (ctx, _tmp) = test_ctx();
        let asset = ctx.config.read().await.assets_dir_path().join("fixture");
        std::fs::create_dir_all(&asset).unwrap();
        let manifest = br#"{"id":"fixture","kind":"sprite","rev":3}"#;
        std::fs::write(asset.join("meta.json"), manifest).unwrap();
        let res = handle_rpc(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"reprocess_asset","arguments":{"asset_id":"fixture","base_rev":2}}}), &ctx).await.unwrap();
        assert_eq!(res["result"]["isError"], true);
        assert_eq!(res["result"]["structuredContent"], json!({"code":"revision_conflict","expected_rev":2,"actual_rev":3}));
        assert_eq!(std::fs::read(asset.join("meta.json")).unwrap(), manifest);
    }

    #[tokio::test]
    async fn mcp_initialize_list_17_tools_call_and_resource() {
        let (ctx, _dir) = test_ctx();

        let init = handle_rpc(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}), &ctx)
            .await
            .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "polypix64");

        let list = handle_rpc(json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}), &ctx)
            .await
            .unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 33);

        let gen = handle_rpc(
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"generate_sprite","arguments":{"prompt":"blue wizard","size":32}}}),
            &ctx,
        )
        .await
        .unwrap();
        let content = gen["result"]["content"].as_array().unwrap();
        assert!(content.iter().any(|c| c["type"] == "image"));
        assert!(content.iter().any(|c| c["type"] == "text"));

        for (id, tool) in [(4, "list_palettes"), (5, "list_presets"), (6, "engine_status"), (7, "get_settings")] {
            let r = handle_rpc(
                json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":tool,"arguments":{}}}),
                &ctx,
            )
            .await
            .unwrap();
            assert_eq!(r["result"]["isError"], false);
        }

        let res = handle_rpc(
            json!({"jsonrpc":"2.0","id":8,"method":"resources/read","params":{"uri":"polypix64://guide"}}),
            &ctx,
        )
        .await
        .unwrap();
        assert!(res["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("PolyPix64"));

        let enh = handle_rpc(
            json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"enhance_motion","arguments":{"prompt":"silver knight","motion":"walk"}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(enh["result"]["isError"], false);

        let pack = handle_rpc(
            json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"animate_directional_pack","arguments":{"prompt":"armored beetle","motion":"walk","directions":4,"frames_per_dir":4,"size":32,"use_video":false,"non_humanoid":true}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(pack["result"]["isError"], false);

        let sid = serde_json::from_str::<Value>(
            gen["result"]["content"].as_array().unwrap()[2]["text"]
                .as_str()
                .unwrap()
                .trim_start_matches("Sprite generated.\n"),
        )
        .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let rep = handle_rpc(
            json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"reprocess_asset","arguments":{"asset_id":sid,"key_color":"#00ff00","key_mode":"global"}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(rep["result"]["isError"], false);

        let vfx_list = handle_rpc(
            json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"list_vfx_scripts","arguments":{}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(vfx_list["result"]["isError"], false);

        let vfx_save = handle_rpc(
            json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"save_vfx_script","arguments":{"id":"mcp-spark","code":"import { fit } from \"pixelfx\";\nexport const meta = { name: \"MCP Spark\", loop: false, fps: 20, duration: 0.5 };\nexport function draw(p,t,o){}"}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(vfx_save["result"]["isError"], false);

        let vfx_get_custom = handle_rpc(
            json!({"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"get_vfx_script","arguments":{"id":"mcp-spark"}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(vfx_get_custom["result"]["isError"], false);
        assert!(vfx_get_custom["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("MCP Spark"));

        let vfx_get_builtin = handle_rpc(
            json!({"jsonrpc":"2.0","id":15,"method":"tools/call","params":{"name":"get_vfx_script","arguments":{"id":"fire/campfire"}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(vfx_get_builtin["result"]["isError"], false);

        let vfx_del = handle_rpc(
            json!({"jsonrpc":"2.0","id":16,"method":"tools/call","params":{"name":"delete_vfx_script","arguments":{"id":"mcp-spark"}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(vfx_del["result"]["isError"], false);

        let vfx_render = handle_rpc(
            json!({"jsonrpc":"2.0","id":29,"method":"tools/call","params":{"name":"render_vfx","arguments":{"id":"impacts/hit-spark","frames":4,"seed":2}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(vfx_render["result"]["isError"], false, "{vfx_render}");
        assert!(vfx_render["result"]["content"][0]["text"].as_str().unwrap().contains("impacts-hit-spark.png"));

        let game = handle_rpc(
            json!({"jsonrpc":"2.0","id":28,"method":"tools/call","params":{"name":"build_game","arguments":{"manifest_yaml":"game: {name: MCP Game, size: 32}\nvfx: [{id: spark, effect: impacts/hit-spark, frames: 3}]\nsfx: [{id: hit, preset: hit}]\nsprites: [{id: gem, prompt: \"blue gem\"}]"}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(game["result"]["isError"], false, "{game}");
        assert!(game["result"]["content"][0]["text"].as_str().unwrap().contains("game_index.json"));

        let sfx_list = handle_rpc(
            json!({"jsonrpc":"2.0","id":30,"method":"tools/call","params":{"name":"list_sfx_presets","arguments":{}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(sfx_list["result"]["isError"], false);
        let sfx_gen = handle_rpc(
            json!({"jsonrpc":"2.0","id":31,"method":"tools/call","params":{"name":"generate_sfx","arguments":{"prompt":"quick coin pickup","seed":5,"variants":2,"id":"mcp-coin"}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(sfx_gen["result"]["isError"], false);
        let sfx_text = sfx_gen["result"]["content"][0]["text"].as_str().unwrap();
        assert!(sfx_text.contains("mcp-coin-2") && sfx_text.contains("\"preset\": \"coin\""));

        let cp = handle_rpc(
            json!({"jsonrpc":"2.0","id":17,"method":"tools/call","params":{"name":"generate_character_pack","arguments":{"prompt":"arcane ranger","attack_prompt":"fires emerald arrow","size":32,"directions":4,"flip_east":true,"use_video_for_walk":false}}}),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(cp["result"]["isError"], false);
    }

    #[tokio::test]
    async fn all_33_tools_declare_full_mcp_annotations() {
        let (ctx, _dir) = test_ctx();
        let list = handle_rpc(json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}), &ctx)
            .await
            .unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 33);

        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            let ann = tool["annotations"].as_object().unwrap_or_else(|| panic!("{name} missing annotations"));
            for key in ["readOnlyHint", "destructiveHint", "idempotentHint", "openWorldHint"] {
                assert!(ann.get(key).and_then(Value::as_bool).is_some(), "{name} missing boolean {key}");
            }
        }

        let by_name = |target: &str| {
            tools
                .iter()
                .find(|t| t["name"] == target)
                .unwrap_or_else(|| panic!("missing tool {target}"))["annotations"]
                .clone()
        };

        for ro in [
            "enhance_motion",
            "list_palettes",
            "list_styles",
            "list_presets",
            "list_models",
            "get_settings",
            "recent_work",
            "engine_status",
            "list_vfx_scripts",
            "get_vfx_script",
            "list_sfx_presets",
        ] {
            let a = by_name(ro);
            assert_eq!(a["readOnlyHint"], true, "{ro}");
            assert_eq!(a["destructiveHint"], false, "{ro}");
        }

        let del = by_name("delete_vfx_script");
        assert_eq!(del["destructiveHint"], true);
        assert_eq!(del["readOnlyHint"], false);
    }

    #[tokio::test]
    async fn mcp_all_remaining_tools_smoke_coverage() {
        let (ctx, tmp) = test_ctx();
        let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([64, 160, 240, 255]));
        let sample_png = tmp.path().join("sample.png");
        img.save(&sample_png).unwrap();
        let sample_str = sample_png.display().to_string();
        let sync_dir = tmp.path().join("sync");

        let calls: Vec<(&str, Value)> = vec![
            ("make_tileset", json!({"prompt": "mossy cobble", "size": 32})),
            ("generate_autotile", json!({"prompt": "meadow grass", "layout": "16", "size": 32})),
            ("make_biome_tileset", json!({"prompt": "forest floor", "size": 32, "layout": "16", "variants": 1, "props": 1})),
            ("make_isometric_tile", json!({"prompt": "stone block", "size": 32, "thickness": 8})),
            ("animate_with_video", json!({"prompt": "knight walk", "motion": "walk", "frames": 4, "size": 32, "image_path": sample_str})),
            ("animate_sprite", json!({"prompt": "slime hop", "motion": "idle", "frames": 4, "size": 32})),
            ("generate_turnaround", json!({"prompt": "forest ranger", "directions": 4, "mode": "image_grid", "size": 32})),
            ("edit_sprite", json!({"image_path": sample_str, "instruction": "add gold trim"})),
            ("pixelate_image", json!({"image_path": sample_str, "width": 16, "colors": 8})),
            ("recolour", json!({"image_path": sample_str, "palette": "pico8", "colors": 8})),
            ("export_asset", json!({"frame_paths": [sample_str], "format": "zip", "name": "mcp-export", "sync_dir": sync_dir.display().to_string()})),
            ("save_palette", json!({"name": "mcp-test-pal", "colors": ["#000000", "#ffffff"]})),
            ("list_styles", json!({})),
            ("list_models", json!({})),
            ("update_settings", json!({"patch": {"default_fps": 12}})),
            ("recent_work", json!({"limit": 5})),
        ];

        for (idx, (tool, arguments)) in calls.into_iter().enumerate() {
            let res = handle_rpc(
                json!({"jsonrpc": "2.0", "id": 100 + idx, "method": "tools/call", "params": {"name": tool, "arguments": arguments}}),
                &ctx,
            )
            .await
            .unwrap();
            assert_eq!(res["result"]["isError"], false, "{tool} failed: {res}");
        }
    }
}
