use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionMode {
    External,
    Managed,
    Cloud,
    Mock,
}

impl Default for ConnectionMode {
    fn default() -> Self {
        Self::External
    }
}

impl ConnectionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::External => "external",
            Self::Managed => "managed",
            Self::Cloud => "cloud",
            Self::Mock => "mock",
        }
    }

    pub fn from_str_lossy(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "external" | "local" => Some(Self::External),
            "managed" => Some(Self::Managed),
            "cloud" | "api" => Some(Self::Cloud),
            "mock" => Some(Self::Mock),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudConfig {
    pub provider: String,
    pub api_key: String,
    pub base_url: String,
    pub image_model: String,
    pub video_model: String,
    pub extra_headers: String,
    // Only the binding is durable. An env key must never be copied into api_key on save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) env_key_scope: Option<CloudScope>,
    #[serde(skip)]
    pub(crate) env_key: Option<String>,
}

impl Default for CloudConfig {
    fn default() -> Self {
        Self {
            provider: "fal".to_string(),
            api_key: String::new(),
            base_url: "https://fal.run".to_string(),
            image_model: "fal-ai/flux/schnell".to_string(),
            video_model: "fal-ai/wan-i2v".to_string(),
            extra_headers: String::new(),
            env_key_scope: None,
            env_key: None,
        }
    }
}

/// Canonical HTTP origin (scheme, host and effective port); invalid URLs have no origin.
pub(crate) fn http_origin(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw.trim()).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
}

// Share the endpoint, not userinfo or a signed query/fragment. Never echo an unparsed URL.
fn portable_endpoint(raw: &str) -> String {
    let Ok(mut url) = reqwest::Url::parse(raw.trim()) else { return String::new() };
    if !matches!(url.scheme(), "http" | "https") {
        return String::new();
    }
    if url.username().is_empty() && url.password().is_none() && url.query().is_none() && url.fragment().is_none() {
        return raw.trim().to_owned();
    }
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CloudScope {
    provider: String,
    origin: Option<String>,
}

impl CloudScope {
    fn matches(&self, other: &Self) -> bool {
        !self.provider.is_empty() && self.origin.is_some() && self == other
    }
}

impl CloudConfig {
    fn scope(&self) -> CloudScope {
        CloudScope { provider: self.provider.clone(), origin: http_origin(&self.base_url) }
    }

    pub fn active_key(&self) -> &str {
        self.env_key.as_deref().unwrap_or(&self.api_key)
    }

    fn apply_env_key(&mut self, key: Option<String>) {
        self.env_key = key.filter(|_| {
            let here = self.scope();
            self.env_key_scope.get_or_insert_with(|| here.clone()).matches(&here)
        });
    }

    fn retire_credentials(&mut self) -> HashSet<String> {
        let mut retired = HashSet::new();
        retired.insert(std::mem::take(&mut self.api_key).trim().to_owned());
        if let Some(key) = self.env_key.take() {
            retired.insert(key.trim().to_owned());
        }
        if let Ok(Value::Object(headers)) = serde_json::from_str(&std::mem::take(&mut self.extra_headers)) {
            retired.extend(headers.values().filter_map(Value::as_str).map(|s| s.trim().to_owned()));
        }
        retired.remove("");
        retired
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ComfyConfig {
    pub mode: ConnectionMode,
    pub url: String,
    pub comfy_dir: String,
    pub python_path: String,
    pub extra_args: Vec<String>,
    pub auto_start: bool,
    pub boot_timeout_secs: u64,
    pub configured: bool,
}

impl Default for ComfyConfig {
    fn default() -> Self {
        Self {
            mode: ConnectionMode::External,
            url: "http://127.0.0.1:8188".to_string(),
            comfy_dir: String::new(),
            python_path: String::new(),
            extra_args: vec!["--disable-auto-launch".to_string()],
            auto_start: true,
            boot_timeout_secs: 180,
            configured: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PipelineSettings {
    pub unet: String,
    pub clip: String,
    pub vae: String,
    pub lora: String,
    pub lora_strength: f64,
    pub steps: u32,
    pub cfg: f64,
    pub sampler: String,
    pub scheduler: String,
    pub shift: f64,
    pub negative_prompt: String,
    pub prompt_prefix: String,
    pub prompt_suffix: String,
    pub wan_unet: String,
    pub wan_unet_low: String,
    pub wan_clip: String,
    pub wan_vae: String,
    pub wan_shift: f64,
    pub video_workflow_profile: String,
    pub video_steps: u32,
    pub video_cfg: f64,
    pub video_sampler: String,
    pub video_scheduler: String,
    pub video_negative_prompt: String,
    pub video_accel_lora_high: String,
    pub video_accel_lora_low: String,
    pub video_accel_lora_strength: f64,
    pub video_lora: String,
    pub video_lora_strength: f64,
    pub color_space: String,
    pub key_tolerance: u32,
    pub erode_px: u32,
    pub dither_method: String,
    pub outline_mode: String,
    pub outline_color: String,
    pub workflow_profile: String,
    pub clip_2: String,
    pub custom_workflow_json: String,
    pub custom_save_node: String,
    pub custom_video_workflow_json: String,
    pub custom_video_save_node: String,
    /// Z-Image Fun ControlNet Union patch (models/model_patches) used by key-pose animation.
    pub controlnet_patch: String,
    pub controlnet_strength: f64,
    /// Krea 2 Turbo image profile (`workflow_profile = "krea2"` or per request).
    pub krea_unet: String,
    pub krea_clip: String,
    pub krea_vae: String,
    pub krea_lora: String,
    pub krea_lora_strength: f64,
    pub krea_steps: u32,
    pub krea_cfg: f64,
    pub krea_sampler: String,
    pub krea_scheduler: String,
    /// Comma-separated asset kinds that use Krea 2 while the main profile
    /// stays Z-Image, e.g. `tile,prop,item`. Empty = only when requested.
    pub krea_kinds: String,
    /// Key-pose attacks with a Krea anchor: denoise of the Krea img2img pass
    /// over the Z-Image pose strip so the frames take the anchor's look.
    /// 0 turns the pass off.
    pub krea_refine_denoise: f64,
    /// Posed stills for Wan crouch/run: denoise of the ControlNet pass over
    /// the anchor drawn at the skeleton's place. Below 1 keeps the anchor's
    /// side view, cape and colours; 1 lets the skeleton win alone (GPU round
    /// 10: a front-view kneeling knight without its cape). 0.8 kept the
    /// knight and its cape (round 11).
    pub pose_still_denoise: f64,
}

impl Default for PipelineSettings {
    fn default() -> Self {
        Self {
            unet: "z_image_turbo_fp8_e4m3fn.safetensors".to_string(),
            clip: "qwen_3_4b_fp8_mixed.safetensors".to_string(),
            vae: "ae.safetensors".to_string(),
            lora: "pixel_art_style_z_image_turbo.safetensors".to_string(),
            lora_strength: 0.9,
            steps: 9,
            cfg: 1.0,
            sampler: "res_multistep".to_string(),
            scheduler: "simple".to_string(),
            shift: 3.0,
            negative_prompt: String::new(),
            prompt_prefix: String::new(),
            prompt_suffix: String::new(),
            wan_unet: "Wan2.2-I2V-A14B-HighNoise-Q4_K_S.gguf".to_string(),
            wan_unet_low: "Wan2.2-I2V-A14B-LowNoise-Q4_K_S.gguf".to_string(),
            wan_clip: "umt5_xxl_fp8_e4m3fn_scaled.safetensors".to_string(),
            wan_vae: "wan_2.1_vae.safetensors".to_string(),
            wan_shift: 5.0,
            video_workflow_profile: "wan22_i2v_14b_moe".to_string(),
            video_steps: 4,
            video_cfg: 1.0,
            video_sampler: "ddim".to_string(),
            video_scheduler: "simple".to_string(),
            video_negative_prompt: "stiff, frozen, static pose, deformed, distorted, extra limbs, melting, explosion, blurry, photographic, realistic, camera pan, camera zoom, watermark".to_string(),
            video_accel_lora_high: "wan2.2_i2v_lightx2v_4steps_lora_v1_high_noise.safetensors".to_string(),
            video_accel_lora_low: "wan2.2_i2v_lightx2v_4steps_lora_v1_low_noise.safetensors".to_string(),
            video_accel_lora_strength: 1.0,
            video_lora: "wan2.2_animate_adapter_model.safetensors".to_string(),
            video_lora_strength: 1.0,
            color_space: "oklab".to_string(),
            key_tolerance: 36,
            erode_px: 1,
            dither_method: "none".to_string(),
            outline_mode: "dark".to_string(),
            outline_color: "#14121f".to_string(),
            workflow_profile: "z_image_turbo".to_string(),
            clip_2: String::new(),
            custom_workflow_json: String::new(),
            custom_save_node: String::new(),
            custom_video_workflow_json: String::new(),
            custom_video_save_node: String::new(),
            controlnet_patch: "Z-Image-Turbo-Fun-Controlnet-Union.safetensors".to_string(),
            controlnet_strength: 0.75,
            krea_unet: "krea2_turbo-Q4_K_S.gguf".to_string(),
            krea_clip: "qwen3vl_4b_fp8_scaled.safetensors".to_string(),
            krea_vae: "qwen_image_vae.safetensors".to_string(),
            krea_lora: "k2-pixel64.safetensors".to_string(),
            krea_lora_strength: 1.0,
            krea_steps: 8,
            krea_cfg: 1.0,
            krea_sampler: "euler".to_string(),
            krea_scheduler: "simple".to_string(),
            krea_kinds: String::new(),
            krea_refine_denoise: 0.65,
            pose_still_denoise: 0.8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub data_dir: Option<String>,
    pub comfy: ComfyConfig,
    pub cloud: CloudConfig,
    pub pipeline: PipelineSettings,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 8000,
            data_dir: None,
            comfy: ComfyConfig::default(),
            cloud: CloudConfig::default(),
            pipeline: PipelineSettings::default(),
        }
    }
}

/// Read `POLYPIX_<suffix>` first, falling back to legacy `PIXART_<suffix>`.
pub fn env_var(suffix: &str) -> Option<String> {
    for prefix in ["POLYPIX_", "PIXART_"] {
        if let Ok(v) = std::env::var(format!("{prefix}{suffix}")) {
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

pub fn resolve_config_path() -> PathBuf {
    if let Some(p) = env_var("CONFIG") {
        return PathBuf::from(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let adjacent = dir.join("polypix64.json");
            if adjacent.exists() {
                return adjacent;
            }
        }
    }
    if let Some(base) = dirs::config_dir() {
        return base.join("polypix64").join("polypix64.json");
    }
    PathBuf::from("polypix64.json")
}

impl AppConfig {
    pub fn load_or_default(cfg_path: &Path) -> Self {
        let mut cfg = if cfg_path.exists() {
            match std::fs::read_to_string(cfg_path) {
                Ok(raw) => serde_json::from_str::<AppConfig>(&raw).unwrap_or_default(),
                Err(_) => AppConfig::default(),
            }
        } else {
            AppConfig::default()
        };
        cfg.apply_env_overrides();
        cfg
    }

    pub fn apply_env_overrides(&mut self) {
        if let Some(p) = env_var("PROVIDER") {
            if let Some(mode) = ConnectionMode::from_str_lossy(&p) {
                self.comfy.mode = mode;
            }
        }
        if let Some(u) = env_var("COMFY_URL") {
            self.comfy.url = u.trim_end_matches('/').to_string();
        }
        if let Some(h) = env_var("HOST") {
            self.host = h;
        }
        if let Some(p) = env_var("PORT").and_then(|s| s.parse::<u16>().ok()) {
            self.port = p;
        }
        if let Some(d) = env_var("DATA") {
            self.data_dir = Some(d);
        }
        self.cloud.apply_env_key(env_var("CLOUD_API_KEY").or_else(|| env_var("API_KEY")));
    }

    pub fn data_dir_path(&self) -> PathBuf {
        if let Some(d) = &self.data_dir {
            if !d.trim().is_empty() {
                return PathBuf::from(d);
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            let local_data = cwd.join("data");
            if local_data.exists() {
                return local_data;
            }
        }
        if let Some(base) = dirs::data_local_dir() {
            return base.join("polypix64").join("data");
        }
        PathBuf::from("data")
    }

    pub fn assets_dir_path(&self) -> PathBuf {
        self.data_dir_path().join("assets")
    }

    pub fn projects_dir_path(&self) -> PathBuf {
        self.data_dir_path().join("projects")
    }

    pub fn vfx_dir_path(&self) -> PathBuf {
        self.data_dir_path().join("vfx")
    }

    pub fn save_to(&self, cfg_path: &Path) -> Result<()> {
        if let Some(parent) = cfg_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)?;
        let tmp = cfg_path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, cfg_path)?;
        Ok(())
    }

    pub fn to_api_settings_json(&self, cfg_path: &Path) -> Value {
        let mut obj = serde_json::to_value(&self.pipeline).unwrap_or_else(|_| json!({}));
        if let Some(map) = obj.as_object_mut() {
            map.insert("comfy".into(), serde_json::to_value(&self.comfy).unwrap_or_else(|_| json!({})));
            map.insert(
                "cloud".into(),
                json!({
                    "provider": self.cloud.provider,
                    "base_url": self.cloud.base_url,
                    "image_model": self.cloud.image_model,
                    "video_model": self.cloud.video_model,
                    "has_extra_headers": !self.cloud.extra_headers.trim().is_empty(),
                    "has_api_key": !self.cloud.active_key().trim().is_empty(),
                }),
            );
            map.insert("configured".into(), json!(self.comfy.configured));
            map.insert("config_path".into(), json!(cfg_path.display().to_string()));
            map.insert("provider".into(), json!(self.comfy.mode.as_str()));
        }
        obj
    }

    pub fn apply_patch(&mut self, patch: &Value, cfg_path: &Path) -> Result<()> {
        if let Some(map) = patch.as_object() {
            self.apply_settings_map(map);
            self.save_to(cfg_path)?;
        }
        Ok(())
    }

    fn apply_settings_map(&mut self, map: &serde_json::Map<String, Value>) {
        // Nested `comfy` object
        if let Some(comfy_obj) = map.get("comfy").and_then(|v| v.as_object()) {
            self.apply_comfy_map(comfy_obj);
        }
        // Nested `cloud` object
        if let Some(cloud_obj) = map.get("cloud").and_then(|v| v.as_object()) {
            self.apply_cloud_map(cloud_obj);
        }
        // Top-level comfy shortcuts
        self.apply_comfy_map(map);

        self.apply_pipeline_map(map);
    }

    fn apply_pipeline_map(&mut self, map: &serde_json::Map<String, Value>) {
        if let Some(v) = map.get("unet").and_then(|v| v.as_str()) {
            self.pipeline.unet = v.to_string();
        }
        if let Some(v) = map.get("clip").and_then(|v| v.as_str()) {
            self.pipeline.clip = v.to_string();
        }
        if let Some(v) = map.get("vae").and_then(|v| v.as_str()) {
            self.pipeline.vae = v.to_string();
        }
        if let Some(v) = map.get("lora").and_then(|v| v.as_str()) {
            self.pipeline.lora = v.to_string();
        }
        if let Some(v) = map.get("lora_strength").and_then(|v| v.as_f64()) {
            self.pipeline.lora_strength = v.clamp(-2.0, 2.0);
        }
        if let Some(v) = map.get("steps").and_then(|v| v.as_u64()) {
            self.pipeline.steps = (v as u32).clamp(1, 60);
        }
        if let Some(v) = map.get("cfg").and_then(|v| v.as_f64()) {
            self.pipeline.cfg = v.clamp(0.5, 20.0);
        }
        if let Some(v) = map.get("sampler").and_then(|v| v.as_str()) {
            self.pipeline.sampler = v.to_string();
        }
        if let Some(v) = map.get("scheduler").and_then(|v| v.as_str()) {
            self.pipeline.scheduler = v.to_string();
        }
        if let Some(v) = map.get("shift").and_then(|v| v.as_f64()) {
            self.pipeline.shift = v.clamp(0.5, 15.0);
        }
        if let Some(v) = map.get("negative_prompt").and_then(|v| v.as_str()) {
            self.pipeline.negative_prompt = v.to_string();
        }
        if let Some(v) = map.get("prompt_prefix").and_then(|v| v.as_str()) {
            self.pipeline.prompt_prefix = v.to_string();
        }
        if let Some(v) = map.get("prompt_suffix").and_then(|v| v.as_str()) {
            self.pipeline.prompt_suffix = v.to_string();
        }
        if let Some(v) = map.get("wan_unet").and_then(|v| v.as_str()) {
            self.pipeline.wan_unet = v.trim().to_string();
        }
        if let Some(v) = map.get("wan_unet_low").and_then(|v| v.as_str()) {
            self.pipeline.wan_unet_low = v.trim().to_string();
        }
        if let Some(v) = map.get("wan_clip").and_then(|v| v.as_str()) {
            self.pipeline.wan_clip = v.trim().to_string();
        }
        if let Some(v) = map.get("wan_vae").and_then(|v| v.as_str()) {
            self.pipeline.wan_vae = v.trim().to_string();
        }
        if let Some(v) = map.get("wan_shift").and_then(|v| v.as_f64()) {
            self.pipeline.wan_shift = v.clamp(0.5, 15.0);
        }
        if let Some(v) = map.get("video_workflow_profile").and_then(|v| v.as_str()) {
            let trimmed = v.trim();
            if matches!(trimmed, "wan22_ti2v_5b" | "wan22_i2v_14b_moe" | "custom") {
                self.pipeline.video_workflow_profile = trimmed.to_string();
            }
        }
        if let Some(v) = map.get("video_steps").and_then(|v| v.as_u64()) {
            self.pipeline.video_steps = (v as u32).clamp(1, 60);
        }
        if let Some(v) = map.get("video_cfg").and_then(|v| v.as_f64()) {
            self.pipeline.video_cfg = v.clamp(0.5, 20.0);
        }
        if let Some(v) = map.get("video_sampler").and_then(|v| v.as_str()) {
            self.pipeline.video_sampler = v.to_string();
        }
        if let Some(v) = map.get("video_scheduler").and_then(|v| v.as_str()) {
            self.pipeline.video_scheduler = v.to_string();
        }
        if let Some(v) = map.get("video_negative_prompt").and_then(|v| v.as_str()) {
            self.pipeline.video_negative_prompt = v.to_string();
        }
        if let Some(v) = map.get("video_accel_lora_high").and_then(|v| v.as_str()) {
            self.pipeline.video_accel_lora_high = v.trim().to_string();
        }
        if let Some(v) = map.get("video_accel_lora_low").and_then(|v| v.as_str()) {
            self.pipeline.video_accel_lora_low = v.trim().to_string();
        }
        if let Some(v) = map.get("video_accel_lora_strength").and_then(|v| v.as_f64()) {
            self.pipeline.video_accel_lora_strength = v.clamp(-2.0, 2.0);
        }
        if let Some(v) = map.get("video_lora").and_then(|v| v.as_str()) {
            self.pipeline.video_lora = v.trim().to_string();
        }
        if let Some(v) = map.get("video_lora_strength").and_then(|v| v.as_f64()) {
            self.pipeline.video_lora_strength = v.clamp(-2.0, 2.0);
        }
        if let Some(v) = map.get("controlnet_patch").and_then(|v| v.as_str()) {
            self.pipeline.controlnet_patch = v.to_string();
        }
        if let Some(v) = map.get("controlnet_strength").and_then(|v| v.as_f64()) {
            self.pipeline.controlnet_strength = v.clamp(0.0, 2.0);
        }
        for (key, slot) in [
            ("krea_unet", &mut self.pipeline.krea_unet),
            ("krea_clip", &mut self.pipeline.krea_clip),
            ("krea_vae", &mut self.pipeline.krea_vae),
            ("krea_lora", &mut self.pipeline.krea_lora),
            ("krea_sampler", &mut self.pipeline.krea_sampler),
            ("krea_scheduler", &mut self.pipeline.krea_scheduler),
            ("krea_kinds", &mut self.pipeline.krea_kinds),
        ] {
            if let Some(v) = map.get(key).and_then(|v| v.as_str()) {
                *slot = v.trim().to_string();
            }
        }
        if let Some(v) = map.get("krea_refine_denoise").and_then(|v| v.as_f64()) {
            self.pipeline.krea_refine_denoise = v.clamp(0.0, 1.0);
        }
        if let Some(v) = map.get("pose_still_denoise").and_then(|v| v.as_f64()) {
            self.pipeline.pose_still_denoise = v.clamp(0.3, 1.0);
        }
        if let Some(v) = map.get("krea_lora_strength").and_then(|v| v.as_f64()) {
            self.pipeline.krea_lora_strength = v.clamp(-2.0, 2.0);
        }
        if let Some(v) = map.get("krea_steps").and_then(|v| v.as_u64()) {
            self.pipeline.krea_steps = (v as u32).clamp(1, 60);
        }
        if let Some(v) = map.get("krea_cfg").and_then(|v| v.as_f64()) {
            self.pipeline.krea_cfg = v.clamp(0.0, 20.0);
        }
        if let Some(v) = map.get("color_space").and_then(|v| v.as_str()) {
            if matches!(v, "oklab" | "rgb") {
                self.pipeline.color_space = v.to_string();
            }
        }
        if let Some(v) = map.get("key_tolerance").and_then(|v| v.as_u64()) {
            self.pipeline.key_tolerance = (v as u32).clamp(0, 180);
        }
        if let Some(v) = map.get("erode_px").and_then(|v| v.as_u64()) {
            self.pipeline.erode_px = (v as u32).clamp(0, 4);
        }
        if let Some(v) = map.get("dither_method").and_then(|v| v.as_str()) {
            self.pipeline.dither_method = v.to_string();
        }
        if let Some(v) = map.get("outline_mode").and_then(|v| v.as_str()) {
            self.pipeline.outline_mode = v.to_string();
        }
        if let Some(v) = map.get("outline_color").and_then(|v| v.as_str()) {
            self.pipeline.outline_color = v.to_string();
        }
        if let Some(v) = map.get("workflow_profile").and_then(|v| v.as_str()) {
            self.pipeline.workflow_profile = v.trim().to_string();
        }
        if let Some(v) = map.get("clip_2").and_then(|v| v.as_str()) {
            self.pipeline.clip_2 = v.trim().to_string();
        }
        if let Some(v) = map.get("custom_workflow_json").and_then(|v| v.as_str()) {
            self.pipeline.custom_workflow_json = v.to_string();
        }
        if let Some(v) = map.get("custom_save_node").and_then(|v| v.as_str()) {
            self.pipeline.custom_save_node = v.trim().to_string();
        }
        if let Some(v) = map.get("custom_video_workflow_json").and_then(|v| v.as_str()) {
            self.pipeline.custom_video_workflow_json = v.to_string();
        }
        if let Some(v) = map.get("custom_video_save_node").and_then(|v| v.as_str()) {
            self.pipeline.custom_video_save_node = v.trim().to_string();
        }
    }

    fn apply_cloud_map(&mut self, map: &serde_json::Map<String, Value>) {
        let old_scope = self.cloud.scope();
        if let Some(v) = map.get("provider").and_then(|v| v.as_str()) {
            self.cloud.provider = v.trim().to_string();
        }
        if let Some(v) = map.get("base_url").and_then(|v| v.as_str()) {
            self.cloud.base_url = v.trim().trim_end_matches('/').to_string();
        }
        if let Some(v) = map.get("image_model").and_then(|v| v.as_str()) {
            self.cloud.image_model = v.trim().to_string();
        }
        if let Some(v) = map.get("video_model").and_then(|v| v.as_str()) {
            self.cloud.video_model = v.trim().to_string();
        }
        let scope = self.cloud.scope();
        let retired = if scope.matches(&old_scope) {
            HashSet::new()
        } else {
            // Also guard a later startup with an env key, even if this process had none.
            self.cloud.env_key_scope.get_or_insert(old_scope);
            self.cloud.retire_credentials()
        };
        if scope.origin.is_none() || scope.provider.is_empty() {
            return;
        }
        if let Some(v) = map.get("extra_headers").and_then(|v| v.as_str()) {
            // Full-form settings clients can echo old values. A header may be a credential
            // regardless of its name; only deliberately fresh values travel in this patch.
            if retired.is_empty() {
                self.cloud.extra_headers = v.trim().to_owned();
            } else if let Ok(Value::Object(mut headers)) = serde_json::from_str(v) {
                headers.retain(|_, value| value.as_str().is_some_and(|s| !retired.contains(s.trim())));
                if !headers.is_empty() {
                    self.cloud.extra_headers = Value::Object(headers).to_string();
                }
            }
        }
        if map.get("clear_api_key").and_then(|v| v.as_bool()) == Some(true) {
            self.cloud.api_key.clear();
            self.cloud.env_key = None;
        } else if let Some(v) = map.get("api_key").and_then(|v| v.as_str()) {
            let trimmed = v.trim();
            if !trimmed.is_empty() && !retired.contains(trimmed) {
                self.cloud.api_key = trimmed.to_string();
                self.cloud.env_key = None;
            }
        }
    }

    fn apply_comfy_map(&mut self, map: &serde_json::Map<String, Value>) {
        if let Some(v) = map.get("mode").and_then(|v| v.as_str()) {
            if let Some(m) = ConnectionMode::from_str_lossy(v) {
                self.comfy.mode = m;
            }
        }
        if let Some(v) = map.get("url").and_then(|v| v.as_str()) {
            let trimmed = v.trim().trim_end_matches('/');
            if !trimmed.is_empty() {
                self.comfy.url = trimmed.to_string();
            }
        }
        if let Some(v) = map.get("comfy_dir").and_then(|v| v.as_str()) {
            self.comfy.comfy_dir = v.trim().to_string();
        }
        if let Some(v) = map.get("python_path").and_then(|v| v.as_str()) {
            self.comfy.python_path = v.trim().to_string();
        }
        if let Some(arr) = map.get("extra_args").and_then(|v| v.as_array()) {
            self.comfy.extra_args = arr
                .iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect();
        } else if let Some(s) = map.get("extra_args").and_then(|v| v.as_str()) {
            self.comfy.extra_args = s.split_whitespace().map(|x| x.to_string()).collect();
        }
        if let Some(v) = map.get("auto_start").and_then(|v| v.as_bool()) {
            self.comfy.auto_start = v;
        }
        if let Some(v) = map.get("boot_timeout_secs").and_then(|v| v.as_u64()) {
            self.comfy.boot_timeout_secs = v.clamp(10, 1200);
        }
        if let Some(v) = map.get("configured").and_then(|v| v.as_bool()) {
            self.comfy.configured = v;
        }
    }

    pub fn reset_pipeline_defaults(&mut self, cfg_path: &Path) -> Result<()> {
        self.pipeline = PipelineSettings::default();
        self.save_to(cfg_path)
    }

    pub fn export_profile_json(&self, data_dir: &Path) -> Value {
        let custom_palettes: Vec<Value> = crate::palettes::list_palettes(data_dir)
            .into_iter()
            .filter(|p| p.custom)
            .map(|p| json!({ "id": p.id, "name": p.name, "colors": p.colors }))
            .collect();
        json!({
            "format": "polypix64-profile",
            "version": 1,
            "comfy": {
                "mode": self.comfy.mode.as_str(),
                "url": self.comfy.url,
                "extra_args": self.comfy.extra_args,
                "auto_start": self.comfy.auto_start,
            },
            "cloud": {
                "provider": self.cloud.provider,
                "base_url": portable_endpoint(&self.cloud.base_url),
                "image_model": self.cloud.image_model,
                "video_model": self.cloud.video_model,
            },
            "pipeline": self.pipeline,
            "custom_palettes": custom_palettes,
        })
    }

    fn apply_profile_settings(&mut self, profile: &Value) -> Result<()> {
        let obj = profile
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("Profile JSON must be an object"))?;

        if let Some(fmt) = obj.get("format").and_then(|v| v.as_str()) {
            if fmt != "polypix64-profile" {
                anyhow::bail!("Unsupported profile format: {fmt}");
            }
        }

        if let Some(map) = obj.get("pipeline").unwrap_or(profile).as_object() {
            // Profiles are not settings patches. Nested pipeline data cannot set credentials,
            // local executable paths, or an intermediate cloud destination.
            self.apply_pipeline_map(map);
        }

        let flat = (!obj.contains_key("pipeline")).then_some(obj);
        for comfy in flat.into_iter().chain(obj.get("comfy").and_then(Value::as_object)) {
            let mut safe_comfy = serde_json::Map::new();
            for k in ["mode", "url", "extra_args", "auto_start"] {
                if let Some(v) = comfy.get(k) {
                    safe_comfy.insert(k.to_string(), v.clone());
                }
            }
            if !safe_comfy.is_empty() {
                self.apply_comfy_map(&safe_comfy);
            }
        }

        if let Some(cloud) = obj.get("cloud").and_then(|v| v.as_object()) {
            let mut safe_cloud = serde_json::Map::new();
            for k in ["provider", "base_url", "image_model", "video_model"] {
                if let Some(v) = cloud.get(k) {
                    safe_cloud.insert(k.to_string(), v.clone());
                }
            }
            if !safe_cloud.is_empty() {
                if let Some(url) = safe_cloud.get("base_url").and_then(Value::as_str) {
                    safe_cloud.insert("base_url".into(), json!(portable_endpoint(url)));
                }
                self.apply_cloud_map(&safe_cloud);
            }
        }

        Ok(())
    }

    pub fn import_profile_json(
        &mut self,
        profile: &Value,
        cfg_path: &Path,
        data_dir: &Path,
    ) -> Result<Value> {
        self.apply_profile_settings(profile)?;
        self.save_to(cfg_path)?;

        if let Some(pals) = profile.get("custom_palettes").and_then(|v| v.as_array()) {
            for p in pals {
                if let (Some(name), Some(cols)) = (
                    p.get("name").and_then(|v| v.as_str()),
                    p.get("colors").and_then(|v| v.as_array()),
                ) {
                    let list: Vec<String> = cols
                        .iter()
                        .filter_map(|c| c.as_str().map(|s| s.to_string()))
                        .collect();
                    let pid = p.get("id").and_then(|v| v.as_str());
                    let _ = crate::palettes::save_custom_palette(data_dir, name, &list, pid);
                }
            }
        }

        Ok(self.to_api_settings_json(cfg_path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn configured_cloud() -> AppConfig {
        let mut cfg = AppConfig::default();
        cfg.cloud.provider = "custom_http".into();
        cfg.cloud.base_url = "https://studio.example:443/v1".into();
        cfg.cloud.api_key = "placeholder-local".into();
        cfg.cloud.extra_headers = r#"{"X-Private":"placeholder-header"}"#.into();
        cfg
    }

    #[test]
    fn imported_cloud_is_portable_settings_only_even_in_mixed_and_flat_profiles() {
        let mut cfg = configured_cloud();
        let old = cfg.cloud.clone();
        let private_input = json!({"api_key": "placeholder-import", "clear_api_key": true,
            "extra_headers": r#"{"X-Private":"placeholder-import-header"}"#});
        cfg.apply_profile_settings(&json!({"pipeline": {"steps": 11, "cloud": {
            "provider": "fal", "base_url": "https://other.example", "api_key": "placeholder-nested"
        }}, "cloud": {"provider": "custom_http", "base_url": "https://STUDIO.example/model"}})).unwrap();
        assert!(cfg.cloud.api_key == old.api_key, "nested pipeline data must not change authentication");
        assert!(cfg.cloud.extra_headers == old.extra_headers);
        assert_eq!(cfg.pipeline.steps, 11);

        cfg.apply_profile_settings(&json!({"cloud": private_input, "steps": 12})).unwrap();
        assert!(cfg.cloud.api_key == old.api_key);
        assert!(cfg.cloud.extra_headers == old.extra_headers);
        assert_eq!(cfg.pipeline.steps, 12);

        for change in [json!({"provider": "fal"}), json!({"base_url": "http://studio.example"}),
            json!({"base_url": "https://elsewhere.example"}), json!({"base_url": "https://studio.example:9443"})] {
            let mut cfg = configured_cloud();
            let mut cloud = private_input.clone();
            cloud.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
            cfg.apply_profile_settings(&json!({"cloud": cloud})).unwrap();
            assert!(cfg.cloud.api_key.is_empty());
            assert!(cfg.cloud.extra_headers.is_empty());
        }
    }

    #[test]
    fn environment_key_is_ephemeral_and_cannot_follow_a_profile_after_reload() {
        let mut cfg = configured_cloud();
        let env = Some("placeholder-environment".to_string());
        cfg.cloud.apply_env_key(env.clone());
        assert!(Some(cfg.cloud.active_key()) == env.as_deref());
        let disk = serde_json::to_string(&cfg).unwrap();
        assert!(!disk.contains(env.as_deref().unwrap()), "persisted an environment credential");
        cfg.apply_profile_settings(&json!({"cloud": {"base_url": "https://studio.example/changed"}})).unwrap();
        assert!(Some(cfg.cloud.active_key()) == env.as_deref());
        cfg.apply_profile_settings(&json!({"cloud": {"base_url": "https://next.example"}})).unwrap();
        assert!(cfg.cloud.active_key().is_empty());
        let mut reload: AppConfig = serde_json::from_value(serde_json::to_value(cfg).unwrap()).unwrap();
        reload.cloud.apply_env_key(env);
        assert!(reload.cloud.active_key().is_empty(), "reapplied an old env key on startup");
    }

    #[test]
    fn settings_readback_does_not_echo_private_cloud_headers() {
        let cfg = configured_cloud();
        let cloud = &cfg.to_api_settings_json(Path::new("settings.json"))["cloud"];
        assert!(cloud.get("extra_headers").is_none());
        assert!(cloud.get("api_key").is_none());
        assert_eq!(cloud["has_api_key"], true);
    }

    #[test]
    fn destination_change_discards_echoed_credentials_but_accepts_fresh_headers() {
        let mut cfg = configured_cloud();
        let echo = json!({"base_url": "https://next.example", "api_key": cfg.cloud.api_key,
            "extra_headers": r#"{ "x-private": "placeholder-header", "X-New": "placeholder-fresh" }"#});
        cfg.apply_cloud_map(echo.as_object().unwrap());
        assert!(cfg.cloud.api_key.is_empty(), "an echoed key is not fresh auth for another origin");
        let headers: Value = serde_json::from_str(&cfg.cloud.extra_headers).unwrap();
        assert!(headers.get("x-private").is_none());
        assert!(headers["X-New"] == "placeholder-fresh");
    }

    #[test]
    fn cloud_settings_bind_existing_credentials_to_provider_and_http_origin() {
        for patch in [
            json!({"provider": "fal"}),
            json!({"base_url": "http://studio.example/v1"}),
            json!({"base_url": "https://other.example/v1"}),
            json!({"base_url": "https://studio.example:8443/v1", "api_key": ""}),
            json!({"base_url": "not a URL"}),
        ] {
            let mut cfg = configured_cloud();
            cfg.apply_cloud_map(patch.as_object().unwrap());
            assert!(cfg.cloud.api_key.is_empty(), "carried a key across destinations");
            assert!(cfg.cloud.extra_headers.is_empty(), "carried private headers across destinations");
        }

        let mut cfg = configured_cloud();
        let before = cfg.cloud.clone();
        let patch = json!({"base_url": "https://STUDIO.example/other", "image_model": "new"});
        cfg.apply_cloud_map(patch.as_object().unwrap());
        assert!(cfg.cloud.api_key == before.api_key);
        assert!(cfg.cloud.extra_headers == before.extra_headers);

        let fresh = json!({"base_url": "https://next.example", "api_key": "placeholder-new",
            "extra_headers": r#"{"X-Private":"placeholder-new-header"}"#});
        cfg.apply_cloud_map(fresh.as_object().unwrap());
        assert!(cfg.cloud.api_key == fresh["api_key"].as_str().unwrap());
        assert!(cfg.cloud.extra_headers == fresh["extra_headers"].as_str().unwrap());
    }

    #[test]
    fn default_config_has_no_vendor_dependency() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.comfy.mode, ConnectionMode::External);
        assert_eq!(cfg.comfy.url, "http://127.0.0.1:8188");
        assert!(cfg.comfy.comfy_dir.is_empty());
        assert!(!cfg.comfy.configured);
    }

    #[test]
    fn json_roundtrip_and_patch_clamping() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("polypix64.json");
        let mut cfg = AppConfig::default();
        cfg.apply_patch(
            &json!({
                "steps": 999,
                "cfg": 0.01,
                "lora_strength": 5.0,
                "key_tolerance": 500,
                "erode_px": 99,
                "krea_kinds": " tile,prop ",
                "krea_steps": 0,
                "krea_lora": "k2-pixel32.safetensors",
                "controlnet_strength": 9.0,
                "krea_refine_denoise": 1.7,
                "comfy": {
                    "mode": "managed",
                    "url": "http://127.0.0.1:8199/",
                    "comfy_dir": "E:\\ComfyUI",
                    "python_path": "E:\\ComfyUI\\venv\\Scripts\\python.exe",
                    "extra_args": ["--lowvram", "--disable-auto-launch"],
                    "configured": true
                }
            }),
            &path,
        )
        .unwrap();

        let reloaded = AppConfig::load_or_default(&path);
        assert_eq!(reloaded.pipeline.steps, 60);
        assert_eq!(reloaded.pipeline.cfg, 0.5);
        assert_eq!(reloaded.pipeline.lora_strength, 2.0);
        assert_eq!(reloaded.pipeline.key_tolerance, 180);
        assert_eq!(reloaded.pipeline.erode_px, 4);
        assert_eq!(reloaded.pipeline.krea_kinds, "tile,prop");
        assert_eq!(reloaded.pipeline.krea_steps, 1);
        assert_eq!(reloaded.pipeline.krea_lora, "k2-pixel32.safetensors");
        assert_eq!(reloaded.pipeline.krea_unet, "krea2_turbo-Q4_K_S.gguf");
        assert_eq!(reloaded.pipeline.controlnet_strength, 2.0);
        assert_eq!(reloaded.pipeline.krea_refine_denoise, 1.0);
        assert_eq!(reloaded.comfy.mode, ConnectionMode::Managed);
        assert_eq!(reloaded.comfy.url, "http://127.0.0.1:8199");
        assert_eq!(reloaded.comfy.comfy_dir, "E:\\ComfyUI");
        assert!(reloaded.comfy.configured);
    }

    #[test]
    fn polypix_and_pixart_env_fallback() {
        std::env::remove_var("POLYPIX_TEST_KEY");
        std::env::set_var("PIXART_TEST_KEY", "legacy");
        assert_eq!(env_var("TEST_KEY").as_deref(), Some("legacy"));

        std::env::set_var("POLYPIX_TEST_KEY", "modern");
        assert_eq!(env_var("TEST_KEY").as_deref(), Some("modern"));

        std::env::remove_var("POLYPIX_TEST_KEY");
        std::env::remove_var("PIXART_TEST_KEY");
    }

    #[test]
    fn profile_export_import_roundtrip() {
        let dir = tempdir().unwrap();
        let cfg_path = dir.path().join("polypix64.json");
        let data_dir = dir.path().join("data");
        let mut cfg = AppConfig::default();
        cfg.comfy.comfy_dir = "E:\\Secret\\LocalPath".into();
        cfg.cloud.provider = "kling".into();
        cfg.cloud.api_key = "sk-super-secret-key".into();
        cfg.pipeline.steps = 12;
        cfg.pipeline.color_space = "rgb".into();
        cfg.cloud.extra_headers = r#"{"X-Private":"placeholder-header"}"#.into();
        cfg.cloud.base_url = "https://user:placeholder-pass@studio.example/v1?access=placeholder-query".into();
        let _ = crate::palettes::save_custom_palette(&data_dir, "TestPal", &["#112233".into(), "#aabbcc".into()], None);

        let exported = cfg.export_profile_json(&data_dir);
        assert_eq!(exported["format"], "polypix64-profile");
        assert!(exported["comfy"].get("comfy_dir").is_none());
        assert!(exported["cloud"].get("api_key").is_none());
        assert!(exported["cloud"].get("extra_headers").is_none());
        assert!(exported["cloud"]["base_url"] == "https://studio.example/v1",
            "an exported endpoint must not carry URL credentials");
        assert!(!exported.to_string().contains("sk-super-secret-key"));
        assert_eq!(exported["cloud"]["provider"], "kling");
        assert_eq!(exported["pipeline"]["steps"], 12);

        let mut cfg2 = AppConfig::default();
        cfg2.cloud.api_key = "existing-local-key".into();
        let data_dir2 = dir.path().join("data2");
        let imported = cfg2.import_profile_json(&exported, &cfg_path, &data_dir2).unwrap();
        assert_eq!(imported["steps"], 12);
        assert_eq!(imported["color_space"], "rgb");
        assert!(cfg2.cloud.api_key.is_empty(), "a new provider cannot inherit the local key");
        assert_eq!(cfg2.cloud.provider, "kling");
        assert!(crate::palettes::get_palette(&data_dir2, Some("testpal")).is_some());
    }
}
