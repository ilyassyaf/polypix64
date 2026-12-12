mod directions;
mod gallery_create;
#[cfg(test)]
mod gallery_tests;
pub(crate) mod revision_io;
pub(crate) mod revisions;
pub(crate) mod revision_view;
use revisions::{commit_new_version, Draft, DraftInputs};
use revision_view::View;
use crate::asset_paths::{file_in, AssetId};

use crate::cloud::CloudClient;
use crate::comfy::{build_image_workflow, build_wan_workflow, build_wan_workflow_ex, detect_save_node, ComfyManager, WorkflowParams};
use crate::config::{AppConfig, ConnectionMode};
use crate::exporters;
use crate::mock;
use crate::palettes::get_palette;
use crate::pipeline;
use crate::poses;
use crate::prompt;
use anyhow::{bail, Result};
use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

/// See `StudioService::texture_lora_strength`.
const TEXTURE_LORA_STRENGTH: f64 = 0.0;

#[derive(Clone)]
pub struct StudioService {
    pub config: Arc<RwLock<AppConfig>>,
    pub comfy: ComfyManager,
    pub cloud: CloudClient,
    gpu_lock: Arc<Mutex<()>>,
}

#[derive(Debug, Clone, Default)]
pub struct SaveVfxReq {
    pub title: String,
    pub preset_id: String,
    pub frames_b64: Vec<String>,
    pub fps: u32,
    pub loop_fx: bool,
    pub seed: Option<u64>,
    pub palette: Option<Vec<String>>,
    pub params: Option<Value>,
    pub bake_on_asset_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct GenerateReq {
    pub prompt: String,
    pub style: String,
    pub view: String,
    pub size: u32,
    pub height: Option<u32>,
    pub colors: usize,
    pub palette: Option<String>,
    pub seed: Option<u64>,
    pub outline: Option<bool>,
    pub dither: bool,
    pub extra: String,
    pub backdrop: String,
    pub era: String,
    pub shading: String,
    pub lighting: String,
    pub facing: String,
    pub color_space: Option<String>,
    pub dither_method: Option<String>,
    pub dither_strength: f32,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub outline_corners: bool,
    pub snap_mode: String,
    pub key_tolerance: Option<u32>,
    pub erode_px: Option<u32>,
    pub key_mode: String,
    pub majority_passes: u32,
    pub despeckle_strength: u32,
    pub symmetry: String,
    pub anchor: String,
    pub count: u32,
    pub custom_prompt: String,
    pub raw_prompt: bool,
    pub original_resolution: bool,
    pub negative_prompt: Option<String>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub sampler: Option<String>,
    pub scheduler: Option<String>,
    pub lora: Option<String>,
    pub lora_strength: Option<f64>,
    /// `krea2` or `z_image`; unset follows `pipeline.krea_kinds`.
    pub image_model: Option<String>,
    pub unet: Option<String>,
    pub neutral_pose: bool,
    pub grid_guide: bool,
}

impl Default for GenerateReq {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            style: "character".into(),
            view: "side".into(),
            size: 64,
            height: None,
            colors: 24,
            palette: Some("auto".into()),
            seed: None,
            outline: None,
            dither: false,
            extra: String::new(),
            backdrop: "transparent".into(),
            era: "16bit".into(),
            shading: "auto".into(),
            lighting: "auto".into(),
            facing: "auto".into(),
            color_space: None,
            dither_method: None,
            dither_strength: 1.0,
            outline_mode: None,
            outline_color: None,
            outline_corners: false,
            snap_mode: "auto".into(),
            key_tolerance: None,
            erode_px: None,
            key_mode: "smart".into(),
            majority_passes: 1,
            despeckle_strength: 1,
            symmetry: "none".into(),
            anchor: "bottom_center".into(),
            count: 1,
            custom_prompt: String::new(),
            raw_prompt: false,
            original_resolution: false,
            negative_prompt: None,
            steps: None,
            cfg: None,
            sampler: None,
            scheduler: None,
            lora: None,
            lora_strength: None,
            image_model: None,
            unet: None,
            neutral_pose: false,
            grid_guide: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct AnimateReq {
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
    /// Key-pose template id (`slash`, `thrust`, `overhead`, `cast`, `hurt`).
    /// When set, poses come from authored skeletons via the Fun ControlNet.
    pub pose_template: String,
    /// `strip` (all keys in one pass, consistent look) or `per_pose`.
    pub keypose_mode: String,
    /// Override the template's weapon line in the pose guide.
    pub weapon_guide: Option<bool>,
    /// With an anchor sprite and pose control: put the anchor in a locked
    /// first cell beside the pose cells (experimental, default off).
    pub reference_cell: Option<bool>,
    /// Image model of the anchor (`krea2`): key poses get a light img2img
    /// pass with it so the frames take the anchor's look.
    pub refine_model: Option<String>,
    /// `false`: prompt-only key poses. No skeleton or ControlNet; each key is
    /// drawn from its written cue by `image_model` (e.g. Krea 2), on a blank
    /// canvas so the anchor's neutral pose doesn't pin the arms.
    pub pose_control: Option<bool>,
    /// Image model for prompt-only key poses (`krea2`, `z_image`).
    pub image_model: Option<String>,
    #[serde(skip)]
    pub ref_image_bytes: Option<Vec<u8>>,
}

impl Default for AnimateReq {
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
            ref_image_bytes: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct CharacterPackReq {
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
    #[serde(skip)]
    pub image_bytes: Option<Vec<u8>>,
    pub non_humanoid: bool,
    pub anti_boil: f32,
    /// `keyposes` (authored skeletons + ControlNet, falls back to the layout
    /// sheet if it fails), `prompt` (same keys from written cues only, drawn
    /// by the anchor's model), `video` (Wan 2.2 image-to-video from the
    /// anchor) or `sheet` (layout-guide sheet only).
    pub attack_mode: String,
    pub keypose_mode: String,
    /// Image model for the neutral anchor (`krea2` / `z_image`); key-pose and
    /// sheet animations stay on Z-Image.
    pub image_model: Option<String>,
}

impl Default for CharacterPackReq {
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
            image_bytes: None,
            non_humanoid: false,
            anti_boil: 0.25,
            attack_mode: "video".into(),
            keypose_mode: "strip".into(),
            image_model: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct TileReq {
    pub prompt: String,
    pub size: u32,
    pub colors: usize,
    pub palette: Option<String>,
    pub seed: Option<u64>,
    pub extra: String,
    pub mode: String,
    pub band: f32,
    pub preview_layout: String,
    pub dither: bool,
    pub dither_method: Option<String>,
    pub color_space: Option<String>,
    pub era: String,
    pub raw_prompt: bool,
    pub custom_prompt: String,
    pub negative_prompt: Option<String>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub lora_strength: Option<f64>,
    /// `krea2` or `z_image`; unset follows `pipeline.krea_kinds`.
    pub image_model: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct AutotileReq {
    pub prompt: String,
    pub size: u32,
    pub colors: usize,
    pub palette: Option<String>,
    pub seed: Option<u64>,
    pub extra: String,
    pub mode: String,
    pub band: f32,
    pub layout: String,
    pub edge_style: String,
    pub bg: String,
    pub dither: bool,
    pub dither_method: Option<String>,
    pub color_space: Option<String>,
    pub era: String,
    pub raw_prompt: bool,
    pub custom_prompt: String,
    pub negative_prompt: Option<String>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub lora_strength: Option<f64>,
    /// `krea2` or `z_image`; unset follows `pipeline.krea_kinds`.
    pub image_model: Option<String>,
    pub image_bytes: Option<Vec<u8>>,
}

impl Default for AutotileReq {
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
            image_bytes: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct BiomeReq {
    pub prompt: String,
    pub path_prompt: String,
    pub props_prompt: String,
    pub size: u32,
    pub colors: usize,
    pub palette: Option<String>,
    pub era: String,
    pub mode: String,
    pub band: f32,
    pub layout: String,
    pub edge_style: String,
    pub variants: u32,
    pub props: u32,
    pub power_of_two: bool,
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
    /// `krea2` or `z_image`; unset follows `pipeline.krea_kinds`.
    pub image_model: Option<String>,
}

impl Default for BiomeReq {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            path_prompt: String::new(),
            props_prompt: String::new(),
            size: 32,
            colors: 16,
            palette: Some("auto".into()),
            era: "16bit".into(),
            mode: "offset_blend".into(),
            band: 0.25,
            layout: "16".into(),
            edge_style: "flat_blend".into(),
            variants: 2,
            props: 3,
            power_of_two: false,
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
        }
    }
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct IsoTileReq {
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
    /// `krea2` or `z_image`; unset follows `pipeline.krea_kinds`.
    pub image_model: Option<String>,
    pub image_bytes: Option<Vec<u8>>,
}

impl Default for TileReq {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            size: 32,
            colors: 16,
            palette: Some("auto".into()),
            seed: None,
            extra: String::new(),
            mode: "mirror".into(),
            band: 0.22,
            preview_layout: "grid".into(),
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
        }
    }
}

#[derive(Debug, Clone)]
pub struct EditReq {
    pub image_bytes: Vec<u8>,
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
    pub mask_bytes: Option<Vec<u8>>,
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

#[derive(Debug, Clone)]
pub struct PixelateReq {
    pub image_bytes: Vec<u8>,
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

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct VideoReq {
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
    pub init_bytes: Option<Vec<u8>>,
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
    /// Pin the pixel scale: frame 0's figure is this many px tall (packs pass
    /// the anchor's height so every clip matches).
    pub body_px: Option<u32>,
    /// Posed still the clip is built around ("crouch": Wan goes from the
    /// anchor down into it; "run": the run loops on it). Drawn with the
    /// key-pose ControlNet (see `Studio::pose_still_plate`).
    pub pose_start: Option<String>,
    /// Image model of the anchor ("krea2" adds the Krea refine to pose stills).
    pub image_model: Option<String>,
    /// Stop after the posed still (tuning): returns its path, no Wan clip.
    pub pose_only: bool,
}

impl Default for VideoReq {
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
            video_size: 480,
            steps: None,
            init_bytes: None,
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
            body_px: None,
            pose_start: None,
            image_model: None,
            pose_only: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct RepackVideoReq {
    pub base_rev: Option<u64>,
    pub frames: Option<u32>,
    pub selected_indices: Option<Vec<usize>>,
    pub fps: Option<u32>,
    #[serde(rename = "loop")]
    pub loop_anim: Option<bool>,
    pub impact: Option<bool>,
    pub stabilize: Option<bool>,
    pub anti_boil: Option<f32>,
    pub anchor: Option<String>,
    pub size: Option<u32>,
    pub original_resolution: Option<bool>,
    pub colors: Option<usize>,
    pub keep_palette: Option<bool>,
    pub key_tolerance: Option<u32>,
    pub erode_px: Option<u32>,
    pub key_mode: Option<String>,
    pub key_color: Option<String>,
    pub palette: Option<String>,
    pub color_space: Option<String>,
    pub dither_method: Option<String>,
    pub outline: Option<bool>,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub matte_mask_b64: Option<String>,
    pub clear_matte_mask: Option<bool>,
    pub ai_mask_b64: Option<String>,
    pub ai_masks_b64: Option<Vec<String>>,
    pub majority_passes: Option<u32>,
    pub despeckle_strength: Option<u32>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct ReprocessReq {
    pub base_rev: Option<u64>,
    // Common
    pub size: Option<u32>,
    pub height: Option<u32>,
    pub original_resolution: Option<bool>,
    pub colors: Option<usize>,
    pub palette: Option<String>,
    pub color_space: Option<String>,
    pub dither: Option<bool>,
    pub dither_method: Option<String>,
    pub dither_strength: Option<f32>,
    pub outline: Option<bool>,
    pub outline_mode: Option<String>,
    pub outline_color: Option<String>,
    pub outline_corners: Option<bool>,
    pub snap_mode: Option<String>,
    pub anchor: Option<String>,
    pub key_mode: Option<String>,
    pub key_color: Option<String>,
    pub key_tolerance: Option<u32>,
    pub erode_px: Option<u32>,
    pub matte_mask_b64: Option<String>,
    pub clear_matte_mask: Option<bool>,
    pub ai_mask_b64: Option<String>,
    pub ai_masks_b64: Option<Vec<String>>,
    pub majority_passes: Option<u32>,
    pub despeckle_strength: Option<u32>,
    pub symmetry: Option<String>,
    pub keep_palette: Option<bool>,
    pub blend_palette: Option<bool>,
    pub thickness: Option<u32>,
    // Animation / Turnaround / Video
    pub frames: Option<u32>,
    pub selected_indices: Option<Vec<usize>>,
    pub fps: Option<u32>,
    #[serde(rename = "loop")]
    pub loop_anim: Option<bool>,
    pub impact: Option<bool>,
    pub stabilize: Option<bool>,
    pub anti_boil: Option<f32>,
    // Tiles / Autotile / Biome
    pub mode: Option<String>,
    pub band: Option<f32>,
    pub preview_layout: Option<String>,
    pub layout: Option<String>,
    pub edge_style: Option<String>,
    pub bg: Option<String>,
    pub props: Option<u32>,
    pub power_of_two: Option<bool>,
    // Pixelate
    pub remove_bg: Option<bool>,
    pub background: Option<String>,
    // Optional custom version label
    pub label: Option<String>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TurnaroundReq {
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
    pub image_bytes: Option<Vec<u8>>,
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

impl Default for TurnaroundReq {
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
            image_bytes: None,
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

#[derive(Debug, Clone)]
pub struct ExportReq {
    pub frames: Vec<Vec<u8>>,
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
    pub tags: Vec<exporters::AnimTag>,
    pub rpgmaker_poses: Option<[usize; 3]>,
    pub sync_dir: Option<String>,
}

fn sync_export_stem(dir: &Path, title: &str) -> Result<String> {
    use std::io::{BufReader, Read};
    let stem = crate::asset_paths::export_slug(title, "_atlas.json").replace('.', "_");
    // v1.7.1 replaced every nonportable character with `_`. For portable titles
    // (walk.v2 -> walk_v2) retain this convention even in a fresh destination.
    let legacy: String = title.chars().take(201).map(|c| {
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' }
    }).collect();
    let atlas_name = format!("{legacy}_atlas.json");
    if crate::asset_paths::validate_filename(&legacy).is_err()
        || crate::asset_paths::validate_filename(&atlas_name).is_err() {
        return Ok(stem);
    }

    // Only reuse a lossy old alias if its atlas identifies this exact animation.
    // Never take a path from the atlas or overwrite another title's game references.
    const MAX_LEGACY_ATLAS: u64 = 8 * 1024 * 1024;
    let path = file_in(dir, &atlas_name)?;
    let meta = match path.metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(stem),
        Err(e) => return Err(e.into()),
    };
    let atlas = if meta.is_file() && meta.len() <= MAX_LEGACY_ATLAS {
        let reader = BufReader::new(std::fs::File::open(path)?).take(MAX_LEGACY_ATLAS);
        serde_json::from_reader::<_, Value>(reader).ok()
    } else {
        None
    };
    let owns_alias = atlas.is_some_and(|atlas| match atlas["name"].as_str() {
        Some(name) => name == title,
        None => atlas["frames"].get(format!("{title}_00.png")).is_some(), // Phaser
    });
    if owns_alias {
        Ok(legacy)
    } else if legacy != stem {
        Ok(stem) // distinct hashed filename for a nonportable title
    } else {
        bail!("Cannot confirm {atlas_name} belongs to this animation; choose a different sync name or folder")
    }
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct DirectionalPackReq {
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
    pub init_bytes: Option<Vec<u8>>,
    pub turnaround_frames: Vec<Vec<u8>>,
    pub turnaround_labels: Vec<String>,
    pub source_asset_id: Option<String>,
    pub iso_diagonals: bool,
    pub grid_mode: bool,
}

fn new_id() -> String {
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let uid = &Uuid::new_v4().simple().to_string()[..6];
    format!("{ts}-{uid}")
}

fn gen_dims(w: u32, h: u32) -> (u32, u32) {
    if w == h {
        return (1024, 1024);
    }
    let ratio = w as f64 / h.max(1) as f64;
    let (gw, gh) = if ratio >= 1.0 {
        let gw = (1024.0 * ratio.sqrt()).round().clamp(512.0, 1536.0);
        let gh = (gw / ratio).round().clamp(512.0, 1536.0);
        (gw as u32, gh as u32)
    } else {
        let gh = (1024.0 * (1.0 / ratio).sqrt()).round().clamp(512.0, 1536.0);
        let gw = (gh * ratio).round().clamp(512.0, 1536.0);
        (gw as u32, gh as u32)
    };
    (((gw / 16) * 16).max(512), ((gh / 16) * 16).max(512))
}

/// Image profile for one generation: an explicit `image_model` wins
/// (`krea2` / `z_image`), otherwise `pipeline.krea_kinds` routes listed asset
/// kinds (`tile`, `prop`, `item`, `character`, ... or `all`) to Krea 2.
/// `None` keeps the configured `workflow_profile`.
/// Profile that guarantees a Z-Image graph: the configured one unless it is Krea 2.
fn z_image_profile(cfg: &AppConfig) -> Option<String> {
    (cfg.pipeline.workflow_profile == "krea2").then(|| "z_image_turbo".to_string())
}

fn image_profile(cfg: &AppConfig, kind: &str, requested: Option<&str>) -> Option<String> {
    match requested.map(|r| r.trim().to_ascii_lowercase()).as_deref() {
        Some("krea2") | Some("krea") => return Some("krea2".into()),
        Some("z_image") | Some("z_image_turbo") => return z_image_profile(cfg),
        _ => {}
    }
    let kind = kind.trim().to_ascii_lowercase();
    cfg.pipeline
        .krea_kinds
        .split(',')
        .map(|k| k.trim().to_ascii_lowercase())
        .any(|k| !k.is_empty() && (k == kind || k == "all"))
        .then(|| "krea2".to_string())
}

/// Extra seeds tried when a clip fails `pipeline::move_check`.
const MOVE_CHECK_RETRIES: usize = 2;

fn random_seed(seed: Option<u64>) -> u64 {
    seed.unwrap_or_else(|| {
        let b = Uuid::new_v4().into_bytes();
        u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64 % (1u64 << 31)
    })
}

fn source_or_canvas(assets_dir: &Path, source: Option<AssetId<'_>>, canvas: Option<&[u8]>) -> Result<Option<RgbaImage>> {
    let from_canvas = || canvas.map(pipeline::decode).transpose();
    let Some(id) = source else { return from_canvas(); };
    let dir = id.directory(assets_dir)?;
    if !file_in(&dir, "meta.json")?.try_exists()? { return from_canvas(); }
    let guard = revisions::open_lock(&dir)?;
    guard.lock_shared()?;
    let Some((_, meta)) = id.optional_record(assets_dir)? else { return from_canvas(); };
    let view = View::select(&dir, &meta, revisions::active(&meta))?;
    let raw_bytes = match std::fs::read(view.file("source.png")?) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return from_canvas(),
        Err(e) => return Err(e.into()),
    };
    let ai_path = view.file("ai_mask.png")?;
    // Decode failure may fall back. Never suppress an identity/containment error.
    let raw = match pipeline::decode(&raw_bytes) {
        Ok(raw) => raw,
        Err(_) if canvas.is_some() => return from_canvas(),
        Err(e) => return Err(e),
    };
    if ai_path.is_file() {
        if let Ok(m_bytes) = std::fs::read(&ai_path) {
            if let Ok(ai_mask) = pipeline::decode(&m_bytes) {
                return Ok(Some(pipeline::apply_ai_alpha_matte(&raw, &ai_mask, 128, 1)));
            }
        }
    }
    Ok(Some(raw))
}

#[allow(clippy::too_many_arguments)]
fn finalize_anim_frames(
    pieces: Vec<RgbaImage>,
    size: u32,
    colors: usize,
    fixed_pal: Option<Vec<String>>,
    use_cs: &str,
    use_dm: &str,
    omode: &str,
    outline_color: &str,
    bg_key: pipeline::Rgb,
    eff_anchor: &str,
    original_resolution: bool,
    fill_inner_holes: bool,
    anti_boil: f32,
    majority_passes: u32,
    despeckle_strength: u32,
) -> (Vec<RgbaImage>, Vec<String>) {
    finalize_anim_frames_scaled(
        pieces, size, colors, fixed_pal, use_cs, use_dm, omode, outline_color, bg_key, eff_anchor,
        original_resolution, fill_inner_holes, anti_boil, majority_passes, despeckle_strength, None,
    )
}

/// `body_px`: pin the pixel scale so frame 0's figure is this tall (the
/// anchor's height), instead of fitting each clip's largest frame into
/// `size`. Keeps one character the same size across a pack's clips (GPU
/// test: a jump clip came out at 70% and attacks at 87% of idle). The
/// canvas grows past `size` when a pose needs more room.
#[allow(clippy::too_many_arguments)]
fn finalize_anim_frames_scaled(
    pieces: Vec<RgbaImage>,
    size: u32,
    colors: usize,
    fixed_pal: Option<Vec<String>>,
    use_cs: &str,
    use_dm: &str,
    omode: &str,
    outline_color: &str,
    bg_key: pipeline::Rgb,
    eff_anchor: &str,
    original_resolution: bool,
    fill_inner_holes: bool,
    anti_boil: f32,
    majority_passes: u32,
    despeckle_strength: u32,
    body_px: Option<u32>,
) -> (Vec<RgbaImage>, Vec<String>) {
    if original_resolution {
        let fixed = fixed_pal.unwrap_or_else(|| {
            if pieces.is_empty() {
                return vec![];
            }
            let thumb = imageops::resize(&pieces[0], 64, 64, FilterType::Nearest);
            let px = pipeline::opaque_pixels(&thumb);
            if px.is_empty() {
                vec![]
            } else {
                let k = colors.min(32).min(px.len()).max(2);
                pipeline::kmeans_palette(&px, k, 10, 7, use_cs)
                    .into_iter()
                    .map(pipeline::rgb_to_hex)
                    .collect()
            }
        });
        return (pieces, fixed);
    }

    let margin = if size >= 24 {
        2
    } else if omode != "none" {
        1
    } else {
        0
    };
    let mut inner = size.saturating_sub(2 * margin).max(8);
    let mw = pieces.iter().map(|f| f.width()).max().unwrap_or(1).max(1);
    let mh = pieces.iter().map(|f| f.height()).max().unwrap_or(1).max(1);
    let fit = (inner as f32 / mw as f32).min(inner as f32 / mh as f32);
    let r = match (body_px, pieces.first()) {
        (Some(bp), Some(f0)) if bp > 0 && f0.height() > 0 => {
            // The figure's own height, not the piece: stabilised pieces share
            // a padded box sized by the tallest pose / jump arc (GPU test:
            // jump came out at 69%).
            let fh = pipeline::trim(f0, 0).height().max(1);
            let r = bp as f32 / fh as f32;
            // Grow the square canvas for poses that no longer fit.
            let need = ((mw as f32 * r).ceil() as u32).max((mh as f32 * r).ceil() as u32);
            inner = inner.max(need);
            r
        }
        _ => fit,
    };
    let size = inner + 2 * margin;
    let resized: Vec<RgbaImage> = pieces
        .into_iter()
        .map(|f| {
            let nw = ((f.width() as f32 * r).round() as u32).max(1);
            let nh = ((f.height() as f32 * r).round() as u32).max(1);
            let mut sm = imageops::resize(
                &f,
                nw,
                nh,
                if r >= 1.0 {
                    FilterType::Nearest
                } else {
                    FilterType::Lanczos3
                },
            );
            for px in sm.pixels_mut() {
                if px[3] > 127 {
                    px[3] = 255;
                } else {
                    *px = Rgba([0, 0, 0, 0]);
                }
            }
            sm = pipeline::defringe_matte(&sm, bg_key, 0.75);
            sm = pipeline::drop_islands(&sm, 0.006);
            if majority_passes > 0 {
                sm = pipeline::majority_filter(&sm, majority_passes);
            }
            sm
        })
        .collect();

    let sheet = pipeline::strip(&resized, 0);
    let fixed = fixed_pal.unwrap_or_else(|| {
        let px = pipeline::opaque_pixels(&sheet);
        let k = colors.min(px.len()).max(4);
        pipeline::kmeans_palette(&px, k, 18, 7, use_cs)
            .into_iter()
            .map(pipeline::rgb_to_hex)
            .collect()
    });

    let out_frames_raw: Vec<RgbaImage> = resized
        .iter()
        .map(|f| {
            let (mut q, _) = pipeline::quantize(f, colors, Some(&fixed), use_cs, use_dm, 1.0);
            if despeckle_strength > 0 {
                q = pipeline::despeckle(&q, despeckle_strength);
            }
            if fill_inner_holes {
                q = pipeline::fill_holes(&q, 0.012);
            }
            q
        })
        .collect();
    let mut out_frames = pipeline::fit_canvas_common(&out_frames_raw, inner, inner, eff_anchor);
    if margin > 0 {
        out_frames = out_frames
            .into_iter()
            .map(|f| {
                let mut c = RgbaImage::new(size, size);
                imageops::overlay(&mut c, &f, margin as i64, margin as i64);
                c
            })
            .collect();
    }
    if anti_boil > 0.0 {
        pipeline::stabilize_temporal_pixels(&mut out_frames, anti_boil);
    }
    if omode != "none" {
        for q in &mut out_frames {
            *q = pipeline::add_outline(q, outline_color, omode, false);
        }
    }
    (out_frames, fixed)
}

fn palette_from_ref_image(
    img: &RgbaImage,
    colors: usize,
    use_cs: &str,
) -> Option<Vec<String>> {
    let px = pipeline::opaque_pixels(img);
    if px.is_empty() {
        return None;
    }
    let k = colors.min(px.len()).max(2);
    Some(
        pipeline::kmeans_palette(&px, k, 18, 7, use_cs)
            .into_iter()
            .map(pipeline::rgb_to_hex)
            .collect(),
    )
}

impl StudioService {
    pub fn new(config: Arc<RwLock<AppConfig>>, comfy: ComfyManager) -> Self {
        Self {
            config,
            comfy,
            cloud: CloudClient::new(),
            gpu_lock: Arc::new(Mutex::new(())),
        }
    }

    async fn run_image_gen(&self, cfg: &AppConfig, params: WorkflowParams) -> Result<Vec<RgbaImage>> {
        if cfg.comfy.mode == ConnectionMode::Mock {
            return Ok(mock::generate_batch(
                &params.prompt,
                params.width,
                params.height,
                Some(params.seed),
                params.batch,
            ));
        }
        if cfg.comfy.mode == ConnectionMode::Cloud {
            let neg = params
                .negative_prompt
                .as_deref()
                .unwrap_or(&cfg.pipeline.negative_prompt);
            return self
                .cloud
                .generate_images(
                    &cfg.cloud,
                    &params.prompt,
                    neg,
                    params.width,
                    params.height,
                    params.seed,
                    params.steps,
                    params.batch,
                    None,
                )
                .await;
        }
        let _g = self.gpu_lock.lock().await;
        let wf = build_image_workflow(cfg, &params);
        let save_id = detect_save_node(&wf, &cfg.pipeline.custom_save_node);
        let bytes_list = self.comfy.run_workflow_ws(wf, &save_id, 420).await?;
        let mut out = Vec::with_capacity(bytes_list.len());
        for b in bytes_list {
            out.push(pipeline::decode(&b)?);
        }
        Ok(out)
    }

    async fn run_image_gen_with_guide(
        &self,
        cfg: &AppConfig,
        mut params: WorkflowParams,
        guide: Option<&RgbaImage>,
    ) -> Result<Vec<RgbaImage>> {
        if let Some(im) = guide {
            if cfg.comfy.mode == ConnectionMode::Cloud {
                let neg = params
                    .negative_prompt
                    .as_deref()
                    .unwrap_or(&cfg.pipeline.negative_prompt);
                return self
                    .cloud
                    .generate_images(
                        &cfg.cloud,
                        &params.prompt,
                        neg,
                        params.width,
                        params.height,
                        params.seed,
                        params.steps,
                        params.batch,
                        Some(im),
                    )
                    .await;
            }
            if cfg.comfy.mode != ConnectionMode::Mock {
                let name = self.comfy.upload_image(pipeline::encode(im)?, None).await?;
                params.init_image = Some(name);
            }
        }
        self.run_image_gen(cfg, params).await
    }

    pub async fn generate_sprite(&self, req: GenerateReq) -> Result<Value> {
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let w = req.size.clamp(8, 1024);
        let h = req.height.unwrap_or(w).clamp(8, 1024);
        let colors = req.colors.clamp(2, 64);
        let count = req.count.clamp(1, 4);
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req
            .dither_method
            .as_deref()
            .unwrap_or(if req.dither { "bayer4" } else { &s.dither_method });
        let use_tol = req.key_tolerance.unwrap_or(s.key_tolerance);
        let use_erode = req.erode_px.unwrap_or(s.erode_px);
        let use_oc = req.outline_color.as_deref().unwrap_or(&s.outline_color);

        let default_out = matches!(
            req.style.as_str(),
            "character" | "creature" | "item" | "prop" | "weapon" | "building" | "vehicle"
        ) && w.max(h) <= 96;
        let omode = if let Some(om) = &req.outline_mode {
            om.as_str()
        } else if let Some(flag) = req.outline {
            if flag { s.outline_mode.as_str() } else { "none" }
        } else if default_out {
            s.outline_mode.as_str()
        } else {
            "none"
        };
        let outline_flag = omode != "none";

        let p = if req.raw_prompt {
            if !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                req.prompt.trim().to_string()
            }
        } else if !req.custom_prompt.trim().is_empty() {
            req.custom_prompt.trim().to_string()
        } else {
            let base = prompt::apply_prompt_template(
                prompt::build_sprite_prompt(
                    &req.prompt,
                    &req.style,
                    &req.view,
                    colors as u32,
                    w,
                    &req.extra,
                    &req.backdrop,
                    &req.era,
                    &req.shading,
                    &req.lighting,
                    &req.facing,
                    Some(h),
                    "",
                ),
                &s.prompt_prefix,
                &s.prompt_suffix,
            );
            prompt::append_anchor_guides(&base, req.neutral_pose, req.grid_guide)
        };
        let (gw, gh) = gen_dims(w, h);
        let seed = random_seed(req.seed);
        let grid_init = if req.grid_guide && cfg.comfy.mode != ConnectionMode::Mock {
            Some(pipeline::make_pixel_grid_guide(gw, gh, (gw / w.clamp(16, 128)).clamp(8, 32)))
        } else {
            None
        };
        let grid_denoise = if grid_init.is_some() { 0.94 } else { 1.0 };

        let sprite_profile = image_profile(&cfg, &req.style, req.image_model.as_deref());
        let image_model_used = sprite_profile.clone().unwrap_or_else(|| cfg.pipeline.workflow_profile.clone());
        let raws = self
            .run_image_gen_with_guide(
                &cfg,
                WorkflowParams {
                    prompt: p.clone(),
                    width: gw,
                    height: gh,
                    seed,
                    steps: req.steps,
                    cfg: req.cfg,
                    batch: count,
                    init_image: None,
                    mask_image: None,
                    denoise: grid_denoise,
                    unet: req.unet.clone(),
                    clip: None,
                    vae: None,
                    lora: req.lora.clone(),
                    lora_strength: req.lora_strength,
                    profile: sprite_profile.clone(),
                    sampler: req.sampler.clone(),
                    scheduler: req.scheduler.clone(),
                    shift: None,
                    negative_prompt: req.negative_prompt.clone(),
                    ..Default::default()
                },
                grid_init.as_ref(),
            )
            .await?;

        let fixed_pal = get_palette(&data_dir, req.palette.as_deref());
        let mut records = Vec::new();
        for (idx, raw) in raws.into_iter().enumerate() {
            let (art, meta_palette, meta_grid) = postprocess_sprite_raw(
                &raw,
                &req.style,
                &req.backdrop,
                w,
                h,
                colors,
                fixed_pal.as_deref(),
                req.dither,
                use_dm,
                req.dither_strength,
                omode,
                use_oc,
                req.outline_corners,
                &req.snap_mode,
                use_cs,
                &req.key_mode,
                use_tol,
                use_erode,
                req.majority_passes,
                req.despeckle_strength,
                &req.symmetry,
                &req.anchor,
                req.original_resolution,
                None,
                None,
                None,
            );

            let aid = new_id();
            let preview_scale = (512 / art.width().max(art.height()).max(1)).clamp(1, 8);
            let files = vec![
                ("source.png", pipeline::encode(&raw)?),
                ("sprite.png", pipeline::encode(&art)?),
                ("preview.png", pipeline::encode(&pipeline::checker_preview(&art, preview_scale))?),
            ];
            let mut rec = self.store(
                &cfg,
                &aid,
                "sprite",
                &req.prompt,
                files,
                json!({
                    "prompt": p, "style": req.style, "view": req.view, "era": req.era,
                    "shading": req.shading, "lighting": req.lighting, "facing": req.facing,
                    "size": w, "height": art.height(), "width": art.width(), "colors": colors,
                    "palette": meta_palette, "palette_name": req.palette.as_deref().unwrap_or("auto"),
                    "seed": seed + idx as u64, "grid": meta_grid, "image_model": image_model_used,
                    "outline": outline_flag, "outline_mode": omode, "outline_color": use_oc,
                    "outline_corners": req.outline_corners,
                    "dither": req.dither, "dither_method": use_dm, "dither_strength": req.dither_strength,
                    "color_space": use_cs, "snap_mode": req.snap_mode, "anchor": req.anchor,
                    "key_mode": req.key_mode, "key_tolerance": use_tol, "erode_px": use_erode,
                    "majority_passes": req.majority_passes, "despeckle_strength": req.despeckle_strength,
                    "symmetry": req.symmetry, "backdrop": req.backdrop, "extra": req.extra,
                    "original_resolution": req.original_resolution, "raw_prompt": req.raw_prompt,
                    "neutral_pose": req.neutral_pose, "grid_guide": req.grid_guide,
                    "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
                }),
            )?;
            if let Some(m) = rec.as_object_mut() {
                m.insert("height".into(), json!(art.height()));
            }
            records.push(rec);
        }

        if records.is_empty() {
            bail!("No images returned by generator");
        }
        let mut primary = records[0].clone();
        if records.len() > 1 {
            if let Some(obj) = primary.as_object_mut() {
                obj.insert("variants".into(), Value::Array(records));
            }
        }
        Ok(primary)
    }

    /// LoRA strength for ground textures when the request doesn't set one. The pixel-art style
    /// LoRA is trained on sprites; on full-frame textures it collapses detail into a regular pixel
    /// grid (cobblestone, lava rock) or flat noise (grass, sand). The tile pipeline already
    /// pixelates and quantizes the result, so textures are generated without it.
    fn texture_lora_strength(requested: Option<f64>) -> Option<f64> {
        requested.or(Some(TEXTURE_LORA_STRENGTH))
    }

    pub async fn tileset(&self, req: TileReq) -> Result<Value> {
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let size = req.size.clamp(8, 512);
        let colors = req.colors.clamp(2, 64);
        let mode = if matches!(req.mode.as_str(), "mirror" | "blend" | "offset_blend" | "none") {
            req.mode.as_str()
        } else {
            "mirror"
        };
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req
            .dither_method
            .as_deref()
            .unwrap_or(if req.dither { "bayer4" } else { "none" });
        let p = if req.raw_prompt {
            if !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                req.prompt.trim().to_string()
            }
        } else if !req.custom_prompt.trim().is_empty() {
            req.custom_prompt.trim().to_string()
        } else {
            prompt::apply_prompt_template(
                prompt::build_tile_prompt(&req.prompt, colors as u32, size, &req.extra, &req.era, "even", ""),
                &s.prompt_prefix,
                &s.prompt_suffix,
            )
        };
        let seed = random_seed(req.seed);

        let raws = self
            .run_image_gen(
                &cfg,
                WorkflowParams {
                    prompt: p.clone(),
                    width: 1024,
                    height: 1024,
                    seed,
                    steps: req.steps,
                    cfg: req.cfg,
                    batch: 1,
                    init_image: None,
                    mask_image: None,
                    denoise: 1.0,
                    unet: None,
                    clip: None,
                    vae: None,
                    lora: None,
                    lora_strength: Self::texture_lora_strength(req.lora_strength),
                    profile: image_profile(&cfg, "tile", req.image_model.as_deref()),
                    sampler: None,
                    scheduler: None,
                    shift: None,
                    negative_prompt: req.negative_prompt.clone(),
                    ..Default::default()
                },
            )
            .await?;
        let raw = raws.into_iter().next().ok_or_else(|| anyhow::anyhow!("No tile generated"))?;
        let fixed_pal = get_palette(&data_dir, req.palette.as_deref());
        let (tile, meta, raw_seam) = pipeline::pixelate_seamless_tile(
            &raw,
            size,
            colors,
            fixed_pal.as_deref(),
            req.dither,
            use_cs,
            Some(use_dm),
            mode,
            req.band,
        );
        let seam = pipeline::seam_score(&tile);

        let aid = new_id();
        let prev_scale = (512 / (size * 3).max(1)).clamp(1, 4);
        let files = vec![
            ("source.png", pipeline::encode(&raw)?),
            ("tile.png", pipeline::encode(&tile)?),
            ("preview.png", pipeline::encode(&pipeline::tile_preview(&tile, 3, prev_scale, &req.preview_layout))?),
        ];
        self.store(
            &cfg,
            &aid,
            "tile",
            &req.prompt,
            files,
            json!({
                "prompt": p, "size": size, "colors": colors, "era": req.era,
                "palette": meta.palette, "palette_name": req.palette.as_deref().unwrap_or("auto"),
                "seed": req.seed, "width": tile.width(), "height": tile.height(),
                "mode": mode, "band": req.band, "preview_layout": req.preview_layout,
                "dither": req.dither, "dither_method": use_dm, "color_space": use_cs,
                "seam": seam, "seam_raw": raw_seam,
                "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            }),
        )
    }

    pub async fn autotile(&self, req: AutotileReq) -> Result<Value> {
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let layout = crate::autotile::AutotileLayout::parse(&req.layout)?;
        let edge_mode = crate::autotile::TerrainEdgeMode::parse(&req.edge_style)?;
        let size = req.size.clamp(8, 128);
        let colors = req.colors.clamp(2, 64);
        let mode = if matches!(req.mode.as_str(), "mirror" | "blend" | "offset_blend" | "none") {
            req.mode.as_str()
        } else {
            "mirror"
        };
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req
            .dither_method
            .as_deref()
            .unwrap_or(if req.dither { "bayer4" } else { "none" });

        let (raw, used_prompt) = if let Some(bytes) = req.image_bytes.as_ref() {
            let decoded = pipeline::decode(bytes)?;
            let label = if req.prompt.trim().is_empty() {
                "canvas autotile".to_string()
            } else {
                req.prompt.trim().to_string()
            };
            (decoded, label)
        } else {
            if req.prompt.trim().is_empty() && req.custom_prompt.trim().is_empty() {
                anyhow::bail!("prompt or image_bytes is required for autotile");
            }
            let p = if req.raw_prompt {
                if !req.custom_prompt.trim().is_empty() {
                    req.custom_prompt.trim().to_string()
                } else {
                    req.prompt.trim().to_string()
                }
            } else if !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                let role = if edge_mode == crate::autotile::TerrainEdgeMode::RaisedLedge {
                    prompt::TileRole::RaisedTerrain
                } else {
                    prompt::TileRole::FlatGround
                };
                prompt::apply_prompt_template(
                    prompt::build_tile_role_prompt(&req.prompt, role, colors as u32, size, &req.extra, &req.era, "even", ""),
                    &s.prompt_prefix,
                    &s.prompt_suffix,
                )
            };
            let seed = random_seed(req.seed);
            let raws = self
                .run_image_gen(
                    &cfg,
                    WorkflowParams {
                        prompt: p.clone(),
                        width: 1024,
                        height: 1024,
                        seed,
                        steps: req.steps,
                        cfg: req.cfg,
                        batch: 1,
                        init_image: None,
                        mask_image: None,
                        denoise: 1.0,
                        unet: None,
                        clip: None,
                        vae: None,
                        lora: None,
                        lora_strength: Self::texture_lora_strength(req.lora_strength),
                        profile: image_profile(&cfg, "tile", req.image_model.as_deref()),
                        sampler: None,
                        scheduler: None,
                        shift: None,
                        negative_prompt: req.negative_prompt.clone(),
                        ..Default::default()
                    },
                )
                .await?;
            let img = raws
                .into_iter()
                .next()
                .ok_or_else(|| anyhow::anyhow!("No tile generated"))?;
            (img, p)
        };

        let fixed_pal = get_palette(&data_dir, req.palette.as_deref());
        let (base_tile, meta, _) = pipeline::pixelate_seamless_tile(
            &raw,
            size,
            colors,
            fixed_pal.as_deref(),
            req.dither,
            use_cs,
            Some(use_dm),
            mode,
            req.band,
        );
        let res = crate::autotile::synthesize_autotile_with_options(
            &base_tile,
            None,
            layout,
            edge_mode,
            &req.bg,
        )?;

        let aid = new_id();
        let sheet_bytes = pipeline::encode(&res.sheet)?;
        let autotile_json = serde_json::to_vec_pretty(&json!({
            "layout": res.layout,
            "edge_style": res.edge_style,
            "tile_size": res.tile_size,
            "cols": res.cols,
            "rows": res.rows,
            "tile_count": res.tile_count,
            "bg": req.bg,
            "mask_map": res.mask_map,
        }))?;
        let title = if req.prompt.trim().is_empty() {
            format!("autotile {} ({})", res.layout, res.tile_size)
        } else {
            req.prompt.trim().to_string()
        };
        let files = vec![
            ("source.png", pipeline::encode(&raw)?),
            ("sprite.png", sheet_bytes.clone()),
            ("tileset.png", sheet_bytes),
            ("preview.png", pipeline::encode(&res.preview)?),
            ("autotile.json", autotile_json),
        ];
        self.store(
            &cfg,
            &aid,
            "autotile",
            &title,
            files,
            json!({
                "prompt": used_prompt,
                "size": size,
                "tile_size": res.tile_size,
                "colors": colors,
                "era": req.era,
                "palette": meta.palette,
                "palette_name": req.palette.as_deref().unwrap_or("auto"),
                "seed": req.seed,
                "layout": res.layout,
                "edge_style": res.edge_style,
                "bg": req.bg,
                "cols": res.cols,
                "rows": res.rows,
                "tile_count": res.tile_count,
                "width": res.sheet.width(),
                "height": res.sheet.height(),
                "mode": mode,
                "band": req.band,
                "dither": req.dither,
                "dither_method": use_dm,
                "color_space": use_cs,
                "from_canvas": req.image_bytes.is_some(),
                "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            }),
        )
    }

    pub async fn make_iso_tile(&self, req: IsoTileReq) -> Result<Value> {
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let tile_w = (req.size.clamp(16, 256) / 2).max(8) * 2;
        let tile_h = tile_w / 2;
        let thickness = req.thickness.min(64);
        let colors = req.colors.clamp(2, 64);
        let mode = if matches!(req.mode.as_str(), "mirror" | "blend" | "offset_blend" | "none") {
            req.mode.as_str()
        } else {
            "offset_blend"
        };
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req
            .dither_method
            .as_deref()
            .unwrap_or(if req.dither { "bayer4" } else { "none" });
        let omode = req
            .outline_mode
            .as_deref()
            .unwrap_or(if req.outline { &s.outline_mode } else { "none" });
        let outline_col = req.outline_color.as_deref().unwrap_or(&s.outline_color);
        let base_seed = random_seed(req.seed);
        let fixed_pal = get_palette(&data_dir, req.palette.as_deref());

        let (raw_top, used_prompt) = if let Some(bytes) = req.image_bytes.as_ref() {
            let decoded = pipeline::decode(bytes)?;
            let label = if req.prompt.trim().is_empty() {
                "canvas isometric tile".to_string()
            } else {
                req.prompt.trim().to_string()
            };
            (decoded, label)
        } else {
            if req.prompt.trim().is_empty() && req.custom_prompt.trim().is_empty() {
                anyhow::bail!("prompt or image_bytes is required for isometric tile");
            }
            let p = if req.raw_prompt {
                if !req.custom_prompt.trim().is_empty() {
                    req.custom_prompt.trim().to_string()
                } else {
                    req.prompt.trim().to_string()
                }
            } else if !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                prompt::apply_prompt_template(
                    prompt::build_tile_role_prompt(
                        &req.prompt,
                        prompt::TileRole::FlatGround,
                        colors as u32,
                        tile_w,
                        "",
                        &req.era,
                        "even",
                        "",
                    ),
                    &s.prompt_prefix,
                    &s.prompt_suffix,
                )
            };
            let imgs = self
                .run_image_gen(
                    &cfg,
                    WorkflowParams {
                        prompt: p.clone(),
                        width: 1024,
                        height: 1024,
                        seed: base_seed,
                        steps: req.steps,
                        cfg: req.cfg,
                        batch: 1,
                        init_image: None,
                        mask_image: None,
                        denoise: 1.0,
                        unet: None,
                        clip: None,
                        vae: None,
                        lora: None,
                        lora_strength: Self::texture_lora_strength(req.lora_strength),
                        profile: image_profile(&cfg, "tile", req.image_model.as_deref()),
                        sampler: None,
                        scheduler: None,
                        shift: None,
                        negative_prompt: req.negative_prompt.clone(),
                        ..Default::default()
                    },
                )
                .await?;
            let img = imgs
                .into_iter()
                .next()
                .ok_or_else(|| anyhow::anyhow!("iso tile returned no image"))?;
            (img, p)
        };

        let raw_side = if thickness > 0 && !req.side_prompt.trim().is_empty() {
            let sp = prompt::apply_prompt_template(
                prompt::build_tile_role_prompt(
                    req.side_prompt.trim(),
                    prompt::TileRole::RaisedTerrain,
                    colors as u32,
                    tile_w,
                    "",
                    &req.era,
                    "even",
                    "",
                ),
                &s.prompt_prefix,
                &s.prompt_suffix,
            );
            self.run_image_gen(
                &cfg,
                WorkflowParams {
                    prompt: sp,
                    width: 1024,
                    height: 1024,
                    seed: base_seed.wrapping_add(17),
                    steps: req.steps,
                    cfg: req.cfg,
                    batch: 1,
                    init_image: None,
                    mask_image: None,
                    denoise: 1.0,
                    unet: None,
                    clip: None,
                    vae: None,
                    lora: None,
                    lora_strength: Self::texture_lora_strength(req.lora_strength),
                    profile: image_profile(&cfg, "tile", req.image_model.as_deref()),
                    sampler: None,
                    scheduler: None,
                    shift: None,
                    negative_prompt: req.negative_prompt.clone(),
                    ..Default::default()
                },
            )
            .await?
            .into_iter()
            .next()
        } else {
            None
        };

        let (top_tile, tmeta, _raw_seam) = pipeline::pixelate_seamless_tile(
            &raw_top,
            tile_w,
            colors,
            fixed_pal.as_deref(),
            req.dither,
            use_cs,
            Some(use_dm),
            mode,
            req.band.clamp(0.05, 0.45),
        );
        let side_tile = raw_side.as_ref().map(|rs| {
            let (st, _, _) = pipeline::pixelate_seamless_tile(
                rs,
                tile_w,
                colors,
                Some(&tmeta.palette),
                req.dither,
                use_cs,
                Some(use_dm),
                mode,
                req.band.clamp(0.05, 0.45),
            );
            st
        });

        let iso_tile = pipeline::make_iso_diamond_tile(
            &top_tile,
            side_tile.as_ref(),
            tile_w,
            thickness,
            omode,
            outline_col,
        );
        let full_h = iso_tile.height();
        let preview = pipeline::iso_tile_preview(&iso_tile, tile_w, tile_h, 5, 5);

        let aid = new_id();
        let tile_bytes = pipeline::encode(&iso_tile)?;
        let preview_bytes = pipeline::encode(&preview)?;
        let src_bytes = pipeline::encode(&raw_top)?;
        let tsx = crate::exporters::make_iso_tiled_tsx(
            &req.prompt,
            "tile.png",
            (iso_tile.width(), full_h),
            tile_w,
            tile_h,
            full_h,
            1,
            1,
        );
        let tres = crate::exporters::make_iso_godot_tileset_tres(
            &req.prompt,
            "tile.png",
            tile_w,
            tile_h,
            full_h,
            1,
            1,
        );

        let mut files: Vec<(&str, Vec<u8>)> = vec![
            ("source.png", src_bytes),
            ("tile.png", tile_bytes),
            ("preview.png", preview_bytes),
            ("iso_tile.tsx", tsx.into_bytes()),
            ("iso_tileset.tres", tres.into_bytes()),
        ];
        let side_bytes_owned = match raw_side.as_ref() {
            Some(rs) => Some(pipeline::encode(rs)?),
            None => None,
        };
        if let Some(ref sb) = side_bytes_owned {
            files.push(("raw_side.png", sb.clone()));
        }

        let pal_name = req.palette.as_deref().unwrap_or("auto");
        let elapsed = (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        let mut rec = self.store(
            &cfg,
            &aid,
            "iso_tile",
            if req.prompt.trim().is_empty() { "isometric tile" } else { &req.prompt },
            files,
            json!({
                "prompt": used_prompt,
                "side_prompt": req.side_prompt,
                "size": tile_w,
                "tile_width": tile_w,
                "tile_height": tile_h,
                "thickness": thickness,
                "width": iso_tile.width(),
                "height": full_h,
                "colors": colors,
                "palette": tmeta.palette,
                "palette_name": pal_name,
                "mode": mode,
                "band": req.band,
                "dither": req.dither,
                "dither_method": use_dm,
                "color_space": use_cs,
                "outline": omode != "none",
                "outline_mode": omode,
                "outline_color": outline_col,
                "seed": base_seed,
                "elapsed": elapsed,
            }),
        )?;
        if let Some(m) = rec.as_object_mut() {
            m.insert("tiled_tsx_url".into(), json!(format!("/files/{aid}/iso_tile.tsx")));
            m.insert("godot_tres_url".into(), json!(format!("/files/{aid}/iso_tileset.tres")));
        }
        Ok(rec)
    }

    pub async fn biome_tileset(&self, req: BiomeReq) -> Result<Value> {
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        if req.prompt.trim().is_empty() && req.custom_prompt.trim().is_empty() {
            anyhow::bail!("prompt is required for biome tileset");
        }

        let layout = crate::autotile::AutotileLayout::parse(&req.layout)?;
        let edge_mode = crate::autotile::TerrainEdgeMode::parse(&req.edge_style)?;
        let size = req.size.clamp(16, 128);
        let colors = req.colors.clamp(4, 64);
        let variants = req.variants.min(4);
        let prop_count = req.props.min(6);
        let mode = if matches!(req.mode.as_str(), "mirror" | "blend" | "offset_blend" | "none") {
            req.mode.as_str()
        } else {
            "offset_blend"
        };
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req
            .dither_method
            .as_deref()
            .unwrap_or(if req.dither { "bayer4" } else { "none" });
        let base_seed = random_seed(req.seed);
        let fixed_pal = get_palette(&data_dir, req.palette.as_deref());

        let total_stages = 2 + variants + if prop_count > 0 { 1 } else { 0 };
        self.comfy.reset_cancel();

        let run_biome_res: Result<Value> = async {
            let check_cancel = || -> Result<()> {
                if self.comfy.is_cancelled() {
                    anyhow::bail!("Biome generation cancelled");
                }
                Ok(())
            };

            let tile_profile = image_profile(&cfg, "tile", req.image_model.as_deref());
            let gen_one = |prompt_str: String, seed: u64, lora_strength: Option<f64>| {
                let cfg_c = cfg.clone();
                let neg = req.negative_prompt.clone();
                let profile = tile_profile.clone();
                async move {
                    let raws = self
                        .run_image_gen(
                            &cfg_c,
                            WorkflowParams {
                                prompt: prompt_str,
                                width: 1024,
                                height: 1024,
                                seed,
                                steps: req.steps,
                                cfg: req.cfg,
                                batch: 1,
                                init_image: None,
                                mask_image: None,
                                denoise: 1.0,
                                unet: None,
                                clip: None,
                                vae: None,
                                lora: None,
                                lora_strength,
                                sampler: None,
                                scheduler: None,
                                shift: None,
                                profile,
                                negative_prompt: neg,
                                ..Default::default()
                            },
                        )
                        .await?;
                    raws.into_iter()
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("No tile generated"))
                }
            };

            let mut stage_idx = 1u32;
            check_cancel()?;
            self.comfy
                .set_batch_stage(stage_idx, total_stages, "Base ground")
                .await;
            let base_prompt = if req.raw_prompt && !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                prompt::apply_prompt_template(
                    prompt::build_tile_role_prompt(
                        &req.prompt,
                        prompt::TileRole::FlatGround,
                        colors as u32,
                        size,
                        "",
                        &req.era,
                        "even",
                        &req.custom_prompt,
                    ),
                    &s.prompt_prefix,
                    &s.prompt_suffix,
                )
            };
            let base_raw = gen_one(base_prompt, base_seed, Self::texture_lora_strength(req.lora_strength)).await?;

            let mut variant_raws = Vec::with_capacity(variants as usize);
            let var_hints = [
                "subtle grass tufts and clover",
                "tiny wildflowers and pebbles",
                "dappled moss patches",
                "worn earth speckles",
            ];
            for vi in 0..variants {
                stage_idx += 1;
                check_cancel()?;
                self.comfy
                    .set_batch_stage(stage_idx, total_stages, &format!("Ground variant {}", vi + 1))
                    .await;
                let extra_hint = var_hints[(vi as usize) % var_hints.len()];
                let vp = prompt::apply_prompt_template(
                    prompt::build_tile_role_prompt(
                        &req.prompt,
                        prompt::TileRole::FlatGround,
                        colors as u32,
                        size,
                        extra_hint,
                        &req.era,
                        "even",
                        "",
                    ),
                    &s.prompt_prefix,
                    &s.prompt_suffix,
                );
                variant_raws.push(gen_one(vp, base_seed.wrapping_add((vi as u64) + 1), Self::texture_lora_strength(req.lora_strength)).await?);
            }

            stage_idx += 1;
            check_cancel()?;
            self.comfy
                .set_batch_stage(stage_idx, total_stages, "Path & transitions")
                .await;
            let path_subj = if req.path_prompt.trim().is_empty() {
                format!("dirt path matching {}", req.prompt.trim())
            } else {
                req.path_prompt.trim().to_string()
            };
            let pp = prompt::apply_prompt_template(
                prompt::build_tile_role_prompt(
                    &path_subj,
                    prompt::TileRole::PathTransition,
                    colors as u32,
                    size,
                    "",
                    &req.era,
                    "even",
                    "",
                ),
                &s.prompt_prefix,
                &s.prompt_suffix,
            );
            let path_raw = gen_one(pp, base_seed.wrapping_add(100), Self::texture_lora_strength(req.lora_strength)).await?;

            let props_raw = if prop_count > 0 {
                stage_idx += 1;
                check_cancel()?;
                self.comfy
                    .set_batch_stage(stage_idx, total_stages, "Scatter props")
                    .await;
                let props_subj = if req.props_prompt.trim().is_empty() {
                    format!(
                        "{} scatter props: pebbles, tufts, wildflowers, small bush",
                        req.prompt.trim()
                    )
                } else {
                    req.props_prompt.trim().to_string()
                };
                let sp = prompt::apply_prompt_template(
                    prompt::build_tile_role_prompt(
                        &props_subj,
                        prompt::TileRole::ScatterProp,
                        colors as u32,
                        size,
                        "",
                        &req.era,
                        "even",
                        "",
                    ),
                    &s.prompt_prefix,
                    &s.prompt_suffix,
                );
                Some(gen_one(sp, base_seed.wrapping_add(200), req.lora_strength).await?)
            } else {
                None
            };

            let slug = req.prompt.trim();
            let composed = compose_biome_from_raw(
                &base_raw,
                &variant_raws,
                &path_raw,
                props_raw.as_ref(),
                prop_count,
                size,
                colors,
                fixed_pal.as_deref(),
                mode,
                req.band,
                layout,
                edge_mode,
                req.power_of_two,
                req.dither,
                use_dm,
                use_cs,
                slug,
                s.key_tolerance,
                &s.outline_color,
            )?;

            let aid = new_id();
            let sheet_bytes = pipeline::encode(&composed.sheet)?;
            let mut files: Vec<(String, Vec<u8>)> = vec![
                ("raw_ground.png".into(), pipeline::encode(&base_raw)?),
                ("raw_path.png".into(), pipeline::encode(&path_raw)?),
                ("sprite.png".into(), sheet_bytes.clone()),
                ("tileset.png".into(), sheet_bytes),
                ("preview.png".into(), pipeline::encode(&composed.preview)?),
                ("biome.json".into(), serde_json::to_vec_pretty(&composed.atlas_json)?),
                ("biome.tsx".into(), composed.tsx.into_bytes()),
                ("biome_tileset.tres".into(), composed.tres.into_bytes()),
            ];
            let mut raw_var_names = Vec::with_capacity(variant_raws.len());
            for (vi, vraw) in variant_raws.iter().enumerate() {
                let rname = format!("raw_var_{vi:02}.png");
                raw_var_names.push(rname.clone());
                files.push((rname, pipeline::encode(vraw)?));
            }
            if let Some(ref praw) = props_raw {
                files.push(("raw_props.png".into(), pipeline::encode(praw)?));
            }
            let file_refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();

            self.store(
                &cfg,
                &aid,
                "biome",
                slug,
                file_refs,
                json!({
                    "prompt": req.prompt,
                    "path_prompt": path_subj,
                    "size": size,
                    "tile_size": size,
                    "colors": composed.biome_pal.len(),
                    "palette": composed.biome_pal,
                    "palette_name": req.palette.as_deref().unwrap_or("auto"),
                    "era": req.era,
                    "mode": mode,
                    "band": req.band,
                    "dither": req.dither,
                    "dither_method": use_dm,
                    "color_space": use_cs,
                    "layout": composed.layout_str,
                    "edge_style": composed.edge_style_str,
                    "variants": variants,
                    "props": composed.props_actual,
                    "raw_variant_files": raw_var_names,
                    "has_raw_props": props_raw.is_some(),
                    "cols": composed.cols,
                    "rows": composed.rows,
                    "tile_count": composed.tile_count,
                    "width": composed.sheet.width(),
                    "height": composed.sheet.height(),
                    "power_of_two": req.power_of_two,
                    "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
                }),
            )
        }
        .await;

        self.comfy.set_progress(crate::comfy::JobProgress::default()).await;
        run_biome_res
    }

    pub async fn edit_sprite(&self, req: EditReq) -> Result<Value> {
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let src = pipeline::decode(&req.image_bytes)?;
        let w = req.size.unwrap_or(src.width()).clamp(8, 1024);
        let h = ((src.height() as f32 * (w as f32 / src.width().max(1) as f32)).round() as u32).max(1);
        let colors = req.colors.clamp(2, 64);
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req.dither_method.as_deref().unwrap_or("none");
        let use_tol = req.key_tolerance.unwrap_or(s.key_tolerance);

        let mut fixed = get_palette(&data_dir, req.palette.as_deref());
        let mut blend_src_pal: Option<Vec<String>> = None;
        if fixed.is_none() && req.keep_palette {
            let px = pipeline::opaque_pixels(&src);
            if !px.is_empty() {
                if req.blend_palette {
                    let k = (colors / 2).max(2).min(px.len());
                    let pal = pipeline::kmeans_palette(&px, k, 18, 7, use_cs);
                    blend_src_pal = Some(pal.into_iter().map(pipeline::rgb_to_hex).collect());
                } else {
                    let pal = pipeline::kmeans_palette(&px, colors.min(px.len()).max(2), 18, 7, use_cs);
                    fixed = Some(pal.into_iter().map(pipeline::rgb_to_hex).collect());
                }
            }
        }

        let p = if req.raw_prompt {
            if !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                req.instruction.trim().to_string()
            }
        } else if !req.custom_prompt.trim().is_empty() {
            req.custom_prompt.trim().to_string()
        } else {
            prompt::apply_prompt_template(
                prompt::build_edit_prompt(&req.instruction, colors as u32, w, &req.era, ""),
                &s.prompt_prefix,
                &s.prompt_suffix,
            )
        };
        let mask_img = match &req.mask_bytes {
            Some(mb) => Some(pipeline::decode(mb)?),
            None => None,
        };
        let seed = random_seed(req.seed);
        let eff_steps = req.steps.unwrap_or_else(|| {
            ((s.steps as f32) / req.strength.max(0.45)).round().clamp(s.steps as f32, 16.0) as u32
        });

        let raw = if cfg.comfy.mode == ConnectionMode::Mock {
            mock::generate_from_image(&p, &src, req.strength, Some(seed), 1024, mask_img.as_ref())
        } else if cfg.comfy.mode == ConnectionMode::Cloud {
            let neg = req.negative_prompt.as_deref().unwrap_or(&s.negative_prompt);
            let imgs = self
                .cloud
                .generate_images(&cfg.cloud, &p, neg, 1024, 1024, seed, Some(eff_steps), 1, Some(&src))
                .await?;
            imgs.into_iter().next().ok_or_else(|| anyhow::anyhow!("Cloud edit returned no image"))?
        } else {
            let _g = self.gpu_lock.lock().await;
            let gen_sz = 1024u32;
            let r = (gen_sz as f32 / src.width().max(1) as f32).min(gen_sz as f32 / src.height().max(1) as f32);
            let nw = ((src.width() as f32 * r).round() as u32).max(1);
            let nh = ((src.height() as f32 * r).round() as u32).max(1);
            let small = imageops::resize(&src, nw, nh, if r > 1.0 { FilterType::Nearest } else { FilterType::Triangle });
            let mut canvas = RgbaImage::from_pixel(gen_sz, gen_sz, Rgba([255, 255, 255, 255]));
            imageops::overlay(&mut canvas, &small, ((gen_sz - nw) / 2) as i64, ((gen_sz - nh) / 2) as i64);
            let init_name = self.comfy.upload_image(pipeline::encode(&canvas)?, None).await?;
            let mask_name = if let Some(mk) = &mask_img {
                let m_res = imageops::resize(mk, nw, nh, FilterType::Nearest);
                let mut plate = RgbaImage::from_pixel(gen_sz, gen_sz, Rgba([0, 0, 0, 255]));
                imageops::overlay(&mut plate, &m_res, ((gen_sz - nw) / 2) as i64, ((gen_sz - nh) / 2) as i64);
                let m_fname = format!("polypix_mask_{}.png", &Uuid::new_v4().simple().to_string()[..10]);
                Some(self.comfy.upload_image(pipeline::encode(&plate)?, Some(&m_fname)).await?)
            } else {
                None
            };
            let wf = build_image_workflow(
                &cfg,
                &WorkflowParams {
                    prompt: p.clone(),
                    width: gen_sz,
                    height: gen_sz,
                    seed,
                    steps: Some(eff_steps),
                    cfg: req.cfg,
                    batch: 1,
                    init_image: Some(init_name),
                    mask_image: mask_name,
                    denoise: req.strength.clamp(0.15, 0.95) as f64,
                    unet: None,
                    clip: None,
                    vae: None,
                    lora: None,
                    lora_strength: req.lora_strength,
                    sampler: None,
                    scheduler: None,
                    shift: None,
                    negative_prompt: req.negative_prompt.clone(),
                    ..Default::default()
                },
            );
            let save_id = detect_save_node(&wf, &cfg.pipeline.custom_video_save_node);
            let imgs = self.comfy.run_workflow_ws(wf, &save_id, 420).await?;
            pipeline::decode(&imgs[0])?
        };

        let work = pipeline::trim(&pipeline::chroma_key(&raw, None, use_tol, s.erode_px, "smart"), 0);
        if let Some(src_pal) = blend_src_pal {
            let new_px = pipeline::opaque_pixels(&work);
            let mut merged = src_pal;
            if !new_px.is_empty() {
                let rem = (colors - merged.len()).max(2).min(new_px.len());
                let extra = pipeline::kmeans_palette(&new_px, rem, 14, 7, use_cs);
                for rgb in extra {
                    let hx = pipeline::rgb_to_hex(rgb);
                    if !merged.contains(&hx) && merged.len() < colors {
                        merged.push(hx);
                    }
                }
            }
            fixed = Some(merged);
        }
        let (mut art, meta) = pipeline::to_pixel_art(
            &work,
            Some(w),
            None,
            colors,
            fixed.as_deref(),
            false,
            req.outline,
            "auto",
            use_cs,
            Some(use_dm),
            1.0,
            req.outline_mode.as_deref(),
            req.outline_color.as_deref().unwrap_or(&s.outline_color),
            false,
            1,
            1,
            "none",
        );
        art = pipeline::fit_canvas(&art, w, h, "bottom_center");
        if mask_img.is_some() {
            art = pipeline::apply_mask(&pipeline::fit_canvas(&src, w, h, "bottom_center"), &art, mask_img.as_ref());
        }

        let aid = new_id();
        let preview_scale = (512 / art.width().max(art.height()).max(1)).clamp(1, 8);
        let mut files = vec![
            ("source.png", pipeline::encode(&raw)?),
            ("sprite.png", pipeline::encode(&art)?),
            ("preview.png", pipeline::encode(&pipeline::checker_preview(&art, preview_scale))?),
            ("before.png", req.image_bytes),
        ];
        if let Some(mk) = &mask_img {
            files.push(("mask.png", pipeline::encode(&pipeline::fit_canvas(mk, w, h, "bottom_center"))?));
        }
        self.store(
            &cfg,
            &aid,
            "edit",
            &req.instruction,
            files,
            json!({
                "prompt": p, "instruction": req.instruction, "strength": req.strength,
                "size": w, "colors": colors, "palette": meta.palette,
                "palette_name": req.palette.as_deref().unwrap_or("auto"),
                "seed": req.seed, "grid": meta.grid,
                "width": art.width(), "height": art.height(), "masked": mask_img.is_some(),
                "outline": req.outline,
                "outline_mode": req.outline_mode.as_deref().unwrap_or(if req.outline { "dark" } else { "none" }),
                "outline_color": req.outline_color.as_deref().unwrap_or(&s.outline_color),
                "dither_method": use_dm, "color_space": use_cs,
                "key_tolerance": use_tol, "erode_px": s.erode_px,
                "keep_palette": req.keep_palette, "blend_palette": req.blend_palette,
                "original_resolution": false,
                "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            }),
        )
    }

    pub async fn animate(&self, req: AnimateReq) -> Result<Value> {
        if !req.pose_template.trim().is_empty() {
            return self.animate_keyposes(req).await;
        }
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let frames = req.frames.clamp(2, 12);
        let size = req.size.clamp(8, 512);
        let colors = req.colors.clamp(2, 64);
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req.dither_method.as_deref().unwrap_or("none");
        let eff_anchor = prompt::resolve_anim_anchor(&req.anchor, &req.style, &req.motion);
        let use_tol = req.key_tolerance.unwrap_or_else(|| s.key_tolerance.max(48));
        let use_erode = req.erode_px.unwrap_or(s.erode_px);
        let (nh_pos, nh_neg) = prompt::non_humanoid_clause(req.non_humanoid, &req.style);
        let eff_neg = if nh_neg.is_empty() {
            req.negative_prompt.clone()
        } else {
            let base_neg = req.negative_prompt.as_deref().unwrap_or(&s.negative_prompt);
            Some(if base_neg.trim().is_empty() {
                nh_neg.to_string()
            } else {
                format!("{base_neg}, {nh_neg}")
            })
        };
        let p = if req.raw_prompt {
            if !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                req.prompt.trim().to_string()
            }
        } else if !req.custom_prompt.trim().is_empty() {
            req.custom_prompt.trim().to_string()
        } else {
            let mut base = prompt::build_sheet_prompt(
                &req.prompt,
                &req.motion,
                frames,
                &req.style,
                &req.view,
                colors as u32,
                size,
                &req.era,
                &req.shading,
                &req.facing,
                req.impact,
                eff_anchor,
                "",
            );
            if !nh_pos.is_empty() {
                base.push_str(", ");
                base.push_str(nh_pos);
            }
            prompt::apply_prompt_template(base, &s.prompt_prefix, &s.prompt_suffix)
        };
        let count = req.count.clamp(1, 4);
        let cw = ((frames * 256).clamp(1536, 2048) / 16) * 16;
        let base_seed = random_seed(req.seed);

        let mut base_fixed_pal = get_palette(&data_dir, req.palette.as_deref());
        let mut palette_locked = false;
        let mut locked_palette_vec: Option<Vec<String>> = None;
        if base_fixed_pal.is_none() && req.keep_palette {
            if let Some(ref bytes) = req.ref_image_bytes {
                if let Ok(ref_im) = pipeline::decode(bytes) {
                    if let Some(pal) = palette_from_ref_image(&ref_im, colors, use_cs) {
                        locked_palette_vec = Some(pal.clone());
                        base_fixed_pal = Some(pal);
                        palette_locked = true;
                    }
                }
            }
        }

        let m_low = req.motion.to_ascii_lowercase();
        let is_jump = ["jump", "leap", "hop", "bounce"].iter().any(|k| m_low.contains(k));
        let is_death = m_low.contains("death");
        let norm_h = req.stabilize && !is_jump && !is_death;
        let preserve_elev = is_jump;
        let omode = req
            .outline_mode
            .as_deref()
            .unwrap_or(if req.outline { "dark" } else { "none" });
        let outline_col = req.outline_color.as_deref().unwrap_or(&s.outline_color);

        let (grid_cols, grid_rows) = if req.layout_guide {
            if frames <= 4 {
                (frames.max(1), 1)
            } else if frames <= 6 {
                (3, 2)
            } else if frames <= 8 {
                (4, 2)
            } else if frames <= 10 {
                (5, 2)
            } else {
                (6, 2)
            }
        } else {
            (frames.max(1), 1)
        };
        let eff_p = if req.layout_guide && !req.raw_prompt {
            prompt::build_layout_sheet_prompt(&p, grid_cols, grid_rows, frames)
        } else {
            p.clone()
        };
        let ref_anchor_im = req
            .ref_image_bytes
            .as_ref()
            .and_then(|b| pipeline::decode(b).ok());

        self.comfy.reset_cancel();
        let mut records = Vec::new();
        for idx in 0..count {
            if idx > 0 && self.comfy.is_cancelled() {
                break;
            }
            if count > 1 {
                self.comfy
                    .set_batch_stage(idx + 1, count, &format!("Take {}", idx + 1))
                    .await;
            }
            let take_seed = base_seed.wrapping_add(idx as u64);

            let (raw_w, raw_h, layout_init, layout_denoise) = if req.layout_guide {
                let lw = grid_cols * 256;
                let lh = grid_rows * 256;
                let guide = pipeline::make_sheet_layout_guide(
                    grid_cols,
                    grid_rows,
                    256,
                    256,
                    ref_anchor_im.as_ref(),
                    Rgba([255, 255, 255, 255]),
                );
                let den = if ref_anchor_im.is_some() { 0.88 } else { 0.94 };
                (lw, lh, Some(guide), den)
            } else {
                (cw, 768, None, 1.0)
            };

            let raw = if cfg.comfy.mode == ConnectionMode::Mock {
                if req.layout_guide {
                    let row_raw = mock::generate_sheet(&eff_p, frames, frames * 128, 128, Some(take_seed));
                    let row_cells = pipeline::slice_grid_cells(&row_raw, frames, 1);
                    pipeline::compose_grid_plate(&row_cells, grid_cols, grid_rows, raw_w, raw_h, [255, 255, 255], 0.78, "bottom_center")
                } else {
                    mock::generate_sheet(&eff_p, frames, cw, 768, Some(take_seed))
                }
            } else {
                let raws = self
                    .run_image_gen_with_guide(
                        &cfg,
                        WorkflowParams {
                            prompt: eff_p.clone(),
                            width: raw_w,
                            height: raw_h,
                            seed: take_seed,
                            steps: req.steps,
                            cfg: req.cfg,
                            batch: 1,
                            init_image: None,
                            mask_image: None,
                            denoise: layout_denoise,
                            unet: None,
                            clip: None,
                            vae: None,
                            lora: None,
                            lora_strength: req.lora_strength,
                            sampler: None,
                            scheduler: None,
                            shift: None,
                            negative_prompt: eff_neg.clone(),
                            ..Default::default()
                        },
                        layout_init.as_ref(),
                    )
                    .await?;
                raws.into_iter().next().ok_or_else(|| anyhow::anyhow!("No sheet generated"))?
            };

            let bg_key = pipeline::dominant_border_color(&raw);
            let keyed = pipeline::chroma_key(&raw, None, use_tol, use_erode, "smart");
            let no_floor = pipeline::strip_floor_line(&keyed);
            let work = pipeline::defringe_matte(&no_floor, bg_key, 0.85);
            let mut pieces_pos = if req.layout_guide {
                pipeline::extract_layout_figures(&work, grid_cols, grid_rows, frames as usize)
                    .into_iter()
                    .map(|c| (c, 0u32))
                    .collect()
            } else {
                pipeline::frames_from_sheet_positioned(&work, frames as usize)
            };
            let cleaned_pos: Vec<(RgbaImage, u32)> = pieces_pos
                .iter()
                .map(|(x, elev)| {
                    let k = pipeline::keep_main(x, 0.12);
                    let d = pipeline::drop_islands(&k, 0.004);
                    let df = pipeline::defringe_matte(&d, bg_key, 0.85);
                    (pipeline::trim(&df, 0), *elev)
                })
                .filter(|(x, _)| x.width() > 2 && x.height() > 2)
                .collect();
            if cleaned_pos.len() >= 2 {
                pieces_pos = cleaned_pos;
            }
            let pieces = pipeline::stabilize_frames_with_elevations(&pieces_pos, norm_h, eff_anchor, preserve_elev, 2);

            let (out_frames, fixed) = finalize_anim_frames(
                pieces,
                size,
                colors,
                base_fixed_pal.clone(),
                use_cs,
                use_dm,
                omode,
                outline_col,
                bg_key,
                eff_anchor,
                req.original_resolution,
                false,
                req.anti_boil,
                0,
                0,
            );

            let beat_durations = prompt::compute_beat_durations(&req.motion, out_frames.len(), req.fps, req.impact);
            let sheet_img = pipeline::strip(&out_frames, 0);
            let fw = out_frames.first().map(|f| f.width()).unwrap_or(size);
            let fh = out_frames.first().map(|f| f.height()).unwrap_or(size);
            let gif_scale = (128 / fw.max(fh).max(1)).max(1);
            let gif = pipeline::make_gif_with_durations(&out_frames, req.fps, Some(&beat_durations), gif_scale)?;

            let aid = new_id();
            let mut owned_names = Vec::new();
            let mut files = vec![
                ("source.png".to_string(), pipeline::encode(&raw)?),
                ("sheet.png".to_string(), pipeline::encode(&sheet_img)?),
                ("anim.gif".to_string(), gif),
            ];
            for (i, f) in out_frames.iter().enumerate() {
                let fnm = format!("frame_{i:02}.png");
                owned_names.push(fnm.clone());
                files.push((fnm, pipeline::encode(f)?));
            }

            let file_refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            let rec = self.store(
                &cfg,
                &aid,
                "animation",
                &req.prompt,
                file_refs,
                json!({
                    "prompt": p, "motion": req.motion, "style": req.style, "view": req.view, "era": req.era,
                    "frames": out_frames.len(), "fps": req.fps, "size": size, "colors": colors,
                    "frame_width": fw, "frame_height": fh,
                    "original_resolution": req.original_resolution,
                    "anchor": eff_anchor, "impact": req.impact, "stabilize": req.stabilize,
                    "frame_durations": beat_durations,
                    "palette": fixed, "palette_name": req.palette.as_deref().unwrap_or("auto"),
                    "palette_locked": palette_locked, "locked_palette": locked_palette_vec,
                    "key_tolerance": use_tol, "erode_px": use_erode,
                    "color_space": use_cs, "dither_method": use_dm,
                    "outline": omode != "none", "outline_mode": omode, "outline_color": outline_col,
                    "anti_boil": req.anti_boil, "non_humanoid": req.non_humanoid,
                    "layout_guide": req.layout_guide, "grid_cols": grid_cols, "grid_rows": grid_rows,
                    "seed": take_seed, "width": sheet_img.width(), "height": sheet_img.height(),
                    "frame_files": owned_names,
                    "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
                }),
            )?;
            records.push(rec);
        }
        if count > 1 {
            self.comfy
                .set_progress(crate::comfy::JobProgress::default())
                .await;
        }
        if records.is_empty() {
            bail!("Animation cancelled");
        }
        let mut primary = records[0].clone();
        if records.len() > 1 {
            if let Some(obj) = primary.as_object_mut() {
                obj.insert("variants".into(), Value::Array(records));
            }
        }
        Ok(primary)
    }

    /// Key-pose animation: authored skeletons (see `poses.rs`) drive the
    /// Z-Image Fun ControlNet, so the model draws windup / contact /
    /// follow-through exactly, and holds set the timing.
    pub async fn animate_keyposes(&self, req: AnimateReq) -> Result<Value> {
        const STRIP_CELL: (u32, u32) = (384, 512);
        const SOLO_CELL: (u32, u32) = (576, 768);
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let tpl = poses::find_template(&req.pose_template)
            .ok_or_else(|| anyhow::anyhow!("Unknown pose template '{}'", req.pose_template.trim()))?;
        let keys = tpl.keys;
        let n = keys.len();
        let per_pose = req.keypose_mode.trim().eq_ignore_ascii_case("per_pose");
        let pose_view = poses::PoseView::from_view(&req.view);
        let mirror = matches!(req.facing.trim().to_ascii_lowercase().as_str(), "left" | "west");
        let weapon = req.weapon_guide.unwrap_or(tpl.weapon);
        let key_names: Vec<&str> = keys.iter().map(|k| k.name).collect();
        let holds: Vec<u32> = keys.iter().map(|k| k.hold).collect();

        let size = req.size.clamp(8, 512);
        let colors = req.colors.clamp(2, 64);
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req.dither_method.as_deref().unwrap_or("none");
        let motion = if req.motion.trim().is_empty() || req.motion.trim() == "walking" {
            tpl.motion.to_string()
        } else {
            req.motion.trim().to_string()
        };
        let eff_anchor = prompt::resolve_anim_anchor(&req.anchor, &req.style, &motion);
        let use_tol = req.key_tolerance.unwrap_or_else(|| s.key_tolerance.max(48));
        let use_erode = req.erode_px.unwrap_or(s.erode_px);
        let (nh_pos, nh_neg) = prompt::non_humanoid_clause(req.non_humanoid, &req.style);
        let eff_neg = if nh_neg.is_empty() {
            req.negative_prompt.clone()
        } else {
            let base_neg = req.negative_prompt.as_deref().unwrap_or(&s.negative_prompt);
            Some(if base_neg.trim().is_empty() { nh_neg.to_string() } else { format!("{base_neg}, {nh_neg}") })
        };
        let (cols, rows) = if per_pose { (1, 1) } else { poses::key_grid(n) };
        let ref_anchor_im = req.ref_image_bytes.as_ref().and_then(|b| pipeline::decode(b).ok());
        let prompt_only = req.pose_control == Some(false);
        let use_control = !prompt_only
            && !matches!(cfg.comfy.mode, ConnectionMode::Cloud | ConnectionMode::Mock)
            && !s.controlnet_patch.trim().is_empty();
        // The Fun ControlNet patch is Z-Image only; prompt-only keys use the
        // requested model (a Krea anchor -> Krea keys, no refine needed).
        let pose_profile = if prompt_only {
            image_profile(&cfg, &req.style, req.image_model.as_deref())
        } else {
            z_image_profile(&cfg)
        };
        let pose_model = pose_profile.clone().unwrap_or_else(|| cfg.pipeline.workflow_profile.clone());
        // Opt-in in-context identity: the anchor sits in a locked first cell
        // (noise mask keeps it) and the pose cells are drawn beside it. Off by
        // default: on the GPU (Krea anchor, Z-Image pose pass) it flattened the
        // figures into plain silhouettes and pulled in background clutter.
        // Mock runs exercise the same layout so tests cover the crop.
        let ref_cell = ref_anchor_im.is_some()
            && rows == 1
            && req.reference_cell.unwrap_or(false)
            && (use_control || cfg.comfy.mode == ConnectionMode::Mock);
        let cue_list = keys
            .iter()
            .map(|k| {
                let cue = poses::key_cue(tpl.id, k.name);
                if cue.is_empty() { k.name.to_string() } else { format!("{} ({cue})", k.name) }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let pose_motion = format!("{motion}, {n} distinct key poses: {}", key_names.join(", "));
        let p = if !req.custom_prompt.trim().is_empty() {
            req.custom_prompt.trim().to_string()
        } else if req.raw_prompt {
            req.prompt.trim().to_string()
        } else {
            let mut base = prompt::build_sheet_prompt(
                &req.prompt,
                &pose_motion,
                if per_pose { 1 } else { n as u32 },
                &req.style,
                &req.view,
                colors as u32,
                size,
                &req.era,
                &req.shading,
                &req.facing,
                true,
                eff_anchor,
                "",
            );
            if !nh_pos.is_empty() {
                base.push_str(", ");
                base.push_str(nh_pos);
            }
            prompt::apply_prompt_template(base, &s.prompt_prefix, &s.prompt_suffix)
        };
        let custom = !req.custom_prompt.trim().is_empty() || req.raw_prompt;
        let eff_p = if per_pose || req.raw_prompt {
            p.clone()
        } else if ref_cell {
            let mut x = prompt::build_layout_sheet_prompt(&p, cols + 1, rows, n as u32 + 1);
            if !custom {
                x.push_str(&format!(
                    ", the first cell is the character reference sprite, the other {n} cells show the exact same character with the same armor, helmet, colors, proportions and weapon, key poses left to right: {cue_list}"
                ));
            }
            x
        } else {
            let mut x = prompt::build_layout_sheet_prompt(&p, cols, rows, n as u32);
            if !custom {
                x.push_str(&format!(", key poses left to right: {cue_list}"));
            }
            x
        };
        // Per-pose passes describe ONE figure; the sheet wording above made the
        // model tile many tiny figures into a single-pose canvas.
        let single_pose_prompt = |key: &str| -> String {
            if custom {
                return p.clone();
            }
            let cue = poses::key_cue(tpl.id, key);
            let cue = if cue.is_empty() { String::new() } else { format!(": {cue}") };
            let lead = if ref_cell {
                format!(
                    "two cells side by side, the left cell is the character reference sprite, the right cell shows the exact same character with the same armor, helmet, colors, proportions and weapon, one full-body figure per cell, {motion}, {key} key pose{cue}, dynamic action pose, no other figures"
                )
            } else {
                format!(
                    "exactly one single full-body character centered alone in the frame, {motion}, {key} key pose{cue}, dynamic action pose, not a sprite sheet, no other figures"
                )
            };
            let extra = format!(
                "{lead}{}",
                if nh_pos.is_empty() { String::new() } else { format!(", {nh_pos}") }
            );
            prompt::apply_prompt_template(
                prompt::build_sprite_prompt(
                    &req.prompt, &req.style, &req.view, colors as u32, size, &extra, "transparent",
                    &req.era, &req.shading, "auto", &req.facing, None, "",
                ),
                &s.prompt_prefix,
                &s.prompt_suffix,
            )
        };

        // Prompt-only keys: the pose has to lead, short and concrete. The long
        // sheet/sprite wording buried the cues at the end and Krea drew the
        // anchor's neutral stance in every key (GPU test).
        let facing_phrase = if pose_view == poses::PoseView::Side {
            if mirror { "side view facing left" } else { "side view facing right" }
        } else {
            "three-quarter front view"
        };
        let prompt_keys_prompt = |ks: &[poses::KeyPose]| -> String {
            let character = req.prompt.trim();
            let cue_of = |k: &poses::KeyPose| {
                let c = poses::key_cue(tpl.id, k.name);
                if c.is_empty() { k.name.to_string() } else { c.to_string() }
            };
            let body = if ks.len() == 1 {
                format!(
                    "{}, {} key pose of a {motion}. Character: {character}. One full-body figure, {facing_phrase}, whole weapon visible, small in frame with empty margin around it, pixel art game sprite, flat colors, plain white background",
                    cue_of(&ks[0]),
                    ks[0].name,
                )
            } else {
                let panels = ks
                    .iter()
                    .enumerate()
                    .map(|(i, k)| format!("panel {}: {}, {}", i + 1, k.name, cue_of(k)))
                    .collect::<Vec<_>>()
                    .join("; ");
                format!(
                    "{} different poses of one {motion}, {panels}. {} panels in one row, every panel shows the same character in a different pose. Character: {character}. {facing_phrase}, full body, whole weapon visible, empty margin around each figure, pixel art game sprites, flat colors, plain white background",
                    ks.len(),
                    ks.len(),
                )
            };
            prompt::apply_prompt_template(body, &s.prompt_prefix, &s.prompt_suffix)
        };

        let mut fixed_pal = get_palette(&data_dir, req.palette.as_deref());
        let mut palette_locked = false;
        let mut locked_palette_vec: Option<Vec<String>> = None;
        if fixed_pal.is_none() && req.keep_palette {
            if let Some(ref bytes) = req.ref_image_bytes {
                if let Ok(ref_im) = pipeline::decode(bytes) {
                    if let Some(pal) = palette_from_ref_image(&ref_im, colors, use_cs) {
                        locked_palette_vec = Some(pal.clone());
                        fixed_pal = Some(pal);
                        palette_locked = true;
                    }
                }
            }
        }
        let omode = req.outline_mode.as_deref().unwrap_or(if req.outline { "dark" } else { "none" });
        let outline_col = req.outline_color.as_deref().unwrap_or(&s.outline_color);
        let seed = random_seed(req.seed);
        let white = Rgba([255, 255, 255, 255]);
        let refine_model = req
            .refine_model
            .as_deref()
            .map(|m| m.trim().to_ascii_lowercase())
            .filter(|m| m == "krea2" || m == "krea");
        let refine_denoise = s.krea_refine_denoise.clamp(0.0, 1.0);
        let refine_krea = refine_model.is_some()
            && pose_model != "krea2"
            && refine_denoise > 0.0
            && !matches!(cfg.comfy.mode, ConnectionMode::Cloud | ConnectionMode::Mock);
        let mut pose_raws: Vec<RgbaImage> = Vec::new();

        // One generation per pass: the whole strip, or one pass per key.
        let passes: Vec<(usize, usize)> = if per_pose { (0..n).map(|i| (i, i + 1)).collect() } else { vec![(0, n)] };
        let (cell_w, cell_h) = if per_pose { SOLO_CELL } else { STRIP_CELL };
        self.comfy.reset_cancel();
        let mut raws: Vec<RgbaImage> = Vec::new();
        let mut sources: Vec<RgbaImage> = Vec::new();
        let mut controls: Vec<RgbaImage> = Vec::new();
        let mut pass_prompts: Vec<String> = Vec::new();
        for (pi, (a, b)) in passes.iter().enumerate() {
            if pi > 0 && self.comfy.is_cancelled() {
                bail!("Animation cancelled");
            }
            if passes.len() > 1 {
                self.comfy
                    .set_batch_stage(pi as u32 + 1, passes.len() as u32, &format!("Key pose {}", keys[*a].name))
                    .await;
            }
            let control = poses::render_pose_sheet(&keys[*a..*b], pose_view, mirror, cols, rows, cell_w, cell_h, weapon);
            let pass_prompt = if prompt_only && !custom {
                prompt_keys_prompt(&keys[*a..*b])
            } else if per_pose {
                single_pose_prompt(keys[*a].name)
            } else {
                eff_p.clone()
            };
            let gen_cols = if ref_cell { cols + 1 } else { cols };
            let (init, mask) = match (ref_cell, ref_anchor_im.as_ref()) {
                (true, Some(anchor)) => {
                    let (plate, mask) = pipeline::compose_turnaround_ref_and_mask(
                        anchor, gen_cols, 1, gen_cols * cell_w, cell_h, [255, 255, 255], "bottom_center",
                    );
                    (plate, Some(mask))
                }
                _ => (
                    pipeline::make_sheet_layout_guide(
                        cols, rows, cell_w, cell_h,
                        if prompt_only { None } else { ref_anchor_im.as_ref() },
                        white,
                    ),
                    None,
                ),
            };
            let gen_control = if ref_cell {
                hcat(&RgbaImage::from_pixel(cell_w, cell_h, Rgba([0, 0, 0, 255])), &control)
            } else {
                control.clone()
            };
            let raw = if cfg.comfy.mode == ConnectionMode::Mock {
                let row_raw = mock::generate_sheet(&pass_prompt, (b - a) as u32, (b - a) as u32 * 128, 128, Some(seed));
                let row_cells = pipeline::slice_grid_cells(&row_raw, (b - a) as u32, 1);
                let poses_plate = pipeline::compose_grid_plate(&row_cells, cols, rows, cols * cell_w, rows * cell_h, [255, 255, 255], 0.72, "bottom_center");
                if ref_cell {
                    let ref_plate = image::imageops::crop_imm(&init, 0, 0, cell_w, cell_h).to_image();
                    hcat(&ref_plate, &poses_plate)
                } else {
                    poses_plate
                }
            } else {
                let control_image = if use_control {
                    Some(self.comfy.upload_image(pipeline::encode(&gen_control)?, None).await?)
                } else {
                    None
                };
                let mask_image = match mask.as_ref() {
                    Some(m) => {
                        let fname = format!("polypix_pose_mask_{}.png", &Uuid::new_v4().simple().to_string()[..10]);
                        Some(self.comfy.upload_image(pipeline::encode(m)?, Some(&fname)).await?)
                    }
                    None => None,
                };
                let out = self
                    .run_image_gen_with_guide(
                        &cfg,
                        WorkflowParams {
                            prompt: pass_prompt.clone(),
                            width: gen_cols * cell_w,
                            height: rows * cell_h,
                            seed,
                            steps: req.steps,
                            cfg: req.cfg,
                            batch: 1,
                            // With pose control the skeleton must win: an anchor
                            // plate at 0.9 kept its neutral arms and view (GPU test),
                            // so identity comes from the one-pass strip, the prompt
                            // and the palette lock instead. Without control the
                            // anchor plate is the only guidance, so keep it.
                            denoise: if use_control || prompt_only { 1.0 } else if ref_anchor_im.is_some() { 0.9 } else { 0.95 },
                            lora_strength: req.lora_strength,
                            negative_prompt: eff_neg.clone(),
                            control_image,
                            mask_image,
                            profile: pose_profile.clone(),
                            ..Default::default()
                        },
                        Some(&init),
                    )
                    .await?;
                let posed = out.into_iter().next().ok_or_else(|| anyhow::anyhow!("No key-pose image generated"))?;
                if refine_krea {
                    // The pose pass is Z-Image (the ControlNet patch is Z-Image
                    // only); a light Krea pass on the same prompt and seed
                    // repaints it in the Krea anchor's look and keeps the poses.
                    if passes.len() > 1 {
                        self.comfy
                            .set_batch_stage(pi as u32 + 1, passes.len() as u32, &format!("Refine {}", keys[*a].name))
                            .await;
                    }
                    pose_raws.push(posed.clone());
                    let out = self
                        .run_image_gen_with_guide(
                            &cfg,
                            WorkflowParams {
                                prompt: pass_prompt.clone(),
                                width: posed.width(),
                                height: posed.height(),
                                seed,
                                batch: 1,
                                denoise: refine_denoise,
                                negative_prompt: eff_neg.clone(),
                                profile: Some("krea2".into()),
                                ..Default::default()
                            },
                            Some(&posed),
                        )
                        .await?;
                    out.into_iter().next().ok_or_else(|| anyhow::anyhow!("No refined key-pose image generated"))?
                } else {
                    posed
                }
            };
            // Drop the reference cell: only the pose cells are frames.
            let poses_raw = if ref_cell && raw.width() > cell_w {
                image::imageops::crop_imm(&raw, raw.width() - cols * cell_w, 0, cols * cell_w, raw.height()).to_image()
            } else {
                raw.clone()
            };
            sources.push(raw);
            raws.push(poses_raw);
            controls.push(gen_control);
            pass_prompts.push(pass_prompt);
        }
        if passes.len() > 1 {
            self.comfy.set_progress(crate::comfy::JobProgress::default()).await;
        }

        let bg_key = pipeline::dominant_border_color(&raws[0]);
        let mut pieces_pos: Vec<(RgbaImage, u32)> = Vec::new();
        for raw in &raws {
            let keyed = pipeline::chroma_key(raw, None, use_tol, use_erode, "smart");
            let work = pipeline::defringe_matte(&pipeline::strip_floor_line(&keyed), bg_key, 0.85);
            let want = if per_pose { 1 } else { n };
            for fig in pipeline::extract_layout_figures(&work, cols, rows, want) {
                let k = pipeline::keep_main(&fig, 0.12);
                let d = pipeline::drop_islands(&k, 0.004);
                let df = pipeline::defringe_matte(&d, bg_key, 0.85);
                pieces_pos.push((pipeline::trim(&df, 0), 0));
            }
        }
        pieces_pos.retain(|(x, _)| x.width() > 2 && x.height() > 2);
        if pieces_pos.is_empty() {
            bail!("No figures found in the key-pose render");
        }
        let pieces = pipeline::stabilize_frames_with_elevations(&pieces_pos, req.stabilize, eff_anchor, false, 2);
        let (out_frames, fixed) = finalize_anim_frames(
            pieces, size, colors, fixed_pal, use_cs, use_dm, omode, outline_col, bg_key, eff_anchor,
            req.original_resolution, false, req.anti_boil, 0, 0,
        );
        let durations = if out_frames.len() == n {
            poses::hold_durations(keys, req.fps)
        } else {
            prompt::compute_beat_durations(&motion, out_frames.len(), req.fps, true)
        };

        let source = if sources.len() == 1 { sources[0].clone() } else { pipeline::strip(&sources, 0) };
        let pose_source = match pose_raws.len() {
            0 => None,
            1 => Some(pose_raws[0].clone()),
            _ => Some(pipeline::strip(&pose_raws, 0)),
        };
        let control_sheet = if controls.len() == 1 { controls[0].clone() } else { pipeline::strip(&controls, 0) };
        let sheet_img = pipeline::strip(&out_frames, 0);
        let fw = out_frames.first().map(|f| f.width()).unwrap_or(size);
        let fh = out_frames.first().map(|f| f.height()).unwrap_or(size);
        let gif_scale = (128 / fw.max(fh).max(1)).max(1);
        let gif = pipeline::make_gif_with_durations(&out_frames, req.fps, Some(&durations), gif_scale)?;

        let aid = new_id();
        let mut owned_names = Vec::new();
        let mut files = vec![
            ("source.png".to_string(), pipeline::encode(&source)?),
            ("sheet.png".to_string(), pipeline::encode(&sheet_img)?),
            ("anim.gif".to_string(), gif),
        ];
        if !prompt_only {
            files.push(("pose_guide.png".to_string(), pipeline::encode(&control_sheet)?));
        }
        if let Some(ps) = pose_source.as_ref() {
            files.push(("pose_pass.png".to_string(), pipeline::encode(ps)?));
        }
        for (i, f) in out_frames.iter().enumerate() {
            let fnm = format!("frame_{i:02}.png");
            owned_names.push(fnm.clone());
            files.push((fnm, pipeline::encode(f)?));
        }
        let file_refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        let mut meta = json!({
                "prompt": if per_pose || prompt_only { pass_prompts.first().cloned().unwrap_or_default() } else { eff_p.clone() },
                "motion": motion, "style": req.style, "view": req.view, "era": req.era,
                "frames": out_frames.len(), "fps": req.fps, "size": size, "colors": colors,
                "frame_width": fw, "frame_height": fh,
                "original_resolution": req.original_resolution,
                "anchor": eff_anchor, "impact": true, "stabilize": req.stabilize,
                "frame_durations": durations,
                "palette": fixed, "palette_name": req.palette.as_deref().unwrap_or("auto"),
                "palette_locked": palette_locked, "locked_palette": locked_palette_vec,
                "key_tolerance": use_tol, "erode_px": use_erode,
                "color_space": use_cs, "dither_method": use_dm,
                "outline": omode != "none", "outline_mode": omode, "outline_color": outline_col,
                "anti_boil": req.anti_boil, "non_humanoid": req.non_humanoid,
        });
        let extra = json!({
                "method": if prompt_only { "prompt_keys" } else { "keyposes" }, "pose_template": tpl.id, "keypose_mode": if per_pose { "per_pose" } else { "strip" },
                "pass_prompts": pass_prompts,
                "image_model": pose_model, "prompt_only": prompt_only,
                "key_names": key_names, "holds": holds, "weapon_guide": weapon, "pose_control": use_control,
                "reference_cell": ref_cell,
                "refine_model": refine_model, "refined": refine_krea,
                "refine_denoise": if refine_krea { Some(refine_denoise) } else { None },
                "grid_cols": cols, "grid_rows": rows,
                "seed": seed, "width": sheet_img.width(), "height": sheet_img.height(),
                "frame_files": owned_names,
                "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        });
        if let (Some(m), Value::Object(x)) = (meta.as_object_mut(), extra) {
            m.extend(x);
        }
        self.store(&cfg, &aid, "animation", &req.prompt, file_refs, meta)
    }

    /// Posed still on the Wan plate: the character drawn in `pose` (see
    /// `poses::pose_still`) by the Z-Image Fun ControlNet pass, refined with
    /// Krea when that is the main model, keyed and put on a clean plate at
    /// the anchor's scale and pixel grid with the feet where the anchor's
    /// are. Returns the plate and the posed figure's height over the
    /// anchor's on the plate.
    #[allow(clippy::too_many_arguments)]
    async fn pose_still_plate(
        &self,
        cfg: &AppConfig,
        req: &VideoReq,
        pose: &str,
        hero: &RgbaImage,
        video_size: u32,
        anchor: &str,
        fill: f32,
        seed: u64,
    ) -> Result<(RgbaImage, f32, Vec<RgbaImage>, f32)> {
        const GEN: u32 = 768;
        let mut passes: Vec<RgbaImage> = Vec::new();
        let (key, cue) = poses::pose_still(pose).ok_or_else(|| anyhow::anyhow!("Unknown pose still '{pose}'"))?;
        let s = &cfg.pipeline;
        let sz = video_size.max(64);
        let bg = pipeline::pick_contrasting_key_color(hero);
        let pl = pipeline::wan_plate_placement(hero.width(), hero.height(), sz, anchor, fill);
        let (cx, ground) = (pl.x as f32 + pl.w as f32 / 2.0, (pl.y + pl.h as i64) as f32);
        let px = if pl.scale >= 1.0 { pl.scale.round() as u32 } else { 1 };
        let view = poses::PoseView::from_view(&req.view);
        // The rig's standing body is ~1 unit tall: px per unit in the pass.
        let unit = GEN as f32 * 0.62;
        let fig = if cfg.comfy.mode == ConnectionMode::Mock {
            // Mock: the anchor at pass scale, squashed for a crouch.
            let k = unit / hero.height().max(1) as f32;
            let squash = if pose == "crouch" { 0.65 } else { 0.92 };
            let w = ((hero.width() as f32 * k).round() as u32).max(1);
            let h = ((hero.height() as f32 * k * squash).round() as u32).max(1);
            image::imageops::resize(hero, w, h, image::imageops::FilterType::Nearest)
        } else {
            if cfg.comfy.mode == ConnectionMode::Cloud || s.controlnet_patch.trim().is_empty() {
                bail!("pose stills need the local Z-Image ControlNet patch");
            }
            let mut control = RgbaImage::from_pixel(GEN, GEN, Rgba([0, 0, 0, 255]));
            poses::draw_pose_at(
                &mut control, &key, view, false, (0, 0, GEN, GEN), GEN as f32 / 2.0, GEN as f32 * 0.94, unit,
                (GEN as f32 / 128.0).max(2.0), false,
            );
            let facing = if view == poses::PoseView::Side { "side view facing right" } else { "three-quarter front view" };
            // Drawn on the plate's key colour: on white, white highlights and
            // eyes were keyed out (GPU round 11).
            let bg_desc = match bg {
                [240, 0, 240] => "plain solid bright magenta #F000F0 chroma background",
                [0, 180, 255] => "plain solid bright cyan #00B4FF chroma background",
                _ => "plain solid bright green #00E640 chroma background",
            };
            let prompt = prompt::apply_prompt_template(
                format!(
                    "{cue}, {} pose. Character: {}. One full-body figure, {facing}, whole weapon visible, same hair, outfit and colours as the reference, pixel art game sprite, flat colors, no floor line, no ground shadow, no drop shadow, {bg_desc}",
                    key.name,
                    req.prompt.trim()
                ),
                &s.prompt_prefix,
                &s.prompt_suffix,
            );
            let control_image = Some(self.comfy.upload_image(pipeline::encode(&control)?, None).await?);
            // Guide: the whole anchor at the skeleton's standing scale and
            // feet. No guide lost the character (GPU round 10); only the head
            // and torso lost the legs, helmet and cape (round 13).
            let mut guide = RgbaImage::from_pixel(GEN, GEN, Rgba([bg[0], bg[1], bg[2], 255]));
            let gk = unit / hero.height().max(1) as f32;
            let (gw, gh) = (((hero.width() as f32 * gk).round() as u32).max(1), (unit.round() as u32).max(1));
            let g = image::imageops::resize(hero, gw, gh, image::imageops::FilterType::Lanczos3);
            image::imageops::overlay(&mut guide, &g, (GEN as i64 - gw as i64) / 2, (GEN as f32 * 0.94) as i64 - gh as i64);
            passes.push(guide.clone());
            passes.push(control.clone());
            let out = self
                .run_image_gen_with_guide(
                    cfg,
                    WorkflowParams {
                        prompt: prompt.clone(),
                        width: GEN,
                        height: GEN,
                        seed,
                        batch: 1,
                        denoise: s.pose_still_denoise.clamp(0.3, 1.0),
                        control_image,
                        // Full strength with the anchor guide kept the knight
                        // and followed the skeleton best (GPU round 11).
                        control_strength: Some(1.0),
                        profile: z_image_profile(cfg),
                        ..Default::default()
                    },
                    Some(&guide),
                )
                .await?;
            let mut posed = out.into_iter().next().ok_or_else(|| anyhow::anyhow!("No pose still generated"))?;
            passes.push(posed.clone());
            // Much lighter than key poses: 0.65 turned the elf's hair blond
            // (round 11) and 0.5 stood a squat back up (round 12).
            let refine = s.krea_refine_denoise.clamp(0.0, 0.3);
            let krea_anchor = cfg.pipeline.workflow_profile == "krea2"
                || image_profile(cfg, &req.style, req.image_model.as_deref()).as_deref() == Some("krea2");
            if refine > 0.0 && krea_anchor {
                // Same as key poses: a light Krea pass repaints the Z-Image
                // figure in the Krea anchor's look and keeps the pose.
                let out = self
                    .run_image_gen_with_guide(
                        cfg,
                        WorkflowParams {
                            prompt,
                            width: GEN,
                            height: GEN,
                            seed,
                            batch: 1,
                            denoise: refine,
                            profile: Some("krea2".into()),
                            ..Default::default()
                        },
                        Some(&posed),
                    )
                    .await?;
                if let Some(r) = out.into_iter().next() {
                    posed = r;
                    passes.push(posed.clone());
                }
            }
            let bgk = pipeline::dominant_border_color(&posed);
            let mut keyed = pipeline::chroma_key(&posed, Some(bgk), s.key_tolerance.max(68), s.erode_px, "global");
            keyed = pipeline::remove_enclosed_chroma(&keyed, bgk, 0.12);
            pipeline::despill_pale(&mut keyed, bgk);
            let work = pipeline::defringe_matte(&pipeline::strip_floor_line(&keyed), bgk, 0.85);
            let k = pipeline::keep_main(&work, 0.12);
            let d = pipeline::drop_islands(&k, 0.004);
            // No palette snap: it mapped drifted blond hair to skin (round 12).
            pipeline::trim(&pipeline::defringe_matte(&d, bgk, 0.85), 0)
        };
        if fig.width() < 3 || fig.height() < 3 {
            bail!("No figure found in the pose still");
        }
        // Sized to the pose's height ratio: the pass draws the figure as tall
        // as its guide whatever the pose (126% without a guide in round 10,
        // 89-100% with the standing anchor in round 12). This was the best
        // GPU result (round 11: 69% crouch, leaning knight run), though the
        // crouch reads a little like shrinking.
        let want = poses::pose_height_ratio(&key, view);
        let drawn = fig.height() as f32 / unit;
        let ratio = want;
        tracing::info!("pose still {pose}: drawn {drawn:.2} of standing, wanted {want:.2}, used {ratio:.2}");
        let fig_scale = pl.h as f32 * ratio / fig.height() as f32;
        let plate = pipeline::place_pose_on_plate(&fig, fig_scale, px, sz, cx, ground, bg);
        Ok((plate, fig.height() as f32 * fig_scale / pl.h.max(1) as f32, passes, drawn))
    }

    pub async fn animate_video(&self, req: VideoReq) -> Result<Value> {
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let is_moe = s.video_workflow_profile.eq_ignore_ascii_case("wan22_i2v_14b_moe");
        let is_custom_vid = s.video_workflow_profile.eq_ignore_ascii_case("custom");
        let use_chroma_plate = is_moe || is_custom_vid;
        let frames = req.frames.clamp(2, 24);
        let fps = req.fps.clamp(4, 24);
        let size = req.size.clamp(8, 512);
        let colors = req.colors.clamp(2, 64);
        let video_size = if use_chroma_plate {
            let base = if req.video_size == 480 { 512 } else { req.video_size };
            ((base.clamp(256, 768) / 16) * 16).max(256)
        } else {
            ((req.video_size.clamp(256, 768) / 32) * 32).max(256)
        };
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req.dither_method.as_deref().unwrap_or("none");
        let eff_anchor = prompt::resolve_anim_anchor(&req.anchor, &req.style, &req.motion);
        let use_tol = req.key_tolerance.unwrap_or_else(|| s.key_tolerance.max(48));
        let use_erode = req.erode_px.unwrap_or(s.erode_px);

        let source = req.source_asset_id.as_deref().map(AssetId::parse).transpose()?;
        let init = source_or_canvas(&cfg.assets_dir_path(), source, req.init_bytes.as_deref())?;
        let m_low = req.motion.to_ascii_lowercase();
        let is_jump = ["jump", "leap", "hop", "bounce"].iter().any(|k| m_low.contains(k));
        let is_destroy = m_low
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| {
                matches!(
                    w,
                    "explode" | "explosion" | "blast" | "shatter" | "crumble" | "destroy" | "death" | "die" | "defeat" | "collapse"
                )
            });
        let eff_loop = req.loop_anim && !is_destroy;
        let is_cyclic = m_low
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| {
                matches!(
                    w,
                    "walk" | "walking" | "stride" | "run" | "running" | "sprint" | "idle" | "breathing" | "fly" | "flying" | "hover" | "float" | "swim"
                        | "channel" | "channeling" | "channelling" | "meditate" | "meditating"
                )
            });
        let has_build_up = m_low
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| matches!(w, "run" | "running" | "sprint" | "channel" | "channeling" | "channelling" | "meditate" | "meditating"));
        let length = if is_moe && is_cyclic && eff_loop {
            if frames <= 8 { 21u32 } else { 29u32 }
        } else if frames >= 10 {
            41u32
        } else {
            33u32
        };
        let eff_shift = if is_moe {
            s.wan_shift.clamp(1.0, 12.0)
        } else {
            (s.wan_shift - ((req.motion_gain - 1.0) as f64) * 0.8).clamp(6.8, 8.5)
        };
        let (nh_pos, nh_neg) = prompt::non_humanoid_clause(req.non_humanoid, &req.style);
        let eff_vid_neg = if nh_neg.is_empty() {
            req.negative_prompt.clone()
        } else {
            let base_neg = req.negative_prompt.as_deref().unwrap_or(&s.video_negative_prompt);
            Some(if base_neg.trim().is_empty() {
                nh_neg.to_string()
            } else {
                format!("{base_neg}, {nh_neg}")
            })
        };
        let mut p = if req.raw_prompt {
            if !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                req.prompt.trim().to_string()
            }
        } else if !req.custom_prompt.trim().is_empty() {
            req.custom_prompt.trim().to_string()
        } else {
            let mut base = prompt::build_video_prompt_ex(
                &req.prompt,
                &req.motion,
                colors as u32,
                &req.era,
                &req.style,
                &req.view,
                req.impact,
                eff_anchor,
                "",
            );
            if req.motion_gain >= 1.5 {
                base.push_str(", clear deliberate limb movement and smooth follow-through");
            }
            if eff_loop && !base.contains("Seamless loop") {
                base.push_str(", seamless start-to-end loop");
            }
            if !nh_pos.is_empty() {
                base.push_str(", ");
                base.push_str(nh_pos);
            }
            prompt::apply_prompt_template(base, &s.prompt_prefix, &s.prompt_suffix)
        };
        let seed = random_seed(req.seed);

        let plate_fill = if is_jump {
            0.54
        } else if is_destroy {
            0.56
        } else if eff_anchor == "center" {
            0.58
        } else {
            0.68
        };
        let mut start_hero: Option<RgbaImage> = None;
        let start_plate = if let Some(ref im) = init {
            let mut clean = if pipeline::has_transparent_border(im) {
                im.clone()
            } else {
                let bg = pipeline::dominant_border_color(im);
                let mut k = pipeline::chroma_key(im, Some(bg), use_tol.min(28), use_erode.min(1), "flood");
                if k.get_pixel(0, 0)[3] == 0 {
                    k = pipeline::remove_enclosed_pure_bg(&k, bg, 18);
                }
                pipeline::defringe_matte(&k, bg, 0.85)
            };
            clean = pipeline::trim(&clean, 0);
            let has_opaque = clean.width() > 2 && clean.height() > 2 && clean.pixels().any(|p| p[3] > 127);
            let use_im = if has_opaque {
                start_hero = Some(clean.clone());
                clean
            } else {
                start_hero = Some(im.clone());
                im.clone()
            };
            let plate = if use_chroma_plate {
                let key_rgb = pipeline::pick_contrasting_key_color(&use_im);
                pipeline::prepare_wan_start_plate_with_bg(&use_im, video_size, eff_anchor, key_rgb, plate_fill)
            } else {
                pipeline::prepare_wan_start_plate(&use_im, video_size, eff_anchor)
            };
            Some(plate)
        } else if !req.raw_prompt
            && cfg.comfy.mode != ConnectionMode::Mock
            && cfg.comfy.mode != ConnectionMode::Cloud
        {
            let hero_backdrop = if use_chroma_plate {
                prompt::pick_prompt_chroma_backdrop(&req.prompt)
            } else {
                "transparent"
            };
            let hero_extra = match req.style.as_str() {
                "building" | "prop" | "vehicle" => {
                    "intact complete structure, clean readable silhouette, no floor shadow, no ground shadow, no contact shadow"
                }
                "creature" => {
                    "full body, dynamic readable pose, clean silhouette, no floor shadow, no ground shadow, no contact shadow"
                }
                "effect" => "centered crisp visual effect core, clean edges, no ground shadow",
                _ => "athletic ready pose, full body, no floor shadow, no ground shadow, no contact shadow, clean background between legs",
            };
            let hero_prompt = prompt::apply_prompt_template(
                prompt::build_sprite_prompt(
                    &req.prompt,
                    &req.style,
                    &req.view,
                    colors as u32,
                    size,
                    hero_extra,
                    hero_backdrop,
                    &req.era,
                    "auto",
                    "auto",
                    "auto",
                    None,
                    "",
                ),
                &s.prompt_prefix,
                &s.prompt_suffix,
            );
            let hero_raws = self
                .run_image_gen(
                    &cfg,
                    WorkflowParams {
                        prompt: hero_prompt,
                        width: 768,
                        height: 768,
                        seed,
                        steps: None,
                        cfg: None,
                        batch: 1,
                        init_image: None,
                        mask_image: None,
                        denoise: 1.0,
                        unet: None,
                        clip: None,
                        vae: None,
                        lora: None,
                        lora_strength: None,
                        sampler: None,
                        scheduler: None,
                        shift: None,
                        negative_prompt: None,
                        ..Default::default()
                    },
                )
                .await?;
            if let Some(hero_raw) = hero_raws.into_iter().next() {
                let hbg = pipeline::dominant_border_color(&hero_raw);
                let hbg_sat = hbg[0].max(hbg[1]).max(hbg[2]).saturating_sub(hbg[0].min(hbg[1]).min(hbg[2]));
                let mut h = if hbg_sat >= 100 {
                    let mut g = pipeline::chroma_key(&hero_raw, Some(hbg), 68, 0, "global");
                    g = pipeline::strip_floor_line(&g);
                    g = pipeline::defringe_matte(&g, hbg, 1.0);
                    g = pipeline::erode_alpha(&g, 1);
                    pipeline::defringe_matte(&g, hbg, 0.85)
                } else {
                    let hero_tol = use_tol.min(34);
                    let mut f = pipeline::chroma_key(&hero_raw, Some(hbg), hero_tol, 0, "flood");
                    f = pipeline::remove_enclosed_pure_bg(&f, hbg, 22);
                    f = pipeline::strip_floor_line(&f);
                    f = pipeline::chroma_key(&f, Some(hbg), hero_tol, 0, "flood");
                    f = pipeline::defringe_matte(&f, hbg, 1.0);
                    f = pipeline::erode_alpha(&f, 1);
                    pipeline::defringe_matte(&f, hbg, 0.85)
                };
                h = pipeline::keep_main(&h, 0.12);
                h = pipeline::drop_islands(&h, 0.004);
                h = pipeline::trim(&h, 0);
                if h.width() > 2 && h.height() > 2 {
                    let pl = if use_chroma_plate {
                        let key_rgb = pipeline::pick_contrasting_key_color(&h);
                        pipeline::prepare_wan_start_plate_with_bg(&h, video_size, eff_anchor, key_rgb, plate_fill)
                    } else {
                        pipeline::prepare_wan_start_plate(&h, video_size, eff_anchor)
                    };
                    start_hero = Some(h);
                    Some(pl)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        // Posed still (crouch / run): Wan's own crouch and run stay shallow
        // and upright on chibi characters (GPU round 9).
        let pose_id: Option<String> = req
            .pose_start
            .as_deref()
            .map(|x| x.trim().to_ascii_lowercase())
            .filter(|x| poses::pose_still(x).is_some() && use_chroma_plate && start_hero.is_some());
        if let Some(pid) = pose_id.as_deref() {
            if req.custom_prompt.trim().is_empty() && !req.raw_prompt {
                if let Some(pp) = prompt::pose_video_prompt(&req.prompt, &req.motion, &req.view, pid) {
                    p = pp;
                }
            }
        }
        if use_chroma_plate && !req.raw_prompt {
            if let Some(ref hero) = start_hero {
                let key_rgb = pipeline::pick_contrasting_key_color(hero);
                let bg_desc = match key_rgb {
                    [240, 0, 240] => "plain solid bright magenta #F000F0 chroma background",
                    [0, 180, 255] => "plain solid bright cyan #00B4FF chroma background",
                    _ => "plain solid bright green #00E640 chroma background",
                };
                // Custom prompts get the plate's colour too: a hand-written
                // background that doesn't match the plate breaks the key.
                let known = [
                    "plain solid pure white #FFFFFF background",
                    "plain solid bright magenta #F000F0 chroma background",
                    "plain solid bright cyan #00B4FF chroma background",
                    "plain solid bright green #00E640 chroma background",
                ];
                if known.iter().any(|k| p.contains(k)) {
                    for k in known {
                        p = p.replace(k, bg_desc);
                    }
                } else if !req.custom_prompt.trim().is_empty() {
                    p = format!("{}, {bg_desc}", p.trim_end().trim_end_matches(['.', ',']));
                }
            }
        }
        let mut pose_plate: Option<RgbaImage> = None;
        let mut pose_ratio = 1.0f32;
        let mut pose_passes: Vec<RgbaImage> = Vec::new();
        let mut pose_drawn = 0f32;
        if let (Some(pid), Some(hero)) = (pose_id.as_deref(), start_hero.as_ref()) {
            match self.pose_still_plate(&cfg, &req, pid, hero, video_size, eff_anchor, plate_fill, seed).await {
                Ok((pl, r, ps, d)) => {
                    pose_plate = Some(pl);
                    pose_ratio = r;
                    pose_passes = ps;
                    pose_drawn = d;
                }
                Err(e) => tracing::warn!("pose still '{pid}' failed, animating from the anchor: {e:#}"),
            }
        }
        if req.pose_only {
            let pp = pose_plate.as_ref().ok_or_else(|| anyhow::anyhow!("No pose still (pose_start crouch|run and an anchor are needed)"))?;
            let dir = data_dir.join("_pose_previews");
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(format!("{}-{}.png", pose_id.as_deref().unwrap_or("pose"), seed));
            std::fs::write(&path, pipeline::encode(pp)?)?;
            let stem = format!("{}-{}", pose_id.as_deref().unwrap_or("pose"), seed);
            if let Some(sp) = start_plate.as_ref() {
                std::fs::write(dir.join(format!("{stem}-start.png")), pipeline::encode(sp)?)?;
            }
            // Guide, skeleton, ControlNet pass, refine: for tuning.
            for (i, ps) in pose_passes.iter().enumerate() {
                std::fs::write(dir.join(format!("{stem}-pass{i}.png")), pipeline::encode(ps)?)?;
            }
            return Ok(json!({ "pose_plate": path.to_string_lossy(), "pose_ratio": pose_ratio, "pose_drawn": pose_drawn, "seed": seed }));
        }
        let pose_mode: Option<&str> = pose_plate.as_ref().and(pose_id.as_deref());
        let pose_is_end = pose_mode == Some("crouch");
        // Run loops on the pose (start = end = pose); a crouch ends on it.
        let cond_img = if pose_mode.is_some() && !pose_is_end {
            pose_plate.as_ref()
        } else {
            start_plate.as_ref().or(init.as_ref())
        };
        let eff_body_px = if pose_mode.is_some() && !pose_is_end {
            req.body_px.map(|b| ((b as f32 * pose_ratio).round() as u32).max(1))
        } else {
            req.body_px
        };
        let count = req.count.clamp(1, 4);
        let use_end_lock = is_moe && req.loop_lock && eff_loop && !is_destroy && cond_img.is_some();
        // One-shot dodge and cast end on the start frame, so the weapon and
        // stance come back (a cast lost its sword on one seed).
        let use_return_lock = is_moe && !eff_loop && pose_mode.is_none() && cond_img.is_some() && prompt::is_return_move(&m_low);
        // Side-view video prompts say "facing right".
        let facing = (req.view == "side").then_some(1.0f32);

        let mut base_fixed_pal = get_palette(&data_dir, req.palette.as_deref());
        let mut palette_locked = false;
        if base_fixed_pal.is_none() && req.keep_palette && !is_destroy {
            if let Some(ref im) = start_hero.as_ref().or(init.as_ref()) {
                if let Some(pal) = palette_from_ref_image(im, colors, use_cs) {
                    base_fixed_pal = Some(pal);
                    palette_locked = true;
                }
            }
        }
        let omode = req
            .outline_mode
            .as_deref()
            .unwrap_or(if req.outline { "dark" } else { "none" });
        let outline_col = req.outline_color.as_deref().unwrap_or(&s.outline_color);

        let uploaded_init_name = if cfg.comfy.mode != ConnectionMode::Mock && cfg.comfy.mode != ConnectionMode::Cloud {
            if let Some(im) = cond_img {
                Some(self.comfy.upload_image(pipeline::encode(im)?, None).await?)
            } else {
                None
            }
        } else {
            None
        };
        let uploaded_end_name = match (pose_is_end, pose_plate.as_ref()) {
            (true, Some(pp)) if cfg.comfy.mode != ConnectionMode::Mock && cfg.comfy.mode != ConnectionMode::Cloud => {
                Some(self.comfy.upload_image(pipeline::encode(pp)?, None).await?)
            }
            _ => None,
        };

        self.comfy.reset_cancel();
        let mut records = Vec::new();
        for idx in 0..count {
            if idx > 0 && self.comfy.is_cancelled() {
                break;
            }
            if count > 1 {
                self.comfy
                    .set_batch_stage(idx + 1, count, &format!("Take {}", idx + 1))
                    .await;
            }
            let mut take_seed = seed.wrapping_add(idx as u64);
            let mut check_fails: Vec<String> = Vec::new();
            let mut check_failed = false;
            let raw_frames = loop {
            let raw_frames = if cfg.comfy.mode == ConnectionMode::Mock {
                mock::generate_video(&p, video_size, video_size, length, Some(take_seed), cond_img)
            } else if cfg.comfy.mode == ConnectionMode::Cloud {
                let neg = eff_vid_neg.as_deref().unwrap_or(&s.video_negative_prompt);
                self.cloud
                    .generate_video_frames(&cfg.cloud, &p, neg, video_size, video_size, length, take_seed, cond_img)
                    .await?
            } else {
                let _g = self.gpu_lock.lock().await;
                let wf = build_wan_workflow_ex(
                    &cfg,
                    &p,
                    video_size,
                    video_size,
                    length,
                    take_seed,
                    uploaded_init_name.as_deref(),
                    req.steps,
                    req.video_cfg,
                    Some(eff_shift),
                    eff_vid_neg.as_deref(),
                    (use_end_lock || use_return_lock) && !pose_is_end,
                    uploaded_end_name.as_deref(),
                );
                let save_id = detect_save_node(&wf, &cfg.pipeline.custom_video_save_node);
                let bytes = self.comfy.run_workflow_ws(wf, &save_id, 2400).await?;
                let mut v = Vec::with_capacity(bytes.len());
                for b in bytes {
                    v.push(pipeline::decode(&b)?);
                }
                v
            };
            // Dodges that kick or step forward get new seeds (elf, GPU tests).
            match pipeline::move_check(&raw_frames, &req.motion, facing) {
                Some(why) if check_fails.len() < MOVE_CHECK_RETRIES && !self.comfy.is_cancelled() => {
                    tracing::info!("seed {take_seed}: {why}; trying another seed");
                    check_fails.push(format!("seed {take_seed}: {why}"));
                    take_seed = take_seed.wrapping_add(7919);
                }
                Some(why) => {
                    check_fails.push(format!("seed {take_seed}: {why}"));
                    check_failed = true;
                    break raw_frames;
                }
                None => break raw_frames,
            }
            };

            // Run and channel loops start from the standing anchor and build up;
            // picking from frame 0 made the loop pop at the wrap (GPU test).
            let build_up = if pose_mode.is_none() && eff_loop && is_cyclic && has_build_up && raw_frames.len() > frames as usize * 2 {
                // The channel orb only appears ~30% in (GPU test); runs settle sooner.
                if m_low.contains("channel") || m_low.contains("meditat") {
                    raw_frames.len() * 3 / 10
                } else {
                    raw_frames.len() / 5
                }
            } else {
                0
            };
            let selected_indices: Vec<usize> = if pose_is_end {
                // The clip goes down into the crouch; play it back up after.
                let half = (frames as usize / 2 + 1).max(2);
                let down = pipeline::pick_video_keyframe_indices(&raw_frames, half, false, false);
                let mut sel = down.clone();
                sel.extend(down.iter().rev().skip(1));
                sel
            } else {
                pipeline::pick_video_keyframe_indices(&raw_frames[build_up..], frames as usize, eff_loop, is_cyclic)
                    .into_iter()
                    .map(|i| i + build_up)
                    .collect()
            };
            let (out_frames, sheet_img, gif, beat_durations, fixed) = pack_video_selection_scaled(
                &raw_frames,
                &selected_indices,
                &req.motion,
                fps,
                size,
                colors,
                base_fixed_pal.clone(),
                use_cs,
                use_dm,
                omode,
                outline_col,
                eff_anchor,
                req.original_resolution,
                req.stabilize,
                req.impact,
                is_jump,
                is_destroy,
                use_tol,
                use_erode,
                req.anti_boil,
                None,
                None,
                None,
                None,
                0,
                0,
                eff_body_px,
                facing,
            )?;
            let fw = out_frames.first().map(|f| f.width()).unwrap_or(size);
            let fh = out_frames.first().map(|f| f.height()).unwrap_or(size);

            let aid = new_id();
            let mut owned_names = Vec::new();
            let mut raw_names = Vec::new();
            let mut files = vec![
                ("source.png".to_string(), pipeline::encode(&raw_frames[0])?),
                ("sheet.png".to_string(), pipeline::encode(&sheet_img)?),
                ("anim.gif".to_string(), gif),
            ];
            if let Some(ref sp) = start_plate {
                files.push(("start_plate.png".to_string(), pipeline::encode(sp)?));
            }
            if let Some(ref pp) = pose_plate {
                files.push(("pose_plate.png".to_string(), pipeline::encode(pp)?));
            }
            for (i, rf) in raw_frames.iter().enumerate() {
                let rfn = format!("raw_{i:02}.png");
                raw_names.push(rfn.clone());
                files.push((rfn, pipeline::encode(rf)?));
            }
            for (i, f) in out_frames.iter().enumerate() {
                let fnm = format!("frame_{i:02}.png");
                owned_names.push(fnm.clone());
                files.push((fnm, pipeline::encode(f)?));
            }
            let file_refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            let mut vmeta = json!({
                    "prompt": p, "motion_prompt": req.motion, "frames": out_frames.len(), "fps": fps,
                    "size": size, "colors": colors, "palette": fixed,
                    "frame_width": fw, "frame_height": fh,
                    "original_resolution": req.original_resolution,
                    "anchor": eff_anchor, "impact": req.impact, "stabilize": req.stabilize,
                    "style": req.style, "view": req.view,
                    "loop": req.loop_anim,
                    "loop_lock": use_end_lock,
                    "anti_boil": req.anti_boil,
                    "non_humanoid": req.non_humanoid,
                    "seed": take_seed,
                    "key_tolerance": use_tol, "erode_px": use_erode,
                    "color_space": use_cs, "dither_method": use_dm,
                    "outline_mode": omode, "outline_color": outline_col,
                    "frame_durations": beat_durations,
                    "palette_name": req.palette.as_deref().unwrap_or("auto"),
                    "palette_locked": palette_locked,
                    "width": sheet_img.width(), "height": sheet_img.height(),
                    "model": if is_custom_vid { "custom-video-workflow" } else if is_moe { "wan2.2-i2v-14b-moe" } else { "wan2.2-ti2v-5b" },
                    "frame_files": owned_names,
                    "raw_frame_files": raw_names,
                    "raw_frame_count": raw_frames.len(),
                    "selected_indices": selected_indices,
                    "rev": 1,
                    "video_frames": raw_frames.len(), "warnings": Vec::<String>::new(),
                    "body_px": eff_body_px,
                    "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            });
            vmeta["pose_start"] = json!(pose_mode);
            vmeta["return_lock"] = json!(use_return_lock);
            if !check_fails.is_empty() {
                vmeta["move_check"] = json!(check_fails);
                if check_failed {
                    vmeta["warnings"] = json!([format!("Every seed tried failed the move check: {}", check_fails.join("; "))]);
                }
            }
            let rec = self.store(&cfg, &aid, "animation", &req.prompt, file_refs, vmeta)?;
            records.push(rec);
        }
        if count > 1 {
            self.comfy
                .set_progress(crate::comfy::JobProgress::default())
                .await;
        }
        if records.is_empty() {
            bail!("Video animation cancelled");
        }
        let mut primary = records[0].clone();
        if records.len() > 1 {
            if let Some(obj) = primary.as_object_mut() {
                obj.insert("variants".into(), Value::Array(records));
            }
        }
        Ok(primary)
    }

    pub async fn repack_video_asset(&self, aid: &str, req: RepackVideoReq) -> Result<Value> {
        validate_asset_id(aid)?;
        let cfg = self.config.read().await.clone();
        let (meta, draft) = revisions::begin(AssetId::parse(aid)?.directory(&cfg.assets_dir_path())?, req.base_rev, DraftInputs::Sources).await?;
        self.repack_from_draft(aid, cfg, meta, draft, req).await
    }

    async fn repack_from_draft(&self, aid: &str, cfg: AppConfig, mut meta: Value, draft: Draft, req: RepackVideoReq) -> Result<Value> {
        let aid_owned = aid.to_string();
        tokio::task::spawn_blocking(move || -> Result<Value> {
            let aid = aid_owned.as_str();
            let data_dir = cfg.data_dir_path();
            let assets_dir = cfg.assets_dir_path();
            let dir = draft.path();
        if directions::is_pack(&meta) {
            bail!("A directional pack is not a single video clip. Use pack reprocessing; legacy packs without temporal sources support only saved-frame resize/FPS.");
        }
        let raw_files = directions::raw_files(&meta)?;
        if raw_files.is_empty() {
            anyhow::bail!("Asset {aid} has no raw clip frames to repack");
        }
        let mut raw_frames = Vec::with_capacity(raw_files.len());
        for f in &raw_files {
            let bytes = std::fs::read(crate::asset_paths::stored_file_in(dir, f)?)?;
            raw_frames.push(pipeline::decode(&bytes)?);
        }

        let orbit = meta["kind"] == "turnaround" && meta["turntable_mode"] == "video_360";
        let motion = meta
            .get("motion_prompt")
            .and_then(|v| v.as_str())
            .unwrap_or(if orbit { "turntable rotation" } else { "walk" })
            .to_string();
        let m_low = motion.to_ascii_lowercase();
        let style = meta.get("style").and_then(|v| v.as_str()).unwrap_or("character");
        let is_jump = ["jump", "leap", "hop", "bounce"].iter().any(|k| m_low.contains(k));
        let is_destroy = m_low
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| {
                matches!(
                    w,
                    "explode" | "explosion" | "blast" | "shatter" | "crumble" | "destroy" | "death" | "die" | "defeat" | "collapse"
                )
            });
        let is_cyclic = m_low
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| {
                matches!(
                    w,
                    "walk" | "walking" | "stride" | "run" | "running" | "sprint" | "idle" | "breathing" | "fly" | "flying" | "hover" | "float" | "swim"
                        | "channel" | "channeling" | "channelling" | "meditate" | "meditating"
                )
            });

        let prev_frames = meta.get("frames").and_then(|v| v.as_u64()).unwrap_or(6) as u32;
        let fps = req
            .fps
            .unwrap_or_else(|| meta.get("fps").and_then(|v| v.as_u64()).unwrap_or(10) as u32)
            .clamp(4, 30);
        let size = req
            .size
            .unwrap_or_else(|| meta.get("size").and_then(|v| v.as_u64()).unwrap_or(64) as u32)
            .clamp(8, 512);
        let original_resolution = req
            .original_resolution
            .unwrap_or_else(|| meta.get("original_resolution").and_then(|v| v.as_bool()).unwrap_or(false));
        let colors = req
            .colors
            .unwrap_or_else(|| meta.get("colors").and_then(|v| v.as_u64()).unwrap_or(24) as usize)
            .clamp(2, 64);
        let loop_flag = req
            .loop_anim
            .unwrap_or_else(|| meta.get("loop").and_then(|v| v.as_bool()).unwrap_or(true));
        let eff_loop = loop_flag && !is_destroy;
        let impact = req
            .impact
            .unwrap_or_else(|| meta.get("impact").and_then(|v| v.as_bool()).unwrap_or(true));
        let stabilize = req
            .stabilize
            .unwrap_or_else(|| meta.get("stabilize").and_then(|v| v.as_bool()).unwrap_or(true));
        let raw_anchor = req
            .anchor
            .as_deref()
            .unwrap_or_else(|| meta.get("anchor").and_then(|v| v.as_str()).unwrap_or("auto"));
        let eff_anchor = prompt::resolve_anim_anchor(raw_anchor, style, &motion);
        let use_tol = req
            .key_tolerance
            .unwrap_or_else(|| meta.get("key_tolerance").and_then(|v| v.as_u64()).unwrap_or(48) as u32);
        let use_erode = req
            .erode_px
            .unwrap_or_else(|| meta.get("erode_px").and_then(|v| v.as_u64()).unwrap_or(1) as u32);
        let key_mode_str = req
            .key_mode
            .as_deref()
            .or_else(|| meta.get("key_mode").and_then(|v| v.as_str()))
            .map(|s| s.to_string());
        let key_color_str = req
            .key_color
            .as_deref()
            .or_else(|| meta.get("key_color").and_then(|v| v.as_str()))
            .unwrap_or("auto")
            .trim()
            .to_string();
        let explicit_key = parse_opt_key_color(Some(&key_color_str));
        let key_color_saved = if explicit_key.is_some() { key_color_str.clone() } else { "auto".into() };
        let matte_mask = resolve_matte_mask(
            dir,
            req.matte_mask_b64.as_deref(),
            req.clear_matte_mask.unwrap_or(false),
        )?;
        let use_cs = req
            .color_space
            .as_deref()
            .unwrap_or_else(|| meta.get("color_space").and_then(|v| v.as_str()).unwrap_or("oklab"))
            .to_string();
        let use_dm = req
            .dither_method
            .as_deref()
            .unwrap_or_else(|| meta.get("dither_method").and_then(|v| v.as_str()).unwrap_or("none"))
            .to_string();
        let omode = if let Some(ref om) = req.outline_mode {
            om.clone()
        } else if let Some(flag) = req.outline {
            if flag { "dark".to_string() } else { "none".to_string() }
        } else {
            meta.get("outline_mode").and_then(|v| v.as_str()).unwrap_or("none").to_string()
        };
        let outline_col = req
            .outline_color
            .as_deref()
            .unwrap_or_else(|| {
                meta.get("outline_color")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&cfg.pipeline.outline_color)
            })
            .to_string();
        let pal_name = req
            .palette
            .as_deref()
            .unwrap_or_else(|| meta.get("palette_name").and_then(|v| v.as_str()).unwrap_or("auto"))
            .to_string();
        let keep_palette = req
            .keep_palette
            .unwrap_or_else(|| meta.get("palette_locked").and_then(|v| v.as_bool()).unwrap_or(false));
        let anti_boil = req
            .anti_boil
            .unwrap_or_else(|| meta.get("anti_boil").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32)
            .clamp(0.0, 1.0);

        let selected_indices: Vec<usize> = match &req.selected_indices {
            _ if orbit => directions::orbit_selection(&meta, &req, raw_frames.len())?,
            Some(v) if !v.is_empty() => v
                .iter()
                .copied()
                .filter(|&i| i < raw_frames.len())
                .take(32)
                .collect(),
            _ if meta.get("kind").and_then(|v| v.as_str()) == Some("turnaround") && req.frames.is_none() => {
                meta.get("selected_indices")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_u64().map(|u| u as usize)).filter(|&i| i < raw_frames.len()).collect())
                    .filter(|v: &Vec<usize>| !v.is_empty())
                    .unwrap_or_else(|| {
                        let target_n = prev_frames.clamp(2, raw_frames.len().min(24) as u32) as usize;
                        (0..target_n).map(|i| ((i as f32) * ((raw_frames.len().saturating_sub(1)) as f32) / (target_n as f32)).round() as usize).collect()
                    })
            }
            // Pose-built clips (a crouch played down and back up) keep their picks.
            _ if meta.get("pose_start").and_then(|v| v.as_str()).is_some() && req.frames.is_none() => meta
                .get("selected_indices")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_u64().map(|u| u as usize)).filter(|&i| i < raw_frames.len()).collect())
                .filter(|v: &Vec<usize>| !v.is_empty())
                .unwrap_or_else(|| pipeline::pick_video_keyframe_indices(&raw_frames, prev_frames.clamp(2, 24) as usize, eff_loop, is_cyclic)),
            _ => {
                let target_n = req.frames.unwrap_or(prev_frames).clamp(2, raw_frames.len().min(24) as u32);
                pipeline::pick_video_keyframe_indices(&raw_frames, target_n as usize, eff_loop, is_cyclic)
            }
        };
        if selected_indices.is_empty() {
            anyhow::bail!("No valid frame indices selected");
        }
        let ai_masks = resolve_ai_video_masks(
            dir,
            req.ai_masks_b64.as_deref(),
            selected_indices.len(),
        )?;

        let mut fixed_pal = get_palette(&data_dir, Some(pal_name.as_str()));
        let mut palette_locked = false;
        if orbit && fixed_pal.is_none() && keep_palette {
            fixed_pal = serde_json::from_value(meta["locked_palette"].clone()).ok();
            palette_locked = fixed_pal.is_some();
        }
        if fixed_pal.is_none() && keep_palette && !is_destroy {
            let sp_path = dir.join("start_plate.png");
            if let Ok(sp_bytes) = std::fs::read(&sp_path) {
                if let Ok(sp_img) = pipeline::decode(&sp_bytes) {
                    let keyed_sp = if pipeline::has_transparent_border(&sp_img) {
                        sp_img
                    } else {
                        let fk = pipeline::dominant_border_color(&sp_img);
                        let fk_sat = fk[0].max(fk[1]).max(fk[2]).saturating_sub(fk[0].min(fk[1]).min(fk[2]));
                        if fk_sat >= 100 {
                            pipeline::chroma_key(&sp_img, Some(fk), 68, 0, "global")
                        } else {
                            pipeline::chroma_key(&sp_img, Some(fk), 32, 0, "flood")
                        }
                    };
                    if let Some(pal) = palette_from_ref_image(&keyed_sp, colors, &use_cs) {
                        fixed_pal = Some(pal);
                        palette_locked = true;
                    }
                }
            }
        }

        let (out_frames, sheet_img, gif, beat_durations, fixed) = pack_video_selection_scaled(
            &raw_frames,
            &selected_indices,
            &motion,
            fps,
            size,
            colors,
            fixed_pal,
            &use_cs,
            &use_dm,
            &omode,
            &outline_col,
            eff_anchor,
            original_resolution,
            stabilize,
            impact,
            is_jump,
            is_destroy,
            use_tol,
            use_erode,
            anti_boil,
            explicit_key,
            key_mode_str.as_deref(),
            matte_mask.as_ref(),
            Some(&ai_masks),
            req.majority_passes.unwrap_or(0),
            req.despeckle_strength.unwrap_or(0),
            // Keep the generation's character scale and facing on repack.
            meta.get("body_px").and_then(|v| v.as_u64()).map(|v| v as u32),
            (meta.get("view").and_then(|v| v.as_str()) == Some("side")).then_some(1.0),
        )?;
        let fw = out_frames.first().map(|f| f.width()).unwrap_or(size);
        let fh = out_frames.first().map(|f| f.height()).unwrap_or(size);

        let mut derived: Vec<(String, Vec<u8>)> = vec![
            ("sheet.png".into(), pipeline::encode(&sheet_img)?),
            ("anim.gif".into(), gif),
        ];

        let mut owned_names = Vec::with_capacity(out_frames.len());
        for (i, f) in out_frames.iter().enumerate() {
            let fnm = format!("frame_{i:02}.png");
            owned_names.push(fnm.clone());
            derived.push((fnm, pipeline::encode(f)?));
        }

        if let Some(obj) = meta.as_object_mut() {
            obj.insert("frames".into(), json!(out_frames.len()));
            obj.insert("fps".into(), json!(fps));
            obj.insert("size".into(), json!(size));
            obj.insert("colors".into(), json!(colors));
            obj.insert("palette".into(), json!(fixed));
            obj.insert("palette_name".into(), json!(pal_name));
            obj.insert("palette_locked".into(), json!(palette_locked));
            obj.insert("frame_width".into(), json!(fw));
            obj.insert("frame_height".into(), json!(fh));
            obj.insert("original_resolution".into(), json!(original_resolution));
            obj.insert("anchor".into(), json!(eff_anchor));
            obj.insert("impact".into(), json!(impact));
            obj.insert("stabilize".into(), json!(stabilize));
            obj.insert("loop".into(), json!(loop_flag));
            obj.insert("anti_boil".into(), json!(anti_boil));
            obj.insert("key_tolerance".into(), json!(use_tol));
            obj.insert("erode_px".into(), json!(use_erode));
            obj.insert("key_color".into(), json!(key_color_saved));
            if let Some(ref km) = key_mode_str {
                obj.insert("key_mode".into(), json!(km));
            }
            obj.insert("has_matte_mask".into(), json!(matte_mask.is_some()));
            obj.insert("has_ai_mask".into(), json!(ai_masks.iter().any(|x| x.is_some())));
            obj.insert("color_space".into(), json!(use_cs));
            obj.insert("dither_method".into(), json!(use_dm));
            obj.insert("outline_mode".into(), json!(omode));
            obj.insert("outline_color".into(), json!(outline_col));
            obj.insert("frame_durations".into(), json!(beat_durations));
            obj.insert("width".into(), json!(sheet_img.width()));
            obj.insert("height".into(), json!(sheet_img.height()));
            obj.insert("frame_files".into(), json!(owned_names));
            obj.insert("selected_indices".into(), json!(selected_indices));
        }
        commit_new_version(draft, &mut meta, derived, req.label.as_deref())?;
        Ok(to_public(&assets_dir, meta))
        })
        .await?
    }

    /// Append poses to a captured orbit without rerendering or replacing its selected frames.
    pub async fn continue_turntable_spin(&self, aid: &str, seed_override: Option<u64>) -> Result<Value> {
        self.continue_turntable_spin_at(aid, seed_override, None).await
    }

    pub async fn continue_turntable_spin_at(&self, aid: &str, seed_override: Option<u64>, base_rev: Option<u64>) -> Result<Value> {
        validate_asset_id(aid)?;
        let cfg = self.config.read().await.clone();
        let s = &cfg.pipeline;
        let assets_dir = cfg.assets_dir_path();
        let (mut meta, draft) = revisions::begin(AssetId::parse(aid)?.directory(&assets_dir)?, base_rev, DraftInputs::ExtendSpin).await?;
        let dir = draft.path();

        anyhow::ensure!(meta["kind"] == "turnaround" && meta["turntable_mode"] == "video_360", "Continue Spin requires a video orbit turnaround");
        let raw_files = directions::raw_files(&meta)?;
        // Fail before contacting the renderer if this saved selection is unusable.
        directions::orbit_selection(&meta, &RepackVideoReq::default(), raw_files.len())?;
        directions::require_spin_inputs(dir, &meta, &raw_files)?;
        let last_name = raw_files
            .last()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Asset {aid} has no raw orbit frames to continue"))?;
        let last_bytes = std::fs::read(crate::asset_paths::stored_file_in(dir, &last_name)?)?;
        let last_raw = pipeline::decode(&last_bytes)?;

        let vp = meta
            .get("prompt")
            .and_then(|v| v.as_str())
            .filter(|x| !x.trim().is_empty())
            .map(|x| x.to_string())
            .unwrap_or_else(|| {
                let title = meta.get("title").and_then(|v| v.as_str()).unwrap_or("subject");
                let st = meta.get("style").and_then(|v| v.as_str()).unwrap_or("character");
                let iso = meta.get("iso_diagonals").and_then(|v| v.as_bool()).unwrap_or(false);
                let nh = meta.get("non_humanoid").and_then(|v| v.as_bool()).unwrap_or(false);
                prompt::build_turntable_video_prompt(title, st, "32bit", iso, nh, "")
            });
        let style = meta.get("style").and_then(|v| v.as_str()).unwrap_or("character").to_string();
        let nh = meta.get("non_humanoid").and_then(|v| v.as_bool()).unwrap_or(false);

        let vid_sz = (last_raw.width().clamp(384, 768) / 16) * 16;
        let start_plate = if last_raw.width() == vid_sz && last_raw.height() == vid_sz {
            last_raw
        } else {
            imageops::resize(&last_raw, vid_sz, vid_sz, FilterType::Lanczos3)
        };

        let is_moe = s.video_workflow_profile.eq_ignore_ascii_case("wan22_i2v_14b_moe");
        let is_obj = matches!(style.as_str(), "building" | "vehicle" | "prop" | "item" | "weapon" | "effect");
        let length: u32 = if is_obj { 49 } else { 33 };
        let eff_shift = if is_moe { s.wan_shift.clamp(1.0, 12.0) } else { 7.4 };
        let seed = random_seed(seed_override);
        let (_, nh_neg) = prompt::non_humanoid_clause(nh, &style);
        let eff_vid_neg = if nh_neg.is_empty() {
            None
        } else {
            let base_neg = &s.video_negative_prompt;
            Some(if base_neg.trim().is_empty() { nh_neg.to_string() } else { format!("{base_neg}, {nh_neg}") })
        };

        let new_frames = if cfg.comfy.mode == ConnectionMode::Mock {
            mock::generate_video(&vp, vid_sz, vid_sz, length, Some(seed), Some(&start_plate))
        } else if cfg.comfy.mode == ConnectionMode::Cloud {
            let neg = eff_vid_neg.as_deref().unwrap_or(&s.video_negative_prompt);
            self.cloud
                .generate_video_frames(&cfg.cloud, &vp, neg, vid_sz, vid_sz, length, seed, Some(&start_plate))
                .await?
        } else {
            let _g = self.gpu_lock.lock().await;
            let init_name = self.comfy.upload_image(pipeline::encode(&start_plate)?, None).await?;
            let wf = build_wan_workflow(
                &cfg,
                &vp,
                vid_sz,
                vid_sz,
                length,
                seed,
                Some(init_name.as_str()),
                None,
                None,
                Some(eff_shift),
                eff_vid_neg.as_deref(),
                false,
            );
            let save_id = detect_save_node(&wf, &cfg.pipeline.custom_video_save_node);
            let bytes = self.comfy.run_workflow_ws(wf, &save_id, 2400).await?;
            let mut v = Vec::with_capacity(bytes.len());
            for b in bytes {
                v.push(pipeline::decode(&b)?);
            }
            v
        };

        tokio::task::spawn_blocking(move || {
            directions::append_spin(draft, &mut meta, new_frames)?;
            Ok(to_public(&assets_dir, meta))
        }).await?
    }

    pub async fn reprocess_asset(&self, aid: &str, req: ReprocessReq) -> Result<Value> {
        validate_asset_id(aid)?;
        let cfg = self.config.read().await.clone();
        let assets_dir = cfg.assets_dir_path();
        let (pre_meta, draft) = revisions::begin(AssetId::parse(aid)?.directory(&assets_dir)?, req.base_rev, DraftInputs::Sources).await?;
        let kind = pre_meta
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        if kind == "animation" && directions::is_pack(&pre_meta) {
            return tokio::task::spawn_blocking(move || {
                let meta = directions::reprocess_pack(draft, pre_meta, req, &cfg)?;
                Ok(to_public(&assets_dir, meta))
            }).await?;
        }
        if (kind == "animation" || kind == "turnaround")
            && pre_meta
                .get("raw_frame_files")
                .and_then(|v| v.as_array())
                .is_some_and(|a| !a.is_empty())
        {
            return self
                .repack_from_draft(
                    aid, cfg, pre_meta, draft,
                    RepackVideoReq {
                        base_rev: req.base_rev,
                        frames: req.frames,
                        selected_indices: req.selected_indices,
                        fps: req.fps,
                        loop_anim: req.loop_anim,
                        impact: req.impact,
                        stabilize: req.stabilize,
                        anchor: req.anchor,
                        size: req.size,
                        original_resolution: req.original_resolution,
                        colors: req.colors,
                        keep_palette: req.keep_palette,
                        key_tolerance: req.key_tolerance,
                        erode_px: req.erode_px,
                        key_mode: req.key_mode.clone(),
                        key_color: req.key_color.clone(),
                        matte_mask_b64: req.matte_mask_b64.clone(),
                        clear_matte_mask: req.clear_matte_mask,
                        ai_mask_b64: req.ai_mask_b64.clone(),
                        ai_masks_b64: req.ai_masks_b64.clone(),
                        palette: req.palette,
                        color_space: req.color_space,
                        dither_method: req.dither_method,
                        outline: req.outline,
                        outline_mode: req.outline_mode,
                        outline_color: req.outline_color,
                        anti_boil: req.anti_boil,
                        majority_passes: req.majority_passes,
                        despeckle_strength: req.despeckle_strength,
                        label: req.label,
                    },
                )
                .await;
        }

        // Option C: if AI (BEN3) is requested without a browser ONNX mask or cached mask, try ComfyUI BEN3 node
        let mut req = req;
        let pre_dir = draft.path();
        if req.key_mode.as_deref() == Some("ai_ben3")
            && req.ai_mask_b64.is_none()
            && !pre_dir.join("ai_mask.png").exists()
        {
            if let Ok(raw_bytes) = std::fs::read(pre_dir.join("source.png")) {
                if let Ok(raw_img) = pipeline::decode(&raw_bytes) {
                    if let Ok(Some(alpha_img)) = self.comfy.run_comfy_ben3_alpha(&raw_img).await {
                        if let Ok(png) = pipeline::encode(&alpha_img) {
                            req.ai_mask_b64 = Some(base64::Engine::encode(
                                &base64::engine::general_purpose::STANDARD,
                                &png,
                            ));
                        }
                    }
                }
            }
        }

        let aid_owned = aid.to_string();
        tokio::task::spawn_blocking(move || -> Result<Value> {
            let aid = aid_owned.as_str();
            let data_dir = cfg.data_dir_path();
            let dir = draft.path();
            let mut meta = pre_meta;
            let s = &cfg.pipeline;

        let m_str = |k: &str, def: &str| -> String {
            meta.get(k).and_then(|v| v.as_str()).unwrap_or(def).to_string()
        };
        let m_u32 = |k: &str, def: u32| -> u32 {
            meta.get(k).and_then(|v| v.as_u64()).map(|n| n as u32).unwrap_or(def)
        };
        let m_bool = |k: &str, def: bool| -> bool {
            meta.get(k).and_then(|v| v.as_bool()).unwrap_or(def)
        };
        let m_f32 = |k: &str, def: f32| -> f32 {
            meta.get(k).and_then(|v| v.as_f64()).map(|n| n as f32).unwrap_or(def)
        };

        let mut derived: Vec<(String, Vec<u8>)> = Vec::new();
        match kind.as_str() {
            "sprite" => {
                let raw_bytes = std::fs::read(dir.join("source.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw source.png"))?;
                let raw = pipeline::decode(&raw_bytes)?;
                let prev_w = m_u32("size", 64);
                let prev_h = m_u32("height", prev_w);
                let w = req.size.unwrap_or(prev_w).clamp(8, 1024);
                let h = req
                    .height
                    .unwrap_or_else(|| {
                        if req.size.is_some() && prev_w == prev_h {
                            w
                        } else if req.size.is_some() {
                            ((prev_h as f32 * (w as f32 / prev_w.max(1) as f32)).round() as u32).max(1)
                        } else {
                            prev_h
                        }
                    })
                    .clamp(8, 1024);
                let colors = req.colors.unwrap_or_else(|| m_u32("colors", 24) as usize).clamp(2, 64);
                let original_resolution = req
                    .original_resolution
                    .unwrap_or_else(|| m_bool("original_resolution", false));
                let pal_name = req.palette.clone().unwrap_or_else(|| m_str("palette_name", "auto"));
                let use_cs = req.color_space.clone().unwrap_or_else(|| m_str("color_space", &s.color_space));
                let use_dm = req.dither_method.clone().unwrap_or_else(|| m_str("dither_method", "none"));
                let dither_flag = req.dither.unwrap_or_else(|| use_dm != "none");
                let dither_strength = req.dither_strength.unwrap_or_else(|| m_f32("dither_strength", 1.0));
                let omode = if let Some(ref om) = req.outline_mode {
                    om.clone()
                } else if let Some(flag) = req.outline {
                    if flag { s.outline_mode.clone() } else { "none".to_string() }
                } else {
                    m_str("outline_mode", "none")
                };
                let use_oc = req.outline_color.clone().unwrap_or_else(|| m_str("outline_color", &s.outline_color));
                let outline_corners = req.outline_corners.unwrap_or_else(|| m_bool("outline_corners", false));
                let snap_mode = req.snap_mode.clone().unwrap_or_else(|| m_str("snap_mode", "auto"));
                let anchor = req.anchor.clone().unwrap_or_else(|| m_str("anchor", "bottom_center"));
                let key_mode = req.key_mode.clone().unwrap_or_else(|| m_str("key_mode", "smart"));
                let key_color_str = req.key_color.clone().unwrap_or_else(|| m_str("key_color", "auto"));
                let explicit_key = parse_opt_key_color(Some(&key_color_str));
                let key_color_saved = if explicit_key.is_some() { key_color_str.clone() } else { "auto".into() };
                let matte_mask = resolve_matte_mask(
                    dir,
                    req.matte_mask_b64.as_deref(),
                    req.clear_matte_mask.unwrap_or(false),
                )?;
                let ai_mask = resolve_ai_mask(dir, req.ai_mask_b64.as_deref())?;
                let use_tol = req.key_tolerance.unwrap_or_else(|| m_u32("key_tolerance", s.key_tolerance));
                let use_erode = req.erode_px.unwrap_or_else(|| m_u32("erode_px", s.erode_px));
                let maj = req.majority_passes.unwrap_or_else(|| m_u32("majority_passes", 1));
                let desp = req.despeckle_strength.unwrap_or_else(|| m_u32("despeckle_strength", 1));
                let sym = req.symmetry.clone().unwrap_or_else(|| m_str("symmetry", "none"));
                let style = m_str("style", "character");
                let backdrop = m_str("backdrop", "transparent");

                let fixed_pal = get_palette(&data_dir, Some(pal_name.as_str()));
                let (art, meta_palette, meta_grid) = postprocess_sprite_raw(
                    &raw,
                    &style,
                    &backdrop,
                    w,
                    h,
                    colors,
                    fixed_pal.as_deref(),
                    dither_flag,
                    &use_dm,
                    dither_strength,
                    &omode,
                    &use_oc,
                    outline_corners,
                    &snap_mode,
                    &use_cs,
                    &key_mode,
                    use_tol,
                    use_erode,
                    maj,
                    desp,
                    &sym,
                    &anchor,
                    original_resolution,
                    explicit_key,
                    matte_mask.as_ref(),
                    ai_mask.as_ref(),
                );
                let preview_scale = (512 / art.width().max(art.height()).max(1)).clamp(1, 8);
                derived.push(("sprite.png".into(), pipeline::encode(&art)?));
                derived.push(("preview.png".into(), pipeline::encode(&pipeline::checker_preview(&art, preview_scale))?));

                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("size".into(), json!(w));
                    obj.insert("width".into(), json!(art.width()));
                    obj.insert("height".into(), json!(art.height()));
                    obj.insert("colors".into(), json!(colors));
                    obj.insert("palette".into(), json!(meta_palette));
                    obj.insert("palette_name".into(), json!(pal_name));
                    obj.insert("grid".into(), meta_grid);
                    obj.insert("outline".into(), json!(omode != "none"));
                    obj.insert("outline_mode".into(), json!(omode));
                    obj.insert("outline_color".into(), json!(use_oc));
                    obj.insert("outline_corners".into(), json!(outline_corners));
                    obj.insert("dither".into(), json!(dither_flag));
                    obj.insert("dither_method".into(), json!(use_dm));
                    obj.insert("dither_strength".into(), json!(dither_strength));
                    obj.insert("color_space".into(), json!(use_cs));
                    obj.insert("snap_mode".into(), json!(snap_mode));
                    obj.insert("anchor".into(), json!(anchor));
                    obj.insert("key_mode".into(), json!(key_mode));
                    obj.insert("key_color".into(), json!(key_color_saved));
                    obj.insert("has_matte_mask".into(), json!(matte_mask.is_some()));
                    obj.insert("has_ai_mask".into(), json!(ai_mask.is_some()));
                    obj.insert("key_tolerance".into(), json!(use_tol));
                    obj.insert("erode_px".into(), json!(use_erode));
                    obj.insert("majority_passes".into(), json!(maj));
                    obj.insert("despeckle_strength".into(), json!(desp));
                    obj.insert("symmetry".into(), json!(sym));
                    obj.insert("original_resolution".into(), json!(original_resolution));
                }
            }
            "tile" => {
                let raw_bytes = std::fs::read(dir.join("source.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw source.png"))?;
                let raw = pipeline::decode(&raw_bytes)?;
                let size = req.size.unwrap_or_else(|| m_u32("size", 32)).clamp(8, 512);
                let colors = req.colors.unwrap_or_else(|| m_u32("colors", 16) as usize).clamp(2, 64);
                let pal_name = req.palette.clone().unwrap_or_else(|| m_str("palette_name", "auto"));
                let mode_in = req.mode.clone().unwrap_or_else(|| m_str("mode", "mirror"));
                let mode = if matches!(mode_in.as_str(), "mirror" | "blend" | "offset_blend" | "none") {
                    mode_in
                } else {
                    "mirror".into()
                };
                let band = req.band.unwrap_or_else(|| m_f32("band", 0.22));
                let preview_layout = req.preview_layout.clone().unwrap_or_else(|| m_str("preview_layout", "grid"));
                let use_cs = req.color_space.clone().unwrap_or_else(|| m_str("color_space", &s.color_space));
                let dither_flag = req.dither.unwrap_or_else(|| m_bool("dither", false));
                let use_dm = req.dither_method.clone().unwrap_or_else(|| {
                    if dither_flag { "bayer4".into() } else { m_str("dither_method", "none") }
                });
                let fixed_pal = get_palette(&data_dir, Some(pal_name.as_str()));
                let (tile, tmeta, raw_seam) = pipeline::pixelate_seamless_tile(
                    &raw,
                    size,
                    colors,
                    fixed_pal.as_deref(),
                    dither_flag,
                    &use_cs,
                    Some(&use_dm),
                    &mode,
                    band,
                );
                let seam = pipeline::seam_score(&tile);
                let prev_scale = (512 / (size * 3).max(1)).clamp(1, 4);
                derived.push(("tile.png".into(), pipeline::encode(&tile)?));
                derived.push(("preview.png".into(), pipeline::encode(&pipeline::tile_preview(&tile, 3, prev_scale, &preview_layout))?));

                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("size".into(), json!(size));
                    obj.insert("width".into(), json!(tile.width()));
                    obj.insert("height".into(), json!(tile.height()));
                    obj.insert("colors".into(), json!(colors));
                    obj.insert("palette".into(), json!(tmeta.palette));
                    obj.insert("palette_name".into(), json!(pal_name));
                    obj.insert("mode".into(), json!(mode));
                    obj.insert("band".into(), json!(band));
                    obj.insert("preview_layout".into(), json!(preview_layout));
                    obj.insert("dither".into(), json!(dither_flag));
                    obj.insert("dither_method".into(), json!(use_dm));
                    obj.insert("color_space".into(), json!(use_cs));
                    obj.insert("seam".into(), json!(seam));
                    obj.insert("seam_raw".into(), json!(raw_seam));
                }
            }
            "iso_tile" => {
                let raw_bytes = std::fs::read(dir.join("source.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw source.png"))?;
                let raw_top = pipeline::decode(&raw_bytes)?;
                let raw_side = if dir.join("raw_side.png").is_file() {
                    Some(pipeline::decode(&std::fs::read(dir.join("raw_side.png"))?)?)
                } else {
                    None
                };
                let tile_w = (req.size.unwrap_or_else(|| m_u32("size", 64)).clamp(16, 256) / 2).max(8) * 2;
                let tile_h = tile_w / 2;
                let thickness = req.thickness.unwrap_or_else(|| m_u32("thickness", 16)).min(64);
                let colors = req.colors.unwrap_or_else(|| m_u32("colors", 16) as usize).clamp(2, 64);
                let pal_name = req.palette.clone().unwrap_or_else(|| m_str("palette_name", "auto"));
                let mode_in = req.mode.clone().unwrap_or_else(|| m_str("mode", "offset_blend"));
                let mode = if matches!(mode_in.as_str(), "mirror" | "blend" | "offset_blend" | "none") {
                    mode_in
                } else {
                    "offset_blend".into()
                };
                let band = req.band.unwrap_or_else(|| m_f32("band", 0.22)).clamp(0.05, 0.45);
                let dither_flag = req.dither.unwrap_or_else(|| m_bool("dither", false));
                let use_cs = req.color_space.clone().unwrap_or_else(|| m_str("color_space", &s.color_space));
                let use_dm = req.dither_method.clone().unwrap_or_else(|| {
                    if dither_flag { "bayer4".into() } else { m_str("dither_method", "none") }
                });
                let omode = req.outline_mode.clone().unwrap_or_else(|| m_str("outline_mode", "dark"));
                let outline_col = req.outline_color.clone().unwrap_or_else(|| m_str("outline_color", &s.outline_color));
                let fixed_pal = get_palette(&data_dir, Some(pal_name.as_str()));

                let (top_tile, tmeta, _) = pipeline::pixelate_seamless_tile(
                    &raw_top,
                    tile_w,
                    colors,
                    fixed_pal.as_deref(),
                    dither_flag,
                    &use_cs,
                    Some(&use_dm),
                    &mode,
                    band,
                );
                let side_tile = raw_side.as_ref().map(|rs| {
                    let (st, _, _) = pipeline::pixelate_seamless_tile(
                        rs,
                        tile_w,
                        colors,
                        Some(&tmeta.palette),
                        dither_flag,
                        &use_cs,
                        Some(&use_dm),
                        &mode,
                        band,
                    );
                    st
                });
                let iso_tile = pipeline::make_iso_diamond_tile(
                    &top_tile,
                    side_tile.as_ref(),
                    tile_w,
                    thickness,
                    &omode,
                    &outline_col,
                );
                let full_h = iso_tile.height();
                let preview = pipeline::iso_tile_preview(&iso_tile, tile_w, tile_h, 5, 5);
                let title = m_str("title", "isometric tile");
                let tsx = crate::exporters::make_iso_tiled_tsx(&title, "tile.png", (iso_tile.width(), full_h), tile_w, tile_h, full_h, 1, 1);
                let tres = crate::exporters::make_iso_godot_tileset_tres(&title, "tile.png", tile_w, tile_h, full_h, 1, 1);
                derived.push(("tile.png".into(), pipeline::encode(&iso_tile)?));
                derived.push(("preview.png".into(), pipeline::encode(&preview)?));
                derived.push(("iso_tile.tsx".into(), tsx.into_bytes()));
                derived.push(("iso_tileset.tres".into(), tres.into_bytes()));

                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("size".into(), json!(tile_w));
                    obj.insert("tile_width".into(), json!(tile_w));
                    obj.insert("tile_height".into(), json!(tile_h));
                    obj.insert("thickness".into(), json!(thickness));
                    obj.insert("width".into(), json!(iso_tile.width()));
                    obj.insert("height".into(), json!(full_h));
                    obj.insert("colors".into(), json!(colors));
                    obj.insert("palette".into(), json!(tmeta.palette));
                    obj.insert("palette_name".into(), json!(pal_name));
                    obj.insert("mode".into(), json!(mode));
                    obj.insert("band".into(), json!(band));
                    obj.insert("dither".into(), json!(dither_flag));
                    obj.insert("dither_method".into(), json!(use_dm));
                    obj.insert("color_space".into(), json!(use_cs));
                    obj.insert("outline".into(), json!(omode != "none"));
                    obj.insert("outline_mode".into(), json!(omode));
                    obj.insert("outline_color".into(), json!(outline_col));
                }
            }
            "autotile" => {
                let raw_bytes = std::fs::read(dir.join("source.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw source.png"))?;
                let raw = pipeline::decode(&raw_bytes)?;
                let size = req.size.unwrap_or_else(|| m_u32("size", 32)).clamp(8, 128);
                let colors = req.colors.unwrap_or_else(|| m_u32("colors", 16) as usize).clamp(2, 64);
                let pal_name = req.palette.clone().unwrap_or_else(|| m_str("palette_name", "auto"));
                let mode_in = req.mode.clone().unwrap_or_else(|| m_str("mode", "mirror"));
                let mode = if matches!(mode_in.as_str(), "mirror" | "blend" | "offset_blend" | "none") {
                    mode_in
                } else {
                    "mirror".into()
                };
                let band = req.band.unwrap_or_else(|| m_f32("band", 0.25));
                let layout_str = req.layout.clone().unwrap_or_else(|| m_str("layout", "16"));
                let edge_str = req.edge_style.clone().unwrap_or_else(|| m_str("edge_style", "flat_blend"));
                let bg = req.bg.clone().unwrap_or_else(|| m_str("bg", "transparent"));
                let layout = crate::autotile::AutotileLayout::parse(&layout_str)?;
                let edge_mode = crate::autotile::TerrainEdgeMode::parse(&edge_str)?;
                let use_cs = req.color_space.clone().unwrap_or_else(|| m_str("color_space", &s.color_space));
                let dither_flag = req.dither.unwrap_or_else(|| m_bool("dither", false));
                let use_dm = req.dither_method.clone().unwrap_or_else(|| {
                    if dither_flag { "bayer4".into() } else { m_str("dither_method", "none") }
                });
                let fixed_pal = get_palette(&data_dir, Some(pal_name.as_str()));
                let (base_tile, tmeta, _) = pipeline::pixelate_seamless_tile(
                    &raw,
                    size,
                    colors,
                    fixed_pal.as_deref(),
                    dither_flag,
                    &use_cs,
                    Some(&use_dm),
                    &mode,
                    band,
                );
                let res = crate::autotile::synthesize_autotile_with_options(
                    &base_tile,
                    None,
                    layout,
                    edge_mode,
                    &bg,
                )?;
                let sheet_bytes = pipeline::encode(&res.sheet)?;
                let autotile_json = serde_json::to_vec_pretty(&json!({
                    "layout": res.layout,
                    "edge_style": res.edge_style,
                    "tile_size": res.tile_size,
                    "cols": res.cols,
                    "rows": res.rows,
                    "tile_count": res.tile_count,
                    "bg": bg,
                    "mask_map": res.mask_map,
                }))?;
                derived.push(("sprite.png".into(), sheet_bytes.clone()));
                derived.push(("tileset.png".into(), sheet_bytes));
                derived.push(("preview.png".into(), pipeline::encode(&res.preview)?));
                derived.push(("autotile.json".into(), autotile_json));

                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("size".into(), json!(size));
                    obj.insert("tile_size".into(), json!(res.tile_size));
                    obj.insert("colors".into(), json!(colors));
                    obj.insert("palette".into(), json!(tmeta.palette));
                    obj.insert("palette_name".into(), json!(pal_name));
                    obj.insert("layout".into(), json!(res.layout));
                    obj.insert("edge_style".into(), json!(res.edge_style));
                    obj.insert("bg".into(), json!(bg));
                    obj.insert("cols".into(), json!(res.cols));
                    obj.insert("rows".into(), json!(res.rows));
                    obj.insert("tile_count".into(), json!(res.tile_count));
                    obj.insert("width".into(), json!(res.sheet.width()));
                    obj.insert("height".into(), json!(res.sheet.height()));
                    obj.insert("mode".into(), json!(mode));
                    obj.insert("band".into(), json!(band));
                    obj.insert("dither".into(), json!(dither_flag));
                    obj.insert("dither_method".into(), json!(use_dm));
                    obj.insert("color_space".into(), json!(use_cs));
                }
            }
            "biome" => {
                let g_bytes = std::fs::read(dir.join("raw_ground.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw_ground.png to reprocess"))?;
                let p_bytes = std::fs::read(dir.join("raw_path.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw_path.png to reprocess"))?;
                let base_raw = pipeline::decode(&g_bytes)?;
                let path_raw = pipeline::decode(&p_bytes)?;
                let var_names: Vec<String> = meta
                    .get("raw_variant_files")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                let mut variant_raws = Vec::with_capacity(var_names.len());
                for vf in &var_names {
                    if let Ok(vb) = std::fs::read(crate::asset_paths::stored_file_in(dir, vf)?) {
                        variant_raws.push(pipeline::decode(&vb)?);
                    }
                }
                let props_raw = if dir.join("raw_props.png").is_file() {
                    Some(pipeline::decode(&std::fs::read(dir.join("raw_props.png"))?)?)
                } else {
                    None
                };

                let size = req.size.unwrap_or_else(|| m_u32("size", 32)).clamp(16, 128);
                let colors = req.colors.unwrap_or_else(|| m_u32("colors", 16) as usize).clamp(4, 64);
                let pal_name = req.palette.clone().unwrap_or_else(|| m_str("palette_name", "auto"));
                let mode_in = req.mode.clone().unwrap_or_else(|| m_str("mode", "offset_blend"));
                let mode = if matches!(mode_in.as_str(), "mirror" | "blend" | "offset_blend" | "none") {
                    mode_in
                } else {
                    "offset_blend".into()
                };
                let band = req.band.unwrap_or_else(|| m_f32("band", 0.25));
                let layout_str = req.layout.clone().unwrap_or_else(|| m_str("layout", "16"));
                let edge_str = req.edge_style.clone().unwrap_or_else(|| m_str("edge_style", "flat_blend"));
                let layout = crate::autotile::AutotileLayout::parse(&layout_str)?;
                let edge_mode = crate::autotile::TerrainEdgeMode::parse(&edge_str)?;
                let pot = req.power_of_two.unwrap_or_else(|| m_bool("power_of_two", false));
                let prop_limit = req.props.unwrap_or_else(|| m_u32("props", 3)).min(6);
                let use_cs = req.color_space.clone().unwrap_or_else(|| m_str("color_space", &s.color_space));
                let dither_flag = req.dither.unwrap_or_else(|| m_bool("dither", false));
                let use_dm = req.dither_method.clone().unwrap_or_else(|| {
                    if dither_flag { "bayer4".into() } else { m_str("dither_method", "none") }
                });
                let fixed_pal = get_palette(&data_dir, Some(pal_name.as_str()));
                let slug = m_str("title", "biome");

                let composed = compose_biome_from_raw(
                    &base_raw,
                    &variant_raws,
                    &path_raw,
                    props_raw.as_ref(),
                    prop_limit,
                    size,
                    colors,
                    fixed_pal.as_deref(),
                    &mode,
                    band,
                    layout,
                    edge_mode,
                    pot,
                    dither_flag,
                    &use_dm,
                    &use_cs,
                    &slug,
                    s.key_tolerance,
                    &s.outline_color,
                )?;
                let sheet_bytes = pipeline::encode(&composed.sheet)?;
                derived.push(("sprite.png".into(), sheet_bytes.clone()));
                derived.push(("tileset.png".into(), sheet_bytes));
                derived.push(("preview.png".into(), pipeline::encode(&composed.preview)?));
                derived.push(("biome.json".into(), serde_json::to_vec_pretty(&composed.atlas_json)?));
                derived.push(("biome.tsx".into(), composed.tsx.into_bytes()));
                derived.push(("biome_tileset.tres".into(), composed.tres.into_bytes()));

                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("size".into(), json!(size));
                    obj.insert("tile_size".into(), json!(size));
                    obj.insert("colors".into(), json!(composed.biome_pal.len()));
                    obj.insert("palette".into(), json!(composed.biome_pal));
                    obj.insert("palette_name".into(), json!(pal_name));
                    obj.insert("mode".into(), json!(mode));
                    obj.insert("band".into(), json!(band));
                    obj.insert("dither".into(), json!(dither_flag));
                    obj.insert("dither_method".into(), json!(use_dm));
                    obj.insert("color_space".into(), json!(use_cs));
                    obj.insert("layout".into(), json!(composed.layout_str));
                    obj.insert("edge_style".into(), json!(composed.edge_style_str));
                    obj.insert("props".into(), json!(composed.props_actual));
                    obj.insert("cols".into(), json!(composed.cols));
                    obj.insert("rows".into(), json!(composed.rows));
                    obj.insert("tile_count".into(), json!(composed.tile_count));
                    obj.insert("width".into(), json!(composed.sheet.width()));
                    obj.insert("height".into(), json!(composed.sheet.height()));
                    obj.insert("power_of_two".into(), json!(pot));
                }
            }
            "edit" => {
                let raw_bytes = std::fs::read(dir.join("source.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw source.png"))?;
                let raw = pipeline::decode(&raw_bytes)?;
                let before_img = std::fs::read(dir.join("before.png"))
                    .ok()
                    .and_then(|b| pipeline::decode(&b).ok());
                let mask_img = std::fs::read(dir.join("mask.png"))
                    .ok()
                    .and_then(|b| pipeline::decode(&b).ok());

                let prev_w = m_u32("size", 64);
                let prev_h = m_u32("height", prev_w);
                let w = req.size.unwrap_or(prev_w).clamp(8, 1024);
                let h = if let Some(ref b) = before_img {
                    ((b.height() as f32 * (w as f32 / b.width().max(1) as f32)).round() as u32).max(1)
                } else {
                    req.height.unwrap_or_else(|| {
                        ((prev_h as f32 * (w as f32 / prev_w.max(1) as f32)).round() as u32).max(1)
                    })
                };
                let colors = req.colors.unwrap_or_else(|| m_u32("colors", 24) as usize).clamp(2, 64);
                let pal_name = req.palette.clone().unwrap_or_else(|| m_str("palette_name", "auto"));
                let use_cs = req.color_space.clone().unwrap_or_else(|| m_str("color_space", &s.color_space));
                let use_dm = req.dither_method.clone().unwrap_or_else(|| m_str("dither_method", "none"));
                let use_tol = req.key_tolerance.unwrap_or_else(|| m_u32("key_tolerance", s.key_tolerance));
                let use_erode = req.erode_px.unwrap_or_else(|| m_u32("erode_px", s.erode_px));
                let omode = if let Some(ref om) = req.outline_mode {
                    om.clone()
                } else if let Some(flag) = req.outline {
                    if flag { "dark".into() } else { "none".into() }
                } else {
                    m_str("outline_mode", if m_bool("outline", false) { "dark" } else { "none" })
                };
                let outline_flag = omode != "none";
                let use_oc = req.outline_color.clone().unwrap_or_else(|| m_str("outline_color", &s.outline_color));
                let keep_pal = req.keep_palette.unwrap_or_else(|| m_bool("keep_palette", true));
                let blend_pal = req.blend_palette.unwrap_or_else(|| m_bool("blend_palette", false));

                let mut fixed = get_palette(&data_dir, Some(pal_name.as_str()));
                let mut blend_src_pal: Option<Vec<String>> = None;
                if fixed.is_none() && keep_pal {
                    if let Some(ref src) = before_img {
                        let px = pipeline::opaque_pixels(src);
                        if !px.is_empty() {
                            if blend_pal {
                                let k = (colors / 2).max(2).min(px.len());
                                let pal = pipeline::kmeans_palette(&px, k, 18, 7, &use_cs);
                                blend_src_pal = Some(pal.into_iter().map(pipeline::rgb_to_hex).collect());
                            } else {
                                let pal = pipeline::kmeans_palette(&px, colors.min(px.len()).max(2), 18, 7, &use_cs);
                                fixed = Some(pal.into_iter().map(pipeline::rgb_to_hex).collect());
                            }
                        }
                    }
                }
                let key_mode = req.key_mode.clone().unwrap_or_else(|| m_str("key_mode", "smart"));
                let key_color_str = req.key_color.clone().unwrap_or_else(|| m_str("key_color", "auto"));
                let explicit_key = parse_opt_key_color(Some(&key_color_str));
                let matte_mask = resolve_matte_mask(
                    dir,
                    req.matte_mask_b64.as_deref(),
                    req.clear_matte_mask.unwrap_or(false),
                )?;
                let ai_mask = resolve_ai_mask(dir, req.ai_mask_b64.as_deref())?;
                let mut keyed_work = if key_mode == "ai_ben3" {
                    if let Some(ref am) = ai_mask {
                        pipeline::apply_ai_alpha_matte(&raw, am, pipeline::tol_to_ai_alpha_threshold(use_tol), use_erode)
                    } else {
                        pipeline::chroma_key(&raw, None, use_tol, use_erode, "smart")
                    }
                } else if let Some(ek) = explicit_key {
                    let k = pipeline::chroma_key(&raw, Some(ek), use_tol, use_erode, &key_mode);
                    pipeline::defringe_matte(&k, ek, 0.90)
                } else {
                    pipeline::chroma_key(&raw, None, use_tol, use_erode, &key_mode)
                };
                if let Some(ref mm) = matte_mask {
                    pipeline::apply_matte_overrides(&raw, &mut keyed_work, mm);
                }
                let work = pipeline::trim(&keyed_work, 0);
                if let Some(src_pal) = blend_src_pal {
                    let new_px = pipeline::opaque_pixels(&work);
                    let mut merged = src_pal;
                    if !new_px.is_empty() {
                        let rem = (colors - merged.len()).max(2).min(new_px.len());
                        let extra = pipeline::kmeans_palette(&new_px, rem, 14, 7, &use_cs);
                        for rgb in extra {
                            let hx = pipeline::rgb_to_hex(rgb);
                            if !merged.contains(&hx) && merged.len() < colors {
                                merged.push(hx);
                            }
                        }
                    }
                    fixed = Some(merged);
                }
                let (mut art, tmeta) = pipeline::to_pixel_art(
                    &work,
                    Some(w),
                    None,
                    colors,
                    fixed.as_deref(),
                    false,
                    outline_flag,
                    "auto",
                    &use_cs,
                    Some(&use_dm),
                    1.0,
                    Some(&omode),
                    &use_oc,
                    false,
                    1,
                    1,
                    "none",
                );
                art = pipeline::fit_canvas(&art, w, h, "bottom_center");
                if mask_img.is_some() {
                    if let Some(ref src) = before_img {
                        art = pipeline::apply_mask(&pipeline::fit_canvas(src, w, h, "bottom_center"), &art, mask_img.as_ref());
                    }
                }
                let preview_scale = (512 / art.width().max(art.height()).max(1)).clamp(1, 8);
                derived.push(("sprite.png".into(), pipeline::encode(&art)?));
                derived.push(("preview.png".into(), pipeline::encode(&pipeline::checker_preview(&art, preview_scale))?));

                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("size".into(), json!(w));
                    obj.insert("width".into(), json!(art.width()));
                    obj.insert("height".into(), json!(art.height()));
                    obj.insert("colors".into(), json!(colors));
                    obj.insert("palette".into(), json!(tmeta.palette));
                    obj.insert("palette_name".into(), json!(pal_name));
                    obj.insert("grid".into(), json!(tmeta.grid));
                    obj.insert("outline".into(), json!(outline_flag));
                    obj.insert("outline_mode".into(), json!(omode));
                    obj.insert("outline_color".into(), json!(use_oc));
                    obj.insert("dither_method".into(), json!(use_dm));
                    obj.insert("color_space".into(), json!(use_cs));
                    obj.insert("key_tolerance".into(), json!(use_tol));
                    obj.insert("erode_px".into(), json!(use_erode));
                    obj.insert("keep_palette".into(), json!(keep_pal));
                    obj.insert("blend_palette".into(), json!(blend_pal));
                }
            }
            "animation" => {
                let raw_bytes = std::fs::read(dir.join("source.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw source.png"))?;
                let raw = pipeline::decode(&raw_bytes)?;
                let frames = req.frames.unwrap_or_else(|| m_u32("frames", 6)).clamp(2, 12);
                let fps = req.fps.unwrap_or_else(|| m_u32("fps", 10)).clamp(4, 30);
                let size = req.size.unwrap_or_else(|| m_u32("size", 64)).clamp(8, 512);
                let colors = req.colors.unwrap_or_else(|| m_u32("colors", 24) as usize).clamp(2, 64);
                let original_resolution = req
                    .original_resolution
                    .unwrap_or_else(|| m_bool("original_resolution", false));
                let pal_name = req.palette.clone().unwrap_or_else(|| m_str("palette_name", "auto"));
                let use_cs = req.color_space.clone().unwrap_or_else(|| m_str("color_space", &s.color_space));
                let use_dm = req.dither_method.clone().unwrap_or_else(|| m_str("dither_method", "none"));
                let omode = if let Some(ref om) = req.outline_mode {
                    om.clone()
                } else if let Some(flag) = req.outline {
                    if flag { "dark".into() } else { "none".into() }
                } else {
                    m_str("outline_mode", if m_bool("outline", false) { "dark" } else { "none" })
                };
                let outline_col = req.outline_color.clone().unwrap_or_else(|| m_str("outline_color", &s.outline_color));
                let motion = m_str("motion", "walk");
                let style = m_str("style", "character");
                let raw_anchor = req.anchor.clone().unwrap_or_else(|| m_str("anchor", "auto"));
                let eff_anchor = prompt::resolve_anim_anchor(&raw_anchor, &style, &motion);
                let stabilize = req.stabilize.unwrap_or_else(|| m_bool("stabilize", true));
                let impact = req.impact.unwrap_or_else(|| m_bool("impact", true));
                let use_tol = req.key_tolerance.unwrap_or_else(|| m_u32("key_tolerance", s.key_tolerance.max(48)));
                let use_erode = req.erode_px.unwrap_or_else(|| m_u32("erode_px", s.erode_px));
                let keep_pal = req.keep_palette.unwrap_or_else(|| m_bool("palette_locked", false));
                let anti_boil = req
                    .anti_boil
                    .unwrap_or_else(|| meta.get("anti_boil").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32)
                    .clamp(0.0, 1.0);

                let key_mode = req.key_mode.clone().unwrap_or_else(|| m_str("key_mode", "smart"));
                let key_color_str = req.key_color.clone().unwrap_or_else(|| m_str("key_color", "auto"));
                let explicit_key = parse_opt_key_color(Some(&key_color_str));
                let key_color_saved = if explicit_key.is_some() { key_color_str.clone() } else { "auto".into() };
                let matte_mask = resolve_matte_mask(
                    dir,
                    req.matte_mask_b64.as_deref(),
                    req.clear_matte_mask.unwrap_or(false),
                )?;
                let ai_mask = resolve_ai_mask(dir, req.ai_mask_b64.as_deref())?;
                let bg_key = explicit_key.unwrap_or_else(|| pipeline::dominant_border_color(&raw));
                let mut keyed = if key_mode == "ai_ben3" {
                    if let Some(ref am) = ai_mask {
                        pipeline::apply_ai_alpha_matte(&raw, am, pipeline::tol_to_ai_alpha_threshold(use_tol), use_erode)
                    } else {
                        pipeline::chroma_key(&raw, explicit_key, use_tol, use_erode, "smart")
                    }
                } else {
                    pipeline::chroma_key(&raw, explicit_key, use_tol, use_erode, &key_mode)
                };
                if let Some(ref mm) = matte_mask {
                    pipeline::apply_matte_overrides(&raw, &mut keyed, mm);
                }
                let no_floor = pipeline::strip_floor_line(&keyed);
                let work = pipeline::defringe_matte(&no_floor, bg_key, 0.85);
                let mut pieces_pos = pipeline::frames_from_sheet_positioned(&work, frames as usize);
                let cleaned_pos: Vec<(RgbaImage, u32)> = pieces_pos
                    .iter()
                    .map(|(x, elev)| {
                        let k = pipeline::keep_main(x, 0.12);
                        let d = pipeline::drop_islands(&k, 0.004);
                        let df = pipeline::defringe_matte(&d, bg_key, 0.85);
                        (pipeline::trim(&df, 0), *elev)
                    })
                    .filter(|(x, _)| x.width() > 2 && x.height() > 2)
                    .collect();
                if cleaned_pos.len() >= 2 {
                    pieces_pos = cleaned_pos;
                }
                let m_low = motion.to_ascii_lowercase();
                let is_jump = ["jump", "leap", "hop", "bounce"].iter().any(|k| m_low.contains(k));
                let is_death = m_low.contains("death");
                let norm_h = stabilize && !is_jump && !is_death;
                let pieces = pipeline::stabilize_frames_with_elevations(&pieces_pos, norm_h, eff_anchor, is_jump, 2);

                let mut fixed_pal = get_palette(&data_dir, Some(pal_name.as_str()));
                let mut palette_locked = false;
                if fixed_pal.is_none() && keep_pal {
                    if let Some(lp) = meta.get("locked_palette").and_then(|v| v.as_array()) {
                        let cols: Vec<String> = lp.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
                        if !cols.is_empty() {
                            fixed_pal = Some(cols);
                            palette_locked = true;
                        }
                    }
                }
                let (out_frames, fixed) = finalize_anim_frames(
                    pieces,
                    size,
                    colors,
                    fixed_pal,
                    &use_cs,
                    &use_dm,
                    &omode,
                    &outline_col,
                    bg_key,
                    eff_anchor,
                    original_resolution,
                    false,
                    anti_boil,
                    0,
                    0,
                );
                let beat_durations = prompt::compute_beat_durations(&motion, out_frames.len(), fps, impact);
                let sheet_img = pipeline::strip(&out_frames, 0);
                let fw = out_frames.first().map(|f| f.width()).unwrap_or(size);
                let fh = out_frames.first().map(|f| f.height()).unwrap_or(size);
                let gif_scale = (128 / fw.max(fh).max(1)).max(1);
                let gif = pipeline::make_gif_with_durations(&out_frames, fps, Some(&beat_durations), gif_scale)?;

                derived.push(("sheet.png".into(), pipeline::encode(&sheet_img)?));
                derived.push(("anim.gif".into(), gif));
                let mut owned_names = Vec::with_capacity(out_frames.len());
                for (i, f) in out_frames.iter().enumerate() {
                    let fnm = format!("frame_{i:02}.png");
                    owned_names.push(fnm.clone());
                    derived.push((fnm, pipeline::encode(f)?));
                }

                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("frames".into(), json!(out_frames.len()));
                    obj.insert("fps".into(), json!(fps));
                    obj.insert("size".into(), json!(size));
                    obj.insert("colors".into(), json!(colors));
                    obj.insert("frame_width".into(), json!(fw));
                    obj.insert("frame_height".into(), json!(fh));
                    obj.insert("original_resolution".into(), json!(original_resolution));
                    obj.insert("anchor".into(), json!(eff_anchor));
                    obj.insert("impact".into(), json!(impact));
                    obj.insert("stabilize".into(), json!(stabilize));
                    obj.insert("anti_boil".into(), json!(anti_boil));
                    obj.insert("frame_durations".into(), json!(beat_durations));
                    obj.insert("palette".into(), json!(fixed));
                    obj.insert("palette_name".into(), json!(pal_name));
                    obj.insert("palette_locked".into(), json!(palette_locked));
                    obj.insert("key_tolerance".into(), json!(use_tol));
                    obj.insert("erode_px".into(), json!(use_erode));
                    obj.insert("key_mode".into(), json!(key_mode));
                    obj.insert("key_color".into(), json!(key_color_saved));
                    obj.insert("has_matte_mask".into(), json!(matte_mask.is_some()));
                    obj.insert("has_ai_mask".into(), json!(ai_mask.is_some()));
                    obj.insert("color_space".into(), json!(use_cs));
                    obj.insert("dither_method".into(), json!(use_dm));
                    obj.insert("outline".into(), json!(omode != "none"));
                    obj.insert("outline_mode".into(), json!(omode));
                    obj.insert("outline_color".into(), json!(outline_col));
                    obj.insert("width".into(), json!(sheet_img.width()));
                    obj.insert("height".into(), json!(sheet_img.height()));
                    obj.insert("frame_files".into(), json!(owned_names));
                }
            }
            "turnaround" => {
                let raw_bytes = std::fs::read(dir.join("source.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw source.png"))?;
                let raw = pipeline::decode(&raw_bytes)?;
                let dirs = m_u32("directions", 4).max(2);
                let size = req.size.unwrap_or_else(|| m_u32("size", 64)).clamp(8, 512);
                let colors = req.colors.unwrap_or_else(|| m_u32("colors", 24) as usize).clamp(2, 64);
                let original_resolution = req
                    .original_resolution
                    .unwrap_or_else(|| m_bool("original_resolution", false));
                let pal_name = req.palette.clone().unwrap_or_else(|| m_str("palette_name", "auto"));
                let use_cs = req.color_space.clone().unwrap_or_else(|| m_str("color_space", &s.color_space));
                let use_dm = req.dither_method.clone().unwrap_or_else(|| m_str("dither_method", "none"));
                let omode = if let Some(ref om) = req.outline_mode {
                    om.clone()
                } else if let Some(flag) = req.outline {
                    if flag { "dark".into() } else { "none".into() }
                } else {
                    m_str("outline_mode", if m_bool("outline", false) { "dark" } else { "none" })
                };
                let outline_col = req.outline_color.clone().unwrap_or_else(|| m_str("outline_color", &s.outline_color));
                let style = m_str("style", "character");
                let raw_anchor = req.anchor.clone().unwrap_or_else(|| m_str("anchor", "bottom_center"));
                let eff_anchor = prompt::resolve_anim_anchor(&raw_anchor, &style, "");
                let stabilize = req.stabilize.unwrap_or_else(|| m_bool("stabilize", true));
                let use_tol = req.key_tolerance.unwrap_or_else(|| m_u32("key_tolerance", s.key_tolerance.max(48)));
                let use_erode = req.erode_px.unwrap_or_else(|| m_u32("erode_px", s.erode_px));
                let keep_pal = req.keep_palette.unwrap_or_else(|| m_bool("keep_palette", true));

                let mut fixed_pal = get_palette(&data_dir, Some(pal_name.as_str()));
                if fixed_pal.is_none() && keep_pal {
                    if let Some(lp) = meta.get("locked_palette").and_then(|v| v.as_array()) {
                        let cols: Vec<String> = lp.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
                        if !cols.is_empty() {
                            fixed_pal = Some(cols);
                        }
                    }
                }
                let key_mode = req.key_mode.clone().unwrap_or_else(|| m_str("key_mode", "smart"));
                let key_color_str = req.key_color.clone().unwrap_or_else(|| m_str("key_color", "auto"));
                let explicit_key = parse_opt_key_color(Some(&key_color_str));
                let matte_mask = resolve_matte_mask(
                    dir,
                    req.matte_mask_b64.as_deref(),
                    req.clear_matte_mask.unwrap_or(false),
                )?;
                let ai_mask = resolve_ai_mask(dir, req.ai_mask_b64.as_deref())?;
                let bg_key = explicit_key.unwrap_or_else(|| pipeline::dominant_border_color(&raw));
                let mut keyed = if key_mode == "ai_ben3" {
                    if let Some(ref am) = ai_mask {
                        pipeline::apply_ai_alpha_matte(&raw, am, pipeline::tol_to_ai_alpha_threshold(use_tol), use_erode)
                    } else {
                        pipeline::chroma_key(&raw, explicit_key, use_tol, use_erode, "smart")
                    }
                } else {
                    pipeline::chroma_key(&raw, explicit_key, use_tol, use_erode, &key_mode)
                };
                if let Some(ref mm) = matte_mask {
                    pipeline::apply_matte_overrides(&raw, &mut keyed, mm);
                }
                let work = pipeline::defringe_matte(&keyed, bg_key, 0.85);
                let grid_cols = m_u32("grid_cols", 0);
                let grid_rows = m_u32("grid_rows", 0);
                let mut pieces = if grid_cols >= 2 && grid_rows >= 2 && grid_cols * grid_rows == dirs {
                    pipeline::slice_grid_cells(&work, grid_cols, grid_rows)
                } else {
                    pipeline::frames_from_sheet(&work, dirs as usize)
                };
                let cleaned: Vec<RgbaImage> = pieces
                    .iter()
                    .map(|x| {
                        let k = pipeline::keep_main(x, 0.12);
                        let d = pipeline::drop_islands(&k, 0.004);
                        let df = pipeline::defringe_matte(&d, bg_key, 0.85);
                        pipeline::trim(&df, 0)
                    })
                    .filter(|x| x.width() > 2 && x.height() > 2)
                    .collect();
                if cleaned.len() >= 2 {
                    pieces = cleaned;
                }
                pieces = pipeline::stabilize_frames(&pieces, stabilize, eff_anchor, 2);

                let (out_frames, fixed) = finalize_anim_frames(
                    pieces,
                    size,
                    colors,
                    fixed_pal,
                    &use_cs,
                    &use_dm,
                    &omode,
                    &outline_col,
                    bg_key,
                    eff_anchor,
                    original_resolution,
                    false,
                    0.0,
                    0,
                    0,
                );
                let fps = req.fps.unwrap_or_else(|| m_u32("fps", 4)).clamp(1, 30);
                let sheet_img = pipeline::strip(&out_frames, 0);
                let fw = out_frames.first().map(|f| f.width()).unwrap_or(size);
                let fh = out_frames.first().map(|f| f.height()).unwrap_or(size);
                let gif_scale = (128 / fw.max(fh).max(1)).max(1);
                let gif = pipeline::make_gif(&out_frames, fps, gif_scale)?;

                derived.push(("sheet.png".into(), pipeline::encode(&sheet_img)?));
                derived.push(("anim.gif".into(), gif));
                let mut owned_names = Vec::with_capacity(out_frames.len());
                for (i, f) in out_frames.iter().enumerate() {
                    let fnm = format!("frame_{i:02}.png");
                    owned_names.push(fnm.clone());
                    derived.push((fnm, pipeline::encode(f)?));
                }

                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("frames".into(), json!(out_frames.len()));
                    obj.insert("fps".into(), json!(fps));
                    obj.insert("size".into(), json!(size));
                    obj.insert("frame_width".into(), json!(fw));
                    obj.insert("frame_height".into(), json!(fh));
                    obj.insert("original_resolution".into(), json!(original_resolution));
                    obj.insert("anchor".into(), json!(eff_anchor));
                    obj.insert("stabilize".into(), json!(stabilize));
                    obj.insert("colors".into(), json!(colors));
                    obj.insert("palette".into(), json!(fixed));
                    obj.insert("palette_name".into(), json!(pal_name));
                    obj.insert("keep_palette".into(), json!(keep_pal));
                    obj.insert("key_tolerance".into(), json!(use_tol));
                    obj.insert("erode_px".into(), json!(use_erode));
                    obj.insert("color_space".into(), json!(use_cs));
                    obj.insert("dither_method".into(), json!(use_dm));
                    obj.insert("outline".into(), json!(omode != "none"));
                    obj.insert("outline_mode".into(), json!(omode));
                    obj.insert("outline_color".into(), json!(outline_col));
                    obj.insert("width".into(), json!(sheet_img.width()));
                    obj.insert("height".into(), json!(sheet_img.height()));
                    obj.insert("frame_files".into(), json!(owned_names));
                }
            }
            "pixelate" => {
                let raw_bytes = std::fs::read(dir.join("source.png"))
                    .map_err(|_| anyhow::anyhow!("Asset {aid} has no raw source.png"))?;
                let mut img = pipeline::decode(&raw_bytes)?;
                let remove_bg = req.remove_bg.unwrap_or_else(|| m_bool("remove_bg", false));
                let bg = req.background.clone().or_else(|| {
                    meta.get("background").and_then(|v| v.as_str()).map(|s| s.to_string())
                });
                let use_tol = req.key_tolerance.unwrap_or_else(|| m_u32("key_tolerance", s.key_tolerance));
                let use_erode = req.erode_px.unwrap_or_else(|| m_u32("erode_px", s.erode_px));
                let key_mode = req.key_mode.clone().unwrap_or_else(|| m_str("key_mode", "smart"));
                let key_color_str = req.key_color.clone().or_else(|| bg.clone()).unwrap_or_else(|| "auto".into());
                let matte_mask = resolve_matte_mask(
                    dir,
                    req.matte_mask_b64.as_deref(),
                    req.clear_matte_mask.unwrap_or(false),
                )?;
                let ai_mask = resolve_ai_mask(dir, req.ai_mask_b64.as_deref())?;
                if remove_bg {
                    let key = parse_opt_key_color(Some(&key_color_str));
                    let raw_copy = img.clone();
                    img = if key_mode == "ai_ben3" {
                        if let Some(ref am) = ai_mask {
                            pipeline::apply_ai_alpha_matte(&img, am, pipeline::tol_to_ai_alpha_threshold(use_tol), use_erode)
                        } else {
                            pipeline::chroma_key(&img, key, use_tol, use_erode, "smart")
                        }
                    } else {
                        pipeline::chroma_key(&img, key, use_tol, use_erode, &key_mode)
                    };
                    if let Some(ref mm) = matte_mask {
                        pipeline::apply_matte_overrides(&raw_copy, &mut img, mm);
                    }
                    img = pipeline::trim(&img, 0);
                }
                let width = req.size.unwrap_or_else(|| m_u32("size", m_u32("width", 64))).clamp(8, 1024);
                let height = req.height.map(|v| v.clamp(8, 1024));
                let colors = req.colors.unwrap_or_else(|| m_u32("colors", 24) as usize).clamp(2, 64);
                let pal_name = req.palette.clone().unwrap_or_else(|| m_str("palette_name", "auto"));
                let use_cs = req.color_space.clone().unwrap_or_else(|| m_str("color_space", &s.color_space));
                let use_dm = req.dither_method.clone().unwrap_or_else(|| m_str("dither_method", "none"));
                let dither_flag = req.dither.unwrap_or_else(|| use_dm != "none");
                let dither_strength = req.dither_strength.unwrap_or_else(|| m_f32("dither_strength", 1.0));
                let omode = if let Some(ref om) = req.outline_mode {
                    om.clone()
                } else if let Some(flag) = req.outline {
                    if flag { "dark".into() } else { "none".into() }
                } else {
                    m_str("outline_mode", if m_bool("outline", false) { "dark" } else { "none" })
                };
                let outline_flag = omode != "none";
                let use_oc = req.outline_color.clone().unwrap_or_else(|| m_str("outline_color", &s.outline_color));
                let outline_corners = req.outline_corners.unwrap_or_else(|| m_bool("outline_corners", false));
                let snap_mode = req.snap_mode.clone().unwrap_or_else(|| m_str("snap_mode", "box"));
                let desp = req.despeckle_strength.unwrap_or_else(|| m_u32("despeckle_strength", 1));
                let sym = req.symmetry.clone().unwrap_or_else(|| m_str("symmetry", "none"));

                let fixed = get_palette(&data_dir, Some(pal_name.as_str()));
                let (art, pmeta) = pipeline::pixelate(
                    &img,
                    width,
                    height,
                    colors,
                    fixed.as_deref(),
                    dither_flag,
                    outline_flag,
                    &use_cs,
                    Some(&use_dm),
                    dither_strength,
                    Some(&omode),
                    &use_oc,
                    outline_corners,
                    &snap_mode,
                    desp,
                    &sym,
                );
                let preview_scale = (512 / art.width().max(art.height()).max(1)).clamp(1, 8);
                derived.push(("sprite.png".into(), pipeline::encode(&art)?));
                derived.push(("preview.png".into(), pipeline::encode(&pipeline::checker_preview(&art, preview_scale))?));

                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("size".into(), json!(width));
                    obj.insert("width".into(), json!(art.width()));
                    obj.insert("height".into(), json!(art.height()));
                    obj.insert("colors".into(), json!(colors));
                    obj.insert("palette".into(), json!(pmeta.palette));
                    obj.insert("palette_name".into(), json!(pal_name));
                    obj.insert("dither".into(), json!(dither_flag));
                    obj.insert("dither_method".into(), json!(use_dm));
                    obj.insert("dither_strength".into(), json!(dither_strength));
                    obj.insert("outline".into(), json!(outline_flag));
                    obj.insert("outline_mode".into(), json!(omode));
                    obj.insert("outline_color".into(), json!(use_oc));
                    obj.insert("outline_corners".into(), json!(outline_corners));
                    obj.insert("remove_bg".into(), json!(remove_bg));
                    obj.insert("background".into(), json!(bg));
                    obj.insert("color_space".into(), json!(use_cs));
                    obj.insert("key_tolerance".into(), json!(use_tol));
                    obj.insert("erode_px".into(), json!(use_erode));
                    obj.insert("key_mode".into(), json!(key_mode));
                    obj.insert("snap_mode".into(), json!(snap_mode));
                    obj.insert("despeckle_strength".into(), json!(desp));
                    obj.insert("symmetry".into(), json!(sym));
                }
            }
            other => bail!("Asset kind '{other}' does not support raw reprocessing"),
        }

        commit_new_version(draft, &mut meta, derived, req.label.as_deref())?;
        Ok(to_public(&assets_dir, meta))
        })
        .await?
    }

    pub async fn activate_asset_version(&self, aid: &str, v: u32, base_rev: Option<u64>) -> Result<Value> {
        self.change_version(aid, v, false, base_rev).await
    }

    pub async fn delete_asset_version(&self, aid: &str, v: u32, base_rev: Option<u64>) -> Result<Value> {
        self.change_version(aid, v, true, base_rev).await
    }

    async fn change_version(&self, aid: &str, v: u32, delete: bool, base_rev: Option<u64>) -> Result<Value> {
        validate_asset_id(aid)?;
        let assets = self.config.read().await.assets_dir_path();
        let asset = AssetId::parse(aid)?.directory(&assets)?;
        let expected = revisions::capture_revision(&asset, base_rev)?;
        tokio::task::spawn_blocking(move || {
            let meta = revisions::update_history(&asset, expected, v, delete)?;
            Ok(to_public(&assets, meta))
        }).await?
    }

    pub async fn turnaround(&self, req: TurnaroundReq) -> Result<Value> {
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let dirs: u32 = if req.directions >= 8 { 8 } else { 4 };
        let labels: Vec<&str> = if dirs == 8 {
            vec!["south", "south_east", "east", "north_east", "north", "north_west", "west", "south_west"]
        } else if req.iso_diagonals {
            vec!["south_east", "south_west", "north_west", "north_east"]
        } else {
            vec!["front", "right", "back", "left"]
        };
        let size = req.size.clamp(8, 512);
        let colors = req.colors.clamp(2, 64);
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req.dither_method.as_deref().unwrap_or("none");
        let eff_anchor = prompt::resolve_anim_anchor(&req.anchor, &req.style, "");
        let use_tol = req.key_tolerance.unwrap_or_else(|| s.key_tolerance.max(48));
        let use_erode = req.erode_px.unwrap_or(s.erode_px);

        let p = if req.raw_prompt {
            if !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                req.prompt.trim().to_string()
            }
        } else if !req.custom_prompt.trim().is_empty() {
            req.custom_prompt.trim().to_string()
        } else {
            let (nh_pos, _) = prompt::non_humanoid_clause(req.non_humanoid, &req.style);
            let mut base = prompt::build_turnaround_prompt_ex(
                &req.prompt,
                dirs,
                &req.style,
                colors as u32,
                size,
                &req.era,
                &req.shading,
                "",
                req.iso_diagonals,
            );
            if !nh_pos.is_empty() {
                base.push_str(", ");
                base.push_str(nh_pos);
            }
            prompt::apply_prompt_template(base, &s.prompt_prefix, &s.prompt_suffix)
        };

        let source = req.source_asset_id.as_deref().map(AssetId::parse).transpose()?;
        let ref_img = source_or_canvas(&cfg.assets_dir_path(), source, req.image_bytes.as_deref())?;
        let mut fixed_pal = get_palette(&data_dir, req.palette.as_deref());
        let mut locked_palette_vec: Option<Vec<String>> = None;
        if fixed_pal.is_none() && req.keep_palette {
            if let Some(ref im) = ref_img {
                fixed_pal = palette_from_ref_image(im, colors, use_cs);
                locked_palette_vec = fixed_pal.clone();
            }
        }

        let use_video_360 = req.mode == "video_360"
            || (req.mode != "image_grid"
                && cfg.comfy.mode != ConnectionMode::Mock
                && (s.video_workflow_profile.eq_ignore_ascii_case("wan22_i2v_14b_moe")
                    || s.video_workflow_profile.eq_ignore_ascii_case("custom")));

        let seed = random_seed(req.seed);
        let omode = req
            .outline_mode
            .as_deref()
            .unwrap_or(if req.outline { "dark" } else { "none" });
        let outline_col = req.outline_color.as_deref().unwrap_or(&s.outline_color);

        if use_video_360 {
            let start_src = if let Some(im) = ref_img.clone() {
                im
            } else {
                let start_view = if req.iso_diagonals { "iso" } else { "front" };
                let start_facing = if req.iso_diagonals { "southeast" } else { "south" };
                let mut sp = prompt::build_sprite_prompt(
                    &req.prompt,
                    &req.style,
                    start_view,
                    colors as u32,
                    size,
                    "",
                    "chroma_auto",
                    &req.era,
                    &req.shading,
                    "auto",
                    start_facing,
                    None,
                    "",
                );
                let (nh_pos, _) = prompt::non_humanoid_clause(req.non_humanoid, &req.style);
                if !nh_pos.is_empty() {
                    sp.push_str(", ");
                    sp.push_str(nh_pos);
                }
                let full_sp = prompt::apply_prompt_template(sp, &s.prompt_prefix, &s.prompt_suffix);
                if cfg.comfy.mode == ConnectionMode::Mock {
                    mock::generate(&full_sp, 1024, 1024, Some(seed))
                } else if cfg.comfy.mode == ConnectionMode::Cloud {
                    let neg = req.negative_prompt.as_deref().unwrap_or(&s.negative_prompt);
                    let imgs = self.cloud.generate_images(&cfg.cloud, &full_sp, neg, 1024, 1024, seed, None, 1, None).await?;
                    imgs.into_iter().next().ok_or_else(|| anyhow::anyhow!("Cloud start sprite returned no image"))?
                } else {
                    let raws = self.run_image_gen(&cfg, WorkflowParams {
                        prompt: full_sp,
                        width: 1024,
                        height: 1024,
                        seed,
                        steps: None,
                        cfg: None,
                        batch: 1,
                        init_image: None,
                        mask_image: None,
                        denoise: 1.0,
                        unet: None,
                        clip: None,
                        vae: None,
                        lora: None,
                        lora_strength: None,
                        sampler: None,
                        scheduler: None,
                        shift: None,
                        negative_prompt: req.negative_prompt.clone(),
                        ..Default::default()
                    }).await?;
                    raws.into_iter().next().ok_or_else(|| anyhow::anyhow!("No start sprite generated"))?
                }
            };

            if fixed_pal.is_none() && req.keep_palette {
                fixed_pal = palette_from_ref_image(&start_src, colors, use_cs);
                locked_palette_vec = fixed_pal.clone();
            }

            let is_moe = s.video_workflow_profile.eq_ignore_ascii_case("wan22_i2v_14b_moe");
            let is_custom_vid = s.video_workflow_profile.eq_ignore_ascii_case("custom");
            let use_chroma_plate = is_moe || is_custom_vid;
            let vid_sz = ((req.video_size.clamp(384, 768)) / 16) * 16;
            let start_plate = if use_chroma_plate || cfg.comfy.mode == ConnectionMode::Mock {
                let key_rgb = pipeline::pick_contrasting_key_color(&start_src);
                pipeline::prepare_wan_start_plate_with_bg(&start_src, vid_sz, eff_anchor, key_rgb, 0.70)
            } else {
                pipeline::prepare_wan_start_plate(&start_src, vid_sz, eff_anchor)
            };

            let vp = if req.raw_prompt && !req.custom_prompt.trim().is_empty() {
                req.custom_prompt.trim().to_string()
            } else {
                let base = prompt::build_turntable_video_prompt(
                    &req.prompt,
                    &req.style,
                    &req.era,
                    req.iso_diagonals,
                    req.non_humanoid,
                    &req.custom_prompt,
                );
                prompt::apply_prompt_template(base, &s.prompt_prefix, &s.prompt_suffix)
            };

            let (_, nh_neg) = prompt::non_humanoid_clause(req.non_humanoid, &req.style);
            let eff_vid_neg = if nh_neg.is_empty() {
                req.negative_prompt.clone()
            } else {
                let base_neg = req.negative_prompt.as_deref().unwrap_or(&s.video_negative_prompt);
                Some(if base_neg.trim().is_empty() { nh_neg.to_string() } else { format!("{base_neg}, {nh_neg}") })
            };
            let is_obj = matches!(req.style.as_str(), "building" | "vehicle" | "prop" | "item" | "weapon" | "effect");
            let length: u32 = if is_obj { 49 } else { 33 };
            let eff_shift = if is_moe { s.wan_shift.clamp(1.0, 12.0) } else { 7.4 };

            let raw_frames = if cfg.comfy.mode == ConnectionMode::Mock {
                mock::generate_video(&vp, vid_sz, vid_sz, length, Some(seed), Some(&start_plate))
            } else if cfg.comfy.mode == ConnectionMode::Cloud {
                let neg = eff_vid_neg.as_deref().unwrap_or(&s.video_negative_prompt);
                self.cloud.generate_video_frames(&cfg.cloud, &vp, neg, vid_sz, vid_sz, length, seed, Some(&start_plate)).await?
            } else {
                let _g = self.gpu_lock.lock().await;
                let init_name = self.comfy.upload_image(pipeline::encode(&start_plate)?, None).await?;
                let wf = build_wan_workflow(
                    &cfg,
                    &vp,
                    vid_sz,
                    vid_sz,
                    length,
                    seed,
                    Some(init_name.as_str()),
                    None,
                    None,
                    Some(eff_shift),
                    eff_vid_neg.as_deref(),
                    false,
                );
                let save_id = detect_save_node(&wf, &cfg.pipeline.custom_video_save_node);
                let bytes = self.comfy.run_workflow_ws(wf, &save_id, 2400).await?;
                let mut v = Vec::with_capacity(bytes.len());
                for b in bytes {
                    v.push(pipeline::decode(&b)?);
                }
                v
            };

            let selected_indices = pipeline::orbit_direction_indices(raw_frames.len(), dirs as usize)?;

            let (out_frames, sheet_img, gif, _beat_durs, fixed) = pack_video_selection(
                &raw_frames,
                &selected_indices,
                "turntable rotation",
                4,
                size,
                colors,
                fixed_pal,
                use_cs,
                use_dm,
                omode,
                outline_col,
                eff_anchor,
                req.original_resolution,
                req.stabilize,
                false,
                false,
                false,
                use_tol,
                use_erode,
                0.0,
                None,
                None,
                None,
                None,
                0,
                0,
            )?;

            let fw = out_frames.first().map(|f| f.width()).unwrap_or(size);
            let fh = out_frames.first().map(|f| f.height()).unwrap_or(size);
            let aid = new_id();
            let mut owned_names = Vec::with_capacity(out_frames.len());
            let mut raw_names = Vec::with_capacity(raw_frames.len());
            let mut files = vec![
                ("source.png".to_string(), pipeline::encode(&start_plate)?),
                ("start_plate.png".to_string(), pipeline::encode(&start_plate)?),
                ("sheet.png".to_string(), pipeline::encode(&sheet_img)?),
                ("anim.gif".to_string(), gif),
            ];
            for (i, rf) in raw_frames.iter().enumerate() {
                let rnm = format!("raw_{i:02}.png");
                raw_names.push(rnm.clone());
                files.push((rnm, pipeline::encode(rf)?));
            }
            for (i, f) in out_frames.iter().enumerate() {
                let fnm = format!("frame_{i:02}.png");
                owned_names.push(fnm.clone());
                files.push((fnm, pipeline::encode(f)?));
            }
            let file_refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            return self.store(
                &cfg,
                &aid,
                "turnaround",
                &req.prompt,
                file_refs,
                json!({
                    "prompt": vp,
                    "turntable_mode": "video_360",
                    "orbit_revolution_frames": raw_frames.len(),
                    "directions": dirs,
                    "direction_labels": labels,
                    "iso_diagonals": req.iso_diagonals,
                    "frames": out_frames.len(),
                    "fps": 4,
                    "loop": false,
                    "impact": false,
                    "size": size,
                    "frame_width": fw,
                    "frame_height": fh,
                    "original_resolution": req.original_resolution,
                    "anchor": eff_anchor,
                    "stabilize": req.stabilize,
                    "colors": colors,
                    "palette": fixed,
                    "palette_name": req.palette.as_deref().unwrap_or("auto"),
                    "palette_locked": locked_palette_vec.is_some(),
                    "reference_locked": ref_img.is_some(),
                    "keep_palette": req.keep_palette,
                    "locked_palette": locked_palette_vec,
                    "style": req.style,
                    "key_tolerance": use_tol,
                    "erode_px": use_erode,
                    "color_space": use_cs,
                    "dither_method": use_dm,
                    "outline": omode != "none",
                    "outline_mode": omode,
                    "outline_color": outline_col,
                    "width": sheet_img.width(),
                    "height": sheet_img.height(),
                    "frame_files": owned_names,
                    "raw_frame_files": raw_names,
                    "selected_indices": selected_indices,
                    "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
                }),
            );
        }

        let (cols, rows, cw, ch): (u32, u32, u32, u32) = if dirs == 8 {
            (4, 2, 1536, 768)
        } else {
            (2, 2, 1024, 1024)
        };

        let ref_and_mask = ref_img.as_ref().map(|im| {
            let key_rgb = [255u8, 0, 255];
            pipeline::compose_turnaround_ref_and_mask(im, cols, rows, cw, ch, key_rgb, eff_anchor)
        });

        let raw = if cfg.comfy.mode == ConnectionMode::Mock {
            if let Some((ref plate, _)) = ref_and_mask {
                let mut mock_grid = mock::generate_grid_sheet(&p, cols, rows, cw, ch, Some(seed));
                // Keep Cell (0,0) from ref_plate so mock mirrors reference lock cleanly
                let cell0 = imageops::crop_imm(plate, 0, 0, cw / cols, ch / rows).to_image();
                imageops::overlay(&mut mock_grid, &cell0, 0, 0);
                mock_grid
            } else {
                mock::generate_grid_sheet(&p, cols, rows, cw, ch, Some(seed))
            }
        } else if cfg.comfy.mode == ConnectionMode::Cloud {
            let neg = req.negative_prompt.as_deref().unwrap_or(&s.negative_prompt);
            let init_ref = ref_and_mask.as_ref().map(|(pl, _)| pl);
            let imgs = self
                .cloud
                .generate_images(&cfg.cloud, &p, neg, cw, ch, seed, None, 1, init_ref)
                .await?;
            imgs.into_iter().next().ok_or_else(|| anyhow::anyhow!("Cloud turnaround returned no image"))?
        } else if let Some((plate, mask)) = ref_and_mask {
            let _g = self.gpu_lock.lock().await;
            let init_name = self.comfy.upload_image(pipeline::encode(&plate)?, None).await?;
            let m_fname = format!("polypix_turn_mask_{}.png", &Uuid::new_v4().simple().to_string()[..10]);
            let mask_name = self.comfy.upload_image(pipeline::encode(&mask)?, Some(&m_fname)).await?;
            let wf = build_image_workflow(
                &cfg,
                &WorkflowParams {
                    prompt: p.clone(),
                    width: cw,
                    height: ch,
                    seed,
                    steps: None,
                    cfg: None,
                    batch: 1,
                    init_image: Some(init_name),
                    mask_image: Some(mask_name),
                    denoise: 1.0,
                    unet: None,
                    clip: None,
                    vae: None,
                    lora: None,
                    lora_strength: None,
                    sampler: None,
                    scheduler: None,
                    shift: None,
                    negative_prompt: req.negative_prompt.clone(),
                    ..Default::default()
                },
            );
            let save_id = detect_save_node(&wf, &cfg.pipeline.custom_video_save_node);
            let bytes = self.comfy.run_workflow_ws(wf, &save_id, 420).await?;
            pipeline::decode(&bytes[0])?
        } else {
            let raws = self
                .run_image_gen(
                    &cfg,
                    WorkflowParams {
                        prompt: p.clone(),
                        width: cw,
                        height: ch,
                        seed,
                        steps: None,
                        cfg: None,
                        batch: 1,
                        init_image: None,
                        mask_image: None,
                        denoise: 1.0,
                        unet: None,
                        clip: None,
                        vae: None,
                        lora: None,
                        lora_strength: None,
                        sampler: None,
                        scheduler: None,
                        shift: None,
                        negative_prompt: req.negative_prompt.clone(),
                        ..Default::default()
                    },
                )
                .await?;
            raws.into_iter().next().ok_or_else(|| anyhow::anyhow!("No turnaround generated"))?
        };

        let bg_key = pipeline::dominant_border_color(&raw);
        let work = pipeline::defringe_matte(
            &pipeline::chroma_key(&raw, None, use_tol, use_erode, "smart"),
            bg_key,
            0.85,
        );
        let mut pieces = pipeline::slice_grid_cells(&work, cols, rows);
        let cleaned: Vec<RgbaImage> = pieces
            .iter()
            .map(|x| {
                let k = pipeline::keep_main(x, 0.12);
                let d = pipeline::drop_islands(&k, 0.004);
                let df = pipeline::defringe_matte(&d, bg_key, 0.85);
                pipeline::trim(&df, 0)
            })
            .filter(|x| x.width() > 2 && x.height() > 2)
            .collect();
        if cleaned.len() >= 2 {
            pieces = cleaned;
        }
        pieces = pipeline::stabilize_frames(&pieces, req.stabilize, eff_anchor, 2);

        let (out_frames, fixed) = finalize_anim_frames(
            pieces,
            size,
            colors,
            fixed_pal,
            use_cs,
            use_dm,
            omode,
            outline_col,
            bg_key,
            eff_anchor,
            req.original_resolution,
            false,
            0.0,
            0,
            0,
        );

        let sheet_img = pipeline::strip(&out_frames, 0);
        let fw = out_frames.first().map(|f| f.width()).unwrap_or(size);
        let fh = out_frames.first().map(|f| f.height()).unwrap_or(size);
        let gif_scale = (128 / fw.max(fh).max(1)).max(1);
        let gif = pipeline::make_gif(&out_frames, 4, gif_scale)?;

        let aid = new_id();
        let mut owned_names = Vec::new();
        let mut files = vec![
            ("source.png".to_string(), pipeline::encode(&raw)?),
            ("sheet.png".to_string(), pipeline::encode(&sheet_img)?),
            ("anim.gif".to_string(), gif),
        ];
        for (i, f) in out_frames.iter().enumerate() {
            let fnm = format!("frame_{i:02}.png");
            owned_names.push(fnm.clone());
            files.push((fnm, pipeline::encode(f)?));
        }
        let file_refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        self.store(
            &cfg,
            &aid,
            "turnaround",
            &req.prompt,
            file_refs,
            json!({
                "prompt": p,
                "directions": dirs,
                "direction_labels": labels,
                "grid_cols": cols,
                "grid_rows": rows,
                "iso_diagonals": req.iso_diagonals,
                "frames": out_frames.len(),
                "fps": 4,
                "size": size,
                "frame_width": fw,
                "frame_height": fh,
                "original_resolution": req.original_resolution,
                "anchor": eff_anchor,
                "stabilize": req.stabilize,
                "colors": colors,
                "palette": fixed,
                "palette_name": req.palette.as_deref().unwrap_or("auto"),
                "reference_locked": ref_img.is_some(),
                "keep_palette": req.keep_palette,
                "locked_palette": locked_palette_vec,
                "style": req.style,
                "key_tolerance": use_tol,
                "erode_px": use_erode,
                "color_space": use_cs,
                "dither_method": use_dm,
                "outline": omode != "none",
                "outline_mode": omode,
                "outline_color": outline_col,
                "width": sheet_img.width(),
                "height": sheet_img.height(),
                "frame_files": owned_names,
                "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            }),
        )
    }

    pub async fn pixelate(&self, req: PixelateReq) -> Result<Value> {
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let svc = self.clone();
        tokio::task::spawn_blocking(move || -> Result<Value> {
            let data_dir = cfg.data_dir_path();
            let s = &cfg.pipeline;

            let mut img = pipeline::decode(&req.image_bytes)?;
            let mut ai_mask_bytes: Option<Vec<u8>> = None;
            if req.remove_bg {
                let tol = req.key_tolerance.unwrap_or(s.key_tolerance);
                let erode = req.erode_px.unwrap_or(s.erode_px);
                if req.key_mode == "ai_ben3" {
                    if let Some(ref raw_b64) = req.ai_mask_b64 {
                        let b64 = raw_b64.trim().split_once(',').map(|(_, r)| r).unwrap_or(raw_b64.trim());
                        if let Ok(bytes) = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64) {
                            if let Ok(am) = pipeline::decode(&bytes) {
                                img = pipeline::apply_ai_alpha_matte(&img, &am, pipeline::tol_to_ai_alpha_threshold(tol), erode);
                                ai_mask_bytes = Some(bytes);
                            }
                        }
                    }
                }
                if ai_mask_bytes.is_none() {
                    let key = req.background.as_deref().map(pipeline::hex_to_rgb);
                    let km = if req.key_mode == "ai_ben3" { "smart" } else { req.key_mode.as_str() };
                    img = pipeline::chroma_key(&img, key, tol, erode, km);
                }
                img = pipeline::trim(&img, 0);
            }
            let fixed = get_palette(&data_dir, req.palette.as_deref());
            let (art, meta) = pipeline::pixelate(
                &img,
                req.width.clamp(8, 1024),
                req.height.map(|v| v.clamp(8, 1024)),
                req.colors,
                fixed.as_deref(),
                req.dither,
                req.outline,
                req.color_space.as_deref().unwrap_or(&s.color_space),
                req.dither_method.as_deref(),
                req.dither_strength,
                req.outline_mode.as_deref(),
                req.outline_color.as_deref().unwrap_or(&s.outline_color),
                req.outline_corners,
                &req.snap_mode,
                req.despeckle_strength,
                &req.symmetry,
            );

            let aid = new_id();
            let preview_scale = (512 / art.width().max(art.height()).max(1)).clamp(1, 8);
            let has_ai_mask = ai_mask_bytes.is_some();
            let mut files = vec![
                ("sprite.png", pipeline::encode(&art)?),
                ("preview.png", pipeline::encode(&pipeline::checker_preview(&art, preview_scale))?),
                ("source.png", req.image_bytes),
            ];
            if let Some(am_bytes) = ai_mask_bytes {
                files.push(("ai_mask.png", am_bytes));
            }
            svc.store(
                &cfg,
                &aid,
                "pixelate",
                "",
                files,
                json!({
                    "width": art.width(), "height": art.height(), "size": req.width.clamp(8, 1024),
                    "palette": meta.palette,
                    "palette_name": req.palette.as_deref().unwrap_or("auto"), "colors": req.colors,
                    "dither": req.dither,
                    "dither_method": req.dither_method.as_deref().unwrap_or(if req.dither { "bayer4" } else { "none" }),
                    "dither_strength": req.dither_strength,
                    "outline": req.outline,
                    "outline_mode": req.outline_mode.as_deref().unwrap_or(if req.outline { "dark" } else { "none" }),
                    "outline_color": req.outline_color.as_deref().unwrap_or(&s.outline_color),
                    "outline_corners": req.outline_corners,
                    "remove_bg": req.remove_bg,
                    "background": req.background,
                    "color_space": req.color_space.as_deref().unwrap_or(&s.color_space),
                    "key_tolerance": req.key_tolerance.unwrap_or(s.key_tolerance),
                    "erode_px": req.erode_px.unwrap_or(s.erode_px),
                    "key_mode": req.key_mode,
                    "has_ai_mask": has_ai_mask,
                    "snap_mode": req.snap_mode,
                    "despeckle_strength": req.despeckle_strength,
                    "symmetry": req.symmetry,
                    "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
                }),
            )
        })
        .await?
    }

    pub async fn repalette(
        &self,
        image_bytes: &[u8],
        palette: Option<&str>,
        colors: usize,
        color_space: Option<&str>,
        dither_method: Option<&str>,
        dither_strength: f32,
    ) -> Result<(Vec<u8>, Vec<String>)> {
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;
        let img = pipeline::decode(image_bytes)?;
        let fixed = get_palette(&data_dir, palette);
        let (out, pal) = pipeline::quantize(
            &img,
            colors,
            fixed.as_deref(),
            color_space.unwrap_or(&s.color_space),
            dither_method.unwrap_or("none"),
            dither_strength,
        );
        Ok((pipeline::encode(&out)?, pal))
    }

    pub async fn export_animation(&self, req: ExportReq) -> Result<Value> {
        let cfg = self.config.read().await.clone();
        // PNG/ASE/ZIP compression and disk writes are synchronous. Don't nest
        // their stack use inside the async stdio dispatcher or block the reactor.
        let studio = self.clone();
        tokio::task::spawn_blocking(move || studio.encode_export(&cfg, req)).await?
    }

    fn encode_export(&self, cfg: &AppConfig, req: ExportReq) -> Result<Value> {
        if req.frames.is_empty() {
            bail!("no frames");
        }
        let mut imgs = Vec::with_capacity(req.frames.len());
        for f in &req.frames {
            imgs.push(pipeline::decode(f)?);
        }
        let w = imgs.iter().map(|i| i.width()).max().unwrap_or(1);
        let h = imgs.iter().map(|i| i.height()).max().unwrap_or(1);
        let imgs: Vec<RgbaImage> = imgs
            .into_iter()
            .map(|i| pipeline::fit_canvas(&i, w, h, "bottom_center"))
            .collect();

        let seq = pipeline::playback_frames(&imgs, req.fps, req.frame_durations.as_deref(), req.ping_pong);
        let scale = req.scale.max(1);
        let scaled: Vec<RgbaImage> = if scale > 1 {
            imgs.iter()
                .map(|i| imageops::resize(i, i.width() * scale, i.height() * scale, FilterType::Nearest))
                .collect()
        } else {
            imgs.clone()
        };
        let (sheet, rects) = exporters::pack_sheet(&scaled, req.columns, req.padding, req.spacing, req.power_of_two)?;
        let title = if req.name.trim().is_empty() { "sprite" } else { req.name.trim() };
        let file_stem = crate::asset_paths::export_slug(title, ".tres");
        let atlas_for = |filename: &str| exporters::atlas_json(
            title,
            (filename, sheet.dimensions()),
            &rects,
            req.fps,
            &req.atlas_format,
            req.frame_durations.as_deref(),
            &req.tags,
        );
        let atlas = atlas_for("sheet.png");
        let gif = pipeline::encode_timed_gif(&seq, scale)?;
        let ase = exporters::make_aseprite(
            &imgs,
            req.fps,
            req.palette.as_deref(),
            "Layer 1",
            req.frame_durations.as_deref(),
            &req.tags,
        )?;
        let godot_for = |filename: &str| exporters::make_godot_tres(
            title,
            filename,
            &rects,
            req.fps,
            req.frame_durations.as_deref(),
            &req.tags,
        );
        let godot_tres = godot_for("sheet.png");

        let aid = new_id();
        let mut owned_names = Vec::new();
        let mut files: Vec<(String, Vec<u8>)> = vec![
            ("anim.gif".into(), gif.clone()),
            ("sheet.png".into(), pipeline::encode(&sheet)?),
            ("atlas.json".into(), serde_json::to_vec_pretty(&atlas)?),
        ];
        for (i, f) in imgs.iter().enumerate() {
            let fnm = format!("frame_{i:02}.png");
            owned_names.push(fnm.clone());
            files.push((fnm, pipeline::encode(f)?));
        }
        let fmt = req.format.as_str();
        let mut has_webp = false;
        let mut has_apng = false;
        let mut has_ase = false;
        let mut has_godot = false;
        let mut has_zip = false;
        let mut has_rpgmaker = false;
        if fmt == "rpgmaker_mv" || fmt == "rpgmaker_vxace" {
            let cell = if fmt == "rpgmaker_vxace" { 32 } else { 48 };
            let rpgm = exporters::make_rpgmaker_sheet(&imgs, &req.tags, cell, req.rpgmaker_poses)?;
            files.push(("rpgmaker.png".into(), pipeline::encode(&rpgm)?));
            has_rpgmaker = true;
        }
        if fmt == "webp" || fmt == "all" {
            files.push(("anim.webp".into(), exporters::make_webp(&seq, scale, true)?));
            has_webp = true;
        }
        if fmt == "apng" || fmt == "all" {
            files.push(("anim.apng".into(), exporters::make_apng(&seq, scale, true)?));
            has_apng = true;
        }
        if matches!(fmt, "ase" | "zip" | "all") {
            files.push((format!("{file_stem}.ase"), ase.clone()));
            has_ase = true;
        }
        if matches!(fmt, "godot" | "zip" | "all") {
            files.push((format!("{file_stem}.tres"), godot_tres.as_bytes().to_vec()));
            has_godot = true;
        }
        if fmt == "zip" || fmt == "all" {
            let zb = exporters::make_zip_bundle(
                title,
                &imgs,
                &sheet,
                &atlas,
                exporters::BundleExtras {
                    palette: req.palette.as_deref(),
                    gif: Some(&gif),
                    ase: Some(&ase),
                    godot: Some(&godot_tres),
                },
            )?;
            files.push(("bundle.zip".into(), zb));
            has_zip = true;
        }

        let mut synced_files: Vec<String> = Vec::new();
        if let Some(ref raw_dir) = req.sync_dir {
            let trimmed_dir = raw_dir.trim();
            if !trimmed_dir.is_empty() {
                let sync_path = std::path::PathBuf::from(trimmed_dir);
                std::fs::create_dir_all(&sync_path)?;
                let safe_name = sync_export_stem(&sync_path, title)?;
                let sheet_name = format!("{safe_name}_sheet.png");
                let mut to_write: Vec<(String, Vec<u8>)> = vec![
                    (sheet_name.clone(), pipeline::encode(&sheet)?),
                    (format!("{safe_name}_atlas.json"), serde_json::to_vec_pretty(&atlas_for(&sheet_name))?),
                ];
                if matches!(fmt, "gif" | "all") {
                    to_write.push((format!("{safe_name}.gif"), gif.clone()));
                }
                if has_godot {
                    let tres = godot_for(&sheet_name);
                    to_write.push((format!("{safe_name}.tres"), tres.into_bytes()));
                }
                if has_ase {
                    to_write.push((format!("{safe_name}.ase"), ase.clone()));
                }
                if has_webp {
                    if let Some((_, b)) = files.iter().find(|(k, _)| k == "anim.webp") {
                        to_write.push((format!("{safe_name}.webp"), b.clone()));
                    }
                }
                if has_apng {
                    if let Some((_, b)) = files.iter().find(|(k, _)| k == "anim.apng") {
                        to_write.push((format!("{safe_name}.apng"), b.clone()));
                    }
                }
                if has_rpgmaker {
                    if let Some((_, b)) = files.iter().find(|(k, _)| k == "rpgmaker.png") {
                        to_write.push((format!("{safe_name}.png"), b.clone()));
                    }
                }
                for (fname, data) in to_write {
                    let dst = file_in(&sync_path, &fname)?;
                    std::fs::write(&dst, data)?;
                    synced_files.push(dst.display().to_string());
                }
            }
        }

        let file_refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        let mut rec = self.store(
            cfg,
            &aid,
            "export",
            title,
            file_refs,
            json!({
                "fps": req.fps, "frames": imgs.len(), "width": w, "height": h, "scale": scale,
                "format": fmt, "atlas": atlas, "frame_files": owned_names,
            }),
        )?;
        if let Some(m) = rec.as_object_mut() {
            if has_webp {
                m.insert("webp_url".into(), json!(format!("/files/{aid}/anim.webp")));
            }
            if has_apng {
                m.insert("apng_url".into(), json!(format!("/files/{aid}/anim.apng")));
            }
            if has_ase {
                m.insert("ase_url".into(), json!(format!("/files/{aid}/{file_stem}.ase")));
            }
            if has_godot {
                m.insert("godot_url".into(), json!(format!("/files/{aid}/{file_stem}.tres")));
            }
            if has_zip {
                m.insert("zip_url".into(), json!(format!("/files/{aid}/bundle.zip")));
            }
            if has_rpgmaker {
                m.insert("rpgmaker_url".into(), json!(format!("/files/{aid}/rpgmaker.png")));
            }
            m.insert("atlas_url".into(), json!(format!("/files/{aid}/atlas.json")));
            if !synced_files.is_empty() {
                m.insert("synced_files".into(), json!(synced_files));
            }
        }
        Ok(rec)
    }

    pub async fn animate_directional_pack(&self, req: DirectionalPackReq) -> Result<Value> {
        let source_id = req.source_asset_id.as_deref().map(AssetId::parse).transpose()?;
        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let data_dir = cfg.data_dir_path();
        let s = &cfg.pipeline;

        let dirs: u32 = if req.directions >= 8 { 8 } else { 4 };
        let labels = directions::labels(dirs, req.iso_diagonals);
        let frames_per_dir = req.frames_per_dir.clamp(3, 12);
        let fps = req.fps.clamp(4, 24);
        let size = req.size.clamp(8, 512);
        let colors = req.colors.clamp(2, 64);
        let use_cs = req.color_space.as_deref().unwrap_or(&s.color_space);
        let use_dm = req.dither_method.as_deref().unwrap_or("none");
        let eff_anchor = prompt::resolve_anim_anchor(&req.anchor, &req.style, &req.motion);
        let use_tol = req.key_tolerance.unwrap_or_else(|| s.key_tolerance.max(48));
        let use_erode = req.erode_px.unwrap_or(s.erode_px);
        let omode = req
            .outline_mode
            .as_deref()
            .unwrap_or(if req.outline { "dark" } else { "none" });
        let outline_col = req.outline_color.as_deref().unwrap_or(&s.outline_color);
        let base_seed = random_seed(req.seed);

        let is_moe = s.video_workflow_profile.eq_ignore_ascii_case("wan22_i2v_14b_moe");
        let is_custom_vid = s.video_workflow_profile.eq_ignore_ascii_case("custom");
        let use_chroma_plate = is_moe || is_custom_vid;
        let video_size = if use_chroma_plate {
            let base = if req.video_size == 480 { 512 } else { req.video_size };
            ((base.clamp(256, 768) / 16) * 16).max(256)
        } else {
            ((req.video_size.clamp(256, 768) / 32) * 32).max(256)
        };

        let (is_jump, is_destroy, is_cyclic) = directions::motion_flags(&req.motion);
        let eff_loop = req.loop_anim && !is_destroy;
        let length = if is_moe && is_cyclic && eff_loop {
            if frames_per_dir <= 8 { 21u32 } else { 29u32 }
        } else if frames_per_dir >= 10 {
            41u32
        } else {
            33u32
        };
        let eff_shift = if is_moe {
            s.wan_shift.clamp(1.0, 12.0)
        } else {
            (s.wan_shift - ((req.motion_gain - 1.0) as f64) * 0.8).clamp(6.8, 8.5)
        };

        let (grid_cols, grid_rows) = (dirs / 2, 2);
        let assets_dir = cfg.assets_dir_path();

        let (dir_plates, turnaround_raw_grid) = if !req.turnaround_frames.is_empty() || !req.turnaround_labels.is_empty() {
            // Explicit timeline pixels win even when a raw reference was also supplied.
            directions::check_order(&req.turnaround_labels, labels)?;
            anyhow::ensure!(req.turnaround_frames.len() == labels.len(), "Timeline needs one frame per direction");
            (req.turnaround_frames.iter().map(|b| pipeline::decode(b)).collect::<Result<Vec<_>>>()?, None)
        } else {
            let source = match source_id {
                Some(sid) => Some(revisions::read_manifest(&sid.directory(&assets_dir)?)?),
                None => None,
            };
            let turnaround = match source {
                Some(rec) if rec["kind"] == "turnaround" => rec,
                _ => self.turnaround(TurnaroundReq {
                    prompt: req.prompt.clone(),
                    directions: dirs,
                    size,
                    colors,
                    palette: req.palette.clone(),
                    seed: Some(base_seed),
                    style: req.style.clone(),
                    era: req.era.clone(),
                    shading: "auto".into(),
                    color_space: req.color_space.clone(),
                    dither_method: req.dither_method.clone(),
                    outline: false,
                    outline_mode: Some("none".into()),
                    outline_color: None,
                    image_bytes: req.init_bytes.clone(),
                    strength: 0.65,
                    keep_palette: true,
                    raw_prompt: req.raw_prompt,
                    custom_prompt: String::new(),
                    negative_prompt: req.negative_prompt.clone(),
                    original_resolution: req.original_resolution,
                    anchor: eff_anchor.to_string(),
                    stabilize: req.stabilize,
                    key_tolerance: req.key_tolerance,
                    erode_px: req.erode_px,
                    non_humanoid: req.non_humanoid,
                    source_asset_id: req.source_asset_id.clone(),
                    iso_diagonals: req.iso_diagonals,
                    mode: "auto".into(),
                    video_size,
                }).await?,
            };
            let id = turnaround["id"].as_str().ok_or_else(|| anyhow::anyhow!("Missing turnaround ID"))?;
            directions::turnaround_plates(&AssetId::parse(id)?.directory(&assets_dir)?, &turnaround, labels, use_tol, use_erode)?
        };

        let mut shared_pal = get_palette(&data_dir, req.palette.as_deref());
        let mut palette_locked = false;
        if shared_pal.is_none() {
            if let Some(pal) = palette_from_ref_image(&dir_plates[0], colors, use_cs) {
                shared_pal = Some(pal);
                palette_locked = true;
            }
        }

        let (_, nh_neg) = prompt::non_humanoid_clause(req.non_humanoid, &req.style);
        let eff_vid_neg = if nh_neg.is_empty() {
            req.negative_prompt.clone()
        } else {
            let base_neg = req.negative_prompt.as_deref().unwrap_or(&s.video_negative_prompt);
            Some(if base_neg.trim().is_empty() {
                nh_neg.to_string()
            } else {
                format!("{base_neg}, {nh_neg}")
            })
        };

        self.comfy.reset_cancel();
        let mut all_frames: Vec<RgbaImage> = Vec::new();
        let mut tags: Vec<exporters::AnimTag> = Vec::with_capacity(dirs as usize);
        let mut first_raw_source: Option<RgbaImage> = None;
        let mut source_files = Vec::new();
        let mut source_clips = Vec::new();

        if req.grid_mode && req.use_video {
            let (vid_w, vid_h): (u32, u32) = if dirs == 8 {
                let vw = (((video_size as f32 * 1.3).round() as u32).clamp(640, 896) / 16) * 16;
                let vh = ((vw / 2) / 16 * 16).max(256);
                (vw, vh)
            } else {
                let vw = ((video_size.clamp(512, 768)) / 16) * 16;
                (vw, vw)
            };
            let start_grid = if let Some(raw_grid) = turnaround_raw_grid {
                imageops::resize(&raw_grid, vid_w, vid_h, FilterType::Lanczos3)
            } else {
                let key_rgb = pipeline::pick_contrasting_key_color(&dir_plates[0]);
                pipeline::compose_grid_plate(&dir_plates, grid_cols, grid_rows, vid_w, vid_h, key_rgb, 0.72, eff_anchor)
            };
            let p = if req.raw_prompt {
                if !req.custom_prompt.trim().is_empty() {
                    req.custom_prompt.trim().to_string()
                } else {
                    req.prompt.trim().to_string()
                }
            } else {
                let mut base = prompt::build_grid_directional_video_prompt(
                    &req.prompt,
                    &req.motion,
                    grid_cols,
                    grid_rows,
                    req.iso_diagonals,
                    &req.era,
                    &req.style,
                    req.impact,
                    eff_anchor,
                    req.non_humanoid,
                    &req.custom_prompt,
                );
                if eff_loop {
                    base.push_str(", seamless start-to-end loop");
                }
                prompt::apply_prompt_template(base, &s.prompt_prefix, &s.prompt_suffix)
            };
            let use_end_lock = is_moe && req.loop_lock && eff_loop && !is_destroy;
            self.comfy
                .set_batch_stage(1, 1, &format!("Grid {grid_cols}×{grid_rows} ({dirs}-dir)"))
                .await;
            let raw_grid_frames: Vec<RgbaImage> = if cfg.comfy.mode == ConnectionMode::Mock {
                mock::generate_video(&p, vid_w, vid_h, length, Some(base_seed), Some(&start_grid))
            } else if cfg.comfy.mode == ConnectionMode::Cloud {
                let neg = eff_vid_neg.as_deref().unwrap_or(&s.video_negative_prompt);
                self.cloud
                    .generate_video_frames(&cfg.cloud, &p, neg, vid_w, vid_h, length, base_seed, Some(&start_grid))
                    .await?
            } else {
                let _g = self.gpu_lock.lock().await;
                let init_name = self.comfy.upload_image(pipeline::encode(&start_grid)?, None).await?;
                let wf = build_wan_workflow(
                    &cfg,
                    &p,
                    vid_w,
                    vid_h,
                    length,
                    base_seed,
                    Some(init_name.as_str()),
                    req.steps,
                    req.video_cfg,
                    Some(eff_shift),
                    eff_vid_neg.as_deref(),
                    use_end_lock,
                );
                let save_id = detect_save_node(&wf, &cfg.pipeline.custom_video_save_node);
                let bytes = self.comfy.run_workflow_ws(wf, &save_id, 2400).await?;
                let mut v = Vec::with_capacity(bytes.len());
                for b in bytes {
                    v.push(pipeline::decode(&b)?);
                }
                v
            };
            first_raw_source = Some(start_grid);
            let selected_indices = pipeline::pick_video_keyframe_indices(&raw_grid_frames, frames_per_dir as usize, eff_loop, is_cyclic);
            source_clips.push(directions::save_clip(&raw_grid_frames, &selected_indices, None, &mut source_files)?);
            let mut tracks = vec![Vec::new(); labels.len()];
            for &time in &selected_indices { directions::push_grid_time(&mut tracks, &raw_grid_frames[time])?; }
            let local_picks: Vec<_> = (0..selected_indices.len()).collect();
            for (label, cell_frames) in labels.iter().zip(&tracks) {
                let (dir_frames, _, _, _, _) = pack_video_selection(
                    cell_frames,
                    &local_picks,
                    &req.motion,
                    fps,
                    size,
                    colors,
                    shared_pal.clone(),
                    use_cs,
                    use_dm,
                    omode,
                    outline_col,
                    eff_anchor,
                    req.original_resolution,
                    req.stabilize,
                    req.impact,
                    is_jump,
                    is_destroy,
                    use_tol,
                    use_erode,
                    req.anti_boil,
                    None,
                    None,
                    None,
                    None,
                    0,
                    0,
                )?;
                let start_idx = all_frames.len();
                all_frames.extend(dir_frames);
                let end_idx = all_frames.len().saturating_sub(1);
                if end_idx >= start_idx {
                    tags.push(exporters::AnimTag {
                        name: (*label).to_string(),
                        from: start_idx,
                        to: end_idx,
                        direction: "forward".into(),
                    });
                }
            }
        } else {
            for (di, label) in labels.iter().enumerate() {
            if di > 0 && self.comfy.is_cancelled() {
                break;
            }
            self.comfy
                .set_batch_stage(di as u32 + 1, dirs, &format!("Dir: {label}"))
                .await;
            let dir_seed = base_seed.wrapping_add(di as u64);
            let plate_src = &dir_plates[di];

            let dir_frames: Vec<RgbaImage> = if req.use_video {
                let p = if req.raw_prompt {
                    if !req.custom_prompt.trim().is_empty() {
                        req.custom_prompt.trim().to_string()
                    } else {
                        req.prompt.trim().to_string()
                    }
                } else {
                    let mut base = prompt::build_directional_video_prompt(
                        &req.prompt,
                        &req.motion,
                        label,
                        colors as u32,
                        &req.era,
                        &req.style,
                        req.impact,
                        eff_anchor,
                        req.non_humanoid,
                        &req.custom_prompt,
                    );
                    if eff_loop {
                        base.push_str(", seamless start-to-end loop");
                    }
                    prompt::apply_prompt_template(base, &s.prompt_prefix, &s.prompt_suffix)
                };

                let plate_fill = if is_jump { 0.54 } else if is_destroy { 0.56 } else if eff_anchor == "center" { 0.58 } else { 0.68 };
                let start_plate = if use_chroma_plate {
                    let key_rgb = pipeline::pick_contrasting_key_color(plate_src);
                    pipeline::prepare_wan_start_plate_with_bg(plate_src, video_size, eff_anchor, key_rgb, plate_fill)
                } else {
                    pipeline::prepare_wan_start_plate(plate_src, video_size, eff_anchor)
                };
                let use_end_lock = is_moe && req.loop_lock && eff_loop && !is_destroy;

                let raw_frames = if cfg.comfy.mode == ConnectionMode::Mock {
                    mock::generate_video(&p, video_size, video_size, length, Some(dir_seed), Some(&start_plate))
                } else if cfg.comfy.mode == ConnectionMode::Cloud {
                    let neg = eff_vid_neg.as_deref().unwrap_or(&s.video_negative_prompt);
                    self.cloud
                        .generate_video_frames(&cfg.cloud, &p, neg, video_size, video_size, length, dir_seed, Some(&start_plate))
                        .await?
                } else {
                    let _g = self.gpu_lock.lock().await;
                    let init_name = self.comfy.upload_image(pipeline::encode(&start_plate)?, None).await?;
                    let wf = build_wan_workflow(
                        &cfg,
                        &p,
                        video_size,
                        video_size,
                        length,
                        dir_seed,
                        Some(init_name.as_str()),
                        req.steps,
                        req.video_cfg,
                        Some(eff_shift),
                        eff_vid_neg.as_deref(),
                        use_end_lock,
                    );
                    let save_id = detect_save_node(&wf, &cfg.pipeline.custom_video_save_node);
                    let bytes = self.comfy.run_workflow_ws(wf, &save_id, 2400).await?;
                    let mut v = Vec::with_capacity(bytes.len());
                    for b in bytes {
                        v.push(pipeline::decode(&b)?);
                    }
                    v
                };
                if first_raw_source.is_none() && !raw_frames.is_empty() {
                    first_raw_source = Some(raw_frames[0].clone());
                }
                let selected_indices = pipeline::pick_video_keyframe_indices(&raw_frames, frames_per_dir as usize, eff_loop, is_cyclic);
                source_clips.push(directions::save_clip(&raw_frames, &selected_indices, Some(di), &mut source_files)?);
                let (out_frames, _, _, _, _) = pack_video_selection(
                    &raw_frames,
                    &selected_indices,
                    &req.motion,
                    fps,
                    size,
                    colors,
                    shared_pal.clone(),
                    use_cs,
                    use_dm,
                    omode,
                    outline_col,
                    eff_anchor,
                    req.original_resolution,
                    req.stabilize,
                    req.impact,
                    is_jump,
                    is_destroy,
                    use_tol,
                    use_erode,
                    req.anti_boil,
                    None,
                    None,
                    None,
                    None,
                    0,
                    0,
                )?;
                out_frames
            } else {
                let dir_view = match *label {
                    "south" => "front",
                    "north" => "back",
                    "east" | "west" => "side",
                    _ => "three_quarter",
                };
                let (nh_pos, _) = prompt::non_humanoid_clause(req.non_humanoid, &req.style);
                let mut base = prompt::build_sheet_prompt(
                    &req.prompt,
                    &req.motion,
                    frames_per_dir,
                    &req.style,
                    dir_view,
                    colors as u32,
                    size,
                    &req.era,
                    "auto",
                    label,
                    req.impact,
                    eff_anchor,
                    "",
                );
                if !nh_pos.is_empty() {
                    base.push_str(", ");
                    base.push_str(nh_pos);
                }
                let p = prompt::apply_prompt_template(base, &s.prompt_prefix, &s.prompt_suffix);
                let cw = ((frames_per_dir * 256).clamp(1536, 2048) / 16) * 16;
                let raw = if cfg.comfy.mode == ConnectionMode::Mock {
                    mock::generate_sheet(&p, frames_per_dir, cw, 768, Some(dir_seed))
                } else {
                    let raws = self
                        .run_image_gen(
                            &cfg,
                            WorkflowParams {
                                prompt: p,
                                width: cw,
                                height: 768,
                                seed: dir_seed,
                                steps: req.steps,
                                cfg: None,
                                batch: 1,
                                init_image: None,
                                mask_image: None,
                                denoise: 1.0,
                                unet: None,
                                clip: None,
                                vae: None,
                                lora: None,
                                lora_strength: None,
                                sampler: None,
                                scheduler: None,
                                shift: None,
                                negative_prompt: eff_vid_neg.clone(),
                                ..Default::default()
                            },
                        )
                        .await?;
                    raws.into_iter().next().ok_or_else(|| anyhow::anyhow!("No sheet generated"))?
                };
                if first_raw_source.is_none() {
                    first_raw_source = Some(raw.clone());
                }
                let (bg_key, pieces_pos) = directions::sheet_poses(&raw, frames_per_dir as usize, use_tol, use_erode, None, None);
                source_clips.push(directions::save_sheet(&raw, di, frames_per_dir as usize, pieces_pos.len(), &mut source_files)?);
                let norm_h = req.stabilize && !is_jump && !is_destroy;
                let pieces = pipeline::stabilize_frames_with_elevations(&pieces_pos, norm_h, eff_anchor, is_jump, 2);
                let (out_frames, _) = finalize_anim_frames(
                    pieces,
                    size,
                    colors,
                    shared_pal.clone(),
                    use_cs,
                    use_dm,
                    omode,
                    outline_col,
                    bg_key,
                    eff_anchor,
                    req.original_resolution,
                    false,
                    req.anti_boil,
                    0,
                    0,
                );
                out_frames
            };

            let start_idx = all_frames.len();
            all_frames.extend(dir_frames);
            let end_idx = all_frames.len().saturating_sub(1);
            if end_idx >= start_idx {
                tags.push(exporters::AnimTag {
                    name: (*label).to_string(),
                    from: start_idx,
                    to: end_idx,
                    direction: "forward".into(),
                });
            }
        }
        }
        self.comfy
            .set_progress(crate::comfy::JobProgress::default())
            .await;

        if all_frames.is_empty() || tags.len() != dirs as usize {
            bail!("Directional pack cancelled");
        }
        let sheet_img = pipeline::strip(&all_frames, 0);
        let fw = all_frames.first().map(|f| f.width()).unwrap_or(size);
        let fh = all_frames.first().map(|f| f.height()).unwrap_or(size);
        let gif_scale = (128 / fw.max(fh).max(1)).max(1);
        let gif = pipeline::make_gif(&all_frames, fps, gif_scale)?;

        let aid = new_id();
        let mut owned_names = Vec::with_capacity(all_frames.len());
        let mut files = vec![
            (
                "source.png".to_string(),
                pipeline::encode(first_raw_source.as_ref().unwrap_or(&dir_plates[0]))?,
            ),
            ("sheet.png".to_string(), pipeline::encode(&sheet_img)?),
            ("anim.gif".to_string(), gif),
        ];
        let mut plate_urls = Vec::with_capacity(dir_plates.len());
        files.append(&mut source_files);
        for (label, plate) in labels.iter().zip(dir_plates.iter()) {
            let pnm = format!("plate_{label}.png");
            plate_urls.push(format!("/files/{aid}/{pnm}"));
            files.push((pnm, pipeline::encode(plate)?));
        }
        for (i, f) in all_frames.iter().enumerate() {
            let fnm = format!("frame_{i:02}.png");
            owned_names.push(fnm.clone());
            files.push((fnm, pipeline::encode(f)?));
        }
        let file_refs = files.iter_mut().map(|(k, v)| (k.as_str(), std::mem::take(v))).collect();
        self.store(
            &cfg,
            &aid,
            "animation",
            &format!("{} ({}-dir {})", req.prompt, dirs, req.motion),
            file_refs,
            json!({
                "prompt": req.prompt,
                "motion": req.motion,
                "directional_pack": true,
                "pack_source": directions::PackSource {
                    media: if !req.use_video { directions::PackMedia::DirectionSheets }
                        else if req.grid_mode { directions::PackMedia::GridVideo } else { directions::PackMedia::DirectionVideos },
                    clips: source_clips,
                },
                "key_tolerance": use_tol,
                "erode_px": use_erode,
                "grid_mode": req.grid_mode && req.use_video,
                "grid_cols": grid_cols,
                "grid_rows": grid_rows,
                "iso_diagonals": req.iso_diagonals,
                "directions": dirs,
                "direction_labels": labels,
                "plate_urls": plate_urls,
                "frames_per_dir": frames_per_dir,
                "frames": all_frames.len(),
                "fps": fps,
                "size": size,
                "colors": colors,
                "frame_width": fw,
                "frame_height": fh,
                "original_resolution": req.original_resolution,
                "anchor": eff_anchor,
                "impact": req.impact,
                "stabilize": req.stabilize,
                "anti_boil": req.anti_boil,
                "non_humanoid": req.non_humanoid,
                "style": req.style,
                "loop": req.loop_anim,
                "palette": shared_pal.unwrap_or_default(),
                "palette_name": req.palette.as_deref().unwrap_or("auto"),
                "palette_locked": palette_locked,
                "color_space": use_cs,
                "dither_method": use_dm,
                "outline_mode": omode,
                "outline_color": outline_col,
                "tags": tags,
                "seed": base_seed,
                "width": sheet_img.width(),
                "height": sheet_img.height(),
                "frame_files": owned_names,
                "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            }),
        )
    }

    pub async fn save_vfx_asset(&self, req: SaveVfxReq) -> Result<Value> {
        let t0 = Instant::now();
        if req.frames_b64.is_empty() || req.frames_b64.len() > 120 {
            bail!("VFX save requires 1..=120 frames");
        }
        let cfg = self.config.read().await.clone();
        let fps = req.fps.clamp(1, 60);

        let mut raw_frames: Vec<RgbaImage> = Vec::with_capacity(req.frames_b64.len());
        for (idx, b64) in req.frames_b64.iter().enumerate() {
            let trimmed = b64.trim();
            let raw_b64 = trimmed
                .split_once("base64,")
                .map(|(_, rest)| rest)
                .unwrap_or(trimmed);
            let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, raw_b64)
                .map_err(|e| anyhow::anyhow!("Invalid base64 on VFX frame {idx}: {e}"))?;
            let img = image::load_from_memory(&bytes)
                .map_err(|e| anyhow::anyhow!("Invalid image on VFX frame {idx}: {e}"))?
                .to_rgba8();
            raw_frames.push(img);
        }

        let fw = raw_frames[0].width().max(1);
        let fh = raw_frames[0].height().max(1);
        let frames: Vec<RgbaImage> = raw_frames
            .into_iter()
            .map(|img| {
                if img.width() == fw && img.height() == fh {
                    img
                } else {
                    let mut canvas = RgbaImage::new(fw, fh);
                    let dx = (fw as i64 - img.width() as i64) / 2;
                    let dy = (fh as i64 - img.height() as i64) / 2;
                    imageops::overlay(&mut canvas, &img, dx, dy);
                    canvas
                }
            })
            .collect();

        let sheet_img = pipeline::strip(&frames, 0);
        let gif_scale = (128 / fw.max(fh).max(1)).max(1);
        let gif = pipeline::make_gif_with_durations(&frames, fps, None, gif_scale)?;

        // Pick the frame with the most visible pixels so one-shot VFX thumbnails aren't blank.
        let best_idx = frames
            .iter()
            .enumerate()
            .max_by_key(|(_, f)| f.pixels().filter(|p| p[3] > 20).count())
            .map(|(i, _)| i)
            .unwrap_or(0);
        let best = &frames[best_idx];
        let prev_scale = (128 / fw.max(fh).max(1)).max(1);
        let preview_img = if prev_scale > 1 {
            imageops::resize(best, fw * prev_scale, fh * prev_scale, FilterType::Nearest)
        } else {
            best.clone()
        };

        let palette: Vec<String> = match &req.palette {
            Some(p) if !p.is_empty() => p.clone(),
            _ => {
                let mut seen = Vec::new();
                'outer: for f in &frames {
                    for p in f.pixels() {
                        if p[3] > 20 {
                            let hex = format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2]);
                            if !seen.contains(&hex) {
                                seen.push(hex);
                                if seen.len() >= 24 {
                                    break 'outer;
                                }
                            }
                        }
                    }
                }
                seen
            }
        };

        let aid = new_id();
        let title = if req.title.trim().is_empty() {
            if req.preset_id.trim().is_empty() {
                "Procedural VFX".to_string()
            } else {
                req.preset_id.clone()
            }
        } else {
            req.title.trim().to_string()
        };

        let mut owned_names = Vec::with_capacity(frames.len());
        let mut files: Vec<(String, Vec<u8>)> = vec![
            ("sheet.png".to_string(), pipeline::encode(&sheet_img)?),
            ("anim.gif".to_string(), gif),
            ("preview.png".to_string(), pipeline::encode(&preview_img)?),
        ];
        for (i, f) in frames.iter().enumerate() {
            let fnm = format!("frame_{i:02}.png");
            owned_names.push(fnm.clone());
            files.push((fnm, pipeline::encode(f)?));
        }

        let file_refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        self.store(
            &cfg,
            &aid,
            "vfx",
            &title,
            file_refs,
            json!({
                "preset_id": req.preset_id,
                "frames": frames.len(),
                "fps": fps,
                "loop": req.loop_fx,
                "seed": req.seed,
                "palette": palette,
                "params": req.params.unwrap_or_else(|| json!({})),
                "bake_on_asset_id": req.bake_on_asset_id,
                "frame_width": fw,
                "frame_height": fh,
                "size": fw.max(fh),
                "width": sheet_img.width(),
                "height": sheet_img.height(),
                "frame_files": owned_names,
                "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            }),
        )
    }

    pub async fn generate_character_pack(&self, req: CharacterPackReq) -> Result<Value> {
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        use zip::CompressionMethod;

        let t0 = Instant::now();
        let cfg = self.config.read().await.clone();
        let assets_dir = cfg.assets_dir_path();
        let size = req.size.clamp(16, 512);
        let colors = req.colors.clamp(4, 64);
        let base_seed = random_seed(req.seed);

        // Stage 1: Neutral Base Anchor (or load existing anchor from canvas / asset)
        let (anchor_rec, anchor_bytes, anchor_palette) = if req.image_bytes.is_some()
            || req.source_asset_id.as_deref().is_some_and(|s| !s.trim().is_empty())
        {
            let bytes = if let Some(ref b) = req.image_bytes {
                b.clone()
            } else if let Some(ref sid) = req.source_asset_id {
                let (sdir, smeta) = AssetId::parse(sid.trim())?.record(&assets_dir)?;
                let view = View::select(&sdir, &smeta, revisions::active(&smeta))?;
                let sp = view.file("sprite.png").ok().filter(|p| p.is_file()).unwrap_or_else(|| view.file("frame_00.png").unwrap_or_else(|_| sdir.join("frame_00.png")));
                std::fs::read(&sp)?
            } else {
                bail!("No anchor image");
            };
            let im = pipeline::decode(&bytes)?;
            let pal = palette_from_ref_image(&im, colors, &cfg.pipeline.color_space);
            (Value::Null, bytes, pal)
        } else {
            let facing = if req.view == "side" { "right" } else { "south" };
            let rec = self
                .generate_sprite(GenerateReq {
                    prompt: req.prompt.clone(),
                    style: req.style.clone(),
                    view: req.view.clone(),
                    size,
                    colors,
                    palette: req.palette.clone(),
                    seed: Some(base_seed),
                    era: req.era.clone(),
                    facing: facing.into(),
                    backdrop: "chroma_auto".into(),
                    neutral_pose: true,
                    grid_guide: req.grid_guide,
                    image_model: req.image_model.clone(),
                    ..Default::default()
                })
                .await?;
            let url = rec["url"].as_str().unwrap_or("");
            let sp = revision_view::resolve_url(&assets_dir, url)?;
            let bytes = std::fs::read(sp)?;
            let pal: Option<Vec<String>> = rec
                .get("palette")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect());
            (rec, bytes, pal)
        };

        let anchor_id = anchor_rec
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| req.source_asset_id.clone());
        // Krea anchor (generated here, or a supplied one the request says is
        // Krea): key-pose attacks get a Krea refine pass to match its look.
        // One pixel scale per character: video clips pin frame 0 to the
        // anchor's figure height.
        let anchor_body_px = pipeline::decode(&anchor_bytes)
            .ok()
            .map(|im| pipeline::trim(&im, 0).height())
            .filter(|&h| h >= 8);
        let anchor_is_krea = match anchor_rec.get("image_model").and_then(|v| v.as_str()) {
            Some(m) => m == "krea2",
            None => req.image_model.as_deref().map(|m| m.trim().to_ascii_lowercase()).is_some_and(|m| m == "krea2" || m == "krea"),
        };

        // Stage 2: Directional Anchors (optional 4/8-dir turnaround)
        let mut turnaround_rec = Value::Null;
        let mut turnaround_bytes: Option<Vec<u8>> = None;
        if req.directions >= 4 {
            let mut tr = self
                .turnaround(TurnaroundReq {
                    prompt: req.prompt.clone(),
                    directions: req.directions,
                    size,
                    colors,
                    palette: req.palette.clone(),
                    seed: Some(base_seed.wrapping_add(11)),
                    style: req.style.clone(),
                    era: req.era.clone(),
                    image_bytes: Some(anchor_bytes.clone()),
                    keep_palette: true,
                    non_humanoid: req.non_humanoid,
                    source_asset_id: anchor_id.clone(),
                    iso_diagonals: req.iso_diagonals,
                    mode: "image_grid".into(),
                    ..Default::default()
                })
                .await?;

            if req.directions == 4 && !req.iso_diagonals && req.flip_east {
                if let Some(tid) = tr["id"].as_str() {
                    if let Ok((tdir, tmeta)) = AssetId::parse(tid).and_then(|id| id.record(&assets_dir)) {
                        if let Ok(view) = View::select(&tdir, &tmeta, revisions::active(&tmeta)) {
                            if let (Ok(p3), Ok(p0), Ok(p2)) = (view.file("frame_03.png"), view.file("frame_00.png"), view.file("frame_02.png")) {
                                if let (Ok(w_b), Ok(f0), Ok(f2)) = (std::fs::read(p3), std::fs::read(p0), std::fs::read(p2)) {
                                    if let (Ok(w_im), Ok(i0), Ok(i2)) = (pipeline::decode(&w_b), pipeline::decode(&f0), pipeline::decode(&f2)) {
                                        let east_im = imageops::flip_horizontal(&w_im);
                                        let new_sheet = pipeline::strip(&[i0, east_im, i2, w_im], 0);
                                        if let Ok(enc) = pipeline::encode(&new_sheet) {
                                            turnaround_bytes = Some(enc);
                                        }
                                        if let Some(obj) = tr.as_object_mut() {
                                            obj.insert("flip_east".into(), json!(true));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if turnaround_bytes.is_none() {
                if let Some(surl) = tr["sheet_url"].as_str() {
                    if let Ok(sp) = revision_view::resolve_url(&assets_dir, surl) {
                        if let Ok(sb) = std::fs::read(sp) {
                            turnaround_bytes = Some(sb);
                        }
                    }
                }
            }
            turnaround_rec = tr;
        }

        // Stage 3: Hybrid Actions (Video for Walk/Run, Layout-Guide Sheet for Idle/Attack/etc.)
        let actions: Vec<String> = if req.actions.is_empty() {
            vec!["idle".into(), "walk".into(), "attack".into()]
        } else {
            req.actions
                .iter()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        };

        let mut anim_map = serde_json::Map::new();
        let mut first_anim_rec: Option<Value> = None;
        let mut zip_entries: Vec<(String, Vec<u8>)> = Vec::new();
        zip_entries.push(("anchor.png".into(), anchor_bytes.clone()));
        if let Some(ref tb) = turnaround_bytes {
            zip_entries.push(("turnaround.png".into(), tb.clone()));
        }

        for (a_idx, act) in actions.iter().enumerate() {
            let act_seed = base_seed.wrapping_add(100 + a_idx as u64 * 17);
            let is_walk = act == "walk" || act == "run";
            let is_attack = act == "attack" || act == "cast" || act == "slash";
            let motion = match act.as_str() {
                "idle" => "breathing idle stance, subtle weapon/cloak sway, loop".to_string(),
                "walk" => "walking cycle in place, smooth rhythmic stride, loop".to_string(),
                "run" => "running cycle in place, energetic stride, loop".to_string(),
                "attack" | "slash" => {
                    if req.attack_prompt.trim().is_empty() {
                        "melee weapon slash attack with anticipation, strike, and follow-through".to_string()
                    } else {
                        format!("attacking: {}", req.attack_prompt.trim())
                    }
                }
                "cast" => {
                    if req.attack_prompt.trim().is_empty() {
                        "casting glowing spell with raised hands and magic burst".to_string()
                    } else {
                        format!("casting spell: {}", req.attack_prompt.trim())
                    }
                }
                other => other.to_string(),
            };
            let frames = if is_walk {
                req.frames_walk.clamp(4, 16)
            } else if is_attack {
                req.frames_attack.clamp(4, 12)
            } else {
                req.frames_idle.clamp(4, 12)
            };

            let attack_mode = req.attack_mode.trim().to_ascii_lowercase();
            let action_anim = is_attack || act == "hurt";
            // `video` (default): every action is Wan 2.2 image-to-video from
            // the anchor with a step prompt (attack, idle, jump, dodge, ...).
            // Walks still follow the "video for walk" switch.
            let video_action = attack_mode == "video" && !(is_walk && !req.use_video_for_walk);
            let looping = is_walk
                || matches!(act.as_str(), "idle" | "channel" | "channeling" | "channelling" | "fly" | "hover" | "swim");
            let one_shot_act = matches!(
                act.as_str(),
                "jump" | "land" | "landing" | "dodge" | "crouch" | "hurt" | "hit" | "death" | "die" | "roll"
            );
            let use_keyposes = action_anim && attack_mode != "sheet" && !video_action;
            // `prompt`: the same key poses from written cues only, drawn by the
            // anchor's model (no skeleton, no Z-Image, no refine pass).
            let prompt_keys = attack_mode == "prompt";
            let mut keypose_rec: Option<Value> = None;
            if use_keyposes {
                let tpl = poses::template_for_action(act, &req.attack_prompt);
                let kp = self
                    .animate(AnimateReq {
                        prompt: req.prompt.clone(),
                        motion: motion.clone(),
                        fps: req.fps.clamp(4, 30),
                        style: req.style.clone(),
                        view: req.view.clone(),
                        facing: if req.view == "side" { "right".into() } else { "auto".into() },
                        size,
                        colors,
                        palette: req.palette.clone(),
                        seed: Some(act_seed),
                        era: req.era.clone(),
                        ref_image_bytes: Some(anchor_bytes.clone()),
                        keep_palette: true,
                        impact: true,
                        anti_boil: req.anti_boil,
                        non_humanoid: req.non_humanoid,
                        pose_template: tpl.id.to_string(),
                        keypose_mode: req.keypose_mode.clone(),
                        refine_model: (anchor_is_krea && !prompt_keys).then(|| "krea2".to_string()),
                        pose_control: prompt_keys.then_some(false),
                        image_model: (prompt_keys && anchor_is_krea).then(|| "krea2".to_string()),
                        ..Default::default()
                    })
                    .await;
                match kp {
                    Ok(r) => keypose_rec = Some(r),
                    Err(e) => tracing::warn!("key-pose {act} failed, falling back to layout sheet: {e:#}"),
                }
            }

            let mut video_rec: Option<Value> = None;
            if (is_walk && req.use_video_for_walk) || video_action {
                // Video models receive ONLY the clean neutral anchor (never grid guides).
                let v = self
                    .animate_video(VideoReq {
                        prompt: req.prompt.clone(),
                        motion: motion.clone(),
                        // A fast strike / jump falls between picks at 6 frames.
                        frames: if video_action && !looping { frames.max(8) } else { frames },
                        fps: req.fps.clamp(4, 30),
                        style: req.style.clone(),
                        view: req.view.clone(),
                        size,
                        colors,
                        palette: req.palette.clone(),
                        seed: Some(act_seed),
                        era: req.era.clone(),
                        init_bytes: Some(anchor_bytes.clone()),
                        source_asset_id: anchor_id.clone(),
                        body_px: anchor_body_px,
                        // Posed stills stay opt-in: in GPU rounds 10-13 they traded
                        // the character's look for the pose. Chibi crouches and runs
                        // are exaggerated in the packer instead.
                        pose_start: None,
                        image_model: req.image_model.clone(),
                        // One-shot moves play once and end back at the ready stance.
                        loop_anim: looping,
                        loop_lock: looping,
                        keep_palette: true,
                        anti_boil: req.anti_boil,
                        non_humanoid: req.non_humanoid,
                        ..Default::default()
                    })
                    .await;
                match v {
                    Ok(r) => video_rec = Some(r),
                    // Attacks fall back to the layout sheet (e.g. no Wan models).
                    Err(e) if video_action => tracing::warn!("video {act} failed, falling back to layout sheet: {e:#}"),
                    Err(e) => return Err(e),
                }
            }

            let (rec, method) = if let Some(r) = keypose_rec {
                (r, if prompt_keys { "prompt_keys" } else { "keyposes" })
            } else if let Some(v) = video_rec {
                (v, "video")
            } else {
                let a = self
                    .animate(AnimateReq {
                        prompt: req.prompt.clone(),
                        motion,
                        frames,
                        fps: req.fps.clamp(4, 30),
                        style: req.style.clone(),
                        view: req.view.clone(),
                        size,
                        colors,
                        palette: req.palette.clone(),
                        seed: Some(act_seed),
                        era: req.era.clone(),
                        ref_image_bytes: Some(anchor_bytes.clone()),
                        keep_palette: true,
                        impact: is_attack,
                        anti_boil: req.anti_boil,
                        non_humanoid: req.non_humanoid,
                        layout_guide: req.layout_guide,
                        ..Default::default()
                    })
                    .await?;
                (a, if req.layout_guide { "layout_sheet" } else { "sheet" })
            };

            let sub_id = rec["id"].as_str().unwrap_or("");
            if let Some(surl) = rec["sheet_url"].as_str() {
                if let Ok(sp) = revision_view::resolve_url(&assets_dir, surl) {
                    if let Ok(sb) = std::fs::read(sp) {
                        zip_entries.push((format!("animations/{act}_sheet.png"), sb));
                    }
                }
            }
            if let Some(gurl) = rec["gif_url"].as_str() {
                if let Ok(gp) = revision_view::resolve_url(&assets_dir, gurl) {
                    if let Ok(gb) = std::fs::read(gp) {
                        zip_entries.push((format!("animations/{act}.gif"), gb));
                    }
                }
            }
            anim_map.insert(
                act.clone(),
                json!({
                    "asset_id": sub_id,
                    "method": method,
                    "frames": rec["frames"],
                    "fps": rec["fps"],
                    // Video clips know whether they loop; other methods loop
                    // unless they are one-shot moves.
                    "loop": rec.get("loop").and_then(|v| v.as_bool()).unwrap_or(looping || (!is_attack && !action_anim && !one_shot_act)),
                    "frame_size": { "w": rec["frame_width"], "h": rec["frame_height"] },
                    "sheet_url": rec["sheet_url"],
                    "gif_url": rec["gif_url"],
                    "frame_urls": rec["frame_urls"],
                }),
            );
            if first_anim_rec.is_none() || act == "walk" {
                first_anim_rec = Some(rec);
            }
        }

        // Stage 4: index.json + character_pack.zip + preview.png
        let aid = new_id();
        let index_manifest = json!({
            "schema": "polypix64.character_pack.v1",
            "id": aid,
            "name": req.prompt.trim(),
            "style": req.style,
            "era": req.era,
            "frame_size": { "w": size, "h": size },
            "directions": req.directions,
            "iso_diagonals": req.iso_diagonals,
            "palette": anchor_palette.clone().unwrap_or_default(),
            "anchor": {
                "asset_id": anchor_id,
                "url": anchor_rec.get("url").cloned().unwrap_or(Value::Null),
            },
            "turnaround": if turnaround_rec.is_null() {
                Value::Null
            } else {
                json!({
                    "asset_id": turnaround_rec["id"],
                    "sheet_url": turnaround_rec["sheet_url"],
                    "frame_urls": turnaround_rec["frame_urls"],
                })
            },
            "animations": Value::Object(anim_map.clone()),
        });
        let index_bytes = serde_json::to_vec_pretty(&index_manifest)?;
        zip_entries.push(("index.json".into(), index_bytes.clone()));

        let mut zip_buf = std::io::Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut zip_buf);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            for (name, data) in &zip_entries {
                zw.start_file(name, opts)?;
                zw.write_all(data)?;
            }
            zw.finish()?;
        }
        let zip_bytes = zip_buf.into_inner();

        let anchor_im = pipeline::decode(&anchor_bytes)?;
        let prev_scale = (192 / anchor_im.width().max(anchor_im.height()).max(1)).clamp(1, 6);
        let preview_im = pipeline::checker_preview(&anchor_im, prev_scale);

        let files = vec![
            ("anchor.png", anchor_bytes),
            ("preview.png", pipeline::encode(&preview_im)?),
            ("index.json", index_bytes),
            ("character_pack.zip", zip_bytes),
        ];
        let mut stored = self.store(
            &cfg,
            &aid,
            "character_pack",
            &req.prompt,
            files,
            json!({
                "prompt": req.prompt,
                "attack_prompt": req.attack_prompt,
                "actions": actions,
                "directions": req.directions,
                "iso_diagonals": req.iso_diagonals,
                "size": size,
                "colors": colors,
                "seed": base_seed,
                "palette": anchor_palette.unwrap_or_default(),
                "anchor_asset_id": anchor_id,
                "turnaround_asset_id": turnaround_rec.get("id").cloned().unwrap_or(Value::Null),
                "animations": Value::Object(anim_map),
                "elapsed": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            }),
        )?;
        if let (Some(obj), Some(first)) = (stored.as_object_mut(), first_anim_rec) {
            obj.insert("primary_animation".into(), first);
        }
        Ok(stored)
    }

    fn store(
        &self,
        cfg: &AppConfig,
        aid: &str,
        kind: &str,
        title: &str,
        files: Vec<(&str, Vec<u8>)>,
        meta: Value,
    ) -> Result<Value> {
        let id = AssetId::parse(aid)?;
        for (name, _) in &files { crate::asset_paths::validate_filename(name)?; }
        let assets = cfg.assets_dir_path();
        let mut m = meta.as_object().cloned().unwrap_or_default();
        m.insert("id".into(), json!(aid));
        m.insert("kind".into(), json!(kind));
        m.insert("title".into(), json!(title));
        m.insert("created".into(), json!(chrono::Utc::now().timestamp_millis() as f64 / 1000.0));
        m.insert("provider".into(), json!(cfg.comfy.mode.as_str()));
        let mut full = Value::Object(m);
        gallery_create::publish_record(&assets, id, |stage| {
            for (name, bytes) in files {
                let mut file = std::fs::File::create_new(revision_view::data_file(stage, name)?)?;
                std::io::Write::write_all(&mut file, &bytes)?;
                file.sync_all()?;
            }
            revision_view::record_files(stage, &mut full)?;
            revision_io::switch_manifest(stage, &full)
        })?;
        Ok(to_public(&assets, full))
    }

    pub async fn list_assets(&self, limit: usize, kind: Option<&str>) -> Vec<Value> {
        let assets_dir = {
            let cfg = self.config.read().await;
            cfg.assets_dir_path()
        };
        let Ok(entries) = std::fs::read_dir(&assets_dir) else {
            return vec![];
        };
        let mut items = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(aid) = name.to_str() else { continue; };
            let Ok(dir) = AssetId::parse(aid).and_then(|id| id.directory(&assets_dir)) else { continue; };
            let Ok(meta_path) = file_in(&dir, "meta.json") else { continue; };
            if !meta_path.is_file() {
                continue;
            }
            if let Ok(raw) = std::fs::read_to_string(&meta_path) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if v.get("id").and_then(Value::as_str) != Some(aid) { continue; }
                    if let Some(k) = kind.filter(|x| !x.is_empty()) {
                        if v.get("kind").and_then(|x| x.as_str()) != Some(k) {
                            continue;
                        }
                    }
                    items.push(to_public(&assets_dir, v));
                }
            }
        }
        items.sort_by(|a, b| {
            let ta = a.get("created").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let tb = b.get("created").and_then(|x| x.as_f64()).unwrap_or(0.0);
            tb.partial_cmp(&ta).unwrap_or(std::cmp::Ordering::Equal)
        });
        items.truncate(limit);
        items
    }

    pub async fn get_asset(&self, aid: &str) -> Option<Value> {
        let id = AssetId::parse(aid).ok()?;
        let assets_dir = {
            let cfg = self.config.read().await;
            cfg.assets_dir_path()
        };
        let dir = id.directory(&assets_dir).ok()?;
        let meta_path = file_in(&dir, "meta.json").ok()?;
        let raw = std::fs::read_to_string(meta_path).ok()?;
        let v = serde_json::from_str::<Value>(&raw).ok()?;
        if v.get("id").and_then(Value::as_str) != Some(aid) { return None; }
        Some(to_public(&assets_dir, v))
    }

    pub async fn delete_asset(&self, aid: &str, base_rev: Option<u64>) -> Result<bool> {
        validate_asset_id(aid)?;
        let asset = AssetId::parse(aid)?.directory(&self.config.read().await.assets_dir_path())?;
        if base_rev.is_none() && !file_in(&asset, "meta.json")?.try_exists()? { return Ok(false); }
        let expected = revisions::capture_revision(&asset, base_rev)?;
        tokio::task::spawn_blocking(move || revisions::remove_asset(&asset, expected)).await??;
        Ok(true)
    }
}

pub fn to_public(assets_dir: &Path, mut meta: Value) -> Value {
    if meta["turntable_mode"] == "video_360" {
        let turn = directions::revolution_frames(&meta);
        if let Ok(names) = directions::raw_files(&meta) {
            meta["raw_frame_count"] = json!(names.len());
            meta["raw_frame_files"] = json!(names);
        }
        meta["orbit_revolution_frames"] = json!(turn);
    }
    let aid = meta.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let files: Vec<String> = meta.get("files").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_else(|| AssetId::parse(&aid).and_then(|id| id.directory(assets_dir))
            .and_then(|dir| View::select(&dir, &meta, revisions::active(&meta)))
            .and_then(|v| v.names()).unwrap_or_default());

    let has = |name: &str| files.iter().any(|f| f == name);
    let frame_files: Vec<String> = meta
        .get("frame_files")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    let raw_frame_files_present = meta
        .get("raw_frame_files")
        .and_then(|v| v.as_array())
        .is_some_and(|a| !a.is_empty());

    let rev = meta.get("rev").and_then(|v| v.as_u64()).unwrap_or(1);
    let q = format!("?v={rev}&version={}", revisions::active(&meta));

    let primary = if has("sprite.png") {
        format!("/files/{aid}/sprite.png{q}")
    } else if has("tile.png") {
        format!("/files/{aid}/tile.png{q}")
    } else if has("sheet.png") {
        format!("/files/{aid}/sheet.png{q}")
    } else if let Some(first) = frame_files.first() {
        revision_view::media_url(&aid, first, &q)
    } else {
        String::new()
    };

    let kind = meta.get("kind").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let can_reprocess = match kind.as_str() {
        "sprite" | "tile" | "autotile" | "edit" | "turnaround" | "pixelate" => has("source.png"),
        "animation" if directions::is_pack(&meta) => !meta["pack_source"].is_null(),
        "animation" => has("source.png") || raw_frame_files_present,
        "biome" => has("raw_ground.png"),
        _ => false,
    };

    if let Some(obj) = meta.as_object_mut() {
        obj.entry("rev").or_insert(json!(1));
        obj.entry("active_version").or_insert(json!(1));
        obj.insert("files".into(), json!(files));
        obj.insert("url".into(), json!(primary));
        obj.insert("can_reprocess".into(), json!(can_reprocess));
        let preview = if has("preview.png") {
            format!("/files/{aid}/preview.png{q}")
        } else {
            primary.clone()
        };
        obj.insert("preview_url".into(), json!(preview));
        if has("anim.gif") {
            obj.insert("gif_url".into(), json!(format!("/files/{aid}/anim.gif{q}")));
        }
        if has("sheet.png") {
            obj.insert("sheet_url".into(), json!(format!("/files/{aid}/sheet.png{q}")));
        }
        if has("source.png") {
            obj.insert("source_url".into(), json!(format!("/files/{aid}/source.png{q}")));
        }
        if has("tileset.png") {
            obj.insert("tileset_url".into(), json!(format!("/files/{aid}/tileset.png{q}")));
        }
        if has("autotile.json") {
            obj.insert("autotile_json_url".into(), json!(format!("/files/{aid}/autotile.json{q}")));
        }
        if has("biome.json") {
            obj.insert("biome_json_url".into(), json!(format!("/files/{aid}/biome.json{q}")));
        }
        if has("biome.tsx") {
            obj.insert("tiled_tsx_url".into(), json!(format!("/files/{aid}/biome.tsx{q}")));
        }
        if has("biome_tileset.tres") {
            obj.insert("godot_tileset_url".into(), json!(format!("/files/{aid}/biome_tileset.tres{q}")));
        }
        if has("iso_tile.tsx") {
            obj.insert("tiled_tsx_url".into(), json!(format!("/files/{aid}/iso_tile.tsx{q}")));
        }
        if has("iso_tileset.tres") {
            obj.insert("godot_tres_url".into(), json!(format!("/files/{aid}/iso_tileset.tres{q}")));
            obj.insert("godot_tileset_url".into(), json!(format!("/files/{aid}/iso_tileset.tres{q}")));
        }
        if has("index.json") {
            obj.insert("index_json_url".into(), json!(revision_view::media_url(&aid, "index.json", &q)));
        }
        if has("character_pack.zip") {
            obj.insert("zip_url".into(), json!(revision_view::media_url(&aid, "character_pack.zip", &q)));
        }
        let frame_urls: Vec<String> = frame_files.iter().map(|f| revision_view::media_url(&aid, f, &q)).collect();
        obj.insert("frame_urls".into(), json!(frame_urls));
        if let Some(plates) = obj.get_mut("plate_urls").and_then(Value::as_array_mut) {
            for url in plates {
                if let Some(path) = url.as_str() { *url = json!(format!("{}{q}", path.split('?').next().unwrap_or(path))); }
            }
        }
        if let Some(raw_files) = obj.get("raw_frame_files").and_then(|v| v.as_array()) {
            let raw_urls: Vec<String> = raw_files
                .iter()
                .filter_map(|v| v.as_str())
                .map(|f| revision_view::media_url(&aid, f, &q))
                .collect();
            obj.insert("raw_frame_urls".into(), json!(raw_urls));
        }
    }
    meta
}

fn validate_asset_id(aid: &str) -> Result<()> {
    AssetId::parse(aid).map(|_| ())
}

fn parse_opt_key_color(opt: Option<&str>) -> Option<pipeline::Rgb> {
    let s = opt?.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(pipeline::hex_to_rgb(s))
    }
}

fn resolve_matte_mask(dir: &Path, mask_b64: Option<&str>, clear: bool) -> Result<Option<RgbaImage>> {
    let path = dir.join("matte_mask.png");
    if clear {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            result => result?,
        }
        return Ok(None);
    }
    if let Some(raw_b64) = mask_b64 {
        let trimmed = raw_b64.trim();
        if !trimmed.is_empty() {
            let b64 = trimmed.split_once(',').map(|(_, rest)| rest).unwrap_or(trimmed);
            let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64)?;
            let img = pipeline::decode(&bytes)?;
            std::fs::write(&path, &bytes)?;
            return Ok(Some(img));
        }
    }
    if path.exists() {
        let bytes = std::fs::read(&path)?;
        return Ok(Some(pipeline::decode(&bytes)?));
    }
    Ok(None)
}

fn resolve_ai_mask(dir: &Path, mask_b64: Option<&str>) -> Result<Option<RgbaImage>> {
    let path = dir.join("ai_mask.png");
    if let Some(raw_b64) = mask_b64 {
        let trimmed = raw_b64.trim();
        if !trimmed.is_empty() {
            let b64 = trimmed.split_once(',').map(|(_, rest)| rest).unwrap_or(trimmed);
            let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64)?;
            let img = pipeline::decode(&bytes)?;
            std::fs::write(&path, &bytes)?;
            return Ok(Some(img));
        }
    }
    if path.exists() {
        let bytes = std::fs::read(&path)?;
        return Ok(Some(pipeline::decode(&bytes)?));
    }
    Ok(None)
}

fn resolve_ai_video_masks(
    dir: &Path,
    masks_b64: Option<&[String]>,
    count: usize,
) -> Result<Vec<Option<RgbaImage>>> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let path = dir.join(format!("ai_mask_{i:02}.png"));
        if let Some(list) = masks_b64 {
            if let Some(raw_b64) = list.get(i) {
                let trimmed = raw_b64.trim();
                if !trimmed.is_empty() {
                    let b64 = trimmed.split_once(',').map(|(_, rest)| rest).unwrap_or(trimmed);
                    let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64)?;
                    let img = pipeline::decode(&bytes)?;
                    std::fs::write(&path, &bytes)?;
                    out.push(Some(img));
                    continue;
                }
            }
        }
        if path.exists() {
            let bytes = std::fs::read(&path)?;
            out.push(Some(pipeline::decode(&bytes)?));
        } else {
            out.push(None);
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn postprocess_sprite_raw(
    raw: &RgbaImage,
    style: &str,
    backdrop: &str,
    w: u32,
    h: u32,
    colors: usize,
    fixed_pal: Option<&[String]>,
    dither: bool,
    use_dm: &str,
    dither_strength: f32,
    omode: &str,
    use_oc: &str,
    outline_corners: bool,
    snap_mode: &str,
    use_cs: &str,
    key_mode: &str,
    use_tol: u32,
    use_erode: u32,
    majority_passes: u32,
    despeckle_strength: u32,
    symmetry: &str,
    anchor: &str,
    original_resolution: bool,
    explicit_key: Option<pipeline::Rgb>,
    matte_mask: Option<&RgbaImage>,
    ai_mask: Option<&RgbaImage>,
) -> (RgbaImage, Vec<String>, Value) {
    let outline_flag = omode != "none";
    let is_keyed_bg = matches!(
        backdrop,
        "transparent" | "chroma_auto" | "chroma_green" | "chroma_magenta"
    ) && style != "scene"
        && style != "tile";
    let is_chroma_bd = backdrop.starts_with("chroma_");
    let key_sprite = |src_img: &RgbaImage| -> RgbaImage {
        let mut keyed = if key_mode == "ai_ben3" {
            if let Some(am) = ai_mask {
                pipeline::apply_ai_alpha_matte(src_img, am, pipeline::tol_to_ai_alpha_threshold(use_tol), use_erode)
            } else if let Some(rgb) = explicit_key {
                let g = pipeline::chroma_key(src_img, Some(rgb), use_tol, use_erode, "smart");
                pipeline::defringe_matte(&g, rgb, 0.90)
            } else {
                pipeline::chroma_key(src_img, None, use_tol, use_erode, "smart")
            }
        } else if let Some(rgb) = explicit_key {
            let g = pipeline::chroma_key(src_img, Some(rgb), use_tol, use_erode, key_mode);
            pipeline::defringe_matte(&g, rgb, 0.90)
        } else {
            let bg = pipeline::dominant_border_color(src_img);
            let bg_sat = bg[0].max(bg[1]).max(bg[2]).saturating_sub(bg[0].min(bg[1]).min(bg[2]));
            if bg_sat >= 100 || (is_chroma_bd && bg_sat >= 40) {
                let g = pipeline::chroma_key(src_img, Some(bg), use_tol.max(64), use_erode, "global");
                pipeline::defringe_matte(&g, bg, 0.95)
            } else {
                pipeline::chroma_key(src_img, None, use_tol, use_erode, key_mode)
            }
        };
        if let Some(mm) = matte_mask {
            pipeline::apply_matte_overrides(src_img, &mut keyed, mm);
        }
        keyed
    };

    if original_resolution {
        let mut art = raw.clone();
        if is_keyed_bg {
            art = key_sprite(&art);
        }
        let pal = if let Some(fp) = fixed_pal {
            fp.to_vec()
        } else {
            let thumb = imageops::resize(&art, 64, 64, FilterType::Nearest);
            let px = pipeline::opaque_pixels(&thumb);
            if px.is_empty() {
                vec![]
            } else {
                let k = colors.min(32).min(px.len()).max(2);
                pipeline::kmeans_palette(&px, k, 10, 7, use_cs)
                    .into_iter()
                    .map(pipeline::rgb_to_hex)
                    .collect()
            }
        };
        (art, pal, Value::Null)
    } else {
        let mut work = raw.clone();
        if is_keyed_bg {
            work = key_sprite(&work);
            work = pipeline::trim(&work, 0);
        }
        let (tw, th) = if style != "scene" && style != "tile" {
            let pad = if omode != "none" && omode != "inline" && w >= 16 && h >= 16 {
                2u32
            } else {
                0u32
            };
            let max_w = w.saturating_sub(pad).max(1);
            let max_h = h.saturating_sub(pad).max(1);
            let ww = work.width().max(1) as f32;
            let wh = work.height().max(1) as f32;
            let scale = (max_w as f32 / ww).min(max_h as f32 / wh);
            (
                ((ww * scale).round() as u32).clamp(1, max_w),
                ((wh * scale).round() as u32).clamp(1, max_h),
            )
        } else {
            (w, h)
        };
        let (mut art, meta) = pipeline::to_pixel_art(
            &work,
            Some(tw),
            Some(th),
            colors,
            fixed_pal,
            dither,
            outline_flag,
            snap_mode,
            use_cs,
            Some(use_dm),
            dither_strength,
            Some(omode),
            use_oc,
            outline_corners,
            majority_passes,
            despeckle_strength,
            symmetry,
        );
        if style != "scene" && style != "tile" {
            let use_anchor = if matches!(style, "item" | "prop" | "weapon" | "effect" | "ui")
                && anchor == "bottom_center"
            {
                "center"
            } else {
                anchor
            };
            art = pipeline::fit_canvas(&art, w, h, use_anchor);
        }
        (art, meta.palette, json!(meta.grid))
    }
}

struct ComposedBiome {
    sheet: RgbaImage,
    preview: RgbaImage,
    biome_pal: Vec<String>,
    atlas_json: Value,
    tsx: String,
    tres: String,
    cols: u32,
    rows: u32,
    tile_count: usize,
    props_actual: usize,
    layout_str: String,
    edge_style_str: String,
}

#[allow(clippy::too_many_arguments)]
fn compose_biome_from_raw(
    base_raw: &RgbaImage,
    variant_raws: &[RgbaImage],
    path_raw: &RgbaImage,
    props_raw: Option<&RgbaImage>,
    prop_count: u32,
    size: u32,
    colors: usize,
    fixed_pal: Option<&[String]>,
    mode: &str,
    band: f32,
    layout: crate::autotile::AutotileLayout,
    edge_mode: crate::autotile::TerrainEdgeMode,
    power_of_two: bool,
    dither: bool,
    use_dm: &str,
    use_cs: &str,
    slug: &str,
    key_tolerance: u32,
    outline_color: &str,
) -> Result<ComposedBiome> {
    let (base_ground, base_meta, _) = pipeline::pixelate_seamless_tile(
        base_raw,
        size,
        colors,
        fixed_pal,
        dither,
        use_cs,
        Some(use_dm),
        mode,
        band,
    );
    let ground_pal: Vec<String> = fixed_pal
        .map(|s| s.to_vec())
        .unwrap_or_else(|| base_meta.palette.clone());

    let mut packed_tiles: Vec<(String, String, Option<u8>, RgbaImage)> = vec![(
        "ground_base".into(),
        "ground_base".into(),
        None,
        base_ground.clone(),
    )];

    let mut variant_tiles = Vec::with_capacity(variant_raws.len());
    for (vi, vraw) in variant_raws.iter().enumerate() {
        let (vtile, _, _) = pipeline::pixelate_seamless_tile(
            vraw,
            size,
            ground_pal.len().max(2),
            Some(&ground_pal),
            dither,
            use_cs,
            Some(use_dm),
            mode,
            band,
        );
        variant_tiles.push(vtile.clone());
        packed_tiles.push((
            format!("ground_var_{}", vi + 1),
            "ground_variant".into(),
            None,
            vtile,
        ));
    }

    let mut biome_pal = ground_pal;
    if fixed_pal.is_none() {
        let (_, p_meta, _) = pipeline::pixelate_seamless_tile(
            path_raw,
            size,
            6,
            None,
            false,
            use_cs,
            Some("none"),
            mode,
            band,
        );
        for hex in p_meta.palette.into_iter().take(4) {
            if !biome_pal.contains(&hex) {
                biome_pal.push(hex);
            }
        }
    }
    let (path_tile, _, _) = pipeline::pixelate_seamless_tile(
        path_raw,
        size,
        biome_pal.len().max(2),
        Some(&biome_pal),
        dither,
        use_cs,
        Some(use_dm),
        mode,
        band,
    );

    let auto_res = crate::autotile::synthesize_autotile_with_options(
        &path_tile,
        Some(&base_ground),
        layout,
        edge_mode,
        "transparent",
    )?;
    for slot in &auto_res.mask_map {
        let sub = imageops::crop_imm(&auto_res.sheet, slot.col * size, slot.row * size, size, size).to_image();
        packed_tiles.push((
            format!("path_mask_{}", slot.mask),
            "autotile_transition".into(),
            Some(slot.mask),
            sub,
        ));
    }

    let mut prop_tiles = Vec::new();
    if prop_count > 0 {
        if let Some(praw) = props_raw {
            let keyed = pipeline::chroma_key(praw, None, key_tolerance, 1, "smart");
            let mut sliced = pipeline::frames_from_sheet(&keyed, prop_count as usize);
            if sliced.is_empty() {
                let cell_w = (keyed.width() / prop_count).max(1);
                for pi in 0..prop_count {
                    sliced.push(imageops::crop_imm(&keyed, pi * cell_w, 0, cell_w, keyed.height()).to_image());
                }
            }
            if fixed_pal.is_none() {
                let (_, pr_meta) = pipeline::pixelate(
                    &keyed,
                    size,
                    Some(size),
                    6,
                    None,
                    false,
                    false,
                    use_cs,
                    Some("none"),
                    1.0,
                    Some("none"),
                    outline_color,
                    false,
                    "box",
                    1,
                    "none",
                );
                for hex in pr_meta.palette.into_iter().take(4) {
                    if !biome_pal.contains(&hex) {
                        biome_pal.push(hex);
                    }
                }
            }
            for (pi, slice) in sliced.into_iter().take(prop_count as usize).enumerate() {
                let (ptile, _) = pipeline::pixelate(
                    &slice,
                    size,
                    Some(size),
                    biome_pal.len().max(2),
                    Some(&biome_pal),
                    false,
                    false,
                    use_cs,
                    Some("none"),
                    1.0,
                    Some("none"),
                    outline_color,
                    false,
                    "box",
                    1,
                    "none",
                );
                prop_tiles.push(ptile.clone());
                packed_tiles.push((
                    format!("prop_{}", pi + 1),
                    "scatter_prop".into(),
                    None,
                    ptile,
                ));
            }
        }
    }

    let (sheet, entries, cols, rows) =
        crate::exporters::pack_biome_sheet(&packed_tiles, size, 0, power_of_two)?;

    let mut preview = auto_res.preview.clone();
    if !variant_tiles.is_empty() || !prop_tiles.is_empty() {
        for gy in 0..7u32 {
            for gx in 0..9u32 {
                let idx = (gy * 9 + gx) as usize;
                if !variant_tiles.is_empty()
                    && auto_res.preview.get_pixel(gx * size + size / 2, gy * size + size / 2)
                        == base_ground.get_pixel(size / 2, size / 2)
                    && idx % 4 == 1
                {
                    let vt = &variant_tiles[idx % variant_tiles.len()];
                    imageops::overlay(&mut preview, vt, (gx * size) as i64, (gy * size) as i64);
                }
                if !prop_tiles.is_empty() && ((gx == 0 && gy == 2) || (gx == 8 && gy == 4) || (gx == 4 && gy == 0)) {
                    let pt = &prop_tiles[idx % prop_tiles.len()];
                    imageops::overlay(&mut preview, pt, (gx * size) as i64, (gy * size) as i64);
                }
            }
        }
    }

    let atlas_json = crate::exporters::make_biome_atlas_json(
        slug,
        "tileset.png",
        sheet.dimensions(),
        size,
        cols,
        rows,
        auto_res.layout,
        auto_res.edge_style,
        &biome_pal,
        &entries,
    );
    let tsx = crate::exporters::make_tiled_tsx(
        slug,
        "tileset.png",
        sheet.dimensions(),
        size,
        cols,
        auto_res.layout,
        &entries,
    );
    let tres = crate::exporters::make_godot_tileset_tres(
        slug,
        "tileset.png",
        size,
        auto_res.layout,
        &entries,
    );

    Ok(ComposedBiome {
        sheet,
        preview,
        biome_pal,
        atlas_json,
        tsx,
        tres,
        cols,
        rows,
        tile_count: entries.len(),
        props_actual: prop_tiles.len(),
        layout_str: auto_res.layout.to_string(),
        edge_style_str: auto_res.edge_style.to_string(),
    })
}



const FORMERLY_SHARED: &[&str] = &[
    "directions", "direction_labels", "raw_frame_files", "raw_frame_count", "video_frames", "frames_per_dir", "tags",
];

const IMMUTABLE_META_KEYS: &[&str] = &[
    "id",
    "kind",
    "title",
    "created",
    "provider",
    "prompt",
    "motion",
    "motion_prompt",
    "path_prompt",
    "seed",
    "style",
    "view",
    "era",
    "shading",
    "lighting",
    "facing",
    "extra",
    "raw_prompt",
    "instruction",
    "strength",
    "masked",
    "from_canvas",
    "reference_locked",
    "locked_palette",
    "model",
    "raw_variant_files",
    "has_raw_props",
    "variants",
    "loop_lock",
    "directional_pack",
    "non_humanoid",
    "backdrop",
    "versions",
    "active_version",
    "next_version",
    "revision_layout",
    "rev",
    "warnings",
    "elapsed",
    "files",
    "url",
    "preview_url",
    "gif_url",
    "sheet_url",
    "source_url",
    "tileset_url",
    "autotile_json_url",
    "biome_json_url",
    "tiled_tsx_url",
    "godot_tileset_url",
    "frame_urls",
    "raw_frame_urls",
    "can_reprocess",
];

fn extract_version_params(meta: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(obj) = meta.as_object() {
        for (k, v) in obj {
            if !IMMUTABLE_META_KEYS.contains(&k.as_str()) {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(out)
}

fn apply_version_params(meta: &mut Value, params: &Value) {
    let Some(obj) = meta.as_object_mut() else {
        return;
    };
    let to_remove: Vec<String> = obj
        .keys()
        // prepare_history already preserved formerly shared fields for old archives.
        .filter(|k| !IMMUTABLE_META_KEYS.contains(&k.as_str()))
        .cloned()
        .collect();
    for k in to_remove {
        obj.remove(&k);
    }
    if let Some(pobj) = params.as_object() {
        for (k, v) in pobj {
            if !IMMUTABLE_META_KEYS.contains(&k.as_str()) {
                obj.insert(k.clone(), v.clone());
            }
        }
    }
}

fn make_version_label(kind: &str, meta: &Value) -> String {
    let orig = meta.get("original_resolution").and_then(|v| v.as_bool()).unwrap_or(false);
    let size = meta.get("size").and_then(|v| v.as_u64()).unwrap_or(64);
    let w = meta.get("width").and_then(|v| v.as_u64()).unwrap_or(size);
    let h = meta.get("height").and_then(|v| v.as_u64()).unwrap_or(size);
    let colors = meta.get("colors").and_then(|v| v.as_u64()).unwrap_or(24);
    let dm = meta.get("dither_method").and_then(|v| v.as_str()).unwrap_or("none");
    let pal = meta.get("palette_name").and_then(|v| v.as_str()).unwrap_or("auto");
    let om = meta.get("outline_mode").and_then(|v| v.as_str()).unwrap_or("none");

    let mut parts: Vec<String> = match kind {
        "animation" | "turnaround" => {
            let frames = meta.get("frames").and_then(|v| v.as_u64()).unwrap_or(4);
            let fps = meta.get("fps").and_then(|v| v.as_u64()).unwrap_or(10);
            let sz_txt = if orig { "orig".to_string() } else { format!("{size}px") };
            vec![format!("{frames}f"), sz_txt, format!("{fps}fps")]
        }
        "tile" => {
            let mode = meta.get("mode").and_then(|v| v.as_str()).unwrap_or("mirror");
            vec![format!("{size}px"), format!("{colors}c"), mode.to_string()]
        }
        "autotile" | "biome" => {
            let layout = meta.get("layout").and_then(|v| v.as_str()).unwrap_or("16");
            let edge = meta.get("edge_style").and_then(|v| v.as_str()).unwrap_or("flat_blend");
            let edge_short = if edge == "raised_ledge" { "ledge" } else { "flat" };
            vec![format!("{size}px"), format!("{layout}t"), edge_short.to_string()]
        }
        _ => {
            let sz_txt = if orig { "orig".to_string() } else { format!("{w}×{h}") };
            vec![sz_txt, format!("{colors}c")]
        }
    };
    if pal != "auto" {
        parts.push(pal.to_string());
    }
    if dm != "none" && !dm.is_empty() {
        parts.push(dm.to_string());
    }
    if om != "none" && om != "auto" && !om.is_empty() {
        parts.push(om.to_string());
    }
    parts.join(" · ")
}



#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn pack_video_selection(
    raw_frames: &[RgbaImage],
    selected_indices: &[usize],
    motion: &str,
    fps: u32,
    size: u32,
    colors: usize,
    fixed_pal: Option<Vec<String>>,
    use_cs: &str,
    use_dm: &str,
    omode: &str,
    outline_col: &str,
    eff_anchor: &str,
    original_resolution: bool,
    stabilize: bool,
    impact: bool,
    is_jump: bool,
    is_destroy: bool,
    use_tol: u32,
    use_erode: u32,
    anti_boil: f32,
    explicit_key: Option<pipeline::Rgb>,
    key_mode_override: Option<&str>,
    matte_mask: Option<&RgbaImage>,
    ai_masks: Option<&[Option<RgbaImage>]>,
    majority_passes: u32,
    despeckle_strength: u32,
) -> Result<(Vec<RgbaImage>, RgbaImage, Vec<u8>, Vec<u32>, Vec<String>)> {
    pack_video_selection_scaled(
        raw_frames, selected_indices, motion, fps, size, colors, fixed_pal, use_cs, use_dm, omode, outline_col,
        eff_anchor, original_resolution, stabilize, impact, is_jump, is_destroy, use_tol, use_erode, anti_boil,
        explicit_key, key_mode_override, matte_mask, ai_masks, majority_passes, despeckle_strength, None, None,
    )
}

#[allow(clippy::too_many_arguments)]
fn pack_video_selection_scaled(
    raw_frames: &[RgbaImage],
    selected_indices: &[usize],
    motion: &str,
    fps: u32,
    size: u32,
    colors: usize,
    fixed_pal: Option<Vec<String>>,
    use_cs: &str,
    use_dm: &str,
    omode: &str,
    outline_col: &str,
    eff_anchor: &str,
    original_resolution: bool,
    stabilize: bool,
    impact: bool,
    is_jump: bool,
    is_destroy: bool,
    use_tol: u32,
    use_erode: u32,
    anti_boil: f32,
    explicit_key: Option<pipeline::Rgb>,
    key_mode_override: Option<&str>,
    matte_mask: Option<&RgbaImage>,
    ai_masks: Option<&[Option<RgbaImage>]>,
    majority_passes: u32,
    despeckle_strength: u32,
    body_px: Option<u32>,
    facing: Option<f32>,
) -> Result<(Vec<RgbaImage>, RgbaImage, Vec<u8>, Vec<u32>, Vec<String>)> {
    let picked: Vec<RgbaImage> = selected_indices
        .iter()
        .filter_map(|&idx| raw_frames.get(idx).cloned())
        .collect();
    let bg_key = explicit_key.unwrap_or_else(|| {
        picked
            .first()
            .map(pipeline::dominant_border_color)
            .unwrap_or([255, 255, 255])
    });
    let (keep_frac, island_frac) = if is_destroy { (0.02, 0.0015) } else { (0.12, 0.004) };
    let keyed_frames: Vec<RgbaImage> = picked
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let fk = explicit_key.unwrap_or_else(|| pipeline::dominant_border_color(f));
            let fk_sat = fk[0].max(fk[1]).max(fk[2]).saturating_sub(fk[0].min(fk[1]).min(fk[2]));
            let ai_frame_mask = ai_masks.and_then(|v| v.get(i)).and_then(|o| o.as_ref());
            let mut keyed = if key_mode_override == Some("ai_ben3") {
                if let Some(am) = ai_frame_mask {
                    pipeline::apply_ai_alpha_matte(f, am, pipeline::tol_to_ai_alpha_threshold(use_tol), use_erode)
                } else {
                    pipeline::chroma_key(f, Some(fk), use_tol, use_erode, "smart")
                }
            } else if explicit_key.is_some() || key_mode_override.is_some() {
                pipeline::chroma_key(f, Some(fk), use_tol, use_erode, key_mode_override.unwrap_or("smart"))
            } else if fk_sat >= 120 {
                pipeline::chroma_key(f, Some(fk), use_tol.max(68), use_erode, "global")
            } else {
                pipeline::chroma_key(f, Some(fk), use_tol, use_erode, "smart")
            };
            if key_mode_override != Some("ai_ben3") {
                // Wan blends the plate into enclosed gaps (between legs, under
                // an arm) that the border flood can't reach.
                keyed = pipeline::remove_enclosed_chroma(&keyed, fk, 0.12);
                pipeline::despill_pale(&mut keyed, fk);
            }
            if let Some(mm) = matte_mask {
                pipeline::apply_matte_overrides(f, &mut keyed, mm);
            }
            let no_floor = if is_destroy {
                keyed
            } else {
                pipeline::strip_floor_line(&keyed)
            };
            let df = pipeline::defringe_matte(&pipeline::defringe_matte(&no_floor, fk, 0.95), fk, 0.75);
            if is_destroy {
                pipeline::drop_islands(&pipeline::keep_main(&df, keep_frac), island_frac)
            } else {
                // Keeps and re-joins a blade the hue key cut off; drop_islands
                // (0.4% of the frame) dropped a 1005 px one (round 20) and
                // adds nothing once pieces under 12% must sit by the body.
                pipeline::reattach_near(f, &df, fk, use_tol, keep_frac, 0.02)
            }
        })
        .collect();
    let mut keyed_frames = keyed_frames;
    // Swing smear: one crescent on the strike frame (see add_swing_arc).
    let m_low = motion.to_ascii_lowercase();
    let swing = impact
        && !is_destroy
        && ["slash", "attack", "swing", "strike", "sword", "blade", "cleave"].iter().any(|k| m_low.contains(k));
    if swing {
        pipeline::add_swing_arc(&mut keyed_frames, facing);
    }
    let elevations = pipeline::compute_frame_elevations(&keyed_frames);
    let pieces_pos: Vec<(RgbaImage, u32)> = keyed_frames
        .into_iter()
        .zip(elevations)
        .map(|(f, e)| (pipeline::trim(&f, 0), e))
        .collect();
    // Moves that change body height must keep it: normalising every frame to
    // the median height erased a Wan crouch (GPU test, 349 -> 309 px raw).
    let posture_change = m_low
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| {
            matches!(
                w,
                "crouch" | "crouching" | "duck" | "ducking" | "kneel" | "kneeling" | "land" | "landing" | "dodge"
                    | "dodging" | "evade" | "backstep" | "hurt" | "hit" | "recoil" | "stagger" | "death" | "die"
                    | "collapse" | "fall" | "falling" | "slide" | "roll" | "rolling"
            )
        });
    // Chibi crouches and runs come out shallow from Wan (GPU rounds 6-9):
    // exaggerate them after keying.
    let mut pieces_pos = pieces_pos;
    let has_w = |ws: &[&str]| m_low.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| ws.contains(&w));
    if has_w(&["crouch", "crouching", "duck", "ducking", "kneel", "kneeling"]) && !is_jump {
        pipeline::deepen_crouch(&mut pieces_pos);
    }
    // Duck-back dodge (rounds 18-19): duck a little deeper and lean back;
    // 22% read as a deep squat on the cloaked elf.
    if has_w(&["dodge", "dodging", "evade", "evading", "backstep"]) && !is_jump && !is_destroy {
        pipeline::duck_dodge(&mut pieces_pos, 0.18);
        pipeline::lean_dodge(&mut pieces_pos, facing);
    }
    let run_bounce = has_w(&["run", "running", "sprint", "sprinting", "dash"])
        && !is_jump
        && !is_destroy
        && pipeline::exaggerate_run(&mut pieces_pos, facing);
    let norm_h = stabilize && !is_jump && !is_destroy && !posture_change;
    let pieces = pipeline::stabilize_frames_with_elevations(&pieces_pos, norm_h, eff_anchor, is_jump || run_bounce, 2);

    let (out_frames, fixed) = finalize_anim_frames_scaled(
        pieces,
        size,
        colors,
        fixed_pal,
        use_cs,
        use_dm,
        omode,
        outline_col,
        bg_key,
        eff_anchor,
        original_resolution,
        true,
        anti_boil,
        majority_passes,
        despeckle_strength,
        body_px,
    );
    let beat_durations = prompt::compute_beat_durations(motion, out_frames.len(), fps, impact);
    let sheet_img = pipeline::strip(&out_frames, 0);
    let fw = out_frames.first().map(|f| f.width()).unwrap_or(size);
    let fh = out_frames.first().map(|f| f.height()).unwrap_or(size);
    let gif_scale = (128 / fw.max(fh).max(1)).max(1);
    let gif = pipeline::make_gif_with_durations(&out_frames, fps, Some(&beat_durations), gif_scale)?;
    Ok((out_frames, sheet_img, gif, beat_durations, fixed))
}

#[cfg(test)]
mod directions_tests;

#[cfg(test)]
mod revision_tests;


/// Place `b` right after `a` (unlike `pipeline::strip`, widths may differ).
fn hcat(a: &RgbaImage, b: &RgbaImage) -> RgbaImage {
    let mut out = RgbaImage::new(a.width() + b.width(), a.height().max(b.height()));
    image::imageops::overlay(&mut out, a, 0, 0);
    image::imageops::overlay(&mut out, b, a.width() as i64, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_ids_are_portable_leaf_tokens() {
        // Pure policy: do not open any files to check an identifier.
        for valid in ["20261204-215824-42c271", "old_asset-01"] {
            assert!(validate_asset_id(valid).is_ok(), "valid historical ID: {valid}");
        }
        for invalid in [".", "name.", "aux", "two words", "bad:label", "", "line\nbreak"] {
            assert!(validate_asset_id(invalid).is_err(), "invalid ID accepted: {invalid:?}");
        }
    }

    #[test]
    fn body_px_pins_scale_and_grows_canvas() {
        let block = |w: u32, h: u32| RgbaImage::from_pixel(w, h, Rgba([180, 40, 40, 255]));
        let fit = |pieces: Vec<RgbaImage>, bp: Option<u32>| {
            finalize_anim_frames_scaled(
                pieces, 64, 8, None, "oklab", "none", "none", "#000000", [255, 255, 255], "bottom_center",
                false, false, 0.0, 0, 0, bp,
            )
            .0
        };
        let h_of = |f: &RgbaImage| pipeline::trim(f, 0).height();
        // Same standing figure, one clip with a tall jump frame.
        let idle = fit(vec![block(40, 100), block(42, 100)], Some(50));
        let jump = fit(vec![block(40, 100), block(40, 160)], Some(50));
        assert_eq!(h_of(&idle[0]), 50);
        assert_eq!(h_of(&jump[0]), 50, "jump keeps the character's scale");
        assert_eq!(h_of(&jump[1]), 80);
        assert!(jump[1].height() >= 84 && jump[1].height() > 64, "canvas grew: {}", jump[1].height());
        // Stabilised jump pieces share a padded box: measure the figure, not the box.
        let mut padded = RgbaImage::new(40, 160);
        image::imageops::overlay(&mut padded, &block(40, 100), 0, 60);
        let jump_padded = fit(vec![padded.clone(), padded], Some(50));
        assert_eq!(h_of(&jump_padded[0]), 50);
        // Without a pin the jump clip shrinks the figure.
        let jump_fit = fit(vec![block(40, 100), block(40, 160)], None);
        assert!(h_of(&jump_fit[0]) < 50);
    }

    #[tokio::test]
    async fn generate_original_res_and_raw_prompt_mock() {
        let dir = std::env::temp_dir().join(format!("polypix64_studio_test_{}", Uuid::new_v4().simple()));
        let mut cfg = AppConfig::default();
        cfg.comfy.mode = ConnectionMode::Mock;
        cfg.data_dir = Some(dir.to_string_lossy().to_string());
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared, comfy);

        let res = studio
            .generate_sprite(GenerateReq {
                prompt: "raw wizard prompt".into(),
                raw_prompt: true,
                original_resolution: true,
                size: 1024,
                ..Default::default()
            })
            .await
            .unwrap();

        assert_eq!(res["width"], 1024);
        assert_eq!(res["height"], 1024);
        assert_eq!(res["prompt"], "raw wizard prompt");
        assert_eq!(res["original_resolution"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn turnaround_4dir_and_8dir_mock() {
        let dir = std::env::temp_dir().join(format!("polypix64_turn_test_{}", Uuid::new_v4().simple()));
        let mut cfg = AppConfig::default();
        cfg.comfy.mode = ConnectionMode::Mock;
        cfg.data_dir = Some(dir.to_string_lossy().to_string());
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared, comfy);

        let ref_img = RgbaImage::from_pixel(32, 32, Rgba([60, 140, 240, 255]));
        let ref_png = pipeline::encode(&ref_img).unwrap();

        let res4 = studio
            .turnaround(TurnaroundReq {
                prompt: "knight".into(),
                directions: 4,
                size: 32,
                colors: 16,
                palette: Some("auto".into()),
                seed: Some(42),
                style: "character".into(),
                era: "16bit".into(),
                shading: "auto".into(),
                color_space: None,
                dither_method: None,
                outline: false,
                outline_mode: None,
                outline_color: None,
                image_bytes: Some(ref_png),
                strength: 0.65,
                keep_palette: true,
                raw_prompt: false,
                custom_prompt: String::new(),
                negative_prompt: None,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(res4["directions"], 4);
        assert_eq!(res4["frames"], 4);
        assert_eq!(res4["reference_locked"], true);

        let res8 = studio
            .turnaround(TurnaroundReq {
                prompt: "knight".into(),
                directions: 8,
                size: 32,
                colors: 16,
                palette: Some("auto".into()),
                seed: Some(42),
                style: "character".into(),
                era: "16bit".into(),
                shading: "auto".into(),
                color_space: None,
                dither_method: None,
                outline: false,
                outline_mode: None,
                outline_color: None,
                image_bytes: None,
                strength: 0.65,
                keep_palette: false,
                raw_prompt: false,
                custom_prompt: String::new(),
                negative_prompt: None,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(res8["directions"], 8);
        assert_eq!(res8["frames"], 8);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn autotile_16_and_47_mock() {
        let dir = std::env::temp_dir().join(format!("polypix64_auto_{}", uuid::Uuid::new_v4()));
        let mut cfg = AppConfig::default();
        cfg.data_dir = Some(dir.to_string_lossy().to_string());
        cfg.comfy.mode = crate::config::ConnectionMode::Mock;
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared, comfy);

        let res16 = studio
            .autotile(AutotileReq {
                prompt: "mossy stone".into(),
                size: 32,
                layout: "16".into(),
                bg: "transparent".into(),
                seed: Some(11),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(res16["kind"], "autotile");
        assert_eq!(res16["layout"], "16");
        assert_eq!(res16["edge_style"], "flat_blend");
        assert_eq!(res16["tile_count"], 16);
        assert_eq!(res16["width"], 128);
        assert_eq!(res16["height"], 128);
        assert!(res16["tileset_url"].as_str().unwrap().split('?').next().unwrap().ends_with("/tileset.png"));
        assert!(res16["autotile_json_url"].as_str().unwrap().split('?').next().unwrap().ends_with("/autotile.json"));

        let res47 = studio
            .autotile(AutotileReq {
                prompt: "forest grass".into(),
                size: 32,
                layout: "47".into(),
                edge_style: "raised_ledge".into(),
                bg: "ground".into(),
                seed: Some(12),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(res47["layout"], "47");
        assert_eq!(res47["edge_style"], "raised_ledge");
        assert_eq!(res47["tile_count"], 47);
        assert_eq!(res47["width"], 256);
        assert_eq!(res47["height"], 192);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn biome_tileset_mock() {
        let dir = std::env::temp_dir().join(format!("polypix64_biome_{}", uuid::Uuid::new_v4()));
        let mut cfg = AppConfig::default();
        cfg.data_dir = Some(dir.to_string_lossy().to_string());
        cfg.comfy.mode = crate::config::ConnectionMode::Mock;
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared, comfy);

        let res16 = studio
            .biome_tileset(BiomeReq {
                prompt: "lush green meadow plains".into(),
                size: 32,
                layout: "16".into(),
                edge_style: "flat_blend".into(),
                variants: 2,
                props: 3,
                seed: Some(42),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(res16["kind"], "biome");
        assert_eq!(res16["layout"], "16");
        assert_eq!(res16["edge_style"], "flat_blend");
        assert_eq!(res16["tile_count"], 1 + 2 + 16 + 3);
        assert!(res16["biome_json_url"].as_str().unwrap().split('?').next().unwrap().ends_with("/biome.json"));
        assert!(res16["tiled_tsx_url"].as_str().unwrap().split('?').next().unwrap().ends_with("/biome.tsx"));
        assert!(res16["godot_tileset_url"].as_str().unwrap().split('?').next().unwrap().ends_with("/biome_tileset.tres"));

        let res47 = studio
            .biome_tileset(BiomeReq {
                prompt: "volcanic obsidian plateau".into(),
                size: 32,
                layout: "47".into(),
                edge_style: "raised_ledge".into(),
                variants: 1,
                props: 2,
                power_of_two: true,
                seed: Some(99),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(res47["layout"], "47");
        assert_eq!(res47["tile_count"], 1 + 1 + 47 + 2);
        assert!(res47["width"].as_u64().unwrap().is_power_of_two());
        assert!(res47["height"].as_u64().unwrap().is_power_of_two());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_profile_routes_requests_and_listed_kinds_to_krea() {
        let mut cfg = AppConfig::default();
        assert_eq!(image_profile(&cfg, "tile", None), None);
        assert_eq!(image_profile(&cfg, "tile", Some("krea2")).as_deref(), Some("krea2"));
        assert_eq!(image_profile(&cfg, "tile", Some("z_image")), None);
        cfg.pipeline.krea_kinds = " Tile, prop ".into();
        assert_eq!(image_profile(&cfg, "tile", None).as_deref(), Some("krea2"));
        assert_eq!(image_profile(&cfg, "prop", None).as_deref(), Some("krea2"));
        assert_eq!(image_profile(&cfg, "character", None), None);
        assert_eq!(image_profile(&cfg, "tile", Some("z_image")), None);
        cfg.pipeline.krea_kinds = "all".into();
        assert_eq!(image_profile(&cfg, "character", None).as_deref(), Some("krea2"));
        // With Krea as the main profile, asking for Z-Image forces the Z-Image graph.
        cfg.pipeline.workflow_profile = "krea2".into();
        assert_eq!(image_profile(&cfg, "tile", Some("z_image")).as_deref(), Some("z_image_turbo"));
        assert_eq!(z_image_profile(&cfg).as_deref(), Some("z_image_turbo"));
    }

    #[tokio::test]
    async fn keypose_animation_uses_template_keys_and_holds_mock() {
        let dir = std::env::temp_dir().join(format!("polypix64_keypose_{}", uuid::Uuid::new_v4()));
        let mut cfg = AppConfig::default();
        cfg.data_dir = Some(dir.to_string_lossy().to_string());
        cfg.comfy.mode = ConnectionMode::Mock;
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared, comfy);
        let anchor = pipeline::encode(&RgbaImage::from_pixel(32, 48, Rgba([200, 60, 40, 255]))).unwrap();

        for (mode, ref_cell) in [("strip", true), ("per_pose", true), ("strip", false), ("per_pose", false)] {
            let anim = studio
                .animate(AnimateReq {
                    prompt: "ember knight".into(),
                    view: "side".into(),
                    fps: 10,
                    size: 32,
                    keep_palette: true,
                    ref_image_bytes: Some(anchor.clone()),
                    pose_template: "slash".into(),
                    keypose_mode: mode.into(),
                    reference_cell: Some(ref_cell),
                    seed: Some(3),
                    ..Default::default()
                })
                .await
                .unwrap();
            assert_eq!(anim["method"], "keyposes");
            assert_eq!(anim["pose_template"], "slash");
            assert_eq!(anim["keypose_mode"], mode);
            assert_eq!(anim["frames"], 4, "{mode}");
            assert_eq!(anim["frame_durations"], json!([200, 100, 200, 100]));
            assert_eq!(anim["key_names"], json!(["windup", "contact", "follow-through", "recover"]));
            assert_eq!(anim["pose_control"], false);
            assert!(anim["palette_locked"].as_bool().unwrap());
            let prompts: Vec<&str> = anim["pass_prompts"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
            assert_eq!(anim["reference_cell"], ref_cell, "{mode}");
            // Frames come from the pose cells only: the reference cell is cropped off.
            let source = image::open(dir.join("assets").join(anim["id"].as_str().unwrap()).join("source.png"));
            let src = source.unwrap();
            let want = match (mode, ref_cell) {
                ("per_pose", true) => 4 * 2 * 576,
                ("per_pose", false) => 4 * 576,
                (_, true) => 5 * 384,
                _ => 4 * 384,
            };
            assert_eq!(src.width(), want, "{mode} ref={ref_cell}");
            if mode == "per_pose" {
                assert_eq!(prompts.len(), 4);
                assert!(prompts[0].contains("windup key pose: sword raised high") && prompts[1].contains("contact key pose"));
                assert!(prompts[2].contains("blade pointing at the ground"));
                if ref_cell {
                    assert!(prompts.iter().all(|p| p.contains("side by side") && p.contains("exact same character")));
                } else {
                    assert!(prompts.iter().all(|p| p.contains("exactly one single full-body character") && !p.contains("side by side")));
                }
            } else {
                assert_eq!(prompts.len(), 1);
                assert!(prompts[0].contains("4 completely separated full-body poses"));
                assert!(prompts[0].contains("follow-through (sword swung through and down low"));
                assert_eq!(prompts[0].contains("the first cell is the character reference"), ref_cell);
            }
        }

        // Krea refine is requested and recorded; Mock has no Krea pass to run.
        let anim = studio
            .animate(AnimateReq {
                prompt: "ember knight".into(),
                size: 32,
                ref_image_bytes: Some(anchor.clone()),
                pose_template: "slash".into(),
                refine_model: Some("Krea2".into()),
                seed: Some(3),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(anim["refine_model"], "krea2");
        assert_eq!(anim["refined"], false);
        assert_eq!(anim["reference_cell"], false);

        // Prompt-only keys: no skeleton, drawn by the requested model.
        let anim = studio
            .animate(AnimateReq {
                prompt: "ember knight".into(),
                size: 32,
                ref_image_bytes: Some(anchor.clone()),
                pose_template: "slash".into(),
                pose_control: Some(false),
                image_model: Some("krea2".into()),
                seed: Some(3),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(anim["prompt_only"], true);
        assert_eq!(anim["pose_control"], false);
        assert_eq!(anim["image_model"], "krea2");
        assert_eq!(anim["frames"], 4);
        let p = anim["prompt"].as_str().unwrap();
        assert!(p.starts_with("4 different poses of one horizontal sword slash attack, panel 1: windup, sword raised high"), "{p}");
        assert!(p.contains("panel 3: follow-through, sword swung through and down low"));
        assert!(!p.contains("sprite sheet"));
        let files = std::fs::read_dir(dir.join("assets").join(anim["id"].as_str().unwrap())).unwrap();
        assert!(!files.flatten().any(|e| e.file_name() == "pose_guide.png"));

        let err = studio
            .animate(AnimateReq { prompt: "x".into(), pose_template: "moonwalk".into(), ..Default::default() })
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Unknown pose template"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn pose_still_clips_end_on_or_loop_on_the_pose_mock() {
        let dir = std::env::temp_dir().join(format!("polypix64_pose_{}", uuid::Uuid::new_v4()));
        let mut cfg = AppConfig::default();
        cfg.data_dir = Some(dir.to_string_lossy().to_string());
        cfg.comfy.mode = ConnectionMode::Mock;
        cfg.pipeline.video_workflow_profile = "wan22_i2v_14b_moe".into();
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared, comfy);
        let mut hero = RgbaImage::new(40, 64);
        for y in 0..64 {
            for x in 8..32 {
                hero.put_pixel(x, y, Rgba([150, 40, 40, 255]));
            }
        }
        let png = pipeline::encode(&hero).unwrap();
        let req = |motion: &str, pose: &str, looping: bool| VideoReq {
            prompt: "knight".into(),
            motion: motion.into(),
            frames: 8,
            size: 64,
            video_size: 256,
            init_bytes: Some(png.clone()),
            seed: Some(3),
            loop_anim: looping,
            loop_lock: looping,
            body_px: Some(64),
            pose_start: Some(pose.into()),
            ..Default::default()
        };
        let crouch = studio.animate_video(req("crouch", "crouch", false)).await.unwrap();
        assert_eq!(crouch["pose_start"], "crouch");
        assert!(crouch["prompt"].as_str().unwrap().contains("into a deep low crouch"), "{}", crouch["prompt"]);
        // Down into the crouch, then the same picks back up.
        let sel: Vec<u64> = crouch["selected_indices"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
        assert_eq!(sel.len(), 9);
        let rev: Vec<u64> = sel.iter().rev().copied().collect();
        assert_eq!(sel, rev, "ping-pong");
        assert_eq!(crouch["body_px"], 64);
        // A re-pack keeps the ping-pong picks.
        let rp = studio
            .repack_video_asset(crouch["id"].as_str().unwrap(), RepackVideoReq::default())
            .await
            .unwrap();
        assert_eq!(rp["selected_indices"], crouch["selected_indices"]);

        let run = studio.animate_video(req("run", "run", true)).await.unwrap();
        assert_eq!(run["pose_start"], "run");
        // The run starts on the (shorter) stride pose: its height pin is scaled.
        let bp = run["body_px"].as_u64().unwrap();
        assert!((45..62).contains(&bp), "{bp}");
        let mut only = req("crouch", "crouch", false);
        only.pose_only = true;
        let po = studio.animate_video(only).await.unwrap();
        assert!(std::path::Path::new(po["pose_plate"].as_str().unwrap()).exists());
        assert!(po["pose_ratio"].as_f64().unwrap() < 0.8);
        // Unknown poses are ignored.
        let slash = studio.animate_video(req("slash", "slash", false)).await.unwrap();
        assert!(slash["pose_start"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn animate_original_res_and_beat_durations_mock() {
        let dir = std::env::temp_dir().join(format!("polypix64_anim_v120_{}", uuid::Uuid::new_v4()));
        let mut cfg = AppConfig::default();
        cfg.data_dir = Some(dir.to_string_lossy().to_string());
        cfg.comfy.mode = ConnectionMode::Mock;
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared, comfy);

        let ref_img = RgbaImage::from_pixel(32, 32, Rgba([20, 180, 90, 255]));
        let ref_png = pipeline::encode(&ref_img).unwrap();

        let anim = studio
            .animate(AnimateReq {
                prompt: "knight".into(),
                motion: "slash".into(),
                frames: 6,
                fps: 12,
                size: 64,
                original_resolution: true,
                impact: true,
                stabilize: true,
                keep_palette: true,
                ref_image_bytes: Some(ref_png.clone()),
                seed: Some(7),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(anim["original_resolution"], true);
        assert!(anim["frame_width"].as_u64().unwrap() > 64);
        assert_eq!(anim["palette_locked"], true);
        let durs = anim["frame_durations"].as_array().unwrap();
        assert_eq!(durs.len(), 6);
        let uniq: std::collections::HashSet<u64> = durs.iter().map(|v| v.as_u64().unwrap()).collect();
        assert!(uniq.len() > 1);

        let vid = studio
            .animate_video(VideoReq {
                prompt: "knight".into(),
                motion: "jump".into(),
                frames: 6,
                fps: 10,
                size: 64,
                video_size: 256,
                original_resolution: true,
                init_bytes: Some(ref_png.clone()),
                keep_palette: true,
                seed: Some(8),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(vid["original_resolution"], true);
        assert!(vid["frame_width"].as_u64().unwrap() > 64);
        assert_eq!(vid["palette_locked"], true);
        let vid_id = vid["id"].as_str().unwrap().to_string();
        assert!(vid["raw_frame_urls"].as_array().unwrap().len() >= 20);
        assert_eq!(vid["selected_indices"].as_array().unwrap().len(), 6);

        let repacked = studio
            .repack_video_asset(
                &vid_id,
                RepackVideoReq {
                    frames: Some(8),
                    fps: Some(16),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(repacked["frames"], 8);
        assert_eq!(repacked["fps"], 16);
        assert_eq!(repacked["rev"], 2);
        assert_eq!(repacked["frame_urls"].as_array().unwrap().len(), 8);

        let custom_pick = studio
            .repack_video_asset(
                &vid_id,
                RepackVideoReq {
                    selected_indices: Some(vec![0, 2, 5, 2]),
                    fps: Some(12),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(custom_pick["frames"], 4);
        assert_eq!(custom_pick["fps"], 12);
        assert_eq!(custom_pick["rev"], 3);
        assert_eq!(custom_pick["selected_indices"], json!([0, 2, 5, 2]));

        let turn = studio
            .turnaround(TurnaroundReq {
                prompt: "knight".into(),
                directions: 4,
                size: 64,
                original_resolution: true,
                image_bytes: Some(ref_png),
                seed: Some(9),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(turn["original_resolution"], true);
        assert!(turn["frame_width"].as_u64().unwrap() > 64);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn highres_source_asset_and_sharp_finalize_preserve_detail() {
        let dir = std::env::temp_dir().join(format!("polypix64_hr_anim_{}", Uuid::new_v4().simple()));
        let mut cfg = AppConfig::default();
        cfg.comfy.mode = ConnectionMode::Mock;
        cfg.data_dir = Some(dir.to_string_lossy().to_string());
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared, comfy);

        // Create a 1024x1024 source.png + ai_mask.png asset and animate via source_asset_id
        let assets_dir = dir.join("assets");
        let sid = "20261208-000000-hrtest";
        let sdir = assets_dir.join(sid);
        std::fs::create_dir_all(&sdir).unwrap();
        std::fs::write(sdir.join("meta.json"), serde_json::to_vec(&json!({"id":sid,"kind":"sprite"})).unwrap()).unwrap();
        let mut hr = RgbaImage::from_pixel(256, 256, Rgba([0, 255, 0, 255]));
        for y in 64..192 {
            for x in 96..160 {
                hr.put_pixel(x, y, Rgba([60, 130, 220, 255]));
            }
        }
        std::fs::write(sdir.join("source.png"), pipeline::encode(&hr).unwrap()).unwrap();
        let mut mask = RgbaImage::from_pixel(256, 256, Rgba([0, 0, 0, 255]));
        for y in 64..192 {
            for x in 96..160 {
                mask.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        std::fs::write(sdir.join("ai_mask.png"), pipeline::encode(&mask).unwrap()).unwrap();

        let vid = studio
            .animate_video(VideoReq {
                prompt: "knight".into(),
                motion: "walk".into(),
                frames: 4,
                size: 64,
                video_size: 256,
                source_asset_id: Some(sid.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(vid["frames"], 4);

        // Verify finalize_anim_frames with majority_passes=0, despeckle_strength=0 preserves crisp highlights
        let mut frame = RgbaImage::from_pixel(24, 32, Rgba([40, 50, 70, 255]));
        for y in 8..10 {
            for x in 10..12 {
                frame.put_pixel(x, y, Rgba([255, 255, 220, 255]));
            }
        }
        let (out, _) = finalize_anim_frames(
            vec![frame],
            64,
            16,
            None,
            "oklab",
            "none",
            "none",
            "#14121f",
            [0, 0, 0],
            "bottom_center",
            false,
            false,
            0.0,
            0,
            0,
        );
        let has_bright = out[0].pixels().any(|p| p[3] > 200 && p[0] > 220 && p[1] > 220);
        assert!(has_bright, "highlight should survive when maj=0 and desp=0");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn iso_tile_and_iso_turnaround_mock() {
        let dir = std::env::temp_dir().join(format!("polypix64_iso_test_{}", Uuid::new_v4().simple()));
        let mut cfg = AppConfig::default();
        cfg.comfy.mode = ConnectionMode::Mock;
        cfg.data_dir = Some(dir.to_string_lossy().to_string());
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        let studio = StudioService::new(shared, comfy);

        let iso = studio
            .make_iso_tile(IsoTileReq {
                prompt: "mossy stone".into(),
                side_prompt: "dark earth".into(),
                size: 64,
                thickness: 16,
                colors: 16,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(iso["kind"], "iso_tile");
        assert_eq!(iso["tile_width"], 64);
        assert_eq!(iso["tile_height"], 32);
        assert_eq!(iso["height"], 48);
        assert!(iso["tiled_tsx_url"].as_str().unwrap().ends_with("iso_tile.tsx"));
        assert!(iso["godot_tres_url"].as_str().unwrap().ends_with("iso_tileset.tres"));

        let turn = studio
            .turnaround(TurnaroundReq {
                prompt: "iso knight".into(),
                directions: 4,
                iso_diagonals: true,
                size: 64,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(turn["direction_labels"], json!(["south_east", "south_west", "north_west", "north_east"]));
        assert_eq!(turn["grid_cols"], 2);
        assert_eq!(turn["grid_rows"], 2);

        let t8 = studio
            .turnaround(TurnaroundReq {
                prompt: "ranger with left sword".into(),
                directions: 8,
                size: 32,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(t8["grid_cols"], 4);
        assert_eq!(t8["grid_rows"], 2);
        assert_eq!(t8["frames"], 8);

        let t8_id = t8["id"].as_str().unwrap();
        let rep = studio
            .reprocess_asset(t8_id, ReprocessReq { size: Some(48), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(rep["frames"], 8);

        let pack = studio
            .animate_directional_pack(DirectionalPackReq {
                prompt: "ranger with left sword".into(),
                motion: "walking cycle".into(),
                directions: 8,
                frames_per_dir: 4,
                size: 32,
                use_video: true,
                grid_mode: true,
                source_asset_id: Some(t8_id.to_string()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(pack["grid_mode"], true);
        assert_eq!(pack["grid_cols"], 4);
        assert_eq!(pack["grid_rows"], 2);
        assert_eq!(pack["frames"], 32);
        assert_eq!(pack["tags"].as_array().unwrap().len(), 8);

        let v360 = studio
            .turnaround(TurnaroundReq {
                prompt: "medieval stone tavern".into(),
                style: "building".into(),
                directions: 4,
                iso_diagonals: true,
                mode: "video_360".into(),
                size: 32,
                video_size: 384,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(v360["turntable_mode"], "video_360");
        assert_eq!(v360["style"], "building");
        assert_eq!(v360["raw_frame_files"].as_array().unwrap().len(), 49);
        assert_eq!(v360["selected_indices"].as_array().unwrap().len(), 4);

        let v360_id = v360["id"].as_str().unwrap();
        let repacked = studio
            .repack_video_asset(
                v360_id,
                RepackVideoReq {
                    selected_indices: Some(vec![31, 4, 16, 24]),
                    fps: Some(4),
                    loop_anim: Some(false),
                    impact: Some(false),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(repacked["kind"], "turnaround");
        assert_eq!(repacked["selected_indices"], json!([31, 4, 16, 24]));
        assert_eq!(repacked["direction_labels"], json!(["south_east", "south_west", "north_west", "north_east"]));

        let spun = studio.continue_turntable_spin(v360_id, Some(999)).await.unwrap();
        assert_eq!(spun["kind"], "turnaround");
        assert_eq!(spun["raw_frame_files"].as_array().unwrap().len(), 97);

        let f0 = RgbaImage::new(16, 16);
        let mut f1 = RgbaImage::new(16, 16);
        f1.put_pixel(8, 8, Rgba([255, 160, 40, 255]));
        let b64_0 = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            pipeline::encode(&f0).unwrap(),
        );
        let b64_1 = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            pipeline::encode(&f1).unwrap(),
        );
        let vfx_rec = studio
            .save_vfx_asset(SaveVfxReq {
                title: "Campfire Test".into(),
                preset_id: "fire/campfire".into(),
                frames_b64: vec![b64_0, b64_1],
                fps: 15,
                loop_fx: true,
                seed: Some(7),
                palette: None,
                params: Some(json!({ "scale": 1.0 })),
                bake_on_asset_id: None,
            })
            .await
            .unwrap();
        assert_eq!(vfx_rec["kind"], "vfx");
        assert_eq!(vfx_rec["frames"], 2);
        assert!(vfx_rec["sheet_url"].as_str().unwrap().contains("sheet.png"));
        assert!(vfx_rec["gif_url"].as_str().unwrap().contains("anim.gif"));
        assert!(vfx_rec["preview_url"].as_str().unwrap().contains("preview.png"));
        assert_eq!(vfx_rec["frame_urls"].as_array().unwrap().len(), 2);

        let cp = studio
            .generate_character_pack(CharacterPackReq {
                prompt: "arcane ranger".into(),
                attack_prompt: "fires glowing emerald arrow".into(),
                actions: vec!["idle".into(), "walk".into(), "attack".into()],
                directions: 4,
                flip_east: true,
                size: 32,
                use_video_for_walk: false,
                layout_guide: true,
                grid_guide: true,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(cp["kind"], "character_pack");
        assert!(cp["index_json_url"].as_str().unwrap().contains("index.json"));
        assert!(cp["zip_url"].as_str().unwrap().contains("character_pack.zip"));
        assert!(cp["animations"]["idle"]["asset_id"].as_str().is_some());
        assert!(cp["animations"]["walk"]["asset_id"].as_str().is_some());
        assert!(cp["animations"]["attack"]["asset_id"].as_str().is_some());
        assert_eq!(cp["animations"]["attack"]["method"], "video");
        assert_eq!(cp["animations"]["idle"]["method"], "video");

        let cp = studio
            .generate_character_pack(CharacterPackReq {
                prompt: "ember knight".into(),
                actions: vec!["attack".into()],
                size: 32,
                attack_mode: "prompt".into(),
                image_model: Some("krea2".into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(cp["animations"]["attack"]["method"], "prompt_keys");

        let cp = studio
            .generate_character_pack(CharacterPackReq {
                prompt: "ember knight".into(),
                actions: vec!["attack".into()],
                size: 32,
                attack_mode: "video".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(cp["animations"]["attack"]["method"], "video");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
