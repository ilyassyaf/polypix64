use crate::comfy::ComfyManager;
use crate::config::{AppConfig, ConnectionMode};
use crate::downloader::DownloadManager;
use crate::meta::config_metadata_json;
use crate::palettes;
use crate::prompt;
use crate::studio::{
    AnimateReq, AutotileReq, BiomeReq, EditReq, ExportReq, GenerateReq, PixelateReq, StudioService,
    TileReq, TurnaroundReq, VideoReq,
};
use axum::extract::{DefaultBodyLimit, Multipart, Path as AxumPath, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::Engine;
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

mod archive_upload;
pub mod game;
mod project_json;
use project_json::ProjectJson;

#[derive(RustEmbed)]
#[folder = "web/"]
struct WebAssets;

pub fn get_web_asset(rel: &str) -> Option<Vec<u8>> {
    WebAssets::get(rel).map(|f| f.data.into_owned())
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<RwLock<AppConfig>>,
    pub config_path: PathBuf,
    pub comfy: ComfyManager,
    pub studio: StudioService,
    pub downloads: DownloadManager,
    pub web_dir: Option<PathBuf>,
    pub game: game::GameSlot,
}

#[derive(Debug, Deserialize)]
pub struct UrlQuery {
    pub url: Option<String>,
    pub comfy_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DownloadQuery {
    pub comfy_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DownloadStartIn {
    pub id: String,
    pub comfy_dir: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DownloadCancelIn {
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct TurnaroundIn {
    pub prompt: String,
    pub directions: u32,
    pub size: u32,
    pub colors: usize,
    pub palette: Option<String>,
    pub seed: Option<u64>,
    pub style: String,
    pub era: String,
    pub shading: String,
    pub color_space: Option<String>,
    pub dither_method: Option<String>,
    pub outline: bool,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub image_b64: Option<String>,
    pub strength: f32,
    pub keep_palette: bool,
    pub raw_prompt: bool,
    pub custom_prompt: String,
    pub negative_prompt: Option<String>,
    pub original_resolution: bool,
    pub anchor: String,
    pub stabilize: bool,
    pub key_tolerance: Option<u32>,
    pub erode_px: Option<u32>,
    pub non_humanoid: bool,
    pub source_asset_id: Option<String>,
    pub iso_diagonals: bool,
    pub mode: String,
    pub video_size: u32,
}

impl Default for TurnaroundIn {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            directions: 4,
            size: 64,
            colors: 24,
            palette: Some("auto".into()),
            seed: None,
            style: "character".into(),
            era: "16bit".into(),
            shading: "auto".into(),
            color_space: None,
            dither_method: None,
            outline: false,
            outline_mode: None,
            outline_color: None,
            image_b64: None,
            strength: 0.65,
            keep_palette: true,
            raw_prompt: false,
            custom_prompt: String::new(),
            negative_prompt: None,
            original_resolution: false,
            anchor: "bottom_center".into(),
            stabilize: true,
            key_tolerance: None,
            erode_px: None,
            non_humanoid: false,
            source_asset_id: None,
            iso_diagonals: false,
            mode: "auto".into(),
            video_size: 512,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct AssetsQuery {
    pub limit: Option<usize>,
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ProjectsQuery {
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct PromptPreviewIn {
    pub kind: String,
    pub prompt: String,
    pub motion: String,
    pub frames: u32,
    pub style: String,
    pub view: String,
    pub size: u32,
    pub height: Option<u32>,
    pub colors: u32,
    pub extra: String,
    pub backdrop: String,
    pub era: String,
    pub shading: String,
    pub lighting: String,
    pub facing: String,
    pub impact: bool,
    pub anchor: String,
    pub raw_prompt: bool,
    pub custom_prompt: String,
    pub neutral_pose: bool,
    pub grid_guide: bool,
}

impl Default for PromptPreviewIn {
    fn default() -> Self {
        Self {
            kind: "sprite".into(),
            prompt: String::new(),
            motion: "walking".into(),
            frames: 6,
            style: "character".into(),
            view: "side".into(),
            size: 64,
            height: None,
            colors: 24,
            extra: String::new(),
            backdrop: "transparent".into(),
            era: "16bit".into(),
            shading: "auto".into(),
            lighting: "auto".into(),
            facing: "auto".into(),
            impact: true,
            anchor: "auto".into(),
            raw_prompt: false,
            custom_prompt: String::new(),
            neutral_pose: false,
            grid_guide: false,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct PaletteSaveIn {
    pub name: String,
    pub colors: Vec<String>,
    pub id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PaletteImportIn {
    pub name: Option<String>,
    pub text: String,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct EditIn {
    pub image_b64: String,
    pub instruction: String,
    pub strength: f32,
    pub size: Option<u32>,
    pub colors: usize,
    pub palette: Option<String>,
    pub seed: Option<u64>,
    pub keep_palette: bool,
    pub blend_palette: bool,
    pub raw_prompt: bool,
    pub custom_prompt: String,
    pub mask_b64: Option<String>,
    pub outline: bool,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub color_space: Option<String>,
    pub dither_method: Option<String>,
    pub key_tolerance: Option<u32>,
    pub era: String,
    pub negative_prompt: Option<String>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub lora_strength: Option<f64>,
}

impl Default for EditIn {
    fn default() -> Self {
        Self {
            image_b64: String::new(),
            instruction: String::new(),
            strength: 0.55,
            size: None,
            colors: 24,
            palette: Some("auto".into()),
            seed: None,
            keep_palette: true,
            blend_palette: false,
            raw_prompt: false,
            custom_prompt: String::new(),
            mask_b64: None,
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
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct PixelateIn {
    pub image_b64: String,
    pub width: u32,
    pub height: Option<u32>,
    pub colors: usize,
    pub palette: Option<String>,
    pub dither: bool,
    pub outline: bool,
    pub remove_bg: bool,
    pub background: Option<String>,
    pub color_space: Option<String>,
    pub dither_method: Option<String>,
    pub dither_strength: f32,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub outline_corners: bool,
    pub key_tolerance: Option<u32>,
    pub erode_px: Option<u32>,
    pub key_mode: String,
    pub snap_mode: String,
    pub despeckle_strength: u32,
    pub symmetry: String,
    pub ai_mask_b64: Option<String>,
}

impl Default for PixelateIn {
    fn default() -> Self {
        Self {
            image_b64: String::new(),
            width: 64,
            height: None,
            colors: 24,
            palette: Some("auto".into()),
            dither: false,
            outline: false,
            remove_bg: false,
            background: None,
            color_space: None,
            dither_method: None,
            dither_strength: 1.0,
            outline_mode: None,
            outline_color: None,
            outline_corners: false,
            key_tolerance: None,
            erode_px: None,
            key_mode: "smart".into(),
            snap_mode: "box".into(),
            despeckle_strength: 1,
            symmetry: "none".into(),
            ai_mask_b64: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct VideoIn {
    pub prompt: String,
    pub motion: String,
    pub frames: u32,
    pub fps: u32,
    pub style: String,
    pub view: String,
    pub size: u32,
    pub colors: usize,
    pub palette: Option<String>,
    pub seed: Option<u64>,
    pub video_size: u32,
    pub steps: Option<u32>,
    pub image_b64: Option<String>,
    #[serde(rename = "loop")]
    pub loop_anim: bool,
    pub motion_gain: f32,
    pub era: String,
    pub color_space: Option<String>,
    pub dither_method: Option<String>,
    pub outline: bool,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub video_cfg: Option<f64>,
    pub negative_prompt: Option<String>,
    pub raw_prompt: bool,
    pub custom_prompt: String,
    pub original_resolution: bool,
    pub anchor: String,
    pub stabilize: bool,
    pub impact: bool,
    pub key_tolerance: Option<u32>,
    pub erode_px: Option<u32>,
    pub keep_palette: bool,
    pub count: u32,
    pub loop_lock: bool,
    pub anti_boil: f32,
    pub non_humanoid: bool,
    pub source_asset_id: Option<String>,
    pub iso_diagonals: bool,
    /// "crouch" or "run": draw that pose first and let Wan animate from it.
    pub pose_start: Option<String>,
    pub image_model: Option<String>,
}

impl Default for VideoIn {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            motion: "walking to the right".into(),
            frames: 12,
            fps: 10,
            style: "character".into(),
            view: "side".into(),
            size: 64,
            colors: 24,
            palette: Some("auto".into()),
            seed: None,
            video_size: 512,
            steps: None,
            image_b64: None,
            loop_anim: true,
            motion_gain: 1.4,
            era: "16bit".into(),
            color_space: None,
            dither_method: None,
            outline: false,
            outline_mode: None,
            outline_color: None,
            video_cfg: None,
            negative_prompt: None,
            raw_prompt: false,
            custom_prompt: String::new(),
            original_resolution: false,
            anchor: "auto".into(),
            stabilize: true,
            impact: true,
            key_tolerance: None,
            erode_px: None,
            keep_palette: false,
            count: 1,
            loop_lock: true,
            anti_boil: 0.0,
            non_humanoid: false,
            source_asset_id: None,
            iso_diagonals: false,
            pose_start: None,
            image_model: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct AnimateIn {
    pub prompt: String,
    pub motion: String,
    pub frames: u32,
    pub fps: u32,
    pub style: String,
    pub view: String,
    pub size: u32,
    pub colors: usize,
    pub palette: Option<String>,
    pub seed: Option<u64>,
    pub era: String,
    pub shading: String,
    pub facing: String,
    pub color_space: Option<String>,
    pub dither_method: Option<String>,
    pub outline: bool,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub raw_prompt: bool,
    pub custom_prompt: String,
    pub negative_prompt: Option<String>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub lora_strength: Option<f64>,
    pub original_resolution: bool,
    pub anchor: String,
    pub stabilize: bool,
    pub impact: bool,
    pub key_tolerance: Option<u32>,
    pub erode_px: Option<u32>,
    pub keep_palette: bool,
    pub count: u32,
    pub anti_boil: f32,
    pub non_humanoid: bool,
    pub layout_guide: bool,
    pub pose_template: String,
    pub keypose_mode: String,
    pub weapon_guide: Option<bool>,
    pub reference_cell: Option<bool>,
    pub refine_model: Option<String>,
    pub pose_control: Option<bool>,
    pub image_model: Option<String>,
    pub image_b64: Option<String>,
}

impl Default for AnimateIn {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            motion: "walking".into(),
            frames: 6,
            fps: 10,
            style: "character".into(),
            view: "side".into(),
            size: 64,
            colors: 24,
            palette: Some("auto".into()),
            seed: None,
            era: "16bit".into(),
            shading: "auto".into(),
            facing: "auto".into(),
            color_space: None,
            dither_method: None,
            outline: false,
            outline_mode: None,
            outline_color: None,
            raw_prompt: false,
            custom_prompt: String::new(),
            negative_prompt: None,
            steps: None,
            cfg: None,
            lora_strength: None,
            original_resolution: false,
            anchor: "auto".into(),
            stabilize: true,
            impact: true,
            key_tolerance: None,
            erode_px: None,
            keep_palette: false,
            count: 1,
            anti_boil: 0.0,
            non_humanoid: false,
            layout_guide: false,
            pose_template: String::new(),
            keypose_mode: "strip".into(),
            weapon_guide: None,
            reference_cell: None,
            refine_model: None,
            pose_control: None,
            image_model: None,
            image_b64: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct CharacterPackIn {
    pub prompt: String,
    pub attack_prompt: String,
    pub actions: Vec<String>,
    pub directions: u32,
    pub iso_diagonals: bool,
    pub flip_east: bool,
    pub frames_idle: u32,
    pub frames_walk: u32,
    pub frames_attack: u32,
    pub fps: u32,
    pub size: u32,
    pub colors: usize,
    pub palette: Option<String>,
    pub style: String,
    pub view: String,
    pub era: String,
    pub seed: Option<u64>,
    pub use_video_for_walk: bool,
    pub layout_guide: bool,
    pub grid_guide: bool,
    pub source_asset_id: Option<String>,
    pub image_b64: Option<String>,
    pub non_humanoid: bool,
    pub anti_boil: f32,
    pub attack_mode: String,
    pub keypose_mode: String,
    pub image_model: Option<String>,
}

impl Default for CharacterPackIn {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            attack_prompt: String::new(),
            actions: vec!["idle".into(), "walk".into(), "attack".into()],
            directions: 4,
            iso_diagonals: false,
            flip_east: false,
            frames_idle: 6,
            frames_walk: 8,
            frames_attack: 6,
            fps: 10,
            size: 64,
            colors: 24,
            palette: Some("auto".into()),
            style: "character".into(),
            view: "front".into(),
            era: "16bit".into(),
            seed: None,
            use_video_for_walk: true,
            layout_guide: true,
            grid_guide: true,
            source_asset_id: None,
            image_b64: None,
            non_humanoid: false,
            anti_boil: 0.25,
            attack_mode: "video".into(),
            keypose_mode: "strip".into(),
            image_model: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct ExportIn {
    pub frames_b64: Vec<String>,
    pub fps: u32,
    pub scale: u32,
    pub format: String,
    pub columns: u32,
    pub padding: u32,
    pub spacing: u32,
    pub power_of_two: bool,
    pub ping_pong: bool,
    pub atlas_format: String,
    pub name: String,
    pub palette: Option<Vec<String>>,
    pub frame_durations: Option<Vec<u32>>,
    pub tags: Vec<crate::exporters::AnimTag>,
    pub rpgmaker_poses: Option<[usize; 3]>,
    pub sync_dir: Option<String>,
}

impl Default for ExportIn {
    fn default() -> Self {
        Self {
            frames_b64: vec![],
            fps: 10,
            scale: 1,
            format: "all".into(),
            columns: 0,
            padding: 0,
            spacing: 0,
            power_of_two: false,
            ping_pong: false,
            atlas_format: "generic".into(),
            name: "sprite".into(),
            palette: None,
            frame_durations: None,
            tags: vec![],
            rpgmaker_poses: None,
            sync_dir: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct DirectionalPackIn {
    pub prompt: String,
    pub motion: String,
    pub directions: u32,
    pub frames_per_dir: u32,
    pub fps: u32,
    pub style: String,
    pub view: String,
    pub size: u32,
    pub colors: usize,
    pub palette: Option<String>,
    pub seed: Option<u64>,
    pub video_size: u32,
    pub steps: Option<u32>,
    #[serde(rename = "loop")]
    pub loop_anim: bool,
    pub loop_lock: bool,
    pub motion_gain: f32,
    pub era: String,
    pub color_space: Option<String>,
    pub dither_method: Option<String>,
    pub outline: bool,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub video_cfg: Option<f64>,
    pub negative_prompt: Option<String>,
    pub raw_prompt: bool,
    pub custom_prompt: String,
    pub original_resolution: bool,
    pub anchor: String,
    pub stabilize: bool,
    pub impact: bool,
    pub key_tolerance: Option<u32>,
    pub erode_px: Option<u32>,
    pub keep_palette: bool,
    pub anti_boil: f32,
    pub non_humanoid: bool,
    pub use_video: bool,
    pub image_b64: Option<String>,
    pub turnaround_frames_b64: Vec<String>,
    pub turnaround_labels: Vec<String>,
    pub source_asset_id: Option<String>,
    pub iso_diagonals: bool,
    pub grid_mode: bool,
}

impl Default for DirectionalPackIn {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            motion: "walking".into(),
            directions: 4,
            frames_per_dir: 6,
            fps: 10,
            style: "character".into(),
            view: "side".into(),
            size: 64,
            colors: 24,
            palette: Some("auto".into()),
            seed: None,
            video_size: 512,
            steps: None,
            loop_anim: true,
            loop_lock: true,
            motion_gain: 1.4,
            era: "16bit".into(),
            color_space: None,
            dither_method: None,
            outline: false,
            outline_mode: None,
            outline_color: None,
            video_cfg: None,
            negative_prompt: None,
            raw_prompt: false,
            custom_prompt: String::new(),
            original_resolution: false,
            anchor: "auto".into(),
            stabilize: true,
            impact: true,
            key_tolerance: None,
            erode_px: None,
            keep_palette: true,
            anti_boil: 0.25,
            non_humanoid: false,
            use_video: true,
            image_b64: None,
            turnaround_frames_b64: vec![],
            turnaround_labels: vec![],
            source_asset_id: None,
            iso_diagonals: false,
            grid_mode: true,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct RepaletteIn {
    pub image_b64: String,
    pub palette: Option<String>,
    pub colors: usize,
    pub color_space: Option<String>,
    pub dither_method: Option<String>,
    pub dither_strength: f32,
}

impl Default for RepaletteIn {
    fn default() -> Self {
        Self {
            image_b64: String::new(),
            palette: Some("auto".into()),
            colors: 24,
            color_space: None,
            dither_method: None,
            dither_strength: 1.0,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ProjectIn {
    pub id: Option<String>,
    pub name: Option<String>,
    pub data: Value,
}

#[derive(Debug, Deserialize)]
pub struct VfxScriptIn {
    pub id: String,
    pub code: String,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct SaveVfxIn {
    pub title: String,
    pub preset_id: String,
    pub frames_b64: Vec<String>,
    pub fps: u32,
    #[serde(rename = "loop", alias = "loop_fx")]
    pub loop_fx: bool,
    pub seed: Option<u64>,
    pub palette: Option<Vec<String>>,
    pub params: Option<Value>,
    pub bake_on_asset_id: Option<String>,
}

impl Default for SaveVfxIn {
    fn default() -> Self {
        Self {
            title: String::new(),
            preset_id: String::new(),
            frames_b64: Vec::new(),
            fps: 15,
            loop_fx: false,
            seed: None,
            palette: None,
            params: None,
            bake_on_asset_id: None,
        }
    }
}

fn decode_b64(s: &str) -> Result<Vec<u8>, (StatusCode, Json<Value>)> {
    let raw = s.split(',').next_back().unwrap_or(s).trim();
    base64::engine::general_purpose::STANDARD
        .decode(raw)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "detail": format!("invalid base64: {e}") }))))
}

fn err500(e: anyhow::Error) -> (StatusCode, Json<Value>) {
    if let Some(c) = e.downcast_ref::<crate::studio::revisions::RevisionConflict>() {
        return (StatusCode::CONFLICT, Json(json!({"code":"revision_conflict","detail":c.to_string(),"expected_rev":c.expected,"actual_rev":c.actual})));
    }
    let status = if e.is::<crate::asset_paths::PathPolicyError>() {
        StatusCode::BAD_REQUEST
    } else if e.is::<crate::asset_paths::AssetNotFound>() {
        StatusCode::NOT_FOUND
    } else { StatusCode::INTERNAL_SERVER_ERROR };
    (status, Json(json!({ "detail": e.to_string() })))
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/web/{*path}", get(serve_web))
        .route("/files/{*path}", get(serve_file))
        .route("/api/health", get(api_health))
        .route("/api/config", get(api_config))
        .route(
            "/api/settings",
            get(api_get_settings)
                .post(api_update_settings)
                .patch(api_update_settings),
        )
        .route("/api/settings/reset", post(api_reset_settings))
        .route("/api/settings/export", get(api_export_settings))
        .route("/api/settings/import", post(api_import_settings))
        .route("/api/comfy/health", get(api_comfy_health))
        .route("/api/comfy/models", get(api_comfy_models))
        .route("/api/models", get(api_comfy_models))
        .route("/api/engine/start", post(api_engine_start))
        .route("/api/engine/interrupt", post(api_engine_interrupt))
        .route("/api/engine/queue", get(api_engine_queue))
        .route("/api/engine/progress", get(api_engine_progress))
        .route("/api/engine/cancel", post(api_cancel_engine))
        .route("/api/prompt/preview", post(api_prompt_preview))
        .route("/api/prompt/enhance-motion", post(api_enhance_motion))
        .route("/api/pose-templates", get(api_pose_templates))
        .route("/api/palettes", post(api_create_palette))
        .route("/api/palettes/{pid}", delete(api_delete_palette))
        .route("/api/palettes/import", post(api_import_palette))
        .route("/api/palettes/{pid}/gpl", get(api_palette_gpl))
        .route("/api/generate", post(api_generate))
        .route("/api/animate", post(api_animate))
        .route("/api/animate-video", post(api_animate_video))
        .route("/api/animate-pack", post(api_animate_pack))
        .route("/api/turnaround", post(api_turnaround))
        .route("/api/character-pack", post(api_character_pack))
        .route("/api/downloads", get(api_list_downloads))
        .route("/api/downloads/start", post(api_start_download))
        .route("/api/downloads/cancel", post(api_cancel_download))
        .route("/api/tileset", post(api_tileset))
        .route("/api/tiles/biome", post(api_biome_tileset))
        .route("/api/tiles/isometric", post(api_iso_tile))
        .route("/api/autotile", post(api_autotile))
        .route("/api/edit", post(api_edit))
        .route("/api/pixelate", post(api_pixelate))
        .route("/api/pixelate-upload", post(api_pixelate_upload))
        .route("/api/repalette", post(api_repalette))
        .route("/api/export", post(api_export))
        .route("/api/assets", get(api_assets))
        .route("/api/assets/{aid}", get(api_get_asset).delete(api_delete_asset))
        .route("/api/assets/{aid}/repack", post(api_repack_asset))
        .route("/api/assets/{aid}/continue-spin", post(api_continue_spin))
        .route("/api/assets/{aid}/reprocess", post(api_reprocess_asset))
        .route("/api/assets/{aid}/versions/{v}/activate", post(api_activate_asset_version))
        .route("/api/assets/{aid}/versions/{v}", delete(api_delete_asset_version))
        .route("/api/ben3/status", get(api_ben3_status))
        .route("/api/ben3/download", post(api_ben3_download))
        .route("/api/ben3/model", get(api_ben3_model))
        .route("/api/projects", get(api_list_projects).post(api_save_project))
        .route("/api/projects/export-pp64", post(api_export_pp64))
        .route("/api/projects/{pid}", get(api_get_project))
        .route("/api/vfx/catalog", get(api_vfx_catalog))
        .route("/api/vfx/scripts", get(api_vfx_list_scripts).post(api_vfx_save_script))
        .route("/api/vfx/scripts/{id}", get(api_vfx_get_script).delete(api_vfx_delete_script))
        .route("/api/vfx/save", post(api_vfx_save))
        .route("/api/sfx/presets", get(api_sfx_presets))
        .route("/api/sfx/generate", post(api_sfx_generate))
        .route("/api/game", get(game::api_get_game).put(game::api_save_game))
        .route("/api/game/open", post(game::api_open_game))
        .route("/api/game/init", post(game::api_init_game))
        .route("/api/game/build", get(game::api_build_progress).post(game::api_build_game))
        .route("/api/game/files/{*path}", get(game::api_game_file))
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024))
        .route(
            "/api/projects/import-pp64",
            archive_upload::route(crate::pp64::MAX_ARCHIVE_BYTES, archive_upload::MULTIPART_OVERHEAD),
        )
        .with_state(state)
}

async fn serve_index(State(st): State<AppState>) -> Response {
    if let Some(bytes) = load_web_bytes(&st.web_dir, "index.html") {
        Html(String::from_utf8_lossy(&bytes).into_owned()).into_response()
    } else {
        (StatusCode::NOT_FOUND, "index.html not found").into_response()
    }
}

async fn serve_web(State(st): State<AppState>, AxumPath(path): AxumPath<String>) -> Response {
    let clean = path.trim_start_matches('/');
    if clean.contains("..") {
        return (StatusCode::BAD_REQUEST, "invalid path").into_response();
    }
    if let Some(bytes) = load_web_bytes(&st.web_dir, clean) {
        let mime = mime_guess::from_path(clean).first_or_octet_stream().to_string();
        ([(header::CONTENT_TYPE, mime)], bytes).into_response()
    } else {
        (StatusCode::NOT_FOUND, "not found").into_response()
    }
}

fn load_web_bytes(web_dir: &Option<PathBuf>, rel: &str) -> Option<Vec<u8>> {
    if let Some(dir) = web_dir {
        let candidate = dir.join(rel);
        if candidate.is_file() {
            return std::fs::read(candidate).ok();
        }
    }
    WebAssets::get(rel).map(|f| f.data.into_owned())
}

#[derive(Deserialize)]
struct FileQuery { version: Option<u64> }

async fn serve_file(State(st): State<AppState>, AxumPath(path): AxumPath<String>, Query(q): Query<FileQuery>) -> Response {
    let parts: Vec<_> = path.split('/').collect();
    let (aid, name, version) = match parts.as_slice() {
        [aid, name] => (*aid, *name, q.version),
        [aid, "versions", v, name] if q.version.is_none() => {
            let Some(n) = v.strip_prefix('v').and_then(|n| n.parse().ok()) else { return StatusCode::NOT_FOUND.into_response(); };
            (*aid, *name, Some(n))
        }
        _ => return (StatusCode::BAD_REQUEST, "invalid file path").into_response(),
    };
    let assets = st.config.read().await.assets_dir_path();
    let target = match crate::studio::revision_view::resolve_file(&assets, aid, name, version) {
        Ok(path) => path,
        Err(e) if e.is::<crate::asset_paths::PathPolicyError>() => return err500(e).into_response(),
        Err(_) => return (StatusCode::NOT_FOUND, "file not found").into_response(),
    };
    match tokio::fs::read(&target).await {
        Ok(bytes) => {
            let mime = mime_guess::from_path(&target).first_or_octet_stream().to_string();
            ([(header::CONTENT_TYPE, mime)], bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "file not found").into_response(),

    }
}

async fn api_health(State(st): State<AppState>) -> Json<Value> {
    let cfg = st.config.read().await.clone();
    if cfg.comfy.mode == ConnectionMode::Cloud {
        let ch = st.studio.cloud.probe_health(&cfg).await;
        let ok = ch.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        return Json(json!({
            "ok": true,
            "provider": "cloud",
            "cloud_provider": cfg.cloud.provider,
            "configured": cfg.comfy.configured,
            "comfy": ch,
            "engine": {
                "running": ok,
                "url": cfg.cloud.base_url,
                "model": cfg.cloud.image_model,
                "cloud_provider": cfg.cloud.provider,
            },
            "models_ready": ok,
            "video_ready": !cfg.cloud.video_model.trim().is_empty(),
            "time": chrono::Utc::now().timestamp()
        }));
    }
    let ch = st.comfy.probe_health(None).await;
    let models = st.comfy.probe_models(None).await;
    let models_ready = if cfg.comfy.mode == ConnectionMode::Mock {
        true
    } else {
        models.checks.iter().filter(|c| c.required).all(|c| c.ok)
    };
    let video_ready = if cfg.comfy.mode == ConnectionMode::Mock {
        true
    } else {
        let has_m = |list: &[String], target: &str| -> bool {
            !target.trim().is_empty()
                && list.iter().any(|m| m.eq_ignore_ascii_case(target) || m.ends_with(target))
        };
        let has_unet = |target: &str| -> bool {
            has_m(&models.diffusion_models, target) || has_m(&models.gguf_models, target)
        };
        let is_moe = cfg.pipeline.video_workflow_profile.eq_ignore_ascii_case("wan22_i2v_14b_moe");
        let low_ok = if is_moe {
            let low_name = if cfg.pipeline.wan_unet_low.trim().is_empty() {
                &cfg.pipeline.wan_unet
            } else {
                &cfg.pipeline.wan_unet_low
            };
            has_unet(low_name)
        } else {
            true
        };
        has_unet(&cfg.pipeline.wan_unet)
            && low_ok
            && has_m(&models.text_encoders, &cfg.pipeline.wan_clip)
            && has_m(&models.vae, &cfg.pipeline.wan_vae)
    };
    let engine = if cfg.comfy.mode == ConnectionMode::Mock {
        json!({"running": true, "model": "procedural (mock)"})
    } else {
        json!({
            "running": ch.running,
            "url": ch.url,
            "model": cfg.pipeline.unet,
            "lora": cfg.pipeline.lora,
            "lora_strength": cfg.pipeline.lora_strength,
            "steps": cfg.pipeline.steps,
            "cfg": cfg.pipeline.cfg,
            "sampler": cfg.pipeline.sampler,
            "gpu": ch.gpu,
            "vram_total": ch.vram_total,
            "vram_free": ch.vram_free,
        })
    };
    Json(json!({
        "ok": true,
        "provider": cfg.comfy.mode.as_str(),
        "configured": cfg.comfy.configured,
        "comfy": ch,
        "engine": engine,
        "models_ready": models_ready,
        "video_ready": video_ready,
        "time": chrono::Utc::now().timestamp()
    }))
}

async fn api_config(State(st): State<AppState>) -> Json<Value> {
    let cfg = st.config.read().await.clone();
    let ch = st.comfy.probe_health(None).await;
    let models = st.comfy.probe_models(None).await;
    let settings = cfg.to_api_settings_json(&st.config_path);
    let models_val = serde_json::to_value(&models).unwrap_or_else(|_| json!({}));
    let engine = if cfg.comfy.mode == ConnectionMode::Mock {
        json!({"running": true, "model": "procedural (mock)"})
    } else if cfg.comfy.mode == ConnectionMode::Cloud {
        let ok = !cfg.cloud.active_key().trim().is_empty() || cfg.cloud.provider == "custom_http";
        json!({"running": ok, "url": cfg.cloud.base_url, "model": cfg.cloud.image_model, "cloud_provider": cfg.cloud.provider})
    } else {
        json!({
            "running": ch.running,
            "url": ch.url,
            "model": cfg.pipeline.unet,
            "gpu": ch.gpu,
            "vram_total": ch.vram_total,
            "vram_free": ch.vram_free,
        })
    };
    let mut out = config_metadata_json(
        &cfg.data_dir_path(),
        settings,
        models_val,
        engine,
        cfg.comfy.mode.as_str(),
        cfg.comfy.configured,
    );
    if let Some(obj) = out.as_object_mut() {
        obj.insert("cloud_providers".into(), crate::cloud::providers_json());
        obj.insert("workflow_profiles".into(), crate::comfy::workflow_profiles_json());
    }
    Json(out)
}

async fn api_get_settings(State(st): State<AppState>) -> Json<Value> {
    let cfg = st.config.read().await;
    Json(cfg.to_api_settings_json(&st.config_path))
}

async fn api_update_settings(
    State(st): State<AppState>,
    Json(patch): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let mut cfg = st.config.write().await;
    cfg.apply_patch(&patch, &st.config_path).map_err(err500)?;
    Ok(Json(cfg.to_api_settings_json(&st.config_path)))
}

async fn api_reset_settings(
    State(st): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let mut cfg = st.config.write().await;
    cfg.reset_pipeline_defaults(&st.config_path).map_err(err500)?;
    Ok(Json(cfg.to_api_settings_json(&st.config_path)))
}

async fn api_export_settings(State(st): State<AppState>) -> Json<Value> {
    let cfg = st.config.read().await;
    let data_dir = cfg.data_dir_path();
    Json(cfg.export_profile_json(&data_dir))
}

async fn api_import_settings(
    State(st): State<AppState>,
    Json(profile): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let mut cfg = st.config.write().await;
    let data_dir = cfg.data_dir_path();
    cfg.import_profile_json(&profile, &st.config_path, &data_dir)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "detail": e.to_string() }))))
}

async fn api_comfy_health(State(st): State<AppState>, Query(q): Query<UrlQuery>) -> Json<Value> {
    let override_url = q.url.as_deref().filter(|s| !s.trim().is_empty());
    let cfg = st.config.read().await.clone();
    if override_url.is_none() && cfg.comfy.mode == ConnectionMode::Cloud {
        return Json(st.studio.cloud.probe_health(&cfg).await);
    }
    let res = st.comfy.probe_health(override_url).await;
    Json(serde_json::to_value(res).unwrap_or_else(|_| json!({})))
}

async fn api_comfy_models(State(st): State<AppState>, Query(q): Query<UrlQuery>) -> Json<Value> {
    let res = st
        .comfy
        .probe_models_with_dir(
            q.url.as_deref().filter(|s| !s.trim().is_empty()),
            q.comfy_dir.as_deref().filter(|s| !s.trim().is_empty()),
        )
        .await;
    Json(serde_json::to_value(res).unwrap_or_else(|_| json!({})))
}

async fn api_engine_start(State(st): State<AppState>) -> Json<Value> {
    match st.comfy.ensure_running().await {
        Ok(()) => Json(json!({ "ok": true, "engine": st.comfy.probe_health(None).await })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string(), "engine": st.comfy.probe_health(None).await })),
    }
}

async fn api_engine_interrupt(State(st): State<AppState>) -> Json<Value> {
    Json(json!({ "ok": st.comfy.interrupt().await }))
}

async fn api_engine_queue(State(st): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(st.comfy.queue_status().await).unwrap_or_else(|_| json!({"running": 0, "pending": 0})))
}

async fn api_engine_progress(State(st): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(st.comfy.current_progress().await).unwrap_or_else(|_| json!({"active": false})))
}

async fn api_cancel_engine(State(st): State<AppState>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    st.comfy.cancel_current().await.map_err(err500)?;
    Ok(Json(json!({ "ok": true })))
}

async fn api_prompt_preview(State(st): State<AppState>, Json(body): Json<PromptPreviewIn>) -> Json<Value> {
    if body.raw_prompt {
        let raw = if !body.custom_prompt.trim().is_empty() {
            body.custom_prompt.trim().to_string()
        } else {
            body.prompt.trim().to_string()
        };
        return Json(json!({ "prompt": raw }));
    }
    if !body.custom_prompt.trim().is_empty() {
        return Json(json!({ "prompt": body.custom_prompt.trim() }));
    }
    let cfg = st.config.read().await.clone();
    let s = &cfg.pipeline;
    let base = match body.kind.as_str() {
        "tile" => prompt::build_tile_prompt(&body.prompt, body.colors, body.size, &body.extra, &body.era, "even", ""),
        "sheet" => prompt::build_sheet_prompt(&body.prompt, &body.motion, body.frames, &body.style, &body.view, body.colors, body.size, &body.era, &body.shading, &body.facing, body.impact, &body.anchor, ""),
        "video" => prompt::build_video_prompt(&body.prompt, &body.motion, body.colors, &body.era, body.impact, &body.anchor, ""),
        "edit" => prompt::build_edit_prompt(&body.prompt, body.colors, body.size, &body.era, ""),
        _ => prompt::build_sprite_prompt(&body.prompt, &body.style, &body.view, body.colors, body.size, &body.extra, &body.backdrop, &body.era, &body.shading, &body.lighting, &body.facing, body.height, ""),
    };
    let p = prompt::apply_prompt_template(base, &s.prompt_prefix, &s.prompt_suffix);
    let p = if body.kind == "sprite" {
        prompt::append_anchor_guides(&p, body.neutral_pose, body.grid_guide)
    } else {
        p
    };
    Json(json!({ "prompt": p }))
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct EnhanceMotionIn {
    prompt: String,
    motion: String,
    style: String,
    view: String,
    #[serde(rename = "loop")]
    loop_anim: bool,
}

impl Default for EnhanceMotionIn {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            motion: String::new(),
            style: "character".into(),
            view: "side".into(),
            loop_anim: true,
        }
    }
}

async fn api_enhance_motion(Json(body): Json<EnhanceMotionIn>) -> Json<Value> {
    let expanded = prompt::expand_motion_description(
        &body.prompt,
        &body.motion,
        &body.style,
        &body.view,
        body.loop_anim,
    );
    Json(json!({ "motion": expanded }))
}

async fn api_create_palette(
    State(st): State<AppState>,
    Json(body): Json<PaletteSaveIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let data_dir = st.config.read().await.data_dir_path();
    let pal = palettes::save_custom_palette(&data_dir, &body.name, &body.colors, body.id.as_deref())
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "detail": e.to_string() }))))?;
    Ok(Json(serde_json::to_value(pal).unwrap()))
}

async fn api_delete_palette(
    State(st): State<AppState>,
    AxumPath(pid): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let data_dir = st.config.read().await.data_dir_path();
    if !palettes::delete_custom_palette(&data_dir, &pid) {
        return Err((StatusCode::NOT_FOUND, Json(json!({ "detail": "no such custom palette" }))));
    }
    Ok(Json(json!({ "ok": true })))
}

async fn api_import_palette(
    State(st): State<AppState>,
    Json(body): Json<PaletteImportIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let data_dir = st.config.read().await.data_dir_path();
    let cols = palettes::parse_palette_text(&body.text);
    if cols.len() < 2 {
        return Err((StatusCode::BAD_REQUEST, Json(json!({ "detail": "no valid colours found in palette text" }))));
    }
    let pal = palettes::save_custom_palette(&data_dir, body.name.as_deref().unwrap_or("Imported Palette"), &cols, None)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "detail": e.to_string() }))))?;
    Ok(Json(serde_json::to_value(pal).unwrap()))
}

async fn api_palette_gpl(State(st): State<AppState>, AxumPath(pid): AxumPath<String>) -> Response {
    let data_dir = st.config.read().await.data_dir_path();
    let Some(cols) = palettes::get_palette(&data_dir, Some(&pid)) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "detail": "no such palette" }))).into_response();
    };
    let gpl = palettes::export_gpl(&pid, &cols);
    (
        [
            (header::CONTENT_TYPE, "text/plain".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{pid}.gpl\"")),
        ],
        gpl,
    )
        .into_response()
}

async fn api_generate(
    State(st): State<AppState>,
    Json(body): Json<GenerateReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if body.prompt.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, Json(json!({ "detail": "prompt is required" }))));
    }
    st.studio.generate_sprite(body).await.map(Json).map_err(err500)
}

async fn api_pose_templates() -> Json<Value> {
    Json(json!({ "templates": crate::poses::templates_json() }))
}

async fn api_animate(
    State(st): State<AppState>,
    Json(body): Json<AnimateIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if body.prompt.trim().is_empty() && body.custom_prompt.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, Json(json!({ "detail": "prompt is required" }))));
    }
    let ref_image_bytes = match &body.image_b64 {
        Some(s) if !s.trim().is_empty() => Some(decode_b64(s)?),
        _ => None,
    };
    st.studio
        .animate(AnimateReq {
            prompt: body.prompt,
            motion: body.motion,
            frames: body.frames,
            fps: body.fps,
            style: body.style,
            view: body.view,
            size: body.size,
            colors: body.colors,
            palette: body.palette,
            seed: body.seed,
            era: body.era,
            shading: body.shading,
            facing: body.facing,
            color_space: body.color_space,
            dither_method: body.dither_method,
            outline: body.outline,
            outline_mode: body.outline_mode,
            outline_color: body.outline_color,
            raw_prompt: body.raw_prompt,
            custom_prompt: body.custom_prompt,
            negative_prompt: body.negative_prompt,
            steps: body.steps,
            cfg: body.cfg,
            lora_strength: body.lora_strength,
            original_resolution: body.original_resolution,
            anchor: body.anchor,
            stabilize: body.stabilize,
            impact: body.impact,
            key_tolerance: body.key_tolerance,
            erode_px: body.erode_px,
            keep_palette: body.keep_palette,
            count: body.count,
            anti_boil: body.anti_boil,
            non_humanoid: body.non_humanoid,
            layout_guide: body.layout_guide,
            pose_template: body.pose_template,
            keypose_mode: body.keypose_mode,
            weapon_guide: body.weapon_guide,
            reference_cell: body.reference_cell,
            refine_model: body.refine_model,
            pose_control: body.pose_control,
            image_model: body.image_model,
            ref_image_bytes,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_character_pack(
    State(st): State<AppState>,
    Json(body): Json<CharacterPackIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if body.prompt.trim().is_empty() && body.image_b64.as_deref().unwrap_or("").trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, Json(json!({ "detail": "prompt or image_b64 is required" }))));
    }
    let image_bytes = match &body.image_b64 {
        Some(s) if !s.trim().is_empty() => Some(decode_b64(s)?),
        _ => None,
    };
    st.studio
        .generate_character_pack(crate::studio::CharacterPackReq {
            prompt: body.prompt,
            attack_prompt: body.attack_prompt,
            actions: body.actions,
            directions: body.directions,
            iso_diagonals: body.iso_diagonals,
            flip_east: body.flip_east,
            frames_idle: body.frames_idle,
            frames_walk: body.frames_walk,
            frames_attack: body.frames_attack,
            fps: body.fps,
            size: body.size,
            colors: body.colors,
            palette: body.palette,
            style: body.style,
            view: body.view,
            era: body.era,
            seed: body.seed,
            use_video_for_walk: body.use_video_for_walk,
            layout_guide: body.layout_guide,
            grid_guide: body.grid_guide,
            source_asset_id: body.source_asset_id,
            image_bytes,
            non_humanoid: body.non_humanoid,
            anti_boil: body.anti_boil,
            attack_mode: body.attack_mode,
            keypose_mode: body.keypose_mode,
            image_model: body.image_model,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_animate_video(
    State(st): State<AppState>,
    Json(body): Json<VideoIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let init_bytes = match &body.image_b64 {
        Some(s) if !s.trim().is_empty() => Some(decode_b64(s)?),
        _ => None,
    };
    st.studio
        .animate_video(VideoReq {
            prompt: body.prompt,
            motion: body.motion,
            frames: body.frames,
            fps: body.fps,
            style: body.style,
            view: body.view,
            size: body.size,
            colors: body.colors,
            palette: body.palette,
            seed: body.seed,
            video_size: body.video_size,
            steps: body.steps,
            init_bytes,
            loop_anim: body.loop_anim,
            motion_gain: body.motion_gain,
            era: body.era,
            color_space: body.color_space,
            dither_method: body.dither_method,
            outline: body.outline,
            outline_mode: body.outline_mode,
            outline_color: body.outline_color,
            video_cfg: body.video_cfg,
            negative_prompt: body.negative_prompt,
            raw_prompt: body.raw_prompt,
            custom_prompt: body.custom_prompt,
            original_resolution: body.original_resolution,
            anchor: body.anchor,
            stabilize: body.stabilize,
            impact: body.impact,
            key_tolerance: body.key_tolerance,
            erode_px: body.erode_px,
            keep_palette: body.keep_palette,
            count: body.count,
            loop_lock: body.loop_lock,
            anti_boil: body.anti_boil,
            non_humanoid: body.non_humanoid,
            source_asset_id: body.source_asset_id,
            iso_diagonals: body.iso_diagonals,
            body_px: None,
            pose_start: body.pose_start,
            image_model: body.image_model,
            pose_only: false,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_animate_pack(
    State(st): State<AppState>,
    Json(body): Json<DirectionalPackIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if body.prompt.trim().is_empty()
        && body.custom_prompt.trim().is_empty()
        && body.image_b64.as_deref().unwrap_or("").trim().is_empty()
        && body.turnaround_frames_b64.is_empty()
        && body.source_asset_id.is_none()
    {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "prompt or reference image is required" })),
        ));
    }
    let init_bytes = match &body.image_b64 {
        Some(s) if !s.trim().is_empty() => Some(decode_b64(s)?),
        _ => None,
    };
    let mut turnaround_frames = Vec::with_capacity(body.turnaround_frames_b64.len());
    for f in &body.turnaround_frames_b64 {
        turnaround_frames.push(decode_b64(f)?);
    }
    st.studio
        .animate_directional_pack(crate::studio::DirectionalPackReq {
            prompt: body.prompt,
            motion: body.motion,
            directions: body.directions,
            frames_per_dir: body.frames_per_dir,
            fps: body.fps,
            style: body.style,
            view: body.view,
            size: body.size,
            colors: body.colors,
            palette: body.palette,
            seed: body.seed,
            video_size: body.video_size,
            steps: body.steps,
            loop_anim: body.loop_anim,
            loop_lock: body.loop_lock,
            motion_gain: body.motion_gain,
            era: body.era,
            color_space: body.color_space,
            dither_method: body.dither_method,
            outline: body.outline,
            outline_mode: body.outline_mode,
            outline_color: body.outline_color,
            video_cfg: body.video_cfg,
            negative_prompt: body.negative_prompt,
            raw_prompt: body.raw_prompt,
            custom_prompt: body.custom_prompt,
            original_resolution: body.original_resolution,
            anchor: body.anchor,
            stabilize: body.stabilize,
            impact: body.impact,
            key_tolerance: body.key_tolerance,
            erode_px: body.erode_px,
            keep_palette: body.keep_palette,
            anti_boil: body.anti_boil,
            non_humanoid: body.non_humanoid,
            use_video: body.use_video,
            init_bytes,
            turnaround_frames,
            turnaround_labels: body.turnaround_labels,
            source_asset_id: body.source_asset_id,
            iso_diagonals: body.iso_diagonals,
            grid_mode: body.grid_mode,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_tileset(
    State(st): State<AppState>,
    Json(body): Json<TileReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    st.studio.tileset(body).await.map(Json).map_err(err500)
}

async fn api_biome_tileset(
    State(st): State<AppState>,
    Json(body): Json<BiomeReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if body.prompt.trim().is_empty() && body.custom_prompt.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "prompt is required" })),
        ));
    }
    st.studio.biome_tileset(body).await.map(Json).map_err(err500)
}

#[derive(Deserialize)]
#[serde(default)]
struct AutotileIn {
    prompt: String,
    size: u32,
    colors: usize,
    palette: Option<String>,
    seed: Option<u64>,
    extra: String,
    mode: String,
    band: f32,
    layout: String,
    edge_style: String,
    bg: String,
    dither: bool,
    dither_method: Option<String>,
    color_space: Option<String>,
    era: String,
    raw_prompt: bool,
    custom_prompt: String,
    negative_prompt: Option<String>,
    steps: Option<u32>,
    cfg: Option<f64>,
    lora_strength: Option<f64>,
    pub image_model: Option<String>,
    image_b64: Option<String>,
}

impl Default for AutotileIn {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            size: 32,
            colors: 16,
            palette: Some("auto".into()),
            seed: None,
            extra: String::new(),
            mode: "mirror".into(),
            band: 0.25,
            layout: "16".into(),
            edge_style: "flat_blend".into(),
            bg: "transparent".into(),
            dither: false,
            dither_method: None,
            color_space: None,
            era: "16bit".into(),
            raw_prompt: false,
            custom_prompt: String::new(),
            negative_prompt: None,
            steps: None,
            cfg: None,
            lora_strength: None,
            image_model: None,
            image_b64: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct IsoTileIn {
    pub prompt: String,
    pub side_prompt: String,
    pub size: u32,
    pub thickness: u32,
    pub colors: usize,
    pub palette: Option<String>,
    pub era: String,
    pub mode: String,
    pub band: f32,
    pub outline: bool,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub dither: bool,
    pub dither_method: Option<String>,
    pub color_space: Option<String>,
    pub seed: Option<u64>,
    pub raw_prompt: bool,
    pub custom_prompt: String,
    pub negative_prompt: Option<String>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub lora_strength: Option<f64>,
    pub image_model: Option<String>,
    pub image_b64: Option<String>,
}

impl Default for IsoTileIn {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            side_prompt: String::new(),
            size: 64,
            thickness: 16,
            colors: 16,
            palette: Some("auto".into()),
            era: "16bit".into(),
            mode: "offset_blend".into(),
            band: 0.22,
            outline: true,
            outline_mode: Some("dark".into()),
            outline_color: None,
            dither: false,
            dither_method: None,
            color_space: None,
            seed: None,
            raw_prompt: false,
            custom_prompt: String::new(),
            negative_prompt: None,
            steps: None,
            cfg: None,
            lora_strength: None,
            image_model: None,
            image_b64: None,
        }
    }
}

async fn api_iso_tile(
    State(st): State<AppState>,
    Json(body): Json<IsoTileIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if body.prompt.trim().is_empty()
        && body.custom_prompt.trim().is_empty()
        && body.image_b64.as_deref().unwrap_or("").trim().is_empty()
    {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "prompt or image_b64 is required" })),
        ));
    }
    let image_bytes = match &body.image_b64 {
        Some(s) if !s.trim().is_empty() => Some(decode_b64(s)?),
        _ => None,
    };
    st.studio
        .make_iso_tile(crate::studio::IsoTileReq {
            prompt: body.prompt,
            side_prompt: body.side_prompt,
            size: body.size,
            thickness: body.thickness,
            colors: body.colors,
            palette: body.palette,
            era: body.era,
            mode: body.mode,
            band: body.band,
            outline: body.outline,
            outline_mode: body.outline_mode,
            outline_color: body.outline_color,
            dither: body.dither,
            dither_method: body.dither_method,
            color_space: body.color_space,
            seed: body.seed,
            raw_prompt: body.raw_prompt,
            custom_prompt: body.custom_prompt,
            negative_prompt: body.negative_prompt,
            steps: body.steps,
            cfg: body.cfg,
            lora_strength: body.lora_strength,
            image_model: body.image_model,
            image_bytes,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_autotile(
    State(st): State<AppState>,
    Json(body): Json<AutotileIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if body.prompt.trim().is_empty()
        && body.custom_prompt.trim().is_empty()
        && body.image_b64.as_deref().unwrap_or("").trim().is_empty()
    {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "prompt or image_b64 is required" })),
        ));
    }
    let image_bytes = match &body.image_b64 {
        Some(s) if !s.trim().is_empty() => Some(decode_b64(s)?),
        _ => None,
    };
    st.studio
        .autotile(AutotileReq {
            prompt: body.prompt,
            size: body.size,
            colors: body.colors,
            palette: body.palette,
            seed: body.seed,
            extra: body.extra,
            mode: body.mode,
            band: body.band,
            layout: body.layout,
            edge_style: body.edge_style,
            bg: body.bg,
            dither: body.dither,
            dither_method: body.dither_method,
            color_space: body.color_space,
            era: body.era,
            raw_prompt: body.raw_prompt,
            custom_prompt: body.custom_prompt,
            negative_prompt: body.negative_prompt,
            steps: body.steps,
            cfg: body.cfg,
            lora_strength: body.lora_strength,
            image_model: body.image_model,
            image_bytes,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_turnaround(
    State(st): State<AppState>,
    Json(body): Json<TurnaroundIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if body.prompt.trim().is_empty() && body.image_b64.as_deref().unwrap_or("").trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, Json(json!({ "detail": "prompt or reference image is required" }))));
    }
    let image_bytes = match &body.image_b64 {
        Some(s) if !s.trim().is_empty() => Some(decode_b64(s)?),
        _ => None,
    };
    st.studio
        .turnaround(TurnaroundReq {
            prompt: body.prompt,
            directions: body.directions,
            size: body.size,
            colors: body.colors,
            palette: body.palette,
            seed: body.seed,
            style: body.style,
            era: body.era,
            shading: body.shading,
            color_space: body.color_space,
            dither_method: body.dither_method,
            outline: body.outline,
            outline_mode: body.outline_mode,
            outline_color: body.outline_color,
            image_bytes,
            strength: body.strength,
            keep_palette: body.keep_palette,
            raw_prompt: body.raw_prompt,
            custom_prompt: body.custom_prompt,
            negative_prompt: body.negative_prompt,
            original_resolution: body.original_resolution,
            anchor: body.anchor,
            stabilize: body.stabilize,
            key_tolerance: body.key_tolerance,
            erode_px: body.erode_px,
            non_humanoid: body.non_humanoid,
            source_asset_id: body.source_asset_id,
            iso_diagonals: body.iso_diagonals,
            mode: body.mode,
            video_size: body.video_size,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_list_downloads(State(st): State<AppState>, Query(q): Query<DownloadQuery>) -> Json<Value> {
    let dir = match q.comfy_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => d.to_string(),
        None => st.config.read().await.comfy.comfy_dir.clone(),
    };
    Json(json!({ "comfy_dir": dir, "items": st.downloads.list_catalog(&dir).await }))
}

async fn api_start_download(
    State(st): State<AppState>,
    Json(body): Json<DownloadStartIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let dir = match body.comfy_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => d.to_string(),
        None => st.config.read().await.comfy.comfy_dir.clone(),
    };
    let res = st
        .downloads
        .start_download(&body.id, &dir, body.url.as_deref())
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "detail": e.to_string() }))))?;
    Ok(Json(serde_json::to_value(res).unwrap_or_else(|_| json!({}))))
}

async fn api_cancel_download(
    State(st): State<AppState>,
    Json(body): Json<DownloadCancelIn>,
) -> Json<Value> {
    Json(json!({ "ok": st.downloads.cancel_download(&body.id).await }))
}

async fn api_edit(
    State(st): State<AppState>,
    Json(body): Json<EditIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let image_bytes = decode_b64(&body.image_b64)?;
    let mask_bytes = match &body.mask_b64 {
        Some(m) if !m.trim().is_empty() => Some(decode_b64(m)?),
        _ => None,
    };
    st.studio
        .edit_sprite(EditReq {
            image_bytes,
            instruction: body.instruction,
            strength: body.strength,
            size: body.size,
            colors: body.colors,
            palette: body.palette,
            seed: body.seed,
            keep_palette: body.keep_palette,
            blend_palette: body.blend_palette,
            raw_prompt: body.raw_prompt,
            custom_prompt: body.custom_prompt,
            mask_bytes,
            outline: body.outline,
            outline_mode: body.outline_mode,
            outline_color: body.outline_color,
            color_space: body.color_space,
            dither_method: body.dither_method,
            key_tolerance: body.key_tolerance,
            era: body.era,
            negative_prompt: body.negative_prompt,
            steps: body.steps,
            cfg: body.cfg,
            lora_strength: body.lora_strength,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_pixelate(
    State(st): State<AppState>,
    Json(body): Json<PixelateIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let image_bytes = decode_b64(&body.image_b64)?;
    st.studio
        .pixelate(PixelateReq {
            image_bytes,
            width: body.width,
            height: body.height,
            colors: body.colors,
            palette: body.palette,
            dither: body.dither,
            outline: body.outline,
            remove_bg: body.remove_bg,
            background: body.background,
            color_space: body.color_space,
            dither_method: body.dither_method,
            dither_strength: body.dither_strength,
            outline_mode: body.outline_mode,
            outline_color: body.outline_color,
            outline_corners: body.outline_corners,
            key_tolerance: body.key_tolerance,
            erode_px: body.erode_px,
            key_mode: body.key_mode,
            snap_mode: body.snap_mode,
            despeckle_strength: body.despeckle_strength,
            symmetry: body.symmetry,
            ai_mask_b64: body.ai_mask_b64,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_pixelate_upload(
    State(st): State<AppState>,
    mut mp: Multipart,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let mut image_bytes = Vec::new();
    let mut width = 64u32;
    let mut colors = 24usize;
    let mut palette = Some("auto".to_string());
    let mut remove_bg = false;

    while let Ok(Some(field)) = mp.next_field().await {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                image_bytes = field.bytes().await.unwrap_or_default().to_vec();
            }
            "width" => {
                if let Ok(t) = field.text().await {
                    width = t.parse().unwrap_or(64);
                }
            }
            "colors" => {
                if let Ok(t) = field.text().await {
                    colors = t.parse().unwrap_or(24);
                }
            }
            "palette" => {
                if let Ok(t) = field.text().await {
                    palette = Some(t);
                }
            }
            "remove_bg" => {
                if let Ok(t) = field.text().await {
                    remove_bg = matches!(t.as_str(), "1" | "true" | "on" | "yes");
                }
            }
            _ => {}
        }
    }
    if image_bytes.is_empty() {
        return Err((StatusCode::BAD_REQUEST, Json(json!({ "detail": "missing file field" }))));
    }
    st.studio
        .pixelate(PixelateReq {
            image_bytes,
            width,
            height: None,
            colors,
            palette,
            dither: false,
            outline: false,
            remove_bg,
            background: None,
            color_space: None,
            dither_method: None,
            dither_strength: 1.0,
            outline_mode: None,
            outline_color: None,
            outline_corners: false,
            key_tolerance: None,
            erode_px: None,
            key_mode: "smart".into(),
            snap_mode: "box".into(),
            despeckle_strength: 1,
            symmetry: "none".into(),
            ai_mask_b64: None,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_repalette(
    State(st): State<AppState>,
    Json(body): Json<RepaletteIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let image_bytes = decode_b64(&body.image_b64)?;
    let (png, pal) = st
        .studio
        .repalette(
            &image_bytes,
            body.palette.as_deref(),
            body.colors,
            body.color_space.as_deref(),
            body.dither_method.as_deref(),
            body.dither_strength,
        )
        .await
        .map_err(err500)?;
    Ok(Json(json!({
        "image_b64": base64::engine::general_purpose::STANDARD.encode(png),
        "palette": pal
    })))
}

async fn api_ben3_status(State(st): State<AppState>) -> Json<Value> {
    let cfg = st.config.read().await.clone();
    let data_dir = cfg.data_dir_path();
    let model_path = data_dir.join("models").join("ben3").join("ben3_model_fp16.onnx");
    let onnx_bytes = model_path.metadata().map(|m| m.len()).unwrap_or(0);
    let onnx_ready = model_path.is_file() && onnx_bytes > 10_000_000;
    let dl_state = st.downloads.get_state("ben3_onnx").await;
    let comfy_node = st.comfy.probe_ben3_node().await;
    Json(json!({
        "onnx_ready": onnx_ready,
        "onnx_bytes": onnx_bytes,
        "onnx_path": model_path.to_string_lossy(),
        "model_url": "/api/ben3/model",
        "download": dl_state,
        "comfy_node": comfy_node,
    }))
}

async fn api_ben3_download(State(st): State<AppState>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let data_dir = st.config.read().await.data_dir_path();
    st.downloads
        .start_download("ben3_onnx", &data_dir.to_string_lossy(), None)
        .await
        .map(|s| Json(json!(s)))
        .map_err(err500)
}

async fn api_ben3_model(
    State(st): State<AppState>,
    req: axum::http::Request<axum::body::Body>,
) -> Response {
    let data_dir = st.config.read().await.data_dir_path();
    let model_path = data_dir.join("models").join("ben3").join("ben3_model_fp16.onnx");
    if !model_path.is_file() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "BEN3 ONNX model not downloaded yet" })),
        )
            .into_response();
    }
    match tower_http::services::ServeFile::new(model_path).try_call(req).await {
        Ok(resp) => resp.into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": format!("Failed to serve BEN3 model: {e}") })),
        )
            .into_response(),
    }
}

async fn api_export(
    State(st): State<AppState>,
    Json(body): Json<ExportIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let mut frames = Vec::with_capacity(body.frames_b64.len());
    for f in &body.frames_b64 {
        frames.push(decode_b64(f)?);
    }
    st.studio
        .export_animation(ExportReq {
            frames,
            fps: body.fps,
            scale: body.scale,
            format: body.format,
            columns: body.columns,
            padding: body.padding,
            spacing: body.spacing,
            power_of_two: body.power_of_two,
            ping_pong: body.ping_pong,
            atlas_format: body.atlas_format,
            name: body.name,
            palette: body.palette,
            frame_durations: body.frame_durations,
            tags: body.tags,
            rpgmaker_poses: body.rpgmaker_poses,
            sync_dir: body.sync_dir,
        })
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_assets(State(st): State<AppState>, Query(q): Query<AssetsQuery>) -> Json<Value> {
    let limit = q.limit.unwrap_or(60).clamp(1, 200);
    let items = st.studio.list_assets(limit, q.kind.as_deref()).await;
    Json(json!({ "items": items }))
}

async fn api_get_asset(
    State(st): State<AppState>,
    AxumPath(aid): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    st.studio
        .get_asset(&aid)
        .await
        .map(Json)
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(json!({ "detail": "no such asset" }))))
}

async fn api_delete_asset(
    State(st): State<AppState>,
    AxumPath(aid): AxumPath<String>,
    Query(q): Query<VersionQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !st.studio.delete_asset(&aid, q.base_rev).await.map_err(err500)? {
        return Err((StatusCode::NOT_FOUND, Json(json!({ "detail": "no such asset" }))));
    }
    Ok(Json(json!({ "ok": true })))
}

async fn api_repack_asset(
    State(st): State<AppState>,
    AxumPath(aid): AxumPath<String>,
    Json(body): Json<crate::studio::RepackVideoReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    st.studio
        .repack_video_asset(&aid, body)
        .await
        .map(Json)
        .map_err(err500)
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ContinueSpinIn {
    pub seed: Option<u64>,
    pub base_rev: Option<u64>,
}

async fn api_continue_spin(
    State(st): State<AppState>,
    AxumPath(aid): AxumPath<String>,
    body: Option<Json<ContinueSpinIn>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let body = body.map(|b| b.0).unwrap_or_default();
    match body.base_rev {
        Some(rev) => st.studio.continue_turntable_spin_at(&aid, body.seed, Some(rev)).await,
        None => st.studio.continue_turntable_spin(&aid, body.seed).await,
    }.map(Json).map_err(err500)
}

async fn api_reprocess_asset(
    State(st): State<AppState>,
    AxumPath(aid): AxumPath<String>,
    Json(body): Json<crate::studio::ReprocessReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    st.studio
        .reprocess_asset(&aid, body)
        .await
        .map(Json)
        .map_err(err500)
}

#[derive(Deserialize)]
struct VersionQuery { base_rev: Option<u64> }

async fn api_activate_asset_version(
    State(st): State<AppState>,
    AxumPath((aid, v)): AxumPath<(String, u32)>,
    Query(q): Query<VersionQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    st.studio
        .activate_asset_version(&aid, v, q.base_rev)
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_delete_asset_version(
    State(st): State<AppState>,
    AxumPath((aid, v)): AxumPath<(String, u32)>,
    Query(q): Query<VersionQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    st.studio
        .delete_asset_version(&aid, v, q.base_rev)
        .await
        .map(Json)
        .map_err(err500)
}

async fn api_save_project(
    State(st): State<AppState>,
    ProjectJson(body): ProjectJson<ProjectIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let dir = st.config.read().await.projects_dir_path();
    let pid = body.id.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
        format!(
            "{}-{}",
            chrono::Local::now().format("%Y%m%d-%H%M%S"),
            &uuid::Uuid::new_v4().simple().to_string()[..4]
        )
    });
    let _ = crate::asset_paths::AssetId::parse(&pid).map_err(err500)?;
    let payload = json!({
        "id": pid,
        "name": body.name.unwrap_or_else(|| "untitled_rom".into()),
        "data": body.data,
        "saved": chrono::Utc::now().timestamp_millis() as f64 / 1000.0
    });
    let dest = dir.join(format!("{pid}.json"));
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        use std::io::Write;
        std::fs::create_dir_all(&dir)?;
        let encoded = serde_json::to_vec(&payload)?;
        let mut tmp = tempfile::Builder::new().prefix(".proj-").tempfile_in(&dir)?;
        tmp.write_all(&encoded)?;
        tmp.flush()?;
        tmp.as_file().sync_all()?;
        let path = tmp.into_temp_path();
        crate::studio::revision_io::durable_rename(&path, &dest, true)?;
        Ok(())
    })
    .await
    .map_err(|e| err500(e.into()))?
    .map_err(err500)?;
    Ok(Json(json!({ "ok": true, "id": pid })))
}

fn safe_pp64_slug(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        "project".into()
    } else {
        trimmed.to_string()
    }
}

async fn api_export_pp64(ProjectJson(body): ProjectJson<Value>) -> Result<Response, (StatusCode, Json<Value>)> {
    let slug = safe_pp64_slug(body.get("name").and_then(|v| v.as_str()).unwrap_or("project"));
    let bytes = tokio::task::spawn_blocking(move || crate::pp64::encode_pp64(&body))
        .await
        .map_err(|e| err500(e.into()))?
        .map_err(archive_upload::archive_error)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{slug}.pp64\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn api_list_projects(State(st): State<AppState>, Query(q): Query<ProjectsQuery>) -> Json<Value> {
    let limit = q.limit.unwrap_or(30).clamp(1, 200);
    let dir = st.config.read().await.projects_dir_path();
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(d) = serde_json::from_str::<Value>(&raw) {
                        let frames = d
                            .get("data")
                            .and_then(|x| x.get("frames"))
                            .and_then(|f| f.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        out.push(json!({
                            "id": d.get("id").and_then(|i| i.as_str()).unwrap_or("project"),
                            "name": d.get("name").and_then(|n| n.as_str()).unwrap_or(""),
                            "saved": d.get("saved").and_then(|s| s.as_f64()).unwrap_or(0.0),
                            "frames": frames
                        }));
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| {
        let sa = a.get("saved").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let sb = b.get("saved").and_then(|x| x.as_f64()).unwrap_or(0.0);
        sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
    });
    out.truncate(limit);
    Json(json!({ "items": out }))
}

async fn api_get_project(
    State(st): State<AppState>,
    AxumPath(pid): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if pid.contains("..") || pid.contains('/') || pid.contains('\\') {
        return Err((StatusCode::BAD_REQUEST, Json(json!({ "detail": "invalid project id" }))));
    }
    let dir = st.config.read().await.projects_dir_path();
    let p = dir.join(format!("{pid}.json"));
    let raw = std::fs::read_to_string(p)
        .map_err(|_| (StatusCode::NOT_FOUND, Json(json!({ "detail": "no such project" }))))?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| err500(e.into()))?;
    Ok(Json(v))
}

async fn api_sfx_presets(State(st): State<AppState>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let dir = st.config.read().await.data_dir_path().join("sfx");
    let saved = tokio::task::spawn_blocking(move || crate::sfx::list_saved(&dir))
        .await
        .map_err(|e| err500(e.into()))?;
    Ok(Json(json!({
        "presets": crate::sfx::preset_catalog_json(),
        "saved": saved,
    })))
}

#[derive(Debug, Deserialize)]
pub struct SfxGenerateIn {
    #[serde(flatten)]
    pub request: crate::sfx::SfxRequest,
    /// When set, also save each variant to data/sfx/<save_id>[-N].wav
    #[serde(default)]
    pub save_id: Option<String>,
}

/// Generate procedural SFX. Returns base64 WAVs so the Studio can play them
/// without a round-trip to disk.
async fn api_sfx_generate(
    State(st): State<AppState>,
    Json(body): Json<SfxGenerateIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let bad = |e: anyhow::Error| (StatusCode::BAD_REQUEST, Json(json!({ "detail": e.to_string() })));
    let variants_n = body.request.variants.unwrap_or(1).clamp(1, crate::sfx::MAX_VARIANTS) as usize;
    let save_ids = match body.save_id.as_deref() {
        Some(base) => Some(crate::sfx::validate_variant_ids(base, variants_n).map_err(bad)?),
        None => None,
    };
    let req = body.request.clone();
    let results = tokio::task::spawn_blocking(move || crate::sfx::generate(&req))
        .await
        .map_err(|e| err500(e.into()))?
        .map_err(bad)?;
    let dir = st.config.read().await.data_dir_path().join("sfx");
    let prompt_copy = body.request.prompt.clone();
    let items = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<Value>> {
        let mut items = Vec::with_capacity(results.len());
        for (i, r) in results.iter().enumerate() {
            let mut item = json!({
                "preset": r.preset,
                "modifiers": r.modifiers,
                "duration_s": r.duration_s,
                "params": r.params,
                "wav_b64": base64::engine::general_purpose::STANDARD.encode(&r.wav),
            });
            if let Some(ids) = &save_ids {
                item["saved"] = crate::sfx::save_sfx(&dir, &ids[i], r, prompt_copy.as_deref())?;
            }
            items.push(item);
        }
        Ok(items)
    })
    .await
    .map_err(|e| err500(e.into()))?
    .map_err(err500)?;
    Ok(Json(json!({ "items": items })))
}

async fn api_vfx_catalog(State(st): State<AppState>) -> Json<Value> {
    let dir = st.config.read().await.vfx_dir_path();
    Json(json!({
        "builtin": crate::vfx::builtin_catalog_json(),
        "custom": crate::vfx::list_custom_scripts(&dir),
    }))
}

async fn api_vfx_list_scripts(State(st): State<AppState>) -> Json<Value> {
    let dir = st.config.read().await.vfx_dir_path();
    Json(json!({ "items": crate::vfx::list_custom_scripts(&dir) }))
}

async fn api_vfx_get_script(
    State(st): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let dir = st.config.read().await.vfx_dir_path();
    crate::vfx::get_custom_script(&dir, &id)
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({ "detail": e.to_string() }))))
}

async fn api_vfx_save_script(
    State(st): State<AppState>,
    Json(body): Json<VfxScriptIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let dir = st.config.read().await.vfx_dir_path();
    crate::vfx::save_custom_script(&dir, &body.id, &body.code)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "detail": e.to_string() }))))
}

async fn api_vfx_delete_script(
    State(st): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let dir = st.config.read().await.vfx_dir_path();
    match crate::vfx::delete_custom_script(&dir, &id) {
        Ok(true) => Ok(Json(json!({ "ok": true, "id": id }))),
        Ok(false) => Err((StatusCode::NOT_FOUND, Json(json!({ "detail": "no such script" })))),
        Err(e) => Err((StatusCode::BAD_REQUEST, Json(json!({ "detail": e.to_string() })))),
    }
}

async fn api_vfx_save(
    State(st): State<AppState>,
    Json(body): Json<SaveVfxIn>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let req = crate::studio::SaveVfxReq {
        title: body.title,
        preset_id: body.preset_id,
        frames_b64: body.frames_b64,
        fps: body.fps,
        loop_fx: body.loop_fx,
        seed: body.seed,
        palette: body.palette,
        params: body.params,
        bake_on_asset_id: body.bake_on_asset_id,
    };
    st.studio
        .save_vfx_asset(req)
        .await
        .map(Json)
        .map_err(err500)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline;
    use axum::body::Body;
    use axum::http::Request;
    use image::{Rgba, RgbaImage};
    use tempfile::tempdir;
    use tower::ServiceExt;

    mod revision_http;
    mod directional_revisions;
    mod game_http;

    fn test_state(mode: ConnectionMode) -> (AppState, tempfile::TempDir) {
        let dir = tempdir().unwrap();
        let cfg_path = dir.path().join("polypix64.json");
        let mut cfg = AppConfig::default();
        cfg.comfy.mode = mode;
        cfg.data_dir = Some(dir.path().join("data").display().to_string());
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared.clone(), comfy.clone());
        let st = AppState {
            config: shared,
            config_path: cfg_path,
            comfy,
            studio,
            downloads: DownloadManager::new(),
            web_dir: None,
            game: Default::default(),
        };
        (st, dir)
    }

    async fn post_json(app: &Router, uri: &str, body: Value) -> (StatusCode, Value) {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let val: Value = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
        (status, val)
    }

    #[tokio::test]
    async fn gallery_routes_respect_stored_identity() {
        let (st, _temp) = test_state(ConnectionMode::Mock);
        let assets = st.config.read().await.assets_dir_path();
        let dir = assets.join("PaperFox");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("meta.json"), br#"{"id":"PaperFox"}"#).unwrap();
        std::fs::write(dir.join("source.png"), b"fixture").unwrap();
        std::fs::write(dir.join("Paper Fox (青).ase"), b"legacy").unwrap();
        let app = build_router(st);
        let get = |path| app.clone().oneshot(Request::builder().uri(path).body(Body::empty()).unwrap());
        assert_eq!(get("/files/PaperFox/source.png").await.unwrap().status(), StatusCode::OK);
        let historical = get("/files/PaperFox/Paper%20Fox%20(%E9%9D%92).ase").await.unwrap();
        assert_eq!(historical.status(), StatusCode::OK);
        assert_eq!(axum::body::to_bytes(historical.into_body(), 32).await.unwrap().as_ref(), b"legacy");
        if !assets.join("paperfox").exists() { std::fs::rename(dir, assets.join("paperfox")).unwrap(); }
        assert_eq!(get("/files/paperfox/source.png").await.unwrap().status(), StatusCode::NOT_FOUND);
        let (status, _) = post_json(&app, "/api/assets/paperfox/versions/1/activate", json!({})).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn sfx_routes_generate_and_save() {
        let (st, _temp) = test_state(ConnectionMode::Mock);
        let sfx_dir = st.config.read().await.data_dir_path().join("sfx");
        let app = build_router(st);
        let (status, val) = post_json(
            &app,
            "/api/sfx/generate",
            json!({ "prompt": "deep explosion", "seed": 3, "variants": 2, "save_id": "boom" }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let items = val["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["preset"], "explosion");
        let wav = base64::engine::general_purpose::STANDARD
            .decode(items[0]["wav_b64"].as_str().unwrap())
            .unwrap();
        assert_eq!(&wav[0..4], b"RIFF");
        assert!(sfx_dir.join("boom-1.wav").exists() && sfx_dir.join("boom-2.json").exists());
        let (status, _) = post_json(&app, "/api/sfx/generate", json!({ "preset": "nope" })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let max64 = "a".repeat(64);
        let (status, _) = post_json(
            &app,
            "/api/sfx/generate",
            json!({ "preset": "coin", "variants": 2, "save_id": max64 }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(!sfx_dir.join(format!("{max64}-1.wav")).exists());
        let resp = app
            .clone()
            .oneshot(Request::builder().uri("/api/sfx/presets").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let val: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(val["presets"].as_array().unwrap().len(), crate::sfx::PRESETS.len());
        assert_eq!(val["saved"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn full_mock_api_routes_work() {
        let (st, _dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);

        // Generate 2 variants
        let (sc, gen) = post_json(&app, "/api/generate", json!({"prompt": "blue wizard", "size": 32, "count": 2})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(gen["variants"].as_array().unwrap().len(), 2);
        let aid = gen["id"].as_str().unwrap().to_string();

        // Sample base64 PNG
        let img = RgbaImage::from_pixel(16, 16, Rgba([60, 120, 220, 255]));
        let b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&img).unwrap());

        // Edit
        let (sc, ed) = post_json(&app, "/api/edit", json!({"image_b64": b64, "instruction": "red cloak", "size": 32})).await;
        assert_eq!(sc, StatusCode::OK);
        assert!(ed["url"].as_str().unwrap().contains("/files/"));

        // Animate
        let (sc, anim) = post_json(&app, "/api/animate", json!({"prompt": "knight", "motion": "slash", "frames": 6, "size": 32, "original_resolution": true, "impact": true, "anchor": "auto", "keep_palette": true, "image_b64": b64})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(anim["frame_urls"].as_array().unwrap().len(), 6);
        assert_eq!(anim["original_resolution"], true);
        assert_eq!(anim["frame_durations"].as_array().unwrap().len(), 6);

        // Animate Video + Turnaround original_resolution + Prompt Preview
        let (sc, vid) = post_json(&app, "/api/animate-video", json!({"prompt": "knight", "motion": "jump", "frames": 4, "video_size": 256, "original_resolution": true})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(vid["original_resolution"], true);

        let (sc, turn) = post_json(&app, "/api/turnaround", json!({"prompt": "knight", "directions": 4, "original_resolution": true})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(turn["original_resolution"], true);

        let (sc, prev) = post_json(&app, "/api/prompt/preview", json!({"kind": "sheet", "prompt": "a ghost", "motion": "fly", "impact": true, "anchor": "auto"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert!(prev["prompt"].as_str().unwrap().contains("floating cleanly"));
        assert!(!prev["prompt"].as_str().unwrap().contains("feet aligned"));

        // Tileset
        let (sc, tile) = post_json(&app, "/api/tileset", json!({"prompt": "stone floor", "size": 32, "mode": "mirror"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(tile["seam"]["total"], 0.0);

        // Pixelate + Repalette + Export
        let (sc, px) = post_json(&app, "/api/pixelate", json!({"image_b64": b64, "width": 16, "palette": "pico8"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(px["width"], 16);

        let (sc, rp) = post_json(&app, "/api/repalette", json!({"image_b64": b64, "palette": "gameboy"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert!(!rp["image_b64"].as_str().unwrap().is_empty());

        let (sc, ex) = post_json(&app, "/api/export", json!({"frames_b64": [b64, b64], "format": "all", "name": "hero"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert!(ex["ase_url"].as_str().unwrap().ends_with("hero.ase"));
        assert!(ex["zip_url"].as_str().unwrap().ends_with("bundle.zip"));

        // Assets list & get
        let r_list = app
            .clone()
            .oneshot(Request::builder().uri("/api/assets").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r_list.status(), StatusCode::OK);
        let list_val: Value = serde_json::from_slice(&axum::body::to_bytes(r_list.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert!(list_val["items"].as_array().unwrap().len() >= 5);

        let r_get = app
            .oneshot(Request::builder().uri(format!("/api/assets/{aid}")).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r_get.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn pp64_http_export_import_roundtrip() {
        let (st, _dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);
        let b64 = base64::engine::general_purpose::STANDARD;
        let mut px = vec![0u8; 4 * 4 * 4];
        px[0..4].copy_from_slice(&[20, 200, 90, 255]);

        let proj = json!({
            "format": "polypix64-project",
            "version": 1,
            "name": "dungeon_hero",
            "width": 4,
            "height": 4,
            "fps": 10,
            "palette": ["#14c85a"],
            "tags": [{ "name": "run", "from": 0, "to": 0, "direction": "forward" }],
            "frames": [{
                "duration_ms": 150,
                "layers": [{ "name": "Base", "visible": true, "opacity": 1.0, "pixels": b64.encode(&px) }]
            }]
        });

        let exp_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/projects/export-pp64")
                    .header("content-type", "application/json")
                    .body(Body::from(proj.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(exp_resp.status(), StatusCode::OK);
        let archive = axum::body::to_bytes(exp_resp.into_body(), usize::MAX).await.unwrap();
        assert!(!archive.is_empty());

        let imp_val = import_archive(app, &archive).await;
        assert_eq!(imp_val["data"]["name"], "dungeon_hero");
        assert_eq!(imp_val["data"]["frames"][0]["duration_ms"], 150);
        assert_eq!(imp_val["data"]["tags"][0]["name"], "run");
    }

    fn archive_request(archive: &[u8], field: &str) -> Request<Body> {
        let boundary = "----pp64boundary";
        let mut mp_body = Vec::new();
        mp_body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"dungeon_hero.pp64\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        mp_body.extend_from_slice(archive);
        mp_body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        Request::post("/api/projects/import-pp64")
            .header("content-type", format!("multipart/form-data; boundary={boundary}"))
            .body(Body::from(mp_body))
            .unwrap()
    }

    async fn import_archive(app: Router, archive: &[u8]) -> Value {
        let imp_resp = app.oneshot(archive_request(archive, "file")).await.unwrap();
        assert_eq!(imp_resp.status(), StatusCode::OK);
        let imp_bytes = axum::body::to_bytes(imp_resp.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&imp_bytes).unwrap()
    }

    mod project_upload;

    #[tokio::test]
    async fn settings_wizard_managed_patch_persists_and_probes_dir() {
        let (st, dir) = test_state(ConnectionMode::External);
        let comfy_dir = dir.path().join("ComfyUI");
        std::fs::create_dir_all(comfy_dir.join("models/diffusion_models")).unwrap();
        std::fs::create_dir_all(comfy_dir.join("models/text_encoders")).unwrap();
        std::fs::create_dir_all(comfy_dir.join("models/vae")).unwrap();
        std::fs::write(comfy_dir.join("models/diffusion_models/z_image_turbo_fp8_e4m3fn.safetensors"), b"x").unwrap();
        std::fs::write(comfy_dir.join("models/text_encoders/qwen_3_4b_fp8_mixed.safetensors"), b"x").unwrap();
        std::fs::write(comfy_dir.join("models/vae/ae.safetensors"), b"x").unwrap();

        let app = build_router(st);

        let patch = json!({
            "comfy": {
                "mode": "managed",
                "url": "http://127.0.0.1:8199",
                "comfy_dir": comfy_dir.to_string_lossy(),
                "python_path": "E:\\ComfyUI\\venv\\Scripts\\python.exe",
                "extra_args": ["--lowvram"],
                "auto_start": true,
                "configured": true
            }
        });
        let save_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/settings")
                    .header("content-type", "application/json")
                    .body(Body::from(patch.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_resp.status(), StatusCode::OK);
        let save_val: Value = serde_json::from_slice(&axum::body::to_bytes(save_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(save_val["provider"], "managed");
        assert_eq!(save_val["comfy"]["mode"], "managed");
        assert_eq!(save_val["comfy"]["auto_start"], true);

        let probe_uri = format!(
            "/api/comfy/models?url=http://127.0.0.1:1&comfy_dir={}",
            comfy_dir.to_string_lossy()
        );
        let probe_resp = app
            .oneshot(Request::builder().uri(&probe_uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(probe_resp.status(), StatusCode::OK);
        let probe_val: Value = serde_json::from_slice(&axum::body::to_bytes(probe_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(probe_val["source"], "disk_scan");
        assert_eq!(probe_val["diffusion_models"][0], "z_image_turbo_fp8_e4m3fn.safetensors");
    }

    #[tokio::test]
    async fn reprocess_and_versioning_roundtrip_all_kinds() {
        let (st, _dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);

        // 1. Sprite: generate 64 -> reprocess 32 bayer4 pico8 -> activate v1 -> delete v2 -> delete v1 fails
        let (sc, gen) = post_json(&app, "/api/generate", json!({"prompt": "knight", "size": 64})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(gen["can_reprocess"], true);
        let sid = gen["id"].as_str().unwrap().to_string();

        let (sc, s_v2) = post_json(&app, &format!("/api/assets/{sid}/reprocess"), json!({"size": 32, "dither": true, "dither_method": "bayer4", "palette": "pico8"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(s_v2["width"], 32);
        assert_eq!(s_v2["height"], 32);
        assert_eq!(s_v2["active_version"], 2);
        assert_eq!(s_v2["versions"].as_array().unwrap().len(), 2);
        assert_eq!(s_v2["rev"], 2);
        assert!(s_v2["url"].as_str().unwrap().contains("?v=2"));

        let (sc, s_v1) = post_json(&app, &format!("/api/assets/{sid}/versions/1/activate"), json!({})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(s_v1["width"], 64);
        assert_eq!(s_v1["active_version"], 1);
        assert_eq!(s_v1["rev"], 3);

        let del_v2 = app
            .clone()
            .oneshot(Request::builder().method("DELETE").uri(format!("/api/assets/{sid}/versions/2")).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(del_v2.status(), StatusCode::OK);
        let del_v2_val: Value = serde_json::from_slice(&axum::body::to_bytes(del_v2.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(del_v2_val["versions"].as_array().unwrap().len(), 1);

        let del_v1 = app
            .clone()
            .oneshot(Request::builder().method("DELETE").uri(format!("/api/assets/{sid}/versions/1")).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_ne!(del_v1.status(), StatusCode::OK);

        // 2. Tile + Autotile + Biome
        let (sc, tile) = post_json(&app, "/api/tileset", json!({"prompt": "brick wall", "size": 32})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(tile["can_reprocess"], true);
        let tid = tile["id"].as_str().unwrap().to_string();
        let (sc, tile_v2) = post_json(&app, &format!("/api/assets/{tid}/reprocess"), json!({"size": 16, "mode": "blend"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(tile_v2["width"], 16);
        assert_eq!(tile_v2["versions"].as_array().unwrap().len(), 2);

        let (sc, auto) = post_json(&app, "/api/autotile", json!({"prompt": "grass", "size": 32, "layout": "16"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(auto["can_reprocess"], true);
        let auid = auto["id"].as_str().unwrap().to_string();
        let (sc, auto_v2) = post_json(&app, &format!("/api/assets/{auid}/reprocess"), json!({"size": 16, "layout": "47", "edge_style": "raised_ledge"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(auto_v2["tile_count"], 47);
        assert_eq!(auto_v2["edge_style"], "raised_ledge");
        assert_eq!(auto_v2["versions"].as_array().unwrap().len(), 2);

        let (sc, biome) = post_json(&app, "/api/tiles/biome", json!({"prompt": "meadow", "size": 32, "layout": "16", "variants": 1, "props": 2})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(biome["can_reprocess"], true);
        let bid = biome["id"].as_str().unwrap().to_string();
        let (sc, biome_v2) = post_json(&app, &format!("/api/assets/{bid}/reprocess"), json!({"size": 16, "layout": "47", "edge_style": "raised_ledge"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(biome_v2["layout"], "47");
        assert_eq!(biome_v2["tile_count"], 1 + 1 + 47 + 2);
        assert_eq!(biome_v2["versions"].as_array().unwrap().len(), 2);

        // 3. Edit + Pixelate
        let img = RgbaImage::from_pixel(16, 16, Rgba([60, 120, 220, 255]));
        let b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&img).unwrap());

        let (sc, ed) = post_json(&app, "/api/edit", json!({"image_b64": b64, "instruction": "red hat", "size": 32})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(ed["can_reprocess"], true);
        let eid = ed["id"].as_str().unwrap().to_string();
        let (sc, ed_v2) = post_json(&app, &format!("/api/assets/{eid}/reprocess"), json!({"colors": 8, "palette": "pico8", "dither_method": "bayer4"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(ed_v2["versions"].as_array().unwrap().len(), 2);

        let (sc, px) = post_json(&app, "/api/pixelate", json!({"image_b64": b64, "width": 32, "palette": "pico8"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(px["can_reprocess"], true);
        let pid = px["id"].as_str().unwrap().to_string();
        let (sc, px_v2) = post_json(&app, &format!("/api/assets/{pid}/reprocess"), json!({"size": 16, "dither": true, "dither_method": "bayer4", "palette": "gameboy"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(px_v2["width"], 16);
        assert_eq!(px_v2["versions"].as_array().unwrap().len(), 2);

        // 4. Animation (Sheet) + Animation (Video via /reprocess & /repack) + Turnaround
        let (sc, sheet) = post_json(&app, "/api/animate", json!({"prompt": "knight", "motion": "walk", "frames": 6, "size": 32})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(sheet["can_reprocess"], true);
        let shid = sheet["id"].as_str().unwrap().to_string();
        let (sc, sh_v2) = post_json(&app, &format!("/api/assets/{shid}/reprocess"), json!({"size": 48, "fps": 16, "dither_method": "bayer4"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(sh_v2["size"], 48);
        assert_eq!(sh_v2["fps"], 16);
        assert_eq!(sh_v2["versions"].as_array().unwrap().len(), 2);

        let (sc, vid) = post_json(&app, "/api/animate-video", json!({"prompt": "knight", "motion": "jump", "frames": 4, "size": 32, "video_size": 256})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(vid["can_reprocess"], true);
        let vid_id = vid["id"].as_str().unwrap().to_string();
        let (sc, vid_v2) = post_json(&app, &format!("/api/assets/{vid_id}/reprocess"), json!({"frames": 8, "size": 48, "palette": "pico8", "dither_method": "bayer4"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(vid_v2["frames"], 8);
        assert_eq!(vid_v2["size"], 48);
        assert_eq!(vid_v2["dither_method"], "bayer4");
        assert_eq!(vid_v2["versions"].as_array().unwrap().len(), 2);
        let (sc, vid_v1) = post_json(&app, &format!("/api/assets/{vid_id}/versions/1/activate"), json!({})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(vid_v1["frames"], 4);
        assert_eq!(vid_v1["size"], 32);

        let (sc, turn) = post_json(&app, "/api/turnaround", json!({"prompt": "knight", "directions": 4, "size": 32})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(turn["can_reprocess"], true);
        let trid = turn["id"].as_str().unwrap().to_string();
        let (sc, tr_v2) = post_json(&app, &format!("/api/assets/{trid}/reprocess"), json!({"size": 48, "palette": "pico8"})).await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(tr_v2["size"], 48);
        assert_eq!(tr_v2["versions"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn enhance_motion_and_multi_take_animate_work() {
        let (st, _dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);

        let (sc, enh) = post_json(
            &app,
            "/api/prompt/enhance-motion",
            json!({
                "prompt": "silver knight",
                "motion": "walk",
                "style": "character",
                "view": "side",
                "loop": true
            }),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        let m = enh["motion"].as_str().unwrap();
        assert!(m.len() > 40);
        assert!(m.contains("walking cycle"));
        assert!(m.contains("seamless loop"));

        let (sc, sheet_multi) = post_json(
            &app,
            "/api/animate",
            json!({"prompt": "silver knight", "motion": "walk", "frames": 4, "size": 32, "count": 2, "seed": 42}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        let vars = sheet_multi["variants"].as_array().unwrap();
        assert_eq!(vars.len(), 2);
        assert_ne!(vars[0]["id"], vars[1]["id"]);
        assert_eq!(vars[0]["seed"], 42);
        assert_eq!(vars[1]["seed"], 43);

        let (sc, vid_multi) = post_json(
            &app,
            "/api/animate-video",
            json!({
                "prompt": "silver knight",
                "motion": "walk",
                "frames": 6,
                "size": 32,
                "video_size": 256,
                "count": 2,
                "loop": true,
                "loop_lock": true,
                "seed": 100
            }),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        let vvars = vid_multi["variants"].as_array().unwrap();
        assert_eq!(vvars.len(), 2);
        assert_ne!(vvars[0]["id"], vvars[1]["id"]);
        assert_eq!(vvars[0]["seed"], 100);
        assert_eq!(vvars[1]["seed"], 101);
        assert!(vvars[0].get("loop_lock").is_some());
    }

    #[tokio::test]
    async fn v140_directional_pack_antiboiling_and_rpgmaker_work() {
        let (st, _dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);

        let (sc, pack) = post_json(
            &app,
            "/api/animate-pack",
            json!({
                "prompt": "armored bear",
                "motion": "walk",
                "directions": 4,
                "frames_per_dir": 4,
                "size": 32,
                "use_video": false,
                "non_humanoid": true,
                "anti_boil": 0.35,
                "seed": 77
            }),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(pack["directional_pack"], true);
        assert_eq!(pack["non_humanoid"], true);
        assert_eq!(pack["frames"], 16);
        let tags = pack["tags"].as_array().unwrap();
        assert_eq!(tags.len(), 4);
        assert_eq!(tags[0]["name"], "south");
        assert_eq!(tags[3]["name"], "west");

        let (sc, anim) = post_json(
            &app,
            "/api/animate",
            json!({"prompt": "knight", "motion": "walk", "frames": 4, "size": 32}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        let aid = anim["id"].as_str().unwrap();
        let (sc, repro) = post_json(
            &app,
            &format!("/api/assets/{aid}/reprocess"),
            json!({"anti_boil": 0.5}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(repro["anti_boil"], 0.5);

        let img = RgbaImage::from_pixel(32, 32, Rgba([80, 140, 220, 255]));
        let b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&img).unwrap());
        let (sc, exp_mv) = post_json(
            &app,
            "/api/export",
            json!({
                "frames_b64": [b64, b64, b64, b64],
                "format": "rpgmaker_mv",
                "name": "hero"
            }),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert!(exp_mv["rpgmaker_url"].as_str().unwrap().ends_with("rpgmaker.png"));

        let (sc, exp_vx) = post_json(
            &app,
            "/api/export",
            json!({
                "frames_b64": [b64, b64, b64, b64],
                "format": "rpgmaker_vxace",
                "name": "hero"
            }),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert!(exp_vx["rpgmaker_url"].as_str().unwrap().ends_with("rpgmaker.png"));
    }

    #[tokio::test]
    async fn reprocess_custom_key_color_and_antiboiling_work() {
        let (st, dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);

        let (sc, gen) = post_json(
            &app,
            "/api/generate",
            json!({"prompt": "knight", "style": "character", "size": 32}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        let sid = gen["id"].as_str().unwrap();

        let (sc, rep_key) = post_json(
            &app,
            &format!("/api/assets/{sid}/reprocess"),
            json!({"key_color": "#00ff00", "key_mode": "global", "key_tolerance": 40}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(rep_key["key_color"], "#00ff00");
        assert_eq!(rep_key["key_mode"], "global");

        let (sc, rep_auto) = post_json(
            &app,
            &format!("/api/assets/{sid}/reprocess"),
            json!({"key_color": "auto"}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(rep_auto["key_color"], "auto");

        // Verify anti_boil locks minor shimmer across aligned frames on reprocess
        let (sc, anim) = post_json(
            &app,
            "/api/animate",
            json!({"prompt": "knight", "motion": "walk", "frames": 4, "size": 32}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        let aid = anim["id"].as_str().unwrap();
        let (sc, repro0) = post_json(
            &app,
            &format!("/api/assets/{aid}/reprocess"),
            json!({"anti_boil": 0.0}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(repro0["anti_boil"], 0.0);

        let (sc, repro_hi) = post_json(
            &app,
            &format!("/api/assets/{aid}/reprocess"),
            json!({"anti_boil": 0.4}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert!((repro_hi["anti_boil"].as_f64().unwrap() - 0.4).abs() < 0.001);
        assert!(repro_hi["sheet_url"].as_str().unwrap().contains(&format!("/files/{aid}/sheet.png")));
        let _ = dir;
    }

    #[tokio::test]
    async fn export_encoded_animation_retains_authored_durations() {
        let (st, dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);
        let colors = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]];
        let inputs: Vec<_> = colors.iter().map(|rgba| {
            let im = RgbaImage::from_pixel(4, 4, Rgba(*rgba));
            base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&im).unwrap())
        }).collect();
        for ping_pong in [false, true] {
            let (status, rec) = post_json(&app, "/api/export", json!({
                "frames_b64": inputs, "frame_durations": [60, 180, 360], "fps": 10,
                "scale": 1, "format": "all", "ping_pong": ping_pong,
            })).await;
            assert_eq!(status, StatusCode::OK, "{rec}");
            let base = dir.path().join("data/assets").join(rec["id"].as_str().unwrap());
            let expected = if ping_pong { vec![(60, 0), (180, 1), (360, 2), (180, 1)] }
                           else { vec![(60, 0), (180, 1), (360, 2)] };
            for name in ["anim.gif", "anim.apng", "anim.webp"] {
                let actual: Vec<_> = decoded_animation(&base, name).into_iter().map(|(ms, pix)| {
                    (ms, colors.iter().position(|col| *col == pix).unwrap())
                }).collect();
                assert_eq!(actual, expected, "{name}, ping_pong={ping_pong}");
            }
        }
    }

    fn decoded_animation(base: &std::path::Path, name: &str) -> Vec<(u32, [u8; 4])> {
        use image::AnimationDecoder;
        use std::io::Cursor;
        let file = Cursor::new(std::fs::read(base.join(name)).unwrap());
        let frames = match name {
            "anim.gif" => image::codecs::gif::GifDecoder::new(file).unwrap().into_frames(),
            "anim.apng" => image::codecs::png::PngDecoder::new(file).unwrap().apng().unwrap().into_frames(),
            "anim.webp" => image::codecs::webp::WebPDecoder::new(file).unwrap().into_frames(),
            _ => panic!("unknown test format {name}"),
        };
        frames.map(|f| {
            let f = f.unwrap();
            let (n, d) = f.delay().numer_denom_ms();
            assert_eq!(n % d, 0, "expected whole milliseconds in {name}");
            (n / d, f.buffer().get_pixel(0, 0).0)
        }).collect()
    }

    #[tokio::test]
    async fn export_mixed_delays_obey_floor_and_legacy_gif_fps() {
        let (st, dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);
        let img = RgbaImage::from_pixel(2, 2, Rgba([22, 80, 255, 255]));
        let b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&img).unwrap());
        // Zero and omitted entries inherit FPS. An authored 66 ms and the 15 fps
        // fallback are equal in milliseconds but historically distinct in GIF.
        for (fps, authored, ms, gif_ms) in [
            (100, [0, 7], [20, 20, 20], [20, 20, 20]),
            (15, [0, 66], [66, 66, 66], [60, 70, 60]),
        ] {
            let (status, rec) = post_json(&app, "/api/export", json!({
                "frames_b64": [b64, b64, b64], "frame_durations": authored, "fps": fps,
                "scale": 1, "format": "all", "ping_pong": true,
            })).await;
            assert_eq!(status, StatusCode::OK, "{rec}");
            let base = dir.path().join("data/assets").join(rec["id"].as_str().unwrap());
            let atlas: Value = serde_json::from_slice(&std::fs::read(base.join("atlas.json")).unwrap()).unwrap();
            let atlas_ms: Vec<_> = atlas["frames"].as_array().unwrap().iter().map(|f| f["duration"].as_u64().unwrap() as u32).collect();
            assert_eq!(atlas_ms, ms, "atlas at {fps} fps");
            let ase = std::fs::read(base.join("sprite.ase")).unwrap();
            let mut p = 128; // frame size and duration fields in each Aseprite frame header
            let mut ase_ms = Vec::new();
            while p < ase.len() {
                ase_ms.push(u32::from(u16::from_le_bytes(ase[p + 8..p + 10].try_into().unwrap())));
                p += u32::from_le_bytes(ase[p..p + 4].try_into().unwrap()) as usize;
            }
            assert_eq!(ase_ms, ms, "Aseprite at {fps} fps");
            for (file, [a, b, c]) in [("anim.gif", gif_ms), ("anim.webp", ms), ("anim.apng", ms)] {
                let actual: Vec<_> = decoded_animation(&base, file).into_iter().map(|(ms, _)| ms).collect();
                assert_eq!(actual, [a, b, c, b], "{file} at {fps} fps");
            }
        }
    }

    #[tokio::test]
    async fn export_unicode_title_keeps_portable_names_and_gallery_links() {
        let (st, dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);
        let img = RgbaImage::from_pixel(4, 4, Rgba([22, 80, 255, 255]));
        let b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&img).unwrap());
        let title = "月の Knight 💫";
        for kind in ["phaser", "unity"] {
            let sync = dir.path().join(format!("game-{kind}"));
            let (sc, rec) = post_json(&app, "/api/export", json!({
                "frames_b64": [b64], "format": "all", "name": title, "atlas_format": kind,
                "sync_dir": sync, "palette": ["#1650ff"],
            })).await;
            assert_eq!(sc, StatusCode::OK, "{rec}");
            assert_eq!(rec["title"], title);
            let root = dir.path().join("data/assets").join(rec["id"].as_str().unwrap());
            let mut zip = zip::ZipArchive::new(std::fs::File::open(root.join("bundle.zip")).unwrap()).unwrap();
            for (key, ext) in [("ase_url", ".ase"), ("godot_url", ".tres")] {
                let url = rec[key].as_str().unwrap();
                let leaf = url.rsplit('/').next().unwrap();
                assert!(leaf.ends_with(ext));
                assert!(leaf.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)), "non-portable file: {leaf}");
                let reply = app.clone().oneshot(Request::get(url).body(Body::empty()).unwrap()).await.unwrap();
                assert_eq!(reply.status(), StatusCode::OK, "{url}");
                let served = axum::body::to_bytes(reply.into_body(), 64 * 1024).await.unwrap();
                let mut packed = Vec::new();
                std::io::Read::read_to_end(&mut zip.by_name(leaf).unwrap(), &mut packed).unwrap();
                assert_eq!(served.as_ref(), packed);
                assert_eq!(served.as_ref(), std::fs::read(root.join(leaf)).unwrap());
                if ext == ".tres" {
                    assert!(std::str::from_utf8(&served).unwrap().contains(&format!("\"name\": &\"{title}\"")));
                }
            }
            let sync_atlas = rec["synced_files"].as_array().unwrap().iter()
                .filter_map(Value::as_str).find(|f| f.ends_with("_atlas.json")).unwrap();
            let synced: Value = serde_json::from_slice(&std::fs::read(sync_atlas).unwrap()).unwrap();
            for atlas in [&rec["atlas"], &synced] {
                if kind == "phaser" {
                    assert!(atlas["frames"].get(format!("{title}_00.png")).is_some());
                } else {
                    assert_eq!(atlas["name"], title);
                    assert_eq!(atlas["sprites"][0]["name"], format!("{title}_00"));
                }
            }
            let mut palette = String::new();
            std::io::Read::read_to_string(&mut zip.by_name("palette.gpl").unwrap(), &mut palette).unwrap();
            assert!(palette.lines().any(|line| line == format!("Name: {title}")));
        }
    }

    #[tokio::test]
    async fn synced_atlas_references_actual_texture_without_changing_bundle() {
        use std::io::Read;
        let (st, dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);
        let img = RgbaImage::from_pixel(4, 4, Rgba([22, 80, 255, 255]));
        let b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&img).unwrap());
        for (kind, ptr) in [("phaser", "/meta/image"), ("unity", "/image"), ("godot", "/texture"), ("generic", "/image")] {
            let sync = dir.path().join(format!("game-{kind}"));
            let (sc, rec) = post_json(&app, "/api/export", json!({
                "name":"hero", "frames_b64":[b64], "format":"all", "scale":1,
                "sync_dir":sync, "atlas_format":kind,
            })).await;
            assert_eq!(sc, StatusCode::OK, "{rec}");
            let disk: Value = serde_json::from_slice(&std::fs::read(sync.join("hero_atlas.json")).unwrap()).unwrap();
            let texture = disk.pointer(ptr).unwrap().as_str().unwrap();
            assert_eq!(texture, "hero_sheet.png", "wrong synced texture for {kind}");
            assert_eq!(pipeline::decode(&std::fs::read(sync.join(texture)).unwrap()).unwrap().get_pixel(0, 0), img.get_pixel(0, 0));
            let bundle = dir.path().join("data/assets").join(rec["id"].as_str().unwrap()).join("bundle.zip");
            let mut zip = zip::ZipArchive::new(std::fs::File::open(bundle).unwrap()).unwrap();
            let mut bytes = Vec::new(); zip.by_name("atlas.json").unwrap().read_to_end(&mut bytes).unwrap();
            let packed: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(packed.pointer(ptr).unwrap(), "sheet.png");
            assert!(zip.by_name("sheet.png").is_ok());
            let tres = std::fs::read_to_string(sync.join("hero.tres")).unwrap();
            assert!(tres.contains("hero_sheet.png"));
        }
    }

    #[tokio::test]
    async fn live_sync_reuses_a_unicode_titles_own_legacy_atlas() {
        let (st, dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);
        let game = dir.path().join("game");
        std::fs::create_dir(&game).unwrap();
        // v1.7.1 mapped either of these titles to `_`; only the first owns these paths.
        let legacy = game.join("__atlas.json");
        std::fs::write(&legacy, json!({"frames": {"月_00.png": {}}, "meta": {"image": "sheet.png"}}).to_string()).unwrap();
        let img = RgbaImage::from_pixel(2, 2, Rgba([20, 80, 160, 255]));
        let b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&img).unwrap());
        for title in ["月", "雨"] {
            let (sc, rec) = post_json(&app, "/api/export", json!({
                "frames_b64": [b64], "format": "godot", "name": title,
                "atlas_format": "generic", "sync_dir": game,
            })).await;
            assert_eq!(sc, StatusCode::OK, "{rec}");
            let atlas: Value = serde_json::from_slice(&std::fs::read(&legacy).unwrap()).unwrap();
            assert_eq!(atlas["name"], "月");
            assert_eq!(atlas["image"], "__sheet.png");
            let written = rec["synced_files"].as_array().unwrap();
            assert_eq!(written.iter().filter_map(Value::as_str).any(|f| std::path::Path::new(f) == legacy), title == "月");
        }
        assert!(std::fs::read_to_string(game.join("_.tres")).unwrap().contains("res://__sheet.png"));
    }

    #[tokio::test]
    async fn live_sync_never_replaces_a_different_titles_dotted_alias() {
        let (st, dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);
        let game = dir.path().join("game");
        let img = RgbaImage::from_pixel(2, 2, Rgba([20, 80, 160, 255]));
        let b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&img).unwrap());
        let request = |title| json!({"frames_b64": [b64], "name": title, "format": "godot", "sync_dir": game});
        let (status, _) = post_json(&app, "/api/export", request("walk.v2")).await;
        assert_eq!(status, StatusCode::OK);
        let old_atlas = game.join("walk_v2_atlas.json");
        let before = std::fs::read(&old_atlas).unwrap();
        let (status, error) = post_json(&app, "/api/export", request("walk_v2")).await;
        assert!(!status.is_success(), "{error}");
        assert_eq!(std::fs::read(old_atlas).unwrap(), before);
    }

    #[tokio::test]
    async fn export_live_sync_writes_to_target_dir() {
        let (st, _dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);
        let sync_tmp = tempfile::tempdir().unwrap();

        let img = RgbaImage::from_pixel(16, 16, Rgba([40, 180, 90, 255]));
        let b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&img).unwrap());

        let (sc, res) = post_json(
            &app,
            "/api/export",
            json!({
                "frames_b64": [b64, b64],
                "format": "godot",
                "name": "slime_hero",
                "sync_dir": sync_tmp.path().display().to_string()
            }),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert!(sync_tmp.path().join("slime_hero_sheet.png").exists());
        assert!(sync_tmp.path().join("slime_hero_atlas.json").exists());
        assert!(sync_tmp.path().join("slime_hero.tres").exists());
        let tres = std::fs::read_to_string(sync_tmp.path().join("slime_hero.tres")).unwrap();
        assert!(tres.contains("slime_hero_sheet.png"));
        assert_eq!(res["synced_files"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn ben3_status_and_ai_mask_reprocess_work() {
        let (st, dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/ben3/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let sc = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let st_res: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(st_res["onnx_ready"], false);
        assert_eq!(st_res["model_url"], "/api/ben3/model");

        let (sc, gen) = post_json(
            &app,
            "/api/generate",
            json!({"prompt": "knight", "style": "character", "size": 32}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        let sid = gen["id"].as_str().unwrap();

        let mut mask = RgbaImage::from_pixel(32, 32, Rgba([0, 0, 0, 255]));
        for y in 8..24 {
            for x in 8..24 {
                mask.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let mask_b64 = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&mask).unwrap());
        let (sc, rep) = post_json(
            &app,
            &format!("/api/assets/{sid}/reprocess"),
            json!({"key_mode": "ai_ben3", "key_tolerance": 52, "ai_mask_b64": mask_b64}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(rep["key_mode"], "ai_ben3");
        assert_eq!(rep["has_ai_mask"], true);
        let mask_file = crate::studio::revision_view::resolve_file(&dir.path().join("data/assets"), sid, "ai_mask.png", Some(2)).unwrap();
        assert_eq!(pipeline::decode(&std::fs::read(mask_file).unwrap()).unwrap(), mask);

        // Subsequent reprocess without resending ai_mask_b64 reuses cached ai_mask.png
        let (sc, rep2) = post_json(
            &app,
            &format!("/api/assets/{sid}/reprocess"),
            json!({"key_mode": "ai_ben3", "key_tolerance": 70}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(rep2["has_ai_mask"], true);
    }

    #[tokio::test]
    async fn iso_tile_and_iso_turnaround_http_routes_work() {
        let (st, _dir) = test_state(ConnectionMode::Mock);
        let app = build_router(st);

        let (sc, iso) = post_json(
            &app,
            "/api/tiles/isometric",
            json!({"prompt": "mossy cobblestone", "size": 64, "thickness": 16, "colors": 16}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(iso["kind"], "iso_tile");
        assert_eq!(iso["tile_width"], 64);
        assert_eq!(iso["tile_height"], 32);
        assert_eq!(iso["height"], 48);

        let (sc, turn) = post_json(
            &app,
            "/api/turnaround",
            json!({"prompt": "iso knight", "directions": 4, "iso_diagonals": true, "size": 64}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(turn["direction_labels"], json!(["south_east", "south_west", "north_west", "north_east"]));
        assert_eq!(turn["grid_cols"], 2);
        assert_eq!(turn["grid_rows"], 2);

        let turn_id = turn["id"].as_str().unwrap();
        let (sc, pack) = post_json(
            &app,
            "/api/animate-pack",
            json!({
                "prompt": "iso knight",
                "motion": "walk",
                "directions": 4,
                "iso_diagonals": true,
                "grid_mode": true,
                "frames_per_dir": 4,
                "size": 32,
                "use_video": true,
                "source_asset_id": turn_id
            }),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(pack["grid_mode"], true);
        assert_eq!(pack["grid_cols"], 2);
        assert_eq!(pack["grid_rows"], 2);
        assert_eq!(pack["frames"], 16);
        assert_eq!(pack["tags"].as_array().unwrap().len(), 4);

        let (sc, v360) = post_json(
            &app,
            "/api/turnaround",
            json!({
                "prompt": "medieval tavern",
                "style": "building",
                "directions": 4,
                "iso_diagonals": true,
                "mode": "video_360",
                "size": 32,
                "video_size": 384
            }),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(v360["turntable_mode"], "video_360");
        assert_eq!(v360["raw_frame_urls"].as_array().unwrap().len(), 49);

        let v360_id = v360["id"].as_str().unwrap();
        let (sc, rep) = post_json(
            &app,
            &format!("/api/assets/{v360_id}/repack"),
            json!({"selected_indices": [30, 5, 16, 25], "fps": 4, "loop": false, "impact": false}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(rep["kind"], "turnaround");
        assert_eq!(rep["selected_indices"], json!([30, 5, 16, 25]));

        let (sc, spun) = post_json(
            &app,
            &format!("/api/assets/{v360_id}/continue-spin"),
            json!({"seed": 1234}),
        )
        .await;
        assert_eq!(sc, StatusCode::OK);
        assert_eq!(spun["kind"], "turnaround");
        assert_eq!(spun["raw_frame_urls"].as_array().unwrap().len(), 97);
    }
}
