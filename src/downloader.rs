use anyhow::{bail, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncSeekExt, AsyncWriteExt, SeekFrom};
use tokio::sync::RwLock;

pub struct ModelCatalogItem {
    pub id: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub folder: &'static str,
    pub size_hint: &'static str,
    pub required: bool,
    pub url: &'static str,
    pub description: &'static str,
}

pub const MODEL_CATALOG: &[ModelCatalogItem] = &[
    ModelCatalogItem {
        id: "z_image_turbo_fp8",
        name: "Z-Image-Turbo fp8 (Image UNet)",
        filename: "z_image_turbo_fp8_e4m3fn.safetensors",
        folder: "diffusion_models",
        size_hint: "~6.1 GB",
        required: true,
        url: "https://huggingface.co/Comfy-Org/z_image_turbo/resolve/main/split_files/diffusion_models/z_image_turbo_fp8_e4m3fn.safetensors",
        description: "Primary fast 9-step sprite generation UNet",
    },
    ModelCatalogItem {
        id: "qwen_3_4b_clip",
        name: "Qwen 3 4B fp8 (Text Encoder)",
        filename: "qwen_3_4b_fp8_mixed.safetensors",
        folder: "text_encoders",
        size_hint: "~4.0 GB",
        required: true,
        url: "https://huggingface.co/Comfy-Org/z_image_turbo/resolve/main/split_files/text_encoders/qwen_3_4b_fp8_mixed.safetensors",
        description: "Text encoder for Z-Image-Turbo",
    },
    ModelCatalogItem {
        id: "ae_vae",
        name: "Flux / Z-Image VAE (ae.safetensors)",
        filename: "ae.safetensors",
        folder: "vae",
        size_hint: "~335 MB",
        required: true,
        url: "https://huggingface.co/Comfy-Org/z_image_turbo/resolve/main/split_files/vae/ae.safetensors",
        description: "Shared VAE decoder/encoder",
    },
    ModelCatalogItem {
        id: "pixel_art_lora",
        name: "Pixel Art Style LoRA",
        filename: "pixel_art_style_z_image_turbo.safetensors",
        folder: "loras",
        size_hint: "~180 MB",
        required: false,
        url: "https://huggingface.co/ostris/z_image_turbo_pixel_art/resolve/main/pixel_art_style_z_image_turbo.safetensors",
        description: "Recommended pixel-art style LoRA",
    },
    ModelCatalogItem {
        id: "umt5_xxl_fp8",
        name: "UMT5 XXL fp8 (Wan Text Encoder)",
        filename: "umt5_xxl_fp8_e4m3fn_scaled.safetensors",
        folder: "text_encoders",
        size_hint: "~4.9 GB",
        required: false,
        url: "https://huggingface.co/Comfy-Org/Wan_2.2_ComfyUI_Repackaged/resolve/main/split_files/text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors",
        description: "Text encoder for Wan 2.2 I2V-14B",
    },
    ModelCatalogItem {
        id: "wan22_i2v_14b_high_q4ks",
        name: "Wan 2.2 I2V-A14B HighNoise Q4_K_S (GGUF)",
        filename: "Wan2.2-I2V-A14B-HighNoise-Q4_K_S.gguf",
        folder: "unet",
        size_hint: "~8.3 GB",
        required: false,
        url: "https://huggingface.co/QuantStack/Wan2.2-I2V-A14B-GGUF/resolve/main/HighNoise/Wan2.2-I2V-A14B-HighNoise-Q4_K_S.gguf",
        description: "High-noise 14B MoE video UNet (GGUF Q4_K_S for 8 GB VRAM)",
    },
    ModelCatalogItem {
        id: "wan22_i2v_14b_low_q4ks",
        name: "Wan 2.2 I2V-A14B LowNoise Q4_K_S (GGUF)",
        filename: "Wan2.2-I2V-A14B-LowNoise-Q4_K_S.gguf",
        folder: "unet",
        size_hint: "~8.3 GB",
        required: false,
        url: "https://huggingface.co/QuantStack/Wan2.2-I2V-A14B-GGUF/resolve/main/LowNoise/Wan2.2-I2V-A14B-LowNoise-Q4_K_S.gguf",
        description: "Low-noise 14B MoE video UNet (GGUF Q4_K_S for 8 GB VRAM)",
    },
    ModelCatalogItem {
        id: "wan21_vae",
        name: "Wan 2.1 VAE (Required for Wan 2.2 14B)",
        filename: "wan_2.1_vae.safetensors",
        folder: "vae",
        size_hint: "~242 MB",
        required: false,
        url: "https://huggingface.co/Comfy-Org/Wan_2.2_ComfyUI_Repackaged/resolve/main/split_files/vae/wan_2.1_vae.safetensors",
        description: "8x spatial VAE required by Wan 2.2 I2V-A14B",
    },
    ModelCatalogItem {
        id: "wan22_lightx2v_4step_high",
        name: "Wan 2.2 I2V LightX2V 4-Step High-Noise LoRA",
        filename: "wan2.2_i2v_lightx2v_4steps_lora_v1_high_noise.safetensors",
        folder: "loras",
        size_hint: "~1.2 GB",
        required: false,
        url: "https://huggingface.co/Comfy-Org/Wan_2.2_ComfyUI_Repackaged/resolve/main/split_files/loras/wan2.2_i2v_lightx2v_4steps_lora_v1_high_noise.safetensors",
        description: "4-step distillation LoRA for HighNoise 14B stage",
    },
    ModelCatalogItem {
        id: "wan22_lightx2v_4step_low",
        name: "Wan 2.2 I2V LightX2V 4-Step Low-Noise LoRA",
        filename: "wan2.2_i2v_lightx2v_4steps_lora_v1_low_noise.safetensors",
        folder: "loras",
        size_hint: "~1.2 GB",
        required: false,
        url: "https://huggingface.co/Comfy-Org/Wan_2.2_ComfyUI_Repackaged/resolve/main/split_files/loras/wan2.2_i2v_lightx2v_4steps_lora_v1_low_noise.safetensors",
        description: "4-step distillation LoRA for LowNoise 14B stage",
    },
    ModelCatalogItem {
        id: "wan22_pixel_animate_lora",
        name: "Wan 2.2 Pixel Animate LoRA (styly-agents)",
        filename: "wan2.2_animate_adapter_model.safetensors",
        folder: "loras",
        size_hint: "~2.3 GB",
        required: false,
        url: "https://huggingface.co/styly-agents/Wan2-2-pixel-animate/resolve/main/wan2.2_animate_adapter_model.safetensors",
        description: "Pixel-art sprite animation LoRA for Wan 2.2 I2V-14B",
    },
    ModelCatalogItem {
        id: "krea2_turbo_q4ks",
        name: "Krea 2 Turbo Q4_K_S GGUF (Image UNet, optional)",
        filename: "krea2_turbo-Q4_K_S.gguf",
        folder: "unet",
        size_hint: "~7.5 GB",
        required: false,
        url: "https://huggingface.co/vantagewithai/Krea-2-Turbo-GGUF/resolve/main/krea2_turbo-Q4_K_S.gguf",
        description: "Second image model (12B, 8 steps) for the krea2 profile; Krea 2 Community License (free under $1M revenue)",
    },
    ModelCatalogItem {
        id: "krea2_qwen3vl_4b",
        name: "Qwen3-VL 4B fp8 (Krea 2 Text Encoder)",
        filename: "qwen3vl_4b_fp8_scaled.safetensors",
        folder: "text_encoders",
        size_hint: "~5.2 GB",
        required: false,
        url: "https://huggingface.co/Comfy-Org/Krea-2/resolve/main/text_encoders/qwen3vl_4b_fp8_scaled.safetensors",
        description: "Text encoder for Krea 2",
    },
    ModelCatalogItem {
        id: "krea2_vae",
        name: "Qwen-Image VAE (Krea 2)",
        filename: "qwen_image_vae.safetensors",
        folder: "vae",
        size_hint: "~250 MB",
        required: false,
        url: "https://huggingface.co/Comfy-Org/Krea-2/resolve/main/vae/qwen_image_vae.safetensors",
        description: "VAE for Krea 2",
    },
    ModelCatalogItem {
        id: "krea2_pixel64_lora",
        name: "Krea 2 Pixel Art LoRA 64px (e-n-v-y)",
        filename: "k2-pixel64.safetensors",
        folder: "loras",
        size_hint: "~74 MB",
        required: false,
        url: "https://huggingface.co/e-n-v-y/Krea-2-Pixel-Art/resolve/main/k2-pixel64.safetensors",
        description: "Pixel-art LoRA for Krea 2 at 64x64 scale (trigger: pixel art)",
    },
    ModelCatalogItem {
        id: "krea2_pixel32_lora",
        name: "Krea 2 Pixel Art LoRA 32px (e-n-v-y)",
        filename: "k2-pixel32.safetensors",
        folder: "loras",
        size_hint: "~74 MB",
        required: false,
        url: "https://huggingface.co/e-n-v-y/Krea-2-Pixel-Art/resolve/main/k2-pixel32.safetensors",
        description: "Pixel-art LoRA for Krea 2 at 32x32 scale",
    },
    ModelCatalogItem {
        id: "z_image_fun_controlnet_union",
        name: "Z-Image-Turbo Fun ControlNet Union (Key-Pose Animation)",
        filename: "Z-Image-Turbo-Fun-Controlnet-Union.safetensors",
        folder: "model_patches",
        size_hint: "~3 GB",
        required: false,
        url: "https://huggingface.co/alibaba-pai/Z-Image-Turbo-Fun-Controlnet-Union/resolve/main/Z-Image-Turbo-Fun-Controlnet-Union.safetensors",
        description: "Pose/canny/depth control patch; drives key-pose attack, cast and hurt animations from authored skeletons",
    },
    ModelCatalogItem {
        id: "ben3_onnx",
        name: "BEN3 AI Background Eraser (FP16 ONNX, Browser WebGPU)",
        filename: "ben3_model_fp16.onnx",
        folder: "ben3",
        size_hint: "~217 MB",
        required: false,
        url: "https://huggingface.co/geek-at/BEN3-ONNX/resolve/main/onnx/model_fp16.onnx",
        description: "DINOv3-based foreground matting model for complex backgrounds (runs locally in browser WebGPU/WASM)",
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct DownloadState {
    pub id: String,
    pub filename: String,
    pub folder: String,
    pub dest_path: String,
    pub status: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u32,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct DownloadManager {
    http: reqwest::Client,
    states: Arc<RwLock<HashMap<String, DownloadState>>>,
    cancels: Arc<RwLock<HashMap<String, Arc<AtomicBool>>>>,
}

impl Default for DownloadManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DownloadManager {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            states: Arc::new(RwLock::new(HashMap::new())),
            cancels: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn get_state(&self, id: &str) -> Option<DownloadState> {
        self.states.read().await.get(id).cloned()
    }

    pub async fn list_catalog(&self, comfy_dir: &str) -> Vec<Value> {
        let states = self.states.read().await;
        let base = comfy_dir.trim();
        MODEL_CATALOG
            .iter()
            .map(|item| {
                let (installed, partial_bytes, dest_path) = if !base.is_empty() {
                    let dest = Path::new(base).join("models").join(item.folder).join(item.filename);
                    let part = part_path(&dest);
                    let inst = dest.is_file();
                    let pbytes = part.metadata().map(|m| m.len()).unwrap_or(0);
                    (inst, pbytes, dest.to_string_lossy().to_string())
                } else {
                    (false, 0, String::new())
                };
                let st = states.get(item.id).cloned();
                json!({
                    "id": item.id,
                    "name": item.name,
                    "filename": item.filename,
                    "folder": item.folder,
                    "size_hint": item.size_hint,
                    "required": item.required,
                    "url": item.url,
                    "description": item.description,
                    "installed": installed,
                    "partial_bytes": partial_bytes,
                    "dest_path": dest_path,
                    "state": st,
                })
            })
            .collect()
    }

    pub async fn start_download(
        &self,
        id: &str,
        comfy_dir: &str,
        custom_url: Option<&str>,
    ) -> Result<DownloadState> {
        let item = MODEL_CATALOG
            .iter()
            .find(|x| x.id == id)
            .ok_or_else(|| anyhow::anyhow!("Unknown model catalog id: {id}"))?;
        let base = comfy_dir.trim();
        if base.is_empty() {
            bail!("ComfyUI Folder is required before downloading models");
        }
        if base.contains("..") {
            bail!("Invalid ComfyUI folder path");
        }

        {
            let states = self.states.read().await;
            if let Some(cur) = states.get(id) {
                if cur.status == "downloading" {
                    return Ok(cur.clone());
                }
            }
        }

        let dest = Path::new(base).join("models").join(item.folder).join(item.filename);
        let url = custom_url
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .unwrap_or(item.url)
            .to_string();

        let init_state = DownloadState {
            id: item.id.to_string(),
            filename: item.filename.to_string(),
            folder: item.folder.to_string(),
            dest_path: dest.to_string_lossy().to_string(),
            status: "downloading".to_string(),
            downloaded_bytes: part_path(&dest).metadata().map(|m| m.len()).unwrap_or(0),
            total_bytes: None,
            percent: 0,
            error: None,
        };

        let cancel_flag = Arc::new(AtomicBool::new(false));
        {
            self.states.write().await.insert(item.id.to_string(), init_state.clone());
            self.cancels.write().await.insert(item.id.to_string(), cancel_flag.clone());
        }

        let mgr = self.clone();
        let id_owned = item.id.to_string();
        tokio::spawn(async move {
            if let Err(e) = mgr.run_download(&id_owned, &url, &dest, cancel_flag).await {
                let mut states = mgr.states.write().await;
                if let Some(st) = states.get_mut(&id_owned) {
                    if st.status != "cancelled" {
                        st.status = "error".to_string();
                        st.error = Some(e.to_string());
                    }
                }
            }
        });

        Ok(init_state)
    }

    pub async fn cancel_download(&self, id: &str) -> bool {
        if let Some(flag) = self.cancels.read().await.get(id) {
            flag.store(true, Ordering::SeqCst);
        }
        let mut states = self.states.write().await;
        if let Some(st) = states.get_mut(id) {
            if st.status == "downloading" {
                st.status = "cancelled".to_string();
                return true;
            }
        }
        false
    }

    async fn run_download(
        &self,
        id: &str,
        url: &str,
        dest: &Path,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<()> {
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let part = part_path(dest);
        let resume_from = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);

        let mut req = self.http.get(url);
        if resume_from > 0 {
            req = req.header("Range", format!("bytes={resume_from}-"));
        }
        let mut resp = req.send().await?;
        let status = resp.status();
        if status.as_u16() == 416 && resume_from > 0 {
            tokio::fs::rename(&part, dest).await?;
            let mut states = self.states.write().await;
            if let Some(st) = states.get_mut(id) {
                st.status = "completed".to_string();
                st.downloaded_bytes = resume_from;
                st.total_bytes = Some(resume_from);
                st.percent = 100;
            }
            return Ok(());
        }
        if !status.is_success() {
            bail!("HTTP {status} downloading {url}");
        }

        let is_partial = status.as_u16() == 206;
        let content_len = resp.content_length();
        let (mut file, mut downloaded, total) = if is_partial && resume_from > 0 {
            let mut f = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .open(&part)
                .await?;
            f.seek(SeekFrom::End(0)).await?;
            (f, resume_from, content_len.map(|c| c + resume_from))
        } else {
            let f = tokio::fs::File::create(&part).await?;
            (f, 0u64, content_len)
        };

        {
            let mut states = self.states.write().await;
            if let Some(st) = states.get_mut(id) {
                st.downloaded_bytes = downloaded;
                st.total_bytes = total;
                st.percent = calc_percent(downloaded, total);
            }
        }

        while let Some(chunk) = resp.chunk().await? {
            if cancel_flag.load(Ordering::SeqCst) {
                file.flush().await?;
                return Ok(());
            }
            file.write_all(&chunk).await?;
            downloaded += chunk.len() as u64;
            let mut states = self.states.write().await;
            if let Some(st) = states.get_mut(id) {
                st.downloaded_bytes = downloaded;
                st.percent = calc_percent(downloaded, st.total_bytes);
            }
        }
        file.flush().await?;
        drop(file);

        if cancel_flag.load(Ordering::SeqCst) {
            return Ok(());
        }
        tokio::fs::rename(&part, dest).await?;
        let mut states = self.states.write().await;
        if let Some(st) = states.get_mut(id) {
            st.status = "completed".to_string();
            st.downloaded_bytes = downloaded;
            st.total_bytes = st.total_bytes.or(Some(downloaded));
            st.percent = 100;
        }
        Ok(())
    }
}

fn part_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

fn calc_percent(done: u64, total: Option<u64>) -> u32 {
    match total {
        Some(t) if t > 0 => ((done * 100) / t).min(100) as u32,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{header, HeaderMap, StatusCode},
        response::Response,
        routing::get,
        Router,
    };

    #[tokio::test]
    async fn resumable_download_and_range_resume() {
        let payload = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ".to_vec();
        let p_clone = payload.clone();
        let app = Router::new().route(
            "/model.bin",
            get(move |headers: HeaderMap| {
                let data = p_clone.clone();
                async move {
                    if let Some(range) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                        if let Some(start_str) = range.strip_prefix("bytes=").and_then(|s| s.strip_suffix('-')) {
                            if let Ok(start) = start_str.parse::<usize>() {
                                let slice = data[start.min(data.len())..].to_vec();
                                return Response::builder()
                                    .status(StatusCode::PARTIAL_CONTENT)
                                    .header(header::CONTENT_LENGTH, slice.len())
                                    .body(Body::from(slice))
                                    .unwrap();
                            }
                        }
                    }
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_LENGTH, data.len())
                        .body(Body::from(data))
                        .unwrap()
                }
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let dir = tempfile::tempdir().unwrap();
        let models_dir = dir.path().join("models").join("vae");
        std::fs::create_dir_all(&models_dir).unwrap();
        let dest = models_dir.join("ae.safetensors");
        std::fs::write(part_path(&dest), &payload[..10]).unwrap();

        let mgr = DownloadManager::new();
        let url = format!("http://{addr}/model.bin");
        mgr.start_download("ae_vae", &dir.path().to_string_lossy(), Some(&url))
            .await
            .unwrap();

        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let list = mgr.list_catalog(&dir.path().to_string_lossy()).await;
            let ae = list.iter().find(|x| x["id"] == "ae_vae").unwrap();
            if ae["installed"] == true {
                break;
            }
        }
        assert_eq!(std::fs::read(&dest).unwrap(), payload);
    }
}
