use crate::config::{AppConfig, ConnectionMode};
use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, RwLock};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

pub const DEFAULT_SAMPLERS: &[&str] = &[
    "res_multistep",
    "euler",
    "euler_ancestral",
    "dpmpp_2m",
    "dpmpp_sde",
    "uni_pc",
    "ddim",
    "lcm",
];

pub const DEFAULT_SCHEDULERS: &[&str] = &[
    "simple",
    "normal",
    "karras",
    "exponential",
    "sgm_uniform",
    "beta",
    "ddim_uniform",
];

const MODEL_EXTS: &[&str] = &["safetensors", "ckpt", "pt", "gguf"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComfyHealth {
    pub ok: bool,
    pub running: bool,
    pub mode: String,
    pub url: String,
    pub configured: bool,
    pub gpu: Option<String>,
    pub vram_total: Option<f64>,
    pub vram_free: Option<f64>,
    pub comfy_version: Option<String>,
    pub python_version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCheck {
    pub id: String,
    pub label: String,
    pub ok: bool,
    pub required: bool,
    pub detail: String,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComfyModels {
    pub ok: bool,
    pub source: String,
    pub diffusion_models: Vec<String>,
    pub gguf_models: Vec<String>,
    pub checkpoints: Vec<String>,
    pub loras: Vec<String>,
    pub text_encoders: Vec<String>,
    pub vae: Vec<String>,
    pub samplers: Vec<String>,
    pub schedulers: Vec<String>,
    pub nodes_present: Vec<String>,
    pub missing_nodes: Vec<String>,
    pub checks: Vec<ModelCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueStatus {
    pub running: usize,
    pub pending: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct JobProgress {
    pub active: bool,
    pub prompt_id: Option<String>,
    pub stage: String,
    pub node: Option<String>,
    pub step: u32,
    pub max_steps: u32,
    pub percent: u32,
    pub batch_index: u32,
    pub batch_total: u32,
    pub batch_label: String,
}

#[derive(Clone)]
pub struct ComfyManager {
    http: reqwest::Client,
    pub config: Arc<RwLock<AppConfig>>,
    child: Arc<Mutex<Option<Child>>>,
    progress: Arc<RwLock<JobProgress>>,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
}

impl ComfyManager {
    pub fn new(config: Arc<RwLock<AppConfig>>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            config,
            child: Arc::new(Mutex::new(None)),
            progress: Arc::new(RwLock::new(JobProgress::default())),
            cancelled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub fn reset_cancel(&self) {
        self.cancelled.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub async fn set_batch_stage(&self, index: u32, total: u32, label: &str) {
        let mut cur = self.current_progress().await;
        cur.active = true;
        cur.batch_index = index;
        cur.batch_total = total;
        cur.batch_label = label.to_string();
        cur.stage = format!("[{index}/{total}] {label}");
        self.set_progress(cur).await;
    }

    pub async fn cancel_current(&self) -> Result<()> {
        self.cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
        self.set_progress(JobProgress::default()).await;
        let cfg = self.config.read().await.clone();
        if cfg.comfy.mode != ConnectionMode::Mock {
            let url = format!("{}/interrupt", cfg.comfy.url.trim_end_matches('/'));
            let _ = self
                .http
                .post(url)
                .timeout(Duration::from_secs(5))
                .send()
                .await;
        }
        Ok(())
    }

    pub async fn current_progress(&self) -> JobProgress {
        self.progress.read().await.clone()
    }

    pub async fn set_progress(&self, p: JobProgress) {
        *self.progress.write().await = p;
    }

    pub async fn probe_health(&self, override_url: Option<&str>) -> ComfyHealth {
        let cfg = self.config.read().await.clone();
        if cfg.comfy.mode == ConnectionMode::Mock && override_url.is_none() {
            return ComfyHealth {
                ok: true,
                running: true,
                mode: "mock".to_string(),
                url: String::new(),
                configured: cfg.comfy.configured,
                gpu: Some("9999-in-1 Demo Chip".to_string()),
                vram_total: Some(64.0),
                vram_free: Some(64.0),
                comfy_version: Some("demo-9999".to_string()),
                python_version: None,
                error: None,
            };
        }

        let url = override_url
            .unwrap_or(&cfg.comfy.url)
            .trim()
            .trim_end_matches('/')
            .to_string();
        if url.is_empty() {
            return ComfyHealth {
                ok: false,
                running: false,
                mode: cfg.comfy.mode.as_str().to_string(),
                url,
                configured: cfg.comfy.configured,
                gpu: None,
                vram_total: None,
                vram_free: None,
                comfy_version: None,
                python_version: None,
                error: Some("ComfyUI URL is empty".to_string()),
            };
        }

        let stats_url = format!("{url}/system_stats");
        match self
            .http
            .get(&stats_url)
            .timeout(Duration::from_secs(3))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
                Ok(v) => {
                    let dev = v
                        .get("devices")
                        .and_then(|d| d.as_array())
                        .and_then(|a| a.first());
                    let gpu = dev
                        .and_then(|d| d.get("name"))
                        .and_then(|n| n.as_str())
                        .map(|s| s.to_string());
                    let vram_total = dev
                        .and_then(|d| d.get("vram_total"))
                        .and_then(|n| n.as_f64())
                        .map(|b| (b / 1e9 * 10.0).round() / 10.0);
                    let vram_free = dev
                        .and_then(|d| d.get("vram_free"))
                        .and_then(|n| n.as_f64())
                        .map(|b| (b / 1e9 * 10.0).round() / 10.0);
                    let comfy_version = v
                        .get("system")
                        .and_then(|s| s.get("comfyui_version"))
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string());
                    let python_version = v
                        .get("system")
                        .and_then(|s| s.get("python_version"))
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string());

                    ComfyHealth {
                        ok: true,
                        running: true,
                        mode: cfg.comfy.mode.as_str().to_string(),
                        url,
                        configured: cfg.comfy.configured,
                        gpu,
                        vram_total,
                        vram_free,
                        comfy_version,
                        python_version,
                        error: None,
                    }
                }
                Err(e) => ComfyHealth {
                    ok: false,
                    running: false,
                    mode: cfg.comfy.mode.as_str().to_string(),
                    url,
                    configured: cfg.comfy.configured,
                    gpu: None,
                    vram_total: None,
                    vram_free: None,
                    comfy_version: None,
                    python_version: None,
                    error: Some(format!("Invalid /system_stats JSON: {e}")),
                },
            },
            Ok(resp) => ComfyHealth {
                ok: false,
                running: false,
                mode: cfg.comfy.mode.as_str().to_string(),
                url,
                configured: cfg.comfy.configured,
                gpu: None,
                vram_total: None,
                vram_free: None,
                comfy_version: None,
                python_version: None,
                error: Some(format!("ComfyUI returned HTTP {}", resp.status())),
            },
            Err(e) => ComfyHealth {
                ok: false,
                running: false,
                mode: cfg.comfy.mode.as_str().to_string(),
                url: url.clone(),
                configured: cfg.comfy.configured,
                gpu: None,
                vram_total: None,
                vram_free: None,
                comfy_version: None,
                python_version: None,
                error: Some(format!("Unreachable at {url}: {e}")),
            },
        }
    }

    pub async fn probe_models(&self, override_url: Option<&str>) -> ComfyModels {
        self.probe_models_with_dir(override_url, None).await
    }

    pub async fn probe_models_with_dir(
        &self,
        override_url: Option<&str>,
        override_dir: Option<&str>,
    ) -> ComfyModels {
        let cfg = self.config.read().await.clone();
        if cfg.comfy.mode == ConnectionMode::Mock && override_url.is_none() {
            return ComfyModels {
                ok: true,
                source: "mock".to_string(),
                diffusion_models: vec!["procedural-mock".to_string()],
                gguf_models: vec![],
                checkpoints: vec![],
                loras: vec![],
                text_encoders: vec![],
                vae: vec![],
                samplers: DEFAULT_SAMPLERS.iter().map(|s| (*s).to_string()).collect(),
                schedulers: DEFAULT_SCHEDULERS.iter().map(|s| (*s).to_string()).collect(),
                nodes_present: vec![],
                missing_nodes: vec![],
                checks: vec![ModelCheck {
                    id: "comfy_online".into(),
                    label: "9999-in-1 Demo Chip".into(),
                    ok: true,
                    required: true,
                    detail: "Offline procedural mode active".into(),
                    folder: String::new(),
                }],
            };
        }

        let url = override_url
            .unwrap_or(&cfg.comfy.url)
            .trim()
            .trim_end_matches('/')
            .to_string();

        if !url.is_empty() {
            let info_url = format!("{url}/object_info");
            if let Ok(resp) = self
                .http
                .get(&info_url)
                .timeout(Duration::from_secs(6))
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(info) = resp.json::<Value>().await {
                        return parse_object_info(&info, &cfg);
                    }
                }
            }
        }

        // Offline fallback: if user provided comfy_dir (or override_dir from wizard), scan models folder directly.
        let scan_dir = override_dir
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| cfg.comfy.comfy_dir.trim());
        if !scan_dir.is_empty() {
            let dir = PathBuf::from(scan_dir);
            if dir.exists() {
                return scan_comfy_dir_models(&dir, &cfg);
            }
        }

        offline_models(&cfg, &url)
    }

    pub async fn probe_ben3_node(&self) -> Option<Ben3NodeInfo> {
        let cfg = self.config.read().await.clone();
        if matches!(cfg.comfy.mode, ConnectionMode::Mock | ConnectionMode::Cloud) {
            return None;
        }
        let base = cfg.comfy.url.trim().trim_end_matches('/');
        if base.is_empty() {
            return None;
        }
        let resp = self
            .http
            .get(format!("{base}/object_info"))
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let info: Value = resp.json().await.ok()?;
        detect_ben3_node_from_info(&info)
    }

    pub async fn run_comfy_ben3_alpha(&self, img: &image::RgbaImage) -> Result<Option<image::RgbaImage>> {
        let Some(node) = self.probe_ben3_node().await else {
            return Ok(None);
        };
        let png = crate::pipeline::encode(img)?;
        let uploaded = self.upload_image(png, None).await?;
        let (wf, save_id) = build_comfy_ben3_workflow(&node, &uploaded);
        let bytes = self.run_workflow_ws(wf, &save_id, 120).await?;
        let Some(first) = bytes.into_iter().next() else {
            return Ok(None);
        };
        let out = crate::pipeline::decode(&first)?;
        let (w, h) = out.dimensions();
        let mut alpha_img = image::RgbaImage::new(w, h);
        for (x, y, p) in out.enumerate_pixels() {
            let a = p[3];
            alpha_img.put_pixel(x, y, image::Rgba([a, a, a, 255]));
        }
        Ok(Some(alpha_img))
    }

    pub async fn ensure_running(&self) -> Result<()> {
        let cfg = self.config.read().await.clone();
        match cfg.comfy.mode {
            ConnectionMode::Mock | ConnectionMode::Cloud => Ok(()),
            ConnectionMode::External => {
                let h = self.probe_health(None).await;
                if h.running {
                    Ok(())
                } else {
                    bail!(
                        "ComfyUI is not reachable at {}. Start your ComfyUI server or switch to Managed mode in Settings.",
                        cfg.comfy.url
                    );
                }
            }
            ConnectionMode::Managed => {
                if self.probe_health(None).await.running {
                    return Ok(());
                }
                let mut guard = self.child.lock().await;
                if self.probe_health(None).await.running {
                    return Ok(());
                }
                let already_booting = match guard.as_mut() {
                    Some(ch) => match ch.try_wait() {
                        Ok(None) => true,
                        _ => {
                            *guard = None;
                            false
                        }
                    },
                    None => false,
                };
                if !already_booting {
                    if cfg.comfy.comfy_dir.trim().is_empty() || cfg.comfy.python_path.trim().is_empty() {
                        bail!("Managed mode requires both ComfyUI folder and Python executable path in Settings.");
                    }
                    let comfy_dir = PathBuf::from(&cfg.comfy.comfy_dir);
                    let main_py = comfy_dir.join("main.py");
                    let python_bin = PathBuf::from(&cfg.comfy.python_path);
                    if !main_py.exists() {
                        bail!("ComfyUI main.py not found at {}", main_py.display());
                    }
                    if !python_bin.exists() {
                        bail!("Python executable not found at {}", python_bin.display());
                    }
                    if !cfg.comfy.auto_start {
                        bail!("ComfyUI is asleep and auto_start is disabled.");
                    }

                    let data_dir = cfg.data_dir_path();
                    std::fs::create_dir_all(&data_dir)?;
                    let log_file = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(data_dir.join("comfy.log"))?;
                    let log_err = log_file.try_clone()?;

                    let (host, port) = parse_host_port(&cfg.comfy.url);
                    let mut cmd = Command::new(&python_bin);
                    cmd.arg(&main_py)
                        .arg("--listen")
                        .arg(&host)
                        .arg("--port")
                        .arg(port.to_string())
                        .args(&cfg.comfy.extra_args)
                        .current_dir(&comfy_dir)
                        .stdout(Stdio::from(log_file))
                        .stderr(Stdio::from(log_err))
                        .kill_on_drop(true);

                    #[cfg(windows)]
                    {
                        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                        cmd.creation_flags(CREATE_NO_WINDOW);
                    }

                    let child = cmd
                        .spawn()
                        .with_context(|| format!("Failed to launch {}", python_bin.display()))?;
                    *guard = Some(child);
                }
                drop(guard);

                let deadline = Instant::now() + Duration::from_secs(cfg.comfy.boot_timeout_secs);
                while Instant::now() < deadline {
                    if self.probe_health(None).await.running {
                        return Ok(());
                    }
                    {
                        let mut g = self.child.lock().await;
                        if let Some(ch) = g.as_mut() {
                            if let Ok(Some(status)) = ch.try_wait() {
                                *g = None;
                                bail!("Managed ComfyUI exited early with status {status}. Check data/comfy.log.");
                            }
                        }
                    }
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
                bail!("Managed ComfyUI did not respond within {}s", cfg.comfy.boot_timeout_secs);
            }
        }
    }

    pub async fn shutdown(&self) {
        let mut guard = self.child.lock().await;
        if let Some(mut child) = guard.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }

    pub async fn interrupt(&self) -> bool {
        let cfg = self.config.read().await.clone();
        if cfg.comfy.mode == ConnectionMode::Mock {
            return true;
        }
        let url = format!("{}/interrupt", cfg.comfy.url.trim_end_matches('/'));
        self.http
            .post(url)
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false)
    }

    pub async fn queue_status(&self) -> QueueStatus {
        let cfg = self.config.read().await.clone();
        if cfg.comfy.mode == ConnectionMode::Mock {
            return QueueStatus { running: 0, pending: 0 };
        }
        let url = format!("{}/queue", cfg.comfy.url.trim_end_matches('/'));
        if let Ok(resp) = self.http.get(url).timeout(Duration::from_secs(3)).send().await {
            if let Ok(d) = resp.json::<Value>().await {
                let running = d
                    .get("queue_running")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                let pending = d
                    .get("queue_pending")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                return QueueStatus { running, pending };
            }
        }
        QueueStatus { running: 0, pending: 0 }
    }

    pub async fn upload_image(&self, png_bytes: Vec<u8>, name: Option<&str>) -> Result<String> {
        self.ensure_running().await?;
        let cfg = self.config.read().await.clone();
        let url = format!("{}/upload/image", cfg.comfy.url.trim_end_matches('/'));
        let fname = name
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("polypix_init_{}.png", &Uuid::new_v4().simple().to_string()[..10]));

        let part = reqwest::multipart::Part::bytes(png_bytes)
            .file_name(fname.clone())
            .mime_str("image/png")?;
        let form = reqwest::multipart::Form::new()
            .part("image", part)
            .text("overwrite", "true")
            .text("type", "input");

        let resp = self.http.post(url).multipart(form).send().await?;
        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            bail!("ComfyUI upload failed: {txt}");
        }
        let body: Value = resp.json().await?;
        Ok(body
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(&fname)
            .to_string())
    }

    /// Execute a ComfyUI workflow over WebSocket + `/prompt`, then fetch output PNG bytes via `/history` + `/view`.
    pub async fn run_workflow_ws(&self, workflow: Value, save_node: &str, timeout_secs: u64) -> Result<Vec<Vec<u8>>> {
        let node_labels: HashMap<String, String> = workflow
            .as_object()
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| {
                        v.get("class_type")
                            .and_then(|c| c.as_str())
                            .map(|c| (k.clone(), c.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let res = async {
            self.ensure_running().await?;
            let cfg = self.config.read().await.clone();
            let base = cfg.comfy.url.trim_end_matches('/').to_string();
            let cid = Uuid::new_v4().simple().to_string();

            let ws_base = if let Some(rest) = base.strip_prefix("https://") {
                format!("wss://{rest}")
            } else if let Some(rest) = base.strip_prefix("http://") {
                format!("ws://{rest}")
            } else {
                format!("ws://{base}")
            };
            let ws_url = format!("{ws_base}/ws?clientId={cid}");
            let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
                .await
                .with_context(|| format!("Failed to connect ComfyUI WebSocket at {ws_url}"))?;

            let prompt_resp = self
                .http
                .post(format!("{base}/prompt"))
                .json(&json!({ "prompt": workflow, "client_id": cid }))
                .send()
                .await?;
            if !prompt_resp.status().is_success() {
                let txt = prompt_resp.text().await.unwrap_or_default();
                bail!("ComfyUI rejected workflow: {txt}");
            }
            let prompt_json: Value = prompt_resp.json().await?;
            let pid = prompt_json
                .get("prompt_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("ComfyUI response missing prompt_id"))?
                .to_string();

            let mut init_prog = self.current_progress().await;
            init_prog.active = true;
            init_prog.prompt_id = Some(pid.clone());
            init_prog.stage = "Queued".into();
            init_prog.node = None;
            init_prog.step = 0;
            init_prog.max_steps = 0;
            init_prog.percent = 0;
            self.set_progress(init_prog).await;

            let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs.max(10));
            loop {
                let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
                if rem.is_zero() {
                    bail!("ComfyUI workflow timed out after {timeout_secs}s");
                }
                match tokio::time::timeout(rem, ws.next()).await {
                    Ok(Some(Ok(Message::Text(txt)))) => {
                        if let Ok(ev) = serde_json::from_str::<Value>(&txt) {
                            let ev_type = ev.get("type").and_then(|t| t.as_str()).unwrap_or("");
                            let data = ev.get("data");
                            let ev_pid = data.and_then(|d| d.get("prompt_id")).and_then(|p| p.as_str());
                            if ev_type == "progress" && (ev_pid == Some(pid.as_str()) || ev_pid.is_none()) {
                                if let (Some(val), Some(max)) = (
                                    data.and_then(|d| d.get("value")).and_then(|v| v.as_u64()),
                                    data.and_then(|d| d.get("max")).and_then(|v| v.as_u64()),
                                ) {
                                    let step = val as u32;
                                    let max_steps = max as u32;
                                    let percent = if max_steps > 0 {
                                        ((val * 100) / max).min(100) as u32
                                    } else {
                                        0
                                    };
                                    let mut cur = self.current_progress().await;
                                    cur.active = true;
                                    cur.step = step;
                                    cur.max_steps = max_steps;
                                    cur.percent = percent;
                                    cur.stage = format!("Step {step}/{max_steps}");
                                    self.set_progress(cur).await;
                                }
                            }
                            if ev_pid == Some(pid.as_str()) {
                                if ev_type == "execution_error" {
                                    bail!("ComfyUI execution_error: {}", ev);
                                }
                                if ev_type == "executing" {
                                    if let Some(nid) = data.and_then(|d| d.get("node")).and_then(|n| n.as_str()) {
                                        let label = node_labels
                                            .get(nid)
                                            .cloned()
                                            .unwrap_or_else(|| nid.to_string());
                                        let mut cur = self.current_progress().await;
                                        cur.active = true;
                                        cur.node = Some(label.clone());
                                        cur.stage = format!("Running {label}");
                                        self.set_progress(cur).await;
                                    } else if data
                                        .and_then(|d| d.get("node"))
                                        .map(|n| n.is_null())
                                        .unwrap_or(false)
                                    {
                                        break;
                                    }
                                }
                                if ev_type == "execution_success" {
                                    break;
                                }
                            }
                        }
                    }
                    Ok(Some(Ok(Message::Close(_)))) | Ok(None) => break,
                    Ok(Some(Err(e))) => bail!("ComfyUI WebSocket error: {e}"),
                    Err(_) => bail!("ComfyUI workflow timed out"),
                    _ => {}
                }
            }

            let mut item_opt: Option<Value> = None;
            for _ in 0..12 {
                let hist: Value = self
                    .http
                    .get(format!("{base}/history/{pid}"))
                    .send()
                    .await?
                    .json()
                    .await?;
                if let Some(entry) = hist.get(&pid) {
                    let status = entry.get("status");
                    if status.and_then(|s| s.get("status_str")).and_then(|s| s.as_str()) == Some("error")
                    {
                        bail!("ComfyUI execution error: {}", status.unwrap_or(&Value::Null));
                    }
                    if entry.get("outputs").is_some() {
                        item_opt = Some(entry.clone());
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            let item = item_opt.ok_or_else(|| anyhow!("Missing history entry for prompt {pid}"))?;
            let mut images = item
                .get("outputs")
                .and_then(|o| o.get(save_node))
                .and_then(|n| n.get("images"))
                .and_then(|a| a.as_array())
                .cloned()
                .unwrap_or_default();

            images.sort_by(|a, b| {
                let fa = a.get("filename").and_then(|x| x.as_str()).unwrap_or("");
                let fb = b.get("filename").and_then(|x| x.as_str()).unwrap_or("");
                fa.cmp(fb)
            });

            let mut out = Vec::with_capacity(images.len());
            for info in images {
                let filename = info.get("filename").and_then(|x| x.as_str()).unwrap_or("");
                let subfolder = info.get("subfolder").and_then(|x| x.as_str()).unwrap_or("");
                let img_type = info.get("type").and_then(|x| x.as_str()).unwrap_or("output");
                let view_resp = self
                    .http
                    .get(format!("{base}/view"))
                    .query(&[
                        ("filename", filename),
                        ("subfolder", subfolder),
                        ("type", img_type),
                    ])
                    .send()
                    .await?;
                if !view_resp.status().is_success() {
                    bail!("ComfyUI /view failed with HTTP {}", view_resp.status());
                }
                out.push(view_resp.bytes().await?.to_vec());
            }
            Ok(out)
        }
        .await;

        self.set_progress(JobProgress::default()).await;
        res
    }
}

#[derive(Debug, Clone, Default)]
pub struct WorkflowParams {
    pub prompt: String,
    pub width: u32,
    pub height: u32,
    pub seed: u64,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub batch: u32,
    pub init_image: Option<String>,
    pub mask_image: Option<String>,
    pub denoise: f64,
    pub unet: Option<String>,
    pub clip: Option<String>,
    pub vae: Option<String>,
    pub lora: Option<String>,
    pub lora_strength: Option<f64>,
    pub sampler: Option<String>,
    pub scheduler: Option<String>,
    pub shift: Option<f64>,
    pub negative_prompt: Option<String>,
    /// Uploaded pose/control image name. Drives the Z-Image Fun ControlNet
    /// (Z-Image / GGUF profiles only).
    pub control_image: Option<String>,
    pub control_strength: Option<f64>,
    /// Per-request image profile override (e.g. `krea2`); `None` uses the
    /// configured `workflow_profile`.
    pub profile: Option<String>,
}

pub fn workflow_profiles_json() -> Value {
    json!([
        { "id": "z_image_turbo", "name": "Z-Image-Turbo (Default)" },
        { "id": "krea2", "name": "Krea 2 Turbo (GGUF or fp8)" },
        { "id": "gguf", "name": "GGUF (UnetLoaderGGUF)" },
        { "id": "sdxl", "name": "SDXL Checkpoint + LoRA" },
        { "id": "flux", "name": "Flux (Dev / Schnell)" },
        { "id": "custom", "name": "Custom ComfyUI Workflow JSON" }
    ])
}

pub fn detect_save_node(wf: &Value, preferred: &str) -> String {
    let pref = preferred.trim();
    if !pref.is_empty() && wf.get(pref).is_some() {
        return pref.to_string();
    }
    if let Some(obj) = wf.as_object() {
        for (id, node) in obj {
            let ct = node.get("class_type").and_then(|v| v.as_str()).unwrap_or("");
            if matches!(ct, "SaveImage" | "PreviewImage" | "SaveAnimatedWEBP" | "VHS_VideoCombine") {
                return id.clone();
            }
        }
    }
    "10".to_string()
}

fn attach_init_mask(wf: &mut Value, p: &WorkflowParams) {
    if let Some(init_img) = p.init_image.as_deref().filter(|x| !x.is_empty()) {
        wf["20"] = json!({ "class_type": "LoadImage", "inputs": { "image": init_img } });
        wf["21"] = json!({ "class_type": "VAEEncode", "inputs": { "pixels": ["20", 0], "vae": ["3", 0] } });
        wf["8"]["inputs"]["latent_image"] = json!(["21", 0]);
        if let Some(mask_img) = p.mask_image.as_deref().filter(|x| !x.is_empty()) {
            wf["22"] = json!({ "class_type": "LoadImageMask", "inputs": { "image": mask_img, "channel": "red" } });
            wf["23"] = json!({ "class_type": "SetLatentNoiseMask", "inputs": { "samples": ["21", 0], "mask": ["22", 0] } });
            wf["8"]["inputs"]["latent_image"] = json!(["23", 0]);
        }
    }
}

fn substitute_placeholders(v: &mut Value, vars: &[(&str, Value)]) {
    match v {
        Value::String(s) => {
            for (ph, val) in vars {
                if s == ph {
                    *v = val.clone();
                    return;
                }
            }
            let mut out = s.clone();
            for (ph, val) in vars {
                if out.contains(ph) {
                    let rep = match val {
                        Value::String(st) => st.clone(),
                        other => other.to_string(),
                    };
                    out = out.replace(ph, &rep);
                }
            }
            *s = out;
        }
        Value::Array(arr) => {
            for item in arr {
                substitute_placeholders(item, vars);
            }
        }
        Value::Object(map) => {
            for val in map.values_mut() {
                substitute_placeholders(val, vars);
            }
        }
        _ => {}
    }
}

pub fn render_custom_workflow(raw_json: &str, cfg: &AppConfig, p: &WorkflowParams) -> Option<Value> {
    if raw_json.trim().is_empty() {
        return None;
    }
    let mut wf: Value = serde_json::from_str(raw_json).ok()?;
    let s = &cfg.pipeline;
    let unet_name = p.unet.as_deref().filter(|x| !x.is_empty()).unwrap_or(&s.unet);
    let lora_name = p.lora.as_deref().unwrap_or(&s.lora);
    let lora_str = p.lora_strength.unwrap_or(s.lora_strength);
    let use_steps = p.steps.unwrap_or(s.steps);
    let use_cfg = p.cfg.unwrap_or(s.cfg);
    let use_sampler = p.sampler.as_deref().filter(|x| !x.is_empty()).unwrap_or(&s.sampler);
    let use_scheduler = p.scheduler.as_deref().filter(|x| !x.is_empty()).unwrap_or(&s.scheduler);
    let neg = p.negative_prompt.as_deref().unwrap_or(&s.negative_prompt).trim();

    let vars: Vec<(&str, Value)> = vec![
        ("{{prompt}}", json!(p.prompt)),
        ("{{negative_prompt}}", json!(neg)),
        ("{{seed}}", json!(p.seed)),
        ("{{width}}", json!(p.width)),
        ("{{height}}", json!(p.height)),
        ("{{steps}}", json!(use_steps)),
        ("{{cfg}}", json!(use_cfg)),
        ("{{batch}}", json!(p.batch.clamp(1, 4))),
        ("{{init_image}}", json!(p.init_image.as_deref().unwrap_or(""))),
        ("{{mask_image}}", json!(p.mask_image.as_deref().unwrap_or(""))),
        ("{{denoise}}", json!(p.denoise)),
        ("{{unet}}", json!(unet_name)),
        ("{{lora}}", json!(lora_name)),
        ("{{lora_strength}}", json!(lora_str)),
        ("{{sampler}}", json!(use_sampler)),
        ("{{scheduler}}", json!(use_scheduler)),
    ];
    substitute_placeholders(&mut wf, &vars);
    Some(wf)
}

pub fn build_image_workflow(cfg: &AppConfig, p: &WorkflowParams) -> Value {
    let s = &cfg.pipeline;
    let profile = p.profile.as_deref().filter(|x| !x.trim().is_empty()).unwrap_or(&s.workflow_profile);
    if profile == "krea2" {
        return build_krea2_workflow(cfg, p);
    }
    if profile == "custom" {
        if let Some(custom_wf) = render_custom_workflow(&s.custom_workflow_json, cfg, p) {
            return custom_wf;
        }
    }

    let unet_name = p.unet.as_deref().filter(|x| !x.is_empty()).unwrap_or(&s.unet);
    let clip_name = p.clip.as_deref().filter(|x| !x.is_empty()).unwrap_or(&s.clip);
    let vae_name = p.vae.as_deref().filter(|x| !x.is_empty()).unwrap_or(&s.vae);
    let lora_name = p.lora.as_deref().unwrap_or(&s.lora);
    let lora_str = p.lora_strength.unwrap_or(s.lora_strength);
    let use_steps = p.steps.unwrap_or(s.steps);
    let use_cfg = p.cfg.unwrap_or(s.cfg);
    let use_sampler = p.sampler.as_deref().filter(|x| !x.is_empty()).unwrap_or(&s.sampler);
    let use_scheduler = p
        .scheduler
        .as_deref()
        .filter(|x| !x.is_empty())
        .unwrap_or(&s.scheduler);
    let use_shift = p.shift.unwrap_or(s.shift);
    let neg = p
        .negative_prompt
        .as_deref()
        .unwrap_or(&s.negative_prompt)
        .trim();

    if profile == "sdxl" {
        let mut wf = json!({
            "1": { "class_type": "CheckpointLoaderSimple", "inputs": { "ckpt_name": unet_name } },
            "4": { "class_type": "CLIPTextEncode", "inputs": { "text": p.prompt, "clip": ["1", 1] } },
            "5": { "class_type": "CLIPTextEncode", "inputs": { "text": neg, "clip": ["1", 1] } },
            "6": { "class_type": "EmptyLatentImage", "inputs": { "width": p.width, "height": p.height, "batch_size": p.batch.clamp(1, 4) } },
            "8": {
                "class_type": "KSampler",
                "inputs": {
                    "seed": p.seed,
                    "steps": use_steps,
                    "cfg": use_cfg,
                    "sampler_name": use_sampler,
                    "scheduler": use_scheduler,
                    "denoise": p.denoise,
                    "model": ["1", 0],
                    "positive": ["4", 0],
                    "negative": ["5", 0],
                    "latent_image": ["6", 0]
                }
            },
            "9": { "class_type": "VAEDecode", "inputs": { "samples": ["8", 0], "vae": ["1", 2] } },
            "10": { "class_type": "SaveImage", "inputs": { "images": ["9", 0], "filename_prefix": "polypix64" } }
        });
        if lora_str != 0.0 && !lora_name.trim().is_empty() {
            wf["11"] = json!({
                "class_type": "LoraLoader",
                "inputs": { "lora_name": lora_name, "strength_model": lora_str, "strength_clip": lora_str, "model": ["1", 0], "clip": ["1", 1] }
            });
            wf["4"]["inputs"]["clip"] = json!(["11", 1]);
            wf["5"]["inputs"]["clip"] = json!(["11", 1]);
            wf["8"]["inputs"]["model"] = json!(["11", 0]);
        }
        if let Some(init_img) = p.init_image.as_deref().filter(|x| !x.is_empty()) {
            wf["20"] = json!({ "class_type": "LoadImage", "inputs": { "image": init_img } });
            wf["21"] = json!({ "class_type": "VAEEncode", "inputs": { "pixels": ["20", 0], "vae": ["1", 2] } });
            wf["8"]["inputs"]["latent_image"] = json!(["21", 0]);
            if let Some(mask_img) = p.mask_image.as_deref().filter(|x| !x.is_empty()) {
                wf["22"] = json!({ "class_type": "LoadImageMask", "inputs": { "image": mask_img, "channel": "red" } });
                wf["23"] = json!({ "class_type": "SetLatentNoiseMask", "inputs": { "samples": ["21", 0], "mask": ["22", 0] } });
                wf["8"]["inputs"]["latent_image"] = json!(["23", 0]);
            }
        }
        return wf;
    }

    if profile == "flux" {
        let clip_node = if !s.clip_2.trim().is_empty() {
            json!({ "class_type": "DualCLIPLoader", "inputs": { "clip_name1": clip_name, "clip_name2": s.clip_2, "type": "flux", "device": "default" } })
        } else {
            json!({ "class_type": "CLIPLoader", "inputs": { "clip_name": clip_name, "type": "flux", "device": "default" } })
        };
        let mut wf = json!({
            "1": { "class_type": "UNETLoader", "inputs": { "unet_name": unet_name, "weight_dtype": "default" } },
            "2": clip_node,
            "3": { "class_type": "VAELoader", "inputs": { "vae_name": vae_name } },
            "4": { "class_type": "CLIPTextEncode", "inputs": { "text": p.prompt, "clip": ["2", 0] } },
            "7": { "class_type": "FluxGuidance", "inputs": { "guidance": use_cfg.max(1.0), "conditioning": ["4", 0] } },
            "5": { "class_type": "ConditioningZeroOut", "inputs": { "conditioning": ["4", 0] } },
            "6": { "class_type": "EmptySD3LatentImage", "inputs": { "width": p.width, "height": p.height, "batch_size": p.batch.clamp(1, 4) } },
            "8": {
                "class_type": "KSampler",
                "inputs": {
                    "seed": p.seed,
                    "steps": use_steps,
                    "cfg": 1.0,
                    "sampler_name": use_sampler,
                    "scheduler": use_scheduler,
                    "denoise": p.denoise,
                    "model": ["1", 0],
                    "positive": ["7", 0],
                    "negative": ["5", 0],
                    "latent_image": ["6", 0]
                }
            },
            "9": { "class_type": "VAEDecode", "inputs": { "samples": ["8", 0], "vae": ["3", 0] } },
            "10": { "class_type": "SaveImage", "inputs": { "images": ["9", 0], "filename_prefix": "polypix64" } }
        });
        attach_init_mask(&mut wf, p);
        if lora_str != 0.0 && !lora_name.trim().is_empty() {
            wf["11"] = json!({
                "class_type": "LoraLoaderModelOnly",
                "inputs": { "lora_name": lora_name, "strength_model": lora_str, "model": ["1", 0] }
            });
            wf["8"]["inputs"]["model"] = json!(["11", 0]);
        }
        return wf;
    }

    let node_1 = if profile == "gguf" || unet_name.trim().to_ascii_lowercase().ends_with(".gguf") {
        json!({ "class_type": "UnetLoaderGGUF", "inputs": { "unet_name": unet_name } })
    } else {
        json!({ "class_type": "UNETLoader", "inputs": { "unet_name": unet_name, "weight_dtype": "default" } })
    };

    let node_5 = if neg.is_empty() {
        json!({
            "class_type": "ConditioningZeroOut",
            "inputs": { "conditioning": ["4", 0] }
        })
    } else {
        json!({
            "class_type": "CLIPTextEncode",
            "inputs": { "text": neg, "clip": ["2", 0] }
        })
    };

    let mut wf = json!({
        "1": node_1,
        "2": { "class_type": "CLIPLoader", "inputs": { "clip_name": clip_name, "type": "lumina2", "device": "default" } },
        "3": { "class_type": "VAELoader", "inputs": { "vae_name": vae_name } },
        "4": { "class_type": "CLIPTextEncode", "inputs": { "text": p.prompt, "clip": ["2", 0] } },
        "5": node_5,
        "6": { "class_type": "EmptySD3LatentImage", "inputs": { "width": p.width, "height": p.height, "batch_size": p.batch.clamp(1, 4) } },
        "7": { "class_type": "ModelSamplingAuraFlow", "inputs": { "shift": use_shift, "model": ["1", 0] } },
        "8": {
            "class_type": "KSampler",
            "inputs": {
                "seed": p.seed,
                "steps": use_steps,
                "cfg": use_cfg,
                "sampler_name": use_sampler,
                "scheduler": use_scheduler,
                "denoise": p.denoise,
                "model": ["7", 0],
                "positive": ["4", 0],
                "negative": ["5", 0],
                "latent_image": ["6", 0]
            }
        },
        "9": { "class_type": "VAEDecode", "inputs": { "samples": ["8", 0], "vae": ["3", 0] } },
        "10": { "class_type": "SaveImage", "inputs": { "images": ["9", 0], "filename_prefix": "polypix64" } }
    });

    attach_init_mask(&mut wf, p);

    if lora_str != 0.0 && !lora_name.trim().is_empty() {
        wf["11"] = json!({
            "class_type": "LoraLoaderModelOnly",
            "inputs": { "lora_name": lora_name, "strength_model": lora_str, "model": ["1", 0] }
        });
        wf["7"]["inputs"]["model"] = json!(["11", 0]);
    }

    attach_fun_controlnet(&mut wf, cfg, p);

    wf
}

/// Z-Image Fun ControlNet Union (pose/canny/depth) as a model patch, matching
/// ComfyUI's `image_z_image_turbo_fun_union_controlnet` template:
/// ModelPatchLoader -> QwenImageDiffsynthControlnet(model, patch, vae, image).
fn attach_fun_controlnet(wf: &mut Value, cfg: &AppConfig, p: &WorkflowParams) {
    let Some(ctrl) = p.control_image.as_deref().filter(|x| !x.is_empty()) else {
        return;
    };
    let patch = cfg.pipeline.controlnet_patch.trim();
    if patch.is_empty() {
        return;
    }
    let strength = p.control_strength.unwrap_or(cfg.pipeline.controlnet_strength);
    let upstream = wf["7"]["inputs"]["model"].clone();
    wf["30"] = json!({ "class_type": "ModelPatchLoader", "inputs": { "name": patch } });
    wf["31"] = json!({ "class_type": "LoadImage", "inputs": { "image": ctrl } });
    wf["32"] = json!({
        "class_type": "QwenImageDiffsynthControlnet",
        "inputs": { "model": upstream, "model_patch": ["30", 0], "vae": ["3", 0], "image": ["31", 0], "strength": strength }
    });
    wf["7"]["inputs"]["model"] = json!(["32", 0]);
}

/// Krea 2 Turbo, as in ComfyUI's `image_krea2_turbo_t2i` template: UNet
/// (`.gguf` via UnetLoaderGGUF), Qwen3-VL-4B text encoder (`krea2` CLIP type),
/// Qwen-Image VAE, 8 steps at cfg 1 with a zeroed negative. Uses the `krea_*`
/// settings so switching profiles never overwrites the Z-Image ones; explicit
/// per-request steps / cfg / LoRA strength still win.
fn build_krea2_workflow(cfg: &AppConfig, p: &WorkflowParams) -> Value {
    let s = &cfg.pipeline;
    let lora_name = s.krea_lora.trim();
    let lora_str = p.lora_strength.unwrap_or(s.krea_lora_strength);
    let neg = p.negative_prompt.as_deref().unwrap_or("").trim();
    let use_cfg = p.cfg.unwrap_or(s.krea_cfg);
    let negative = if neg.is_empty() || use_cfg <= 1.0 {
        json!({ "class_type": "ConditioningZeroOut", "inputs": { "conditioning": ["4", 0] } })
    } else {
        json!({ "class_type": "CLIPTextEncode", "inputs": { "text": neg, "clip": ["2", 0] } })
    };
    let mut wf = json!({
        "1": unet_loader_node(&s.krea_unet),
        "2": { "class_type": "CLIPLoader", "inputs": { "clip_name": s.krea_clip, "type": "krea2", "device": "default" } },
        "3": { "class_type": "VAELoader", "inputs": { "vae_name": s.krea_vae } },
        "4": { "class_type": "CLIPTextEncode", "inputs": { "text": p.prompt, "clip": ["2", 0] } },
        "5": negative,
        "6": { "class_type": "EmptyLatentImage", "inputs": { "width": p.width, "height": p.height, "batch_size": p.batch.clamp(1, 4) } },
        "8": {
            "class_type": "KSampler",
            "inputs": {
                "seed": p.seed,
                "steps": p.steps.unwrap_or(s.krea_steps),
                "cfg": use_cfg,
                "sampler_name": p.sampler.as_deref().filter(|x| !x.is_empty()).unwrap_or(&s.krea_sampler),
                "scheduler": p.scheduler.as_deref().filter(|x| !x.is_empty()).unwrap_or(&s.krea_scheduler),
                "denoise": p.denoise,
                "model": ["1", 0],
                "positive": ["4", 0],
                "negative": ["5", 0],
                "latent_image": ["6", 0]
            }
        },
        "9": { "class_type": "VAEDecode", "inputs": { "samples": ["8", 0], "vae": ["3", 0] } },
        "10": { "class_type": "SaveImage", "inputs": { "images": ["9", 0], "filename_prefix": "polypix64" } }
    });
    attach_init_mask(&mut wf, p);
    if lora_str != 0.0 && !lora_name.is_empty() {
        wf["11"] = json!({
            "class_type": "LoraLoaderModelOnly",
            "inputs": { "lora_name": lora_name, "strength_model": lora_str, "model": ["1", 0] }
        });
        wf["8"]["inputs"]["model"] = json!(["11", 0]);
    }
    wf
}

fn unet_loader_node(name: &str) -> Value {
    if name.trim().to_ascii_lowercase().ends_with(".gguf") {
        json!({ "class_type": "UnetLoaderGGUF", "inputs": { "unet_name": name } })
    } else {
        json!({ "class_type": "UNETLoader", "inputs": { "unet_name": name, "weight_dtype": "default" } })
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_wan_workflow(
    cfg: &AppConfig,
    prompt: &str,
    width: u32,
    height: u32,
    length: u32,
    seed: u64,
    init_image: Option<&str>,
    steps: Option<u32>,
    cfg_override: Option<f64>,
    shift_override: Option<f64>,
    negative_prompt: Option<&str>,
    lock_end_frame: bool,
) -> Value {
    build_wan_workflow_ex(
        cfg, prompt, width, height, length, seed, init_image, steps, cfg_override, shift_override, negative_prompt,
        lock_end_frame, None,
    )
}

/// `end_image`: an explicit last frame (Wan 2.2 MoE first-last-frame), e.g. a
/// posed still the clip must reach. `lock_end_frame` without it ends on the
/// start image (loop lock).
#[allow(clippy::too_many_arguments)]
pub fn build_wan_workflow_ex(
    cfg: &AppConfig,
    prompt: &str,
    width: u32,
    height: u32,
    length: u32,
    seed: u64,
    init_image: Option<&str>,
    steps: Option<u32>,
    cfg_override: Option<f64>,
    shift_override: Option<f64>,
    negative_prompt: Option<&str>,
    lock_end_frame: bool,
    end_image: Option<&str>,
) -> Value {
    let end_image = end_image.filter(|x| !x.is_empty());
    let s = &cfg.pipeline;
    let use_steps = steps.unwrap_or(s.video_steps).max(1);
    let use_cfg = cfg_override.unwrap_or(s.video_cfg);
    let use_shift = shift_override.unwrap_or(s.wan_shift);
    let use_neg = negative_prompt
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .unwrap_or(&s.video_negative_prompt);

    if s.video_workflow_profile.eq_ignore_ascii_case("custom") {
        if let Ok(mut wf) = serde_json::from_str::<Value>(&s.custom_video_workflow_json) {
            let vars = [
                ("{{prompt}}", json!(prompt)),
                ("{{negative}}", json!(use_neg)),
                ("{{seed}}", json!(seed)),
                ("{{width}}", json!(width)),
                ("{{height}}", json!(height)),
                ("{{length}}", json!(length)),
                ("{{image}}", json!(init_image.unwrap_or(""))),
                ("{{end_image}}", json!(end_image.unwrap_or(if lock_end_frame { init_image.unwrap_or("") } else { "" }))),
                ("{{steps}}", json!(use_steps)),
                ("{{cfg}}", json!(use_cfg)),
                ("{{shift}}", json!(use_shift)),
                ("{{sampler}}", json!(s.video_sampler)),
                ("{{scheduler}}", json!(s.video_scheduler)),
                ("{{unet}}", json!(s.wan_unet)),
                ("{{unet_low}}", json!(s.wan_unet_low)),
                ("{{clip}}", json!(s.wan_clip)),
                ("{{vae}}", json!(s.wan_vae)),
                ("{{lora}}", json!(s.video_lora)),
            ];
            substitute_placeholders(&mut wf, &vars);
            return wf;
        }
    }

    let is_moe = s.video_workflow_profile.eq_ignore_ascii_case("wan22_i2v_14b_moe");

    if is_moe {
        let low_unet = if !s.wan_unet_low.trim().is_empty() {
            s.wan_unet_low.as_str()
        } else {
            s.wan_unet.as_str()
        };
        let split_step = (use_steps / 2).max(1).min(use_steps.saturating_sub(1).max(1));
        let valid_init = init_image.filter(|x| !x.is_empty());
        let use_first_last = (lock_end_frame || end_image.is_some()) && valid_init.is_some();
        let mut wf = json!({
            "1": unet_loader_node(&s.wan_unet),
            "1b": unet_loader_node(low_unet),
            "2": { "class_type": "CLIPLoader", "inputs": { "clip_name": s.wan_clip, "type": "wan", "device": "default" } },
            "3": { "class_type": "VAELoader", "inputs": { "vae_name": s.wan_vae } },
            "4": { "class_type": "CLIPTextEncode", "inputs": { "text": prompt, "clip": ["2", 0] } },
            "5": { "class_type": "CLIPTextEncode", "inputs": { "text": use_neg, "clip": ["2", 0] } },
            "7": {
                "class_type": if use_first_last { "WanFirstLastFrameToVideo" } else { "WanImageToVideo" },
                "inputs": {
                    "positive": ["4", 0],
                    "negative": ["5", 0],
                    "vae": ["3", 0],
                    "width": width,
                    "height": height,
                    "length": length,
                    "batch_size": 1
                }
            }
        });
        if let Some(init_img) = valid_init {
            wf["20"] = json!({ "class_type": "LoadImage", "inputs": { "image": init_img } });
            wf["7"]["inputs"]["start_image"] = json!(["20", 0]);
            if let Some(end) = end_image {
                wf["21"] = json!({ "class_type": "LoadImage", "inputs": { "image": end } });
                wf["7"]["inputs"]["end_image"] = json!(["21", 0]);
            } else if use_first_last {
                wf["7"]["inputs"]["end_image"] = json!(["20", 0]);
            }
        }

        let mut hi_ref = json!(["1", 0]);
        if !s.video_accel_lora_high.trim().is_empty() && s.video_accel_lora_strength != 0.0 {
            wf["11"] = json!({
                "class_type": "LoraLoaderModelOnly",
                "inputs": { "lora_name": s.video_accel_lora_high, "strength_model": s.video_accel_lora_strength, "model": hi_ref }
            });
            hi_ref = json!(["11", 0]);
        }
        if !s.video_lora.trim().is_empty() && s.video_lora_strength != 0.0 {
            wf["12"] = json!({
                "class_type": "LoraLoaderModelOnly",
                "inputs": { "lora_name": s.video_lora, "strength_model": s.video_lora_strength, "model": hi_ref }
            });
            hi_ref = json!(["12", 0]);
        }
        wf["6"] = json!({ "class_type": "ModelSamplingSD3", "inputs": { "shift": use_shift, "model": hi_ref } });

        let mut lo_ref = json!(["1b", 0]);
        if !s.video_accel_lora_low.trim().is_empty() && s.video_accel_lora_strength != 0.0 {
            wf["13"] = json!({
                "class_type": "LoraLoaderModelOnly",
                "inputs": { "lora_name": s.video_accel_lora_low, "strength_model": s.video_accel_lora_strength, "model": lo_ref }
            });
            lo_ref = json!(["13", 0]);
        }
        if !s.video_lora.trim().is_empty() && s.video_lora_strength != 0.0 {
            wf["14"] = json!({
                "class_type": "LoraLoaderModelOnly",
                "inputs": { "lora_name": s.video_lora, "strength_model": s.video_lora_strength, "model": lo_ref }
            });
            lo_ref = json!(["14", 0]);
        }
        wf["6b"] = json!({ "class_type": "ModelSamplingSD3", "inputs": { "shift": use_shift, "model": lo_ref } });

        wf["8"] = json!({
            "class_type": "KSamplerAdvanced",
            "inputs": {
                "add_noise": "enable",
                "noise_seed": seed,
                "steps": use_steps,
                "cfg": use_cfg,
                "sampler_name": s.video_sampler,
                "scheduler": s.video_scheduler,
                "start_at_step": 0,
                "end_at_step": split_step,
                "return_with_leftover_noise": "enable",
                "model": ["6", 0],
                "positive": ["7", 0],
                "negative": ["7", 1],
                "latent_image": ["7", 2]
            }
        });
        wf["8b"] = json!({
            "class_type": "KSamplerAdvanced",
            "inputs": {
                "add_noise": "disable",
                "noise_seed": seed,
                "steps": use_steps,
                "cfg": use_cfg,
                "sampler_name": s.video_sampler,
                "scheduler": s.video_scheduler,
                "start_at_step": split_step,
                "end_at_step": use_steps,
                "return_with_leftover_noise": "disable",
                "model": ["6b", 0],
                "positive": ["7", 0],
                "negative": ["7", 1],
                "latent_image": ["8", 0]
            }
        });
        wf["9"] = json!({ "class_type": "VAEDecode", "inputs": { "samples": ["8b", 0], "vae": ["3", 0] } });
        wf["10"] = json!({ "class_type": "SaveImage", "inputs": { "images": ["9", 0], "filename_prefix": "polypix64vid" } });
        return wf;
    }

    let mut wf = json!({
        "1": unet_loader_node(&s.wan_unet),
        "2": { "class_type": "CLIPLoader", "inputs": { "clip_name": s.wan_clip, "type": "wan", "device": "default" } },
        "3": { "class_type": "VAELoader", "inputs": { "vae_name": s.wan_vae } },
        "4": { "class_type": "CLIPTextEncode", "inputs": { "text": prompt, "clip": ["2", 0] } },
        "5": { "class_type": "CLIPTextEncode", "inputs": { "text": use_neg, "clip": ["2", 0] } },
        "6": { "class_type": "ModelSamplingSD3", "inputs": { "shift": use_shift, "model": ["1", 0] } },
        "7": { "class_type": "Wan22ImageToVideoLatent", "inputs": { "vae": ["3", 0], "width": width, "height": height, "length": length, "batch_size": 1 } },
        "8": {
            "class_type": "KSampler",
            "inputs": {
                "seed": seed,
                "steps": use_steps,
                "cfg": use_cfg,
                "sampler_name": s.video_sampler,
                "scheduler": s.video_scheduler,
                "denoise": 1.0,
                "model": ["6", 0],
                "positive": ["4", 0],
                "negative": ["5", 0],
                "latent_image": ["7", 0]
            }
        },
        "9": { "class_type": "VAEDecode", "inputs": { "samples": ["8", 0], "vae": ["3", 0] } },
        "10": { "class_type": "SaveImage", "inputs": { "images": ["9", 0], "filename_prefix": "polypix64vid" } }
    });
    if let Some(init_img) = init_image.filter(|x| !x.is_empty()) {
        wf["20"] = json!({ "class_type": "LoadImage", "inputs": { "image": init_img } });
        wf["7"]["inputs"]["start_image"] = json!(["20", 0]);
    }
    if !s.video_lora.trim().is_empty() && s.video_lora_strength != 0.0 {
        wf["11"] = json!({
            "class_type": "LoraLoaderModelOnly",
            "inputs": { "lora_name": s.video_lora, "strength_model": s.video_lora_strength, "model": ["1", 0] }
        });
        wf["6"]["inputs"]["model"] = json!(["11", 0]);
    }
    wf
}

fn extract_node_choices(info: &Value, node: &str, field: &str) -> Vec<String> {
    info.get(node)
        .and_then(|n| n.get("input"))
        .and_then(|i| i.get("required"))
        .and_then(|r| r.get(field))
        .and_then(|f| f.as_array())
        .and_then(|arr| arr.first())
        .and_then(|list| list.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_object_info(info: &Value, cfg: &AppConfig) -> ComfyModels {
    let diffusion_models = extract_node_choices(info, "UNETLoader", "unet_name");
    let gguf_models = extract_node_choices(info, "UnetLoaderGGUF", "unet_name");
    let checkpoints = extract_node_choices(info, "CheckpointLoaderSimple", "ckpt_name");
    let text_encoders = extract_node_choices(info, "CLIPLoader", "clip_name");
    let vae = extract_node_choices(info, "VAELoader", "vae_name");

    let mut lora_set = BTreeSet::new();
    for l in extract_node_choices(info, "LoraLoaderModelOnly", "lora_name") {
        lora_set.insert(l);
    }
    for l in extract_node_choices(info, "LoraLoader", "lora_name") {
        lora_set.insert(l);
    }
    let loras: Vec<String> = lora_set.into_iter().collect();

    let mut samplers = extract_node_choices(info, "KSampler", "sampler_name");
    if samplers.is_empty() {
        samplers = DEFAULT_SAMPLERS.iter().map(|s| (*s).to_string()).collect();
    }
    let mut schedulers = extract_node_choices(info, "KSampler", "scheduler");
    if schedulers.is_empty() {
        schedulers = DEFAULT_SCHEDULERS.iter().map(|s| (*s).to_string()).collect();
    }

    let required_nodes = [
        "UNETLoader",
        "CLIPLoader",
        "VAELoader",
        "ModelSamplingAuraFlow",
        "KSampler",
        "VAEDecode",
        "SaveImage",
    ];
    let mut nodes_present = Vec::new();
    let mut missing_nodes = Vec::new();
    for node in required_nodes {
        if info.get(node).is_some() {
            nodes_present.push(node.to_string());
        } else {
            missing_nodes.push(node.to_string());
        }
    }

    let checks = build_model_checks(
        true,
        &nodes_present,
        &missing_nodes,
        &diffusion_models,
        &gguf_models,
        &checkpoints,
        &text_encoders,
        &vae,
        &loras,
        cfg,
    );

    ComfyModels {
        ok: true,
        source: "comfy_api".to_string(),
        diffusion_models,
        gguf_models,
        checkpoints,
        loras,
        text_encoders,
        vae,
        samplers,
        schedulers,
        nodes_present,
        missing_nodes,
        checks,
    }
}

fn scan_dir_models(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if MODEL_EXTS.contains(&ext.to_ascii_lowercase().as_str()) {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        out.push(name.to_string());
                    }
                }
            }
        }
    }
    out.sort();
    out
}

fn scan_comfy_dir_models(comfy_dir: &Path, cfg: &AppConfig) -> ComfyModels {
    let models = comfy_dir.join("models");
    let diffusion_models = scan_dir_models(&models.join("diffusion_models"));
    let unet_gguf = scan_dir_models(&models.join("unet"));
    let checkpoints = scan_dir_models(&models.join("checkpoints"));
    let loras = scan_dir_models(&models.join("loras"));
    let text_encoders = scan_dir_models(&models.join("text_encoders"));
    let vae = scan_dir_models(&models.join("vae"));
    let checks = build_model_checks(
        false,
        &[],
        &[],
        &diffusion_models,
        &unet_gguf,
        &checkpoints,
        &text_encoders,
        &vae,
        &loras,
        cfg,
    );
    ComfyModels {
        ok: false,
        source: "disk_scan".to_string(),
        diffusion_models,
        gguf_models: unet_gguf,
        checkpoints,
        loras,
        text_encoders,
        vae,
        samplers: DEFAULT_SAMPLERS.iter().map(|s| (*s).to_string()).collect(),
        schedulers: DEFAULT_SCHEDULERS.iter().map(|s| (*s).to_string()).collect(),
        nodes_present: vec![],
        missing_nodes: vec![],
        checks,
    }
}

fn offline_models(cfg: &AppConfig, url: &str) -> ComfyModels {
    let checks = vec![
        ModelCheck {
            id: "comfy_online".into(),
            label: "ComfyUI API".into(),
            ok: false,
            required: true,
            detail: format!("Offline — could not reach {url}"),
            folder: String::new(),
        },
        ModelCheck {
            id: "unet".into(),
            label: format!("UNet ({})", cfg.pipeline.unet),
            ok: false,
            required: true,
            detail: "Waiting for ComfyUI connection".into(),
            folder: "models/diffusion_models/".into(),
        },
        ModelCheck {
            id: "clip".into(),
            label: format!("Text Encoder ({})", cfg.pipeline.clip),
            ok: false,
            required: true,
            detail: "Waiting for ComfyUI connection".into(),
            folder: "models/text_encoders/".into(),
        },
        ModelCheck {
            id: "vae".into(),
            label: format!("VAE ({})", cfg.pipeline.vae),
            ok: false,
            required: true,
            detail: "Waiting for ComfyUI connection".into(),
            folder: "models/vae/".into(),
        },
    ];
    ComfyModels {
        ok: false,
        source: "offline".to_string(),
        diffusion_models: vec![],
        gguf_models: vec![],
        checkpoints: vec![],
        loras: vec![],
        text_encoders: vec![],
        vae: vec![],
        samplers: DEFAULT_SAMPLERS.iter().map(|s| (*s).to_string()).collect(),
        schedulers: DEFAULT_SCHEDULERS.iter().map(|s| (*s).to_string()).collect(),
        nodes_present: vec![],
        missing_nodes: vec![],
        checks,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_model_checks(
    online: bool,
    nodes_present: &[String],
    missing_nodes: &[String],
    diffusion_models: &[String],
    gguf_models: &[String],
    checkpoints: &[String],
    text_encoders: &[String],
    vae: &[String],
    loras: &[String],
    cfg: &AppConfig,
) -> Vec<ModelCheck> {
    let has_name = |list: &[String], target: &str| -> bool {
        let set: HashSet<&str> = list.iter().map(|s| s.as_str()).collect();
        set.contains(target) || (!list.is_empty() && target.is_empty())
    };
    let unet_ok = has_name(diffusion_models, &cfg.pipeline.unet)
        || has_name(gguf_models, &cfg.pipeline.unet)
        || !diffusion_models.is_empty()
        || !gguf_models.is_empty()
        || !checkpoints.is_empty();
    let unet_exact = has_name(diffusion_models, &cfg.pipeline.unet) || has_name(gguf_models, &cfg.pipeline.unet);
    let clip_ok = has_name(text_encoders, &cfg.pipeline.clip) || !text_encoders.is_empty();
    let clip_exact = has_name(text_encoders, &cfg.pipeline.clip);
    let vae_ok = has_name(vae, &cfg.pipeline.vae) || !vae.is_empty();
    let vae_exact = has_name(vae, &cfg.pipeline.vae);
    let lora_ok = cfg.pipeline.lora.trim().is_empty() || has_name(loras, &cfg.pipeline.lora);

    let mut checks = vec![ModelCheck {
        id: "comfy_online".into(),
        label: "ComfyUI API".into(),
        ok: online,
        required: true,
        detail: if online {
            "Connected and responding".into()
        } else {
            "ComfyUI server offline (showing disk scan)".into()
        },
        folder: String::new(),
    }];

    if online {
        checks.push(ModelCheck {
            id: "nodes".into(),
            label: "Core ComfyUI Nodes".into(),
            ok: missing_nodes.is_empty(),
            required: true,
            detail: if missing_nodes.is_empty() {
                format!("{} required nodes ready", nodes_present.len())
            } else {
                format!("Missing nodes: {}", missing_nodes.join(", "))
            },
            folder: "custom_nodes / ComfyUI core".into(),
        });
    }

    checks.push(ModelCheck {
        id: "unet".into(),
        label: format!("UNet / Diffusion ({})", cfg.pipeline.unet),
        ok: unet_ok,
        required: true,
        detail: if unet_exact {
            "Exact default model found".into()
        } else if unet_ok {
            format!(
                "Found {} model(s) — pick your preferred one in Settings",
                diffusion_models.len() + gguf_models.len() + checkpoints.len()
            )
        } else {
            format!("Place {} in models/diffusion_models/", cfg.pipeline.unet)
        },
        folder: "models/diffusion_models/".into(),
    });

    checks.push(ModelCheck {
        id: "clip".into(),
        label: format!("Text Encoder ({})", cfg.pipeline.clip),
        ok: clip_ok,
        required: true,
        detail: if clip_exact {
            "Exact text encoder found".into()
        } else if clip_ok {
            format!("Found {} encoder(s)", text_encoders.len())
        } else {
            format!("Place {} in models/text_encoders/", cfg.pipeline.clip)
        },
        folder: "models/text_encoders/".into(),
    });

    checks.push(ModelCheck {
        id: "vae".into(),
        label: format!("VAE ({})", cfg.pipeline.vae),
        ok: vae_ok,
        required: true,
        detail: if vae_exact {
            "Exact VAE found".into()
        } else if vae_ok {
            format!("Found {} VAE(s)", vae.len())
        } else {
            format!("Place {} in models/vae/", cfg.pipeline.vae)
        },
        folder: "models/vae/".into(),
    });

    checks.push(ModelCheck {
        id: "lora".into(),
        label: format!("Pixel-Art LoRA ({})", cfg.pipeline.lora),
        ok: lora_ok,
        required: false,
        detail: if lora_ok {
            "Pixel-art LoRA ready".into()
        } else {
            format!("Optional: place {} in models/loras/", cfg.pipeline.lora)
        },
        folder: "models/loras/".into(),
    });

    checks
}

fn parse_host_port(url: &str) -> (String, u16) {
    let stripped = url
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("127.0.0.1:8188");
    if let Some((h, p)) = stripped.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return (h.to_string(), port);
        }
    }
    (stripped.to_string(), 8188)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_builder_includes_lora_and_mask() {
        let cfg = AppConfig::default();
        let wf = build_image_workflow(
            &cfg,
            &WorkflowParams {
                prompt: "16bit wizard".into(),
                width: 1024,
                height: 1024,
                seed: 42,
                steps: None,
                cfg: None,
                batch: 1,
                init_image: Some("init.png".into()),
                mask_image: Some("mask.png".into()),
                denoise: 0.55,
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
        );
        assert_eq!(wf["11"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(wf["7"]["inputs"]["model"], json!(["11", 0]));
        assert_eq!(wf["22"]["class_type"], "LoadImageMask");
        assert_eq!(wf["8"]["inputs"]["latent_image"], json!(["23", 0]));
    }

    #[test]
    fn object_info_parser_extracts_models_and_checks() {
        let cfg = AppConfig::default();
        let info = json!({
            "UNETLoader": { "input": { "required": { "unet_name": [["z_image_turbo_fp8_e4m3fn.safetensors"]] } } },
            "UnetLoaderGGUF": { "input": { "required": { "unet_name": [["z_image_turbo-Q4_K_M.gguf"]] } } },
            "CheckpointLoaderSimple": { "input": { "required": { "ckpt_name": [["sdxl_pixel.safetensors"]] } } },
            "CLIPLoader": { "input": { "required": { "clip_name": [["qwen_3_4b_fp8_mixed.safetensors"]] } } },
            "VAELoader": { "input": { "required": { "vae_name": [["ae.safetensors"]] } } },
            "LoraLoaderModelOnly": { "input": { "required": { "lora_name": [["pixel_art_style_z_image_turbo.safetensors"]] } } },
            "KSampler": { "input": { "required": {
                "sampler_name": [["res_multistep", "euler"]],
                "scheduler": [["simple", "normal"]]
            } } },
            "ModelSamplingAuraFlow": {},
            "VAEDecode": {},
            "SaveImage": {}
        });
        let parsed = parse_object_info(&info, &cfg);
        assert!(parsed.ok);
        assert_eq!(parsed.diffusion_models, vec!["z_image_turbo_fp8_e4m3fn.safetensors"]);
        assert_eq!(parsed.gguf_models, vec!["z_image_turbo-Q4_K_M.gguf"]);
        assert_eq!(parsed.checkpoints, vec!["sdxl_pixel.safetensors"]);
        assert!(parsed.missing_nodes.is_empty());
        assert!(parsed.checks.iter().all(|c| c.ok));
    }

    #[test]
    fn krea2_profile_builds_the_krea_turbo_graph_from_its_own_settings() {
        let cfg = AppConfig::default();
        let p = WorkflowParams {
            prompt: "pixel art mossy stone".into(),
            width: 1024,
            height: 1024,
            seed: 5,
            batch: 1,
            denoise: 1.0,
            profile: Some("krea2".into()),
            ..Default::default()
        };
        let wf = build_image_workflow(&cfg, &p);
        assert_eq!(wf["1"]["class_type"], "UnetLoaderGGUF");
        assert_eq!(wf["1"]["inputs"]["unet_name"], "krea2_turbo-Q4_K_S.gguf");
        assert_eq!(wf["2"]["inputs"]["type"], "krea2");
        assert_eq!(wf["2"]["inputs"]["clip_name"], "qwen3vl_4b_fp8_scaled.safetensors");
        assert_eq!(wf["3"]["inputs"]["vae_name"], "qwen_image_vae.safetensors");
        assert_eq!(wf["5"]["class_type"], "ConditioningZeroOut");
        assert_eq!(wf["6"]["class_type"], "EmptyLatentImage");
        assert_eq!(wf["8"]["inputs"]["steps"], json!(8));
        assert_eq!(wf["8"]["inputs"]["cfg"], json!(1.0));
        assert_eq!(wf["8"]["inputs"]["sampler_name"], "euler");
        assert_eq!(wf["11"]["inputs"]["lora_name"], "k2-pixel64.safetensors");
        assert_eq!(wf["8"]["inputs"]["model"], json!(["11", 0]));
        // Z-Image settings are untouched and still drive the default profile.
        let z = build_image_workflow(&cfg, &WorkflowParams { profile: None, ..p.clone() });
        assert_eq!(z["2"]["inputs"]["type"], "lumina2");
        assert_eq!(z["1"]["inputs"]["unet_name"], json!(cfg.pipeline.unet));

        // fp8 safetensors use the plain UNet loader; LoRA strength 0 drops the LoRA; img2img works.
        let mut fp8 = AppConfig::default();
        fp8.pipeline.krea_unet = "krea2_turbo_fp8_scaled.safetensors".into();
        let wf = build_image_workflow(
            &fp8,
            &WorkflowParams { lora_strength: Some(0.0), init_image: Some("in.png".into()), denoise: 0.6, ..p },
        );
        assert_eq!(wf["1"]["class_type"], "UNETLoader");
        assert!(wf.get("11").is_none());
        assert_eq!(wf["8"]["inputs"]["latent_image"], json!(["21", 0]));
        assert_eq!(wf["8"]["inputs"]["denoise"], json!(0.6));
    }

    #[test]
    fn pose_control_image_attaches_fun_controlnet_patch() {
        let cfg = AppConfig::default();
        let base = WorkflowParams { prompt: "knight".into(), width: 1536, height: 512, seed: 1, batch: 1, denoise: 1.0, ..Default::default() };
        let plain = build_image_workflow(&cfg, &base);
        assert!(plain.get("32").is_none());

        let p = WorkflowParams { control_image: Some("pose.png".into()), control_strength: Some(0.7), ..base };
        let wf = build_image_workflow(&cfg, &p);
        assert_eq!(wf["30"]["class_type"], "ModelPatchLoader");
        assert_eq!(wf["30"]["inputs"]["name"], json!(cfg.pipeline.controlnet_patch));
        assert_eq!(wf["31"]["inputs"]["image"], "pose.png");
        assert_eq!(wf["32"]["class_type"], "QwenImageDiffsynthControlnet");
        assert_eq!(wf["32"]["inputs"]["strength"], json!(0.7));
        assert_eq!(wf["32"]["inputs"]["vae"], json!(["3", 0]));
        // LoRA -> ControlNet patch -> AuraFlow shift -> sampler.
        assert_eq!(wf["32"]["inputs"]["model"], json!(["11", 0]));
        assert_eq!(wf["7"]["inputs"]["model"], json!(["32", 0]));

        let mut no_patch = AppConfig::default();
        no_patch.pipeline.controlnet_patch.clear();
        assert!(build_image_workflow(&no_patch, &p).get("32").is_none());
    }

    #[test]
    fn wan_workflow_applies_overrides() {
        let mut cfg = AppConfig::default();
        cfg.pipeline.video_workflow_profile = "wan22_ti2v_5b".into();
        cfg.pipeline.video_lora = "wan2.2_4step.safetensors".into();
        cfg.pipeline.video_lora_strength = 0.85;
        let wf = build_wan_workflow(&cfg, "walk", 480, 480, 17, 99, None, Some(12), Some(3.5), Some(5.5), Some("no blur"), false);
        assert_eq!(wf["8"]["inputs"]["steps"], json!(12));
        assert_eq!(wf["8"]["inputs"]["cfg"], json!(3.5));
        assert_eq!(wf["6"]["inputs"]["shift"], json!(5.5));
        assert_eq!(wf["5"]["inputs"]["text"], json!("no blur"));
        assert_eq!(wf["11"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(wf["6"]["inputs"]["model"], json!(["11", 0]));
    }

    #[test]
    fn wan_moe_workflow_builds_gguf_dual_stage_graph() {
        let mut cfg = AppConfig::default();
        cfg.pipeline.video_workflow_profile = "wan22_i2v_14b_moe".into();
        cfg.pipeline.wan_unet = "Wan2.2-I2V-A14B-HighNoise-Q4_K_S.gguf".into();
        cfg.pipeline.wan_unet_low = "Wan2.2-I2V-A14B-LowNoise-Q4_K_S.gguf".into();
        cfg.pipeline.wan_vae = "wan_2.1_vae.safetensors".into();
        cfg.pipeline.wan_shift = 5.0;
        cfg.pipeline.video_steps = 4;
        cfg.pipeline.video_cfg = 1.0;
        cfg.pipeline.video_sampler = "ddim".into();
        cfg.pipeline.video_accel_lora_high = "lightx2v_high.safetensors".into();
        cfg.pipeline.video_accel_lora_low = "lightx2v_low.safetensors".into();
        cfg.pipeline.video_lora = "wan2.2_animate_adapter_model.safetensors".into();

        let wf = build_wan_workflow(&cfg, "slash", 512, 512, 33, 42, Some("plate.png"), None, None, None, None, false);
        assert_eq!(wf["1"]["class_type"], "UnetLoaderGGUF");
        assert_eq!(wf["1b"]["class_type"], "UnetLoaderGGUF");
        assert_eq!(wf["7"]["class_type"], "WanImageToVideo");
        assert_eq!(wf["7"]["inputs"]["start_image"], json!(["20", 0]));
        assert_eq!(wf["11"]["inputs"]["lora_name"], json!("lightx2v_high.safetensors"));
        assert_eq!(wf["12"]["inputs"]["lora_name"], json!("wan2.2_animate_adapter_model.safetensors"));
        assert_eq!(wf["12"]["inputs"]["model"], json!(["11", 0]));
        assert_eq!(wf["6"]["inputs"]["model"], json!(["12", 0]));
        assert_eq!(wf["13"]["inputs"]["lora_name"], json!("lightx2v_low.safetensors"));
        assert_eq!(wf["14"]["inputs"]["lora_name"], json!("wan2.2_animate_adapter_model.safetensors"));
        assert_eq!(wf["14"]["inputs"]["model"], json!(["13", 0]));
        assert_eq!(wf["6b"]["inputs"]["model"], json!(["14", 0]));
        assert_eq!(wf["8"]["class_type"], "KSamplerAdvanced");
        assert_eq!(wf["8"]["inputs"]["start_at_step"], json!(0));
        assert_eq!(wf["8"]["inputs"]["end_at_step"], json!(2));
        assert_eq!(wf["8"]["inputs"]["noise_seed"], json!(42));
        assert_eq!(wf["8b"]["class_type"], "KSamplerAdvanced");
        assert_eq!(wf["8b"]["inputs"]["start_at_step"], json!(2));
        assert_eq!(wf["8b"]["inputs"]["end_at_step"], json!(4));
        assert_eq!(wf["8b"]["inputs"]["latent_image"], json!(["8", 0]));
        assert_eq!(wf["9"]["inputs"]["samples"], json!(["8b", 0]));
    }

    #[test]
    fn multi_model_workflows_and_custom_placeholders() {
        let mut cfg = AppConfig::default();
        let base_p = WorkflowParams {
            prompt: "pixel hero".into(),
            width: 1024,
            height: 1024,
            seed: 777,
            steps: Some(20),
            cfg: Some(7.0),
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
            negative_prompt: Some("blur".into()),
            ..Default::default()
        };

        cfg.pipeline.workflow_profile = "gguf".into();
        let wf_gguf = build_image_workflow(&cfg, &base_p);
        assert_eq!(wf_gguf["1"]["class_type"], "UnetLoaderGGUF");

        cfg.pipeline.workflow_profile = "sdxl".into();
        let wf_sdxl = build_image_workflow(&cfg, &base_p);
        assert_eq!(wf_sdxl["1"]["class_type"], "CheckpointLoaderSimple");
        assert_eq!(wf_sdxl["6"]["class_type"], "EmptyLatentImage");

        cfg.pipeline.workflow_profile = "flux".into();
        cfg.pipeline.clip_2 = "t5xxl_fp8.safetensors".into();
        let wf_flux = build_image_workflow(&cfg, &base_p);
        assert_eq!(wf_flux["2"]["class_type"], "DualCLIPLoader");
        assert_eq!(wf_flux["7"]["class_type"], "FluxGuidance");

        cfg.pipeline.workflow_profile = "custom".into();
        cfg.pipeline.custom_workflow_json = json!({
            "3": { "class_type": "KSampler", "inputs": { "seed": "{{seed}}", "steps": "{{steps}}" } },
            "6": { "class_type": "CLIPTextEncode", "inputs": { "text": "style: {{prompt}}" } },
            "99": { "class_type": "SaveImage", "inputs": { "images": ["8", 0] } }
        })
        .to_string();
        let wf_cust = build_image_workflow(&cfg, &base_p);
        assert_eq!(wf_cust["3"]["inputs"]["seed"], json!(777));
        assert_eq!(wf_cust["3"]["inputs"]["steps"], json!(20));
        assert_eq!(wf_cust["6"]["inputs"]["text"], json!("style: pixel hero"));
        assert_eq!(detect_save_node(&wf_cust, ""), "99");
        assert_eq!(detect_save_node(&wf_cust, "6"), "6");
    }

    #[test]
    fn custom_video_workflow_and_default_14b_moe() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.pipeline.workflow_profile, "z_image_turbo");
        assert_eq!(cfg.pipeline.video_workflow_profile, "wan22_i2v_14b_moe");

        let wf_def = build_wan_workflow(&cfg, "walk", 512, 512, 21, 99, Some("hero.png"), None, None, None, None, false);
        assert_eq!(wf_def["1"]["class_type"], "UnetLoaderGGUF");
        assert_eq!(wf_def["1b"]["class_type"], "UnetLoaderGGUF");
        assert_eq!(wf_def["7"]["class_type"], "WanImageToVideo");
        assert_eq!(wf_def["8"]["class_type"], "KSamplerAdvanced");
        assert_eq!(wf_def["8"]["inputs"]["steps"], json!(4));

        cfg.pipeline.video_workflow_profile = "wan22_ti2v_5b".into();
        let wf_5b = build_wan_workflow(&cfg, "walk", 512, 512, 21, 99, Some("hero.png"), None, None, None, None, false);
        assert_eq!(wf_5b["7"]["class_type"], "Wan22ImageToVideoLatent");
        assert_eq!(wf_5b["8"]["class_type"], "KSampler");

        cfg.pipeline.video_workflow_profile = "custom".into();
        cfg.pipeline.custom_video_workflow_json = json!({
            "5": { "class_type": "CLIPTextEncode", "inputs": { "text": "{{prompt}}" } },
            "7": { "class_type": "LoadImage", "inputs": { "image": "{{image}}" } },
            "8": { "class_type": "KSampler", "inputs": { "seed": "{{seed}}", "steps": "{{steps}}", "length": "{{length}}" } },
            "42": { "class_type": "SaveImage", "inputs": { "images": ["8", 0] } }
        })
        .to_string();
        let wf_cust = build_wan_workflow(&cfg, "jump", 512, 512, 33, 555, Some("ninja.png"), Some(6), None, None, None, false);
        assert_eq!(wf_cust["5"]["inputs"]["text"], json!("jump"));
        assert_eq!(wf_cust["7"]["inputs"]["image"], json!("ninja.png"));
        assert_eq!(wf_cust["8"]["inputs"]["seed"], json!(555));
        assert_eq!(wf_cust["8"]["inputs"]["steps"], json!(6));
        assert_eq!(wf_cust["8"]["inputs"]["length"], json!(33));
        assert_eq!(detect_save_node(&wf_cust, ""), "42");
    }

    #[test]
    fn test_build_wan_moe_loop_lock_uses_first_last_frame_node() {
        let mut cfg = AppConfig::default();
        cfg.pipeline.video_workflow_profile = "wan22_i2v_14b_moe".into();

        let wf_locked = build_wan_workflow(&cfg, "walk", 512, 512, 21, 99, Some("start.png"), None, None, None, None, true);
        assert_eq!(wf_locked["7"]["class_type"], "WanFirstLastFrameToVideo");
        assert_eq!(wf_locked["7"]["inputs"]["start_image"], json!(["20", 0]));
        assert_eq!(wf_locked["7"]["inputs"]["end_image"], json!(["20", 0]));

        let wf_unlocked = build_wan_workflow(&cfg, "walk", 512, 512, 21, 99, Some("start.png"), None, None, None, None, false);
        assert_eq!(wf_unlocked["7"]["class_type"], "WanImageToVideo");
        assert_eq!(wf_unlocked["7"]["inputs"]["start_image"], json!(["20", 0]));
        assert!(wf_unlocked["7"]["inputs"].get("end_image").is_none());

        // A posed end frame: first-last-frame with its own image.
        let wf_pose = build_wan_workflow_ex(&cfg, "crouch", 512, 512, 21, 99, Some("start.png"), None, None, None, None, false, Some("pose.png"));
        assert_eq!(wf_pose["7"]["class_type"], "WanFirstLastFrameToVideo");
        assert_eq!(wf_pose["7"]["inputs"]["end_image"], json!(["21", 0]));
        assert_eq!(wf_pose["21"]["inputs"]["image"], "pose.png");
        let wf_no_init = build_wan_workflow(&cfg, "walk", 512, 512, 21, 99, None, None, None, None, None, true);
        assert_eq!(wf_no_init["7"]["class_type"], "WanImageToVideo");
        assert!(wf_no_init["7"]["inputs"].get("end_image").is_none());
    }

    #[test]
    fn detect_and_build_comfy_ben3_workflows() {
        let info_rmbg = json!({
            "RMBG": {
                "input": { "required": { "model": [["RMBG-2.0", "BEN3"]] } }
            }
        });
        let n1 = detect_ben3_node_from_info(&info_rmbg).expect("should detect RMBG BEN3");
        assert_eq!(n1.backend, "rmbg");
        assert_eq!(n1.model_name, "BEN3");
        let (wf1, save1) = build_comfy_ben3_workflow(&n1, "input.png");
        assert_eq!(wf1["2"]["class_type"], "RMBG");
        assert_eq!(wf1[&save1]["class_type"], "SaveImage");

        let info_native = json!({
            "BEN3ModelLoader": {
                "input": { "required": { "model_name": [["ben3_fp16.safetensors"]] } }
            },
            "BEN3RemoveBackground": {}
        });
        let n2 = detect_ben3_node_from_info(&info_native).expect("should detect native BEN3");
        assert_eq!(n2.backend, "ben3_native");
        let (wf2, save2) = build_comfy_ben3_workflow(&n2, "input.png");
        assert_eq!(wf2["2"]["class_type"], "BEN3ModelLoader");
        assert_eq!(wf2["3"]["class_type"], "BEN3RemoveBackground");
        assert_eq!(wf2[&save2]["class_type"], "SaveImage");
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Ben3NodeInfo {
    pub backend: String,
    pub model_name: String,
}

pub fn detect_ben3_node_from_info(info: &Value) -> Option<Ben3NodeInfo> {
    let rmbg_models = extract_node_choices(info, "RMBG", "model");
    if let Some(m) = rmbg_models.into_iter().find(|s| s.to_ascii_lowercase().contains("ben3")) {
        return Some(Ben3NodeInfo {
            backend: "rmbg".into(),
            model_name: m,
        });
    }
    if info.get("BEN3ModelLoader").is_some() && info.get("BEN3RemoveBackground").is_some() {
        let model_name = extract_node_choices(info, "BEN3ModelLoader", "model_name")
            .into_iter()
            .next()
            .unwrap_or_else(|| "ben3_fp16.safetensors".into());
        return Some(Ben3NodeInfo {
            backend: "ben3_native".into(),
            model_name,
        });
    }
    None
}

pub fn build_comfy_ben3_workflow(node: &Ben3NodeInfo, input_image_name: &str) -> (Value, String) {
    if node.backend == "rmbg" {
        let wf = json!({
            "1": { "class_type": "LoadImage", "inputs": { "image": input_image_name } },
            "2": { "class_type": "RMBG", "inputs": { "image": ["1", 0], "model": node.model_name } },
            "3": { "class_type": "SaveImage", "inputs": { "images": ["2", 0], "filename_prefix": "polypix_ben3" } }
        });
        (wf, "3".into())
    } else {
        let wf = json!({
            "1": { "class_type": "LoadImage", "inputs": { "image": input_image_name } },
            "2": { "class_type": "BEN3ModelLoader", "inputs": { "model_name": node.model_name, "precision": "auto", "image_size": 1024 } },
            "3": { "class_type": "BEN3RemoveBackground", "inputs": { "ben3_model": ["2", 0], "images": ["1", 0], "background": "transparent" } },
            "4": { "class_type": "SaveImage", "inputs": { "images": ["3", 0], "filename_prefix": "polypix_ben3" } }
        });
        (wf, "4".into())
    }
}
