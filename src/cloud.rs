use crate::config::{http_origin, AppConfig, CloudConfig};
use crate::pipeline;
use anyhow::{anyhow, bail, Result};
use base64::Engine as _;
use image::RgbaImage;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION};
use serde_json::{json, Value};
use std::{path::PathBuf, process::Stdio, time::Duration};
use uuid::Uuid;

pub struct CloudProviderSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    pub image_model: &'static str,
    pub video_model: &'static str,
}

pub const CLOUD_PROVIDERS: &[CloudProviderSpec] = &[
    CloudProviderSpec {
        id: "fal",
        name: "fal.ai (Flux / Wan / Kling)",
        base_url: "https://fal.run",
        image_model: "fal-ai/flux/schnell",
        video_model: "fal-ai/wan-i2v",
    },
    CloudProviderSpec {
        id: "replicate",
        name: "Replicate",
        base_url: "https://api.replicate.com/v1",
        image_model: "black-forest-labs/flux-schnell",
        video_model: "wan-video/wan-2.1-i2v-480p",
    },
    CloudProviderSpec {
        id: "seedance",
        name: "Seedance (BytePlus / Ark)",
        base_url: "https://ark.ap-southeast.bytepluses.com/api/v3",
        image_model: "seedream-3-0-t2i-250415",
        video_model: "seedance-1-0-pro-250528",
    },
    CloudProviderSpec {
        id: "kling",
        name: "Kling AI",
        base_url: "https://api.klingai.com/v1",
        image_model: "kling-v1-5",
        video_model: "kling-v1-6",
    },
    CloudProviderSpec {
        id: "wan_cloud",
        name: "Wan Cloud (DashScope)",
        base_url: "https://dashscope-intl.aliyuncs.com/api/v1",
        image_model: "wanx2.1-t2i-turbo",
        video_model: "wan2.1-i2v-turbo",
    },
    CloudProviderSpec {
        id: "openai_compat",
        name: "OpenAI-Compatible API",
        base_url: "https://api.openai.com/v1",
        image_model: "gpt-image-1",
        video_model: "",
    },
    CloudProviderSpec {
        id: "custom_http",
        name: "Custom HTTP Endpoint",
        base_url: "http://127.0.0.1:9000/generate",
        image_model: "default",
        video_model: "default",
    },
];

pub fn providers_json() -> Value {
    Value::Array(
        CLOUD_PROVIDERS
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "base_url": p.base_url,
                    "image_model": p.image_model,
                    "video_model": p.video_model,
                })
            })
            .collect(),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSource {
    Url(String),
    Base64(String),
}

struct VideoScratch(PathBuf);

impl Drop for VideoScratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone)]
pub struct CloudClient {
    api: reqwest::Client,
    http: reqwest::Client,
    poll_interval: Duration,
    poll_timeout: Duration,
    ffmpeg: PathBuf,
}

impl Default for CloudClient {
    fn default() -> Self {
        Self::new()
    }
}

impl CloudClient {
    pub fn new() -> Self {
        let client = || reqwest::Client::builder().timeout(Duration::from_secs(180));
        // Arbitrary extra headers may be secrets; never follow a redirect with them or
        // replay a prediction POST. Unsigned media downloads can still follow CDN redirects.
        let api = client().redirect(reqwest::redirect::Policy::none()).retry(reqwest::retry::never())
            .build()
            .expect("initialize cloud API client");
        let http = client().build().expect("initialize cloud media client");
        Self { api, http, poll_interval: Duration::from_secs(2), poll_timeout: Duration::from_secs(240), ffmpeg: "ffmpeg".into() }
    }

    pub async fn probe_health(&self, cfg: &AppConfig) -> Value {
        let c = &cfg.cloud;
        let has_key = !c.active_key().trim().is_empty();
        let has_url = !c.base_url.trim().is_empty();
        let ok = if c.provider == "custom_http" {
            has_url
        } else {
            has_key && has_url
        };
        let error = if !has_url {
            Some("Cloud base URL is empty".to_string())
        } else if !has_key && c.provider != "custom_http" {
            Some(format!("API key required for {}", c.provider))
        } else {
            None
        };
        json!({
            "ok": ok,
            "running": ok,
            "mode": "cloud",
            "provider": c.provider,
            "url": c.base_url,
            "has_api_key": has_key,
            "image_model": c.image_model,
            "video_model": c.video_model,
            "error": error,
        })
    }

    fn build_headers(&self, cfg: &CloudConfig) -> HeaderMap {
        let mut headers = HeaderMap::new();
        let key = cfg.active_key().trim();
        if !key.is_empty() {
            let val = if cfg.provider == "fal" {
                format!("Key {key}")
            } else {
                format!("Bearer {key}")
            };
            if let Ok(hv) = HeaderValue::from_str(&val) {
                headers.insert(AUTHORIZATION, hv);
            }
        }
        if !cfg.extra_headers.trim().is_empty() {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&cfg.extra_headers) {
                for (k, v) in map {
                    if let (Ok(hn), Some(vs)) = (HeaderName::from_bytes(k.as_bytes()), v.as_str()) {
                        if let Ok(hv) = HeaderValue::from_str(vs) {
                            headers.insert(hn, hv);
                        }
                    }
                }
            }
        }
        headers
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_images(
        &self,
        cfg: &CloudConfig,
        prompt: &str,
        neg: &str,
        w: u32,
        h: u32,
        seed: u64,
        steps: Option<u32>,
        batch: u32,
        init_image: Option<&RgbaImage>,
    ) -> Result<Vec<RgbaImage>> {
        self.generate_images_with_refs(cfg, prompt, neg, w, h, seed, steps, batch, init_image, &[])
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_images_with_refs(
        &self,
        cfg: &CloudConfig,
        prompt: &str,
        neg: &str,
        w: u32,
        h: u32,
        seed: u64,
        steps: Option<u32>,
        batch: u32,
        init_image: Option<&RgbaImage>,
        extra_refs: &[&RgbaImage],
    ) -> Result<Vec<RgbaImage>> {
        let base = cfg.base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            bail!("Cloud base URL is empty");
        }
        if cfg.active_key().trim().is_empty() && cfg.provider != "custom_http" {
            bail!("Cloud API key is missing for provider '{}'", cfg.provider);
        }

        let headers = self.build_headers(cfg);
        let encode_img = |img: &RgbaImage| -> Result<String> {
            let bytes = pipeline::encode(img)?;
            Ok(format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            ))
        };
        let init_b64 = match init_image {
            Some(img) => Some(encode_img(img)?),
            None => None,
        };
        let mut all_refs: Vec<String> = Vec::new();
        if let Some(ref b) = init_b64 {
            all_refs.push(b.clone());
        }
        for r in extra_refs {
            all_refs.push(encode_img(r)?);
        }

        let resp_val = match cfg.provider.as_str() {
            "fal" => {
                let endpoint = format!("{base}/{}", cfg.image_model.trim_start_matches('/'));
                let mut body = json!({
                    "prompt": prompt,
                    "image_size": { "width": w, "height": h },
                    "num_images": batch.clamp(1, 4),
                    "seed": seed,
                });
                if let Some(st) = steps {
                    body["num_inference_steps"] = json!(st);
                }
                if !neg.trim().is_empty() {
                    body["negative_prompt"] = json!(neg);
                }
                if all_refs.len() > 1 {
                    body["image_urls"] = json!(all_refs);
                } else if let Some(ref b64) = init_b64 {
                    body["image_url"] = json!(b64);
                }
                self.post_json(&endpoint, &headers, &body).await?
            }
            "replicate" => {
                let endpoint = format!("{base}/models/{}/predictions", cfg.image_model.trim_matches('/'));
                let mut input = json!({
                    "prompt": prompt,
                    "width": w,
                    "height": h,
                    "seed": seed,
                    "num_outputs": batch.clamp(1, 4),
                });
                if let Some(ref b64) = init_b64 {
                    input["image"] = json!(b64);
                }
                if !extra_refs.is_empty() {
                    input["reference_images"] = json!(all_refs);
                }
                let mut h2 = headers.clone();
                h2.insert(HeaderName::from_static("prefer"), HeaderValue::from_static("wait"));
                let created = self.post_json(&endpoint, &h2, &json!({ "input": input })).await?;
                return self.finish_replicate(created, &headers, base, batch.clamp(1, 4)).await;
            }
            "seedance" | "openai_compat" => {
                let endpoint = format!("{base}/images/generations");
                let mut body = json!({
                    "model": cfg.image_model,
                    "prompt": prompt,
                    "n": batch.clamp(1, 4),
                    "size": format!("{w}x{h}"),
                    "response_format": "b64_json",
                });
                if let Some(ref b64) = init_b64 {
                    body["image"] = json!(b64);
                }
                if !extra_refs.is_empty() {
                    body["reference_images"] = json!(all_refs);
                }
                self.post_json(&endpoint, &headers, &body).await?
            }
            "kling" => {
                let endpoint = format!("{base}/images/generations");
                let mut body = json!({
                    "model_name": cfg.image_model,
                    "prompt": prompt,
                    "negative_prompt": neg,
                    "n": batch.clamp(1, 4),
                });
                if let Some(ref b64) = init_b64 {
                    body["image"] = json!(b64);
                }
                let created = self.post_json(&endpoint, &headers, &body).await?;
                if let Some(tid) = created.pointer("/data/task_id").and_then(|v| v.as_str()) {
                    self.poll_until(&format!("{endpoint}/{tid}"), &headers, |v| {
                        let st = v.pointer("/data/task_status").and_then(|s| s.as_str()).unwrap_or("");
                        match st {
                            "succeed" => Ok(true),
                            "failed" => Err(anyhow!("Kling task failed: {v}")),
                            _ => Ok(false),
                        }
                    })
                    .await?
                } else {
                    created
                }
            }
            "wan_cloud" => {
                let endpoint = format!("{base}/services/aigc/text2image/image-synthesis");
                let mut h2 = headers.clone();
                h2.insert(
                    HeaderName::from_static("x-dashscope-async"),
                    HeaderValue::from_static("enable"),
                );
                let body = json!({
                    "model": cfg.image_model,
                    "input": { "prompt": prompt, "negative_prompt": neg },
                    "parameters": { "size": format!("{w}*{h}"), "n": batch.clamp(1, 4), "seed": seed },
                });
                let created = self.post_json(&endpoint, &h2, &body).await?;
                if let Some(tid) = created.pointer("/output/task_id").and_then(|v| v.as_str()) {
                    self.poll_until(&format!("{base}/tasks/{tid}"), &headers, |v| {
                        let st = v.pointer("/output/task_status").and_then(|s| s.as_str()).unwrap_or("");
                        match st {
                            "SUCCEEDED" => Ok(true),
                            "FAILED" | "CANCELED" => Err(anyhow!("Wan Cloud task failed: {v}")),
                            _ => Ok(false),
                        }
                    })
                    .await?
                } else {
                    created
                }
            }
            _ => {
                let mut body = json!({
                    "model": cfg.image_model,
                    "prompt": prompt,
                    "negative_prompt": neg,
                    "width": w,
                    "height": h,
                    "seed": seed,
                    "batch": batch.clamp(1, 4),
                });
                if let Some(ref b64) = init_b64 {
                    body["image_b64"] = json!(b64);
                }
                self.post_json(base, &headers, &body).await?
            }
        };

        let sources = extract_image_sources(&resp_val);
        if sources.is_empty() {
            bail!("Cloud provider '{}' returned no image outputs: {}", cfg.provider, resp_val);
        }
        self.decode_sources(sources, None).await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_video_frames(
        &self,
        cfg: &CloudConfig,
        prompt: &str,
        neg: &str,
        w: u32,
        h: u32,
        length: u32,
        seed: u64,
        init_image: Option<&RgbaImage>,
    ) -> Result<Vec<RgbaImage>> {
        let base = cfg.base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            bail!("Cloud base URL is empty");
        }
        if cfg.active_key().trim().is_empty() && cfg.provider != "custom_http" {
            bail!("Cloud API key is missing for provider '{}'", cfg.provider);
        }
        let headers = self.build_headers(cfg);
        let init_b64 = match init_image {
            Some(img) => Some(format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(pipeline::encode(img)?)
            )),
            None => None,
        };

        let resp_val = match cfg.provider.as_str() {
            "fal" => {
                let endpoint = format!("{base}/{}", cfg.video_model.trim_start_matches('/'));
                let mut body = json!({ "prompt": prompt, "seed": seed });
                if let Some(ref b64) = init_b64 {
                    body["image_url"] = json!(b64);
                }
                self.post_json(&endpoint, &headers, &body).await?
            }
            "replicate" => {
                let endpoint = format!("{base}/models/{}/predictions", cfg.video_model.trim_matches('/'));
                let mut input = json!({ "prompt": prompt, "seed": seed });
                if let Some(ref b64) = init_b64 {
                    input["image"] = json!(b64);
                }
                let created = self.post_json(&endpoint, &headers, &json!({ "input": input })).await?;
                return self.finish_replicate(created, &headers, base, length).await;
            }
            "seedance" => {
                let endpoint = format!("{base}/contents/generations/tasks");
                let mut content = vec![json!({ "type": "text", "text": prompt })];
                if let Some(ref b64) = init_b64 {
                    content.push(json!({ "type": "image_url", "image_url": { "url": b64 } }));
                }
                let created = self
                    .post_json(&endpoint, &headers, &json!({ "model": cfg.video_model, "content": content }))
                    .await?;
                if let Some(tid) = created.get("id").and_then(|v| v.as_str()) {
                    self.poll_until(&format!("{endpoint}/{tid}"), &headers, |v| {
                        let st = v.get("status").and_then(|s| s.as_str()).unwrap_or("");
                        match st {
                            "succeeded" => Ok(true),
                            "failed" | "cancelled" => Err(anyhow!("Seedance task failed: {v}")),
                            _ => Ok(false),
                        }
                    })
                    .await?
                } else {
                    created
                }
            }
            "kling" => {
                let endpoint = format!("{base}/videos/image2video");
                let mut body = json!({
                    "model_name": cfg.video_model,
                    "prompt": prompt,
                    "negative_prompt": neg,
                    "duration": "5",
                });
                if let Some(ref b64) = init_b64 {
                    body["image"] = json!(b64);
                }
                let created = self.post_json(&endpoint, &headers, &body).await?;
                if let Some(tid) = created.pointer("/data/task_id").and_then(|v| v.as_str()) {
                    self.poll_until(&format!("{endpoint}/{tid}"), &headers, |v| {
                        let st = v.pointer("/data/task_status").and_then(|s| s.as_str()).unwrap_or("");
                        match st {
                            "succeed" => Ok(true),
                            "failed" => Err(anyhow!("Kling video failed: {v}")),
                            _ => Ok(false),
                        }
                    })
                    .await?
                } else {
                    created
                }
            }
            "wan_cloud" => {
                let endpoint = format!("{base}/services/aigc/video-generation/video-synthesis");
                let mut h2 = headers.clone();
                h2.insert(
                    HeaderName::from_static("x-dashscope-async"),
                    HeaderValue::from_static("enable"),
                );
                let mut inp = json!({ "prompt": prompt });
                if let Some(ref b64) = init_b64 {
                    inp["img_url"] = json!(b64);
                }
                let created = self
                    .post_json(&endpoint, &h2, &json!({ "model": cfg.video_model, "input": inp }))
                    .await?;
                if let Some(tid) = created.pointer("/output/task_id").and_then(|v| v.as_str()) {
                    self.poll_until(&format!("{base}/tasks/{tid}"), &headers, |v| {
                        let st = v.pointer("/output/task_status").and_then(|s| s.as_str()).unwrap_or("");
                        match st {
                            "SUCCEEDED" => Ok(true),
                            "FAILED" | "CANCELED" => Err(anyhow!("Wan Cloud video failed: {v}")),
                            _ => Ok(false),
                        }
                    })
                    .await?
                } else {
                    created
                }
            }
            _ => {
                let mut body = json!({
                    "model": cfg.video_model,
                    "prompt": prompt,
                    "negative_prompt": neg,
                    "width": w,
                    "height": h,
                    "length": length,
                    "seed": seed,
                });
                if let Some(ref b64) = init_b64 {
                    body["image_b64"] = json!(b64);
                }
                self.post_json(base, &headers, &body).await?
            }
        };

        let sources = extract_image_sources(&resp_val);
        if !sources.is_empty() {
            return self.decode_sources(sources, Some(length)).await;
        }
        if let Some(vurl) = extract_video_url(&resp_val) {
            let (bytes, _) = self.download_media(&vurl).await?;
            return self.decode_video(&bytes, length).await;
        }
        bail!("Cloud video provider '{}' returned no frames or video_url: {}", cfg.provider, resp_val);
    }

    async fn post_json(&self, url: &str, headers: &HeaderMap, body: &Value) -> Result<Value> {
        let resp = self.api.post(url).headers(headers.clone()).json(body).send().await?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            bail!("Cloud API HTTP {status}: {text}");
        }
        serde_json::from_str(&text).map_err(|e| anyhow!("Invalid Cloud API JSON: {e}: {text}"))
    }

    async fn finish_replicate(&self, created: Value, headers: &HeaderMap, base: &str, count: u32) -> Result<Vec<RgbaImage>> {
        let prediction = if replicate_done(&created)? {
            created
        } else {
            let poll = replicate_poll_url(&created, base)?;
            self.poll_until(poll, headers, replicate_done).await?
        };
        let mut sources = Vec::new();
        if let Some(output) = prediction.get("output") {
            push_output_sources(output, &mut sources);
            if sources.is_empty() {
                if let Some(url) = output.get("video_url").and_then(Value::as_str) {
                    sources.push(ImageSource::Url(url.to_owned()));
                }
            }
        }
        if sources.is_empty() {
            bail!("Replicate prediction succeeded with no output media");
        }
        self.decode_sources(sources, Some(count)).await
    }

    async fn poll_until<F>(&self, url: &str, headers: &HeaderMap, mut done: F) -> Result<Value>
    where
        F: FnMut(&Value) -> Result<bool>,
    {
        let deadline = tokio::time::Instant::now() + self.poll_timeout;
        let timed_out = || anyhow!("Cloud task polling timed out after {:?}", self.poll_timeout);
        let http_error = |error: reqwest::Error| {
            if error.is_timeout() { timed_out() } else { error.without_url().into() }
        };
        tokio::time::timeout_at(deadline, async {
            loop {
                tokio::time::sleep(self.poll_interval).await;
                let resp = self.api.get(url).headers(headers.clone()).send().await.map_err(http_error)?;
                let status = resp.status();
                if !status.is_success() {
                    bail!("Cloud poll HTTP {status}");
                }
                let v = resp.json().await.map_err(http_error)?;
                if tokio::time::Instant::now() >= deadline {
                    return Err(timed_out());
                }
                if done(&v)? {
                    return Ok(v);
                }
            }
        }).await.map_err(|_| timed_out())?
    }

    async fn decode_sources(&self, sources: Vec<ImageSource>, video_limit: Option<u32>) -> Result<Vec<RgbaImage>> {
        let mut out = Vec::with_capacity(sources.len());
        for src in sources {
            let (bytes, video_hint) = match src {
                ImageSource::Base64(b64) => {
                    let clean = b64.split(',').next_back().unwrap_or(&b64).trim();
                    (base64::engine::general_purpose::STANDARD.decode(clean)?, b64.starts_with("data:video/"))
                }
                ImageSource::Url(url) => self.download_media(&url).await?,
            };
            // Trust a recognized image signature over an incorrect filename or MIME hint.
            if let Some(limit) = video_limit.filter(|_| image::guess_format(&bytes).is_err()
                && (video_hint || bytes.get(4..8) == Some(b"ftyp") || bytes.starts_with(b"\x1a\x45\xdf\xa3"))) {
                out.extend(self.decode_video(&bytes, limit).await?);
            } else {
                out.push(pipeline::decode(&bytes)?);
            }
        }
        Ok(out)
    }

    async fn download_media(&self, url: &str) -> Result<(Vec<u8>, bool)> {
        let resp = self.http.get(url).send().await.map_err(reqwest::Error::without_url)?;
        if !resp.status().is_success() {
            bail!("Failed downloading cloud media: HTTP {}", resp.status());
        }
        let mime = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok())
            .unwrap_or("").to_ascii_lowercase();
        let video_hint = mime.starts_with("video/") || mime_guess::from_path(resp.url().path())
            .first_raw().is_some_and(|m| m.starts_with("video/"));
        Ok((resp.bytes().await.map_err(reqwest::Error::without_url)?.to_vec(), video_hint))
    }

    async fn decode_video(&self, bytes: &[u8], count: u32) -> Result<Vec<RgbaImage>> {
        let tmp = std::env::temp_dir().join(format!("polypix64_vid_{}", Uuid::new_v4().simple()));
        std::fs::create_dir(&tmp)?;
        let tmp = VideoScratch(tmp);
        let vid_path = tmp.0.join("clip");
        std::fs::write(&vid_path, bytes)?;

        let count = count.max(1);
        let output = tokio::process::Command::new(&self.ffmpeg)
            .args(["-nostdin", "-loglevel", "error", "-protocol_whitelist", "file", "-format_whitelist",
                "mov,matroska,webm,avi,mpeg,mpegts,ogg,flv,asf", "-i"]).arg(&vid_path)
            .args(["-map", "0:v:0", "-fps_mode", "passthrough", "-frames:v"]).arg(count.to_string())
            .arg(tmp.0.join("frame_%03d.png")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped())
            .kill_on_drop(true).output().await.map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => anyhow!("Cloud video decoder unavailable: install ffmpeg on PATH"),
                _ => anyhow!("Could not start cloud video decoder: {e}"),
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
            let tail = lines[lines.len().saturating_sub(20)..].join("\n");
            if tail.is_empty() {
                bail!("ffmpeg failed extracting frames from cloud video");
            }
            bail!("ffmpeg failed extracting frames from cloud video: {tail}");
        }
        let mut frames = Vec::new();
        for idx in 1..=count {
            match std::fs::read(tmp.0.join(format!("frame_{idx:03}.png"))) {
                Ok(png) => frames.push(pipeline::decode(&png)?),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(e.into()),
            }
        }
        if frames.is_empty() {
            bail!("No frames extracted from cloud video");
        }
        Ok(frames)
    }
}

fn replicate_done(prediction: &Value) -> Result<bool> {
    match prediction.get("status").and_then(Value::as_str) {
        Some("starting" | "processing") => Ok(false),
        Some("succeeded") => Ok(true),
        Some("failed") => bail!("Replicate prediction failed: {}",
            prediction.get("error").and_then(Value::as_str).unwrap_or("no reason provided")),
        Some("canceled" | "cancelled") => bail!("Replicate prediction canceled"),
        Some("aborted") => bail!("Replicate prediction aborted"),
        Some("timed_out" | "timeout") => bail!("Replicate prediction timed out"),
        _ => bail!("Replicate prediction has an unknown or missing status"),
    }
}

fn replicate_poll_url<'a>(prediction: &'a Value, base: &str) -> Result<&'a str> {
    let poll = prediction.pointer("/urls/get").and_then(Value::as_str)
        .ok_or_else(|| anyhow!("Replicate prediction missing polling URL"))?;
    if http_origin(base).is_none_or(|origin| http_origin(poll).as_ref() != Some(&origin)) {
        bail!("Replicate polling URL is outside the configured API origin");
    }
    Ok(poll)
}

fn push_media_source(item: &Value, dst: &mut Vec<ImageSource>) {
    if let Some(s) = item.as_str() {
        if s.starts_with("http://") || s.starts_with("https://") {
            dst.push(ImageSource::Url(s.to_owned()));
        } else if !s.trim().is_empty() {
            dst.push(ImageSource::Base64(s.to_owned()));
        }
    } else if let Some(obj) = item.as_object() {
        if let Some(b) = obj.get("b64_json").and_then(Value::as_str)
            .or_else(|| obj.get("image_b64").and_then(Value::as_str)) {
            dst.push(ImageSource::Base64(b.to_owned()));
        } else if let Some(url) = obj.get("url").and_then(Value::as_str) {
            dst.push(ImageSource::Url(url.to_owned()));
        }
    }
}

fn push_output_sources(output: &Value, dst: &mut Vec<ImageSource>) {
    let items = output.as_array().map(Vec::as_slice).unwrap_or_else(|| std::slice::from_ref(output));
    for item in items {
        push_media_source(item, dst);
    }
}

pub fn extract_image_sources(v: &Value) -> Vec<ImageSource> {
    let mut out = Vec::new();
    if let Some(arr) = v.get("data").and_then(|x| x.as_array()) {
        for item in arr {
            push_media_source(item, &mut out);
        }
    }
    if let Some(arr) = v.get("images").and_then(|x| x.as_array()) {
        for item in arr {
            push_media_source(item, &mut out);
        }
    }
    if let Some(img) = v.get("image") {
        push_media_source(img, &mut out);
    }
    if let Some(b) = v.get("image_b64").and_then(|x| x.as_str()) {
        out.push(ImageSource::Base64(b.to_string()));
    }
    if let Some(u) = v.get("url").and_then(|x| x.as_str()) {
        out.push(ImageSource::Url(u.to_string()));
    }
    if let Some(arr) = v.pointer("/data/task_result/images").and_then(|x| x.as_array()) {
        for item in arr {
            push_media_source(item, &mut out);
        }
    }
    if let Some(arr) = v.pointer("/output/results").and_then(|x| x.as_array()) {
        for item in arr {
            push_media_source(item, &mut out);
        }
    }
    if let Some(rep) = v.get("output") {
        push_output_sources(rep, &mut out);
    }
    out
}

fn extract_video_url(v: &Value) -> Option<String> {
    for ptr in [
        "/video/url",
        "/content/video_url",
        "/output/video_url",
        "/data/task_result/videos/0/url",
        "/video_url",
    ] {
        if let Some(s) = v.pointer(ptr).and_then(|x| x.as_str()) {
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::{get, post}, Json, Router};
    use image::Rgba;
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

    struct ReplicateFixture {
        cfg: CloudConfig,
        // POST predictions, GET prediction status, GET media.
        calls: Arc<[AtomicUsize; 3]>,
        server: tokio::task::JoinHandle<()>,
    }

    impl ReplicateFixture {
        async fn serve(responses: impl FnOnce(&str) -> Vec<Value>, mime: &'static str, bytes: Vec<u8>) -> Self {
            Self::serve_with_delay(responses, mime, bytes, Duration::ZERO).await
        }

        async fn serve_with_delay(responses: impl FnOnce(&str) -> Vec<Value>, mime: &'static str, bytes: Vec<u8>, delay: Duration) -> Self {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let mut responses = responses(&base).into_iter();
            let created = responses.next().unwrap();
            let polled: Vec<_> = responses.collect();
            let calls: Arc<[AtomicUsize; 3]> = Arc::new(Default::default());
            let (post_count, poll_count, media_count) = (calls.clone(), calls.clone(), calls.clone());
            let app = Router::new()
                .route("/models/fixture/predictions", post(move || {
                    post_count[0].fetch_add(1, Ordering::SeqCst);
                    let response = created.clone();
                    async move { Json(response) }
                }))
                .route("/poll", get(move || {
                    let i = poll_count[1].fetch_add(1, Ordering::SeqCst);
                    let response = polled.get(i).or_else(|| polled.last()).cloned()
                        .unwrap_or_else(|| json!({"status":"failed", "error":"unexpected poll"}));
                    async move { tokio::time::sleep(delay).await; Json(response) }
                }))
                .route("/media/{name}", get(move || {
                    media_count[2].fetch_add(1, Ordering::SeqCst);
                    let body = bytes.clone();
                    async move { ([(reqwest::header::CONTENT_TYPE, mime)], body) }
                }));
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
            let cfg = CloudConfig { provider: "replicate".into(), api_key: "placeholder-fixture".into(),
                base_url: base, image_model: "fixture".into(), video_model: "fixture".into(), ..Default::default() };
            Self { cfg, calls, server }
        }

        fn counts(&self) -> [usize; 3] {
            std::array::from_fn(|i| self.calls[i].load(Ordering::SeqCst))
        }

        async fn video(&self, client: &CloudClient, count: u32) -> Result<Vec<RgbaImage>> {
            client.generate_video_frames(&self.cfg, "fixture", "", 16, 16, count, 1, None).await
        }
    }

    impl Drop for ReplicateFixture {
        fn drop(&mut self) { self.server.abort(); }
    }

    fn pending_prediction(base: &str) -> Value {
        json!({"status":"starting", "output":null, "urls":{"get":format!("{base}/poll")}})
    }

    fn fixture_client() -> CloudClient {
        CloudClient { poll_interval: Duration::from_millis(5), ..CloudClient::new() }
    }

    #[tokio::test]
    async fn replicate_succeeded_without_output_does_not_download_prediction_metadata() {
        let png = pipeline::encode(&RgbaImage::new(4, 4)).unwrap();
        let fixture = ReplicateFixture::serve(|base| vec![json!({"status":"succeeded", "output":null,
            "url":format!("{base}/media/metadata")})], "image/png", png).await;
        let result = fixture.video(&fixture_client(), 3).await;
        assert!(result.is_err(), "metadata is not a prediction output");
        assert!(result.unwrap_err().to_string().contains("no output"));
        assert_eq!(fixture.counts(), [1, 0, 0]);
    }

    #[tokio::test]
    async fn replicate_poll_deadline_includes_a_stalled_get() {
        let fixture = ReplicateFixture::serve_with_delay(|base| vec![pending_prediction(base),
            json!({"status":"failed", "error":"late reply"})], "image/png", vec![], Duration::from_secs(5)).await;
        let client = CloudClient { poll_timeout: Duration::from_secs(1), ..fixture_client() };
        let error = fixture.video(&client, 3).await.unwrap_err();
        assert!(error.to_string().contains("timed out"), "wrong deadline error: {error}");
        assert_eq!(fixture.counts(), [1, 1, 0]);
    }

    fn fixture_mp4() -> Vec<u8> {
        static MP4: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        MP4.get_or_init(|| {
            let dir = tempfile::tempdir().unwrap();
            for (n, color) in [[255,0,0,255], [0,255,0,255], [0,0,255,255]].into_iter().enumerate() {
                RgbaImage::from_pixel(16, 16, Rgba(color)).save(dir.path().join(format!("{n}.png"))).unwrap();
            }
            let encoded = std::process::Command::new("ffmpeg").current_dir(dir.path())
                .args(["-nostdin", "-loglevel", "error", "-framerate", "3", "-i", "%d.png",
                    "-frames:v", "3", "-c:v", "mpeg4", "-q:v", "2", "-pix_fmt", "yuv420p", "clip.mp4"])
                .output().expect("ffmpeg on PATH is required for the real MP4 regression fixture");
            assert!(encoded.status.success(), "local MP4 encoding failed: {}", String::from_utf8_lossy(&encoded.stderr));
            std::fs::read(dir.path().join("clip.mp4")).unwrap()
        }).clone()
    }

    #[tokio::test]
    async fn replicate_real_mp4_decodes_red_green_blue_in_order_after_one_submission() {
        for (poll, name, mime, count) in [(true, "clip.mp4?download=1", "application/octet-stream", 3),
            (false, "opaque-id", "video/mp4", 3), (false, "opaque-id", "application/octet-stream", 1)] {
            let fixture = ReplicateFixture::serve(|base| {
                let success = json!({"status":"succeeded", "output":format!("{base}/media/{name}")});
                if poll { vec![pending_prediction(base), success] } else { vec![success] }
            }, mime, fixture_mp4()).await;
            let frames = fixture.video(&fixture_client(), count).await.unwrap();
            assert_eq!(fixture.counts(), [1, usize::from(poll), 1]);
            assert_eq!(frames.len(), count as usize);
            for (i, frame) in frames.iter().enumerate() {
                assert_eq!(frame.dimensions(), (16, 16));
                let pixel = frame.get_pixel(8, 8).0;
                assert!((0..3).all(|c| if c == i { pixel[c] > 220 } else { pixel[c] < 35 }),
                    "unexpected color in frame {i}: {pixel:?}");
            }
        }
    }

    #[tokio::test]
    async fn replicate_distinguishes_missing_decoder_from_bad_video_without_resubmitting() {
        for missing in [true, false] {
            let fixture = ReplicateFixture::serve(|base| vec![json!({"status":"succeeded",
                "output":[format!("{base}/media/clip.mp4")]})], "video/mp4",
                if missing { fixture_mp4() } else { b"not a video".to_vec() }).await;
            let mut client = fixture_client();
            let dir = tempfile::tempdir().unwrap();
            if missing { client.ffmpeg = dir.path().join("absent-decoder"); }
            let error = fixture.video(&client, 3).await.unwrap_err();
            let expected = if missing { "install ffmpeg" } else { "ffmpeg failed" };
            assert!(error.to_string().contains(expected), "incorrect decoder error: {error}");
            assert_eq!(fixture.counts(), [1, 0, 1]);
        }
    }

    #[tokio::test]
    async fn replicate_image_frames_keep_their_image_decoder_and_array_order() {
        let first = RgbaImage::from_pixel(8, 9, Rgba([40, 120, 200, 128]));
        let inline = base64::engine::general_purpose::STANDARD.encode(pipeline::encode(&first).unwrap());
        let second = RgbaImage::from_pixel(7, 6, Rgba([99, 10, 55, 255]));
        let mut webp = std::io::Cursor::new(Vec::new());
        second.write_to(&mut webp, image::ImageFormat::WebP).unwrap();
        let fixture = ReplicateFixture::serve(|base| vec![json!({"status":"succeeded", "output":[
            format!("data:image/png;base64,{inline}"), {"url":format!("{base}/media/label.mp4")}
        ]})], "image/webp", webp.into_inner()).await;
        let dir = tempfile::tempdir().unwrap();
        let client = CloudClient { ffmpeg: dir.path().join("absent-decoder"), ..fixture_client() };
        assert_eq!(fixture.video(&client, 2).await.unwrap(), vec![first, second]);
        assert_eq!(fixture.counts(), [1, 0, 1]);
    }

    #[tokio::test]
    async fn replicate_pending_and_partial_images_poll_to_success_once() {
        let image = RgbaImage::from_pixel(16, 16, Rgba([44, 121, 200, 255]));
        let fixture = ReplicateFixture::serve(|base| vec![
            pending_prediction(base),
            json!({"status":"processing", "output":[format!("{base}/media/partial.png")]}),
            json!({"status":"succeeded", "output":[format!("{base}/media/done.png")]}),
        ], "image/png", pipeline::encode(&image).unwrap()).await;
        let images = fixture_client().generate_images(&fixture.cfg, "fixture", "", 16, 16, 1, None, 1, None).await.unwrap();
        assert_eq!(fixture.counts(), [1, 2, 1]);
        assert_eq!(images, vec![image]);
    }

    #[tokio::test]
    async fn replicate_terminal_failure_and_cancellation_never_fetch_output_or_resubmit() {
        for (status, message) in [("failed", "failed"), ("canceled", "canceled"),
            ("cancelled", "canceled"), ("aborted", "aborted"), ("timed_out", "timed out")] {
            for poll in [false, true] {
                let fixture = ReplicateFixture::serve(|base| {
                    let terminal = json!({"status":status, "error":"fixture cause", "output":format!("{base}/media/partial")});
                    if poll { vec![pending_prediction(base), terminal] } else { vec![terminal] }
                }, "image/png", vec![]).await;
                let error = fixture.video(&fixture_client(), 3).await.unwrap_err();
                assert!(error.to_string().contains(&format!("prediction {message}")), "wrong terminal error: {error}");
                assert_eq!(fixture.counts(), [1, usize::from(poll), 0]);
            }
        }
    }

    #[test]
    fn authenticated_poll_url_is_scoped_to_the_configured_origin() {
        let base = "https://api.example/v1";
        let allowed = json!({"urls": {"get": "https://API.example:443/jobs/1"}});
        assert!(replicate_poll_url(&allowed, base).is_ok());
        for other in ["https://other.example/jobs/1", "http://api.example/jobs/1",
            "https://api.example:8443/jobs/1", "invalid"] {
            assert!(replicate_poll_url(&json!({"urls": {"get": other}}), base).is_err());
        }
    }

    #[test]
    fn extract_image_sources_all_provider_shapes() {
        let openai = json!({ "data": [{ "b64_json": "AAAA" }] });
        assert_eq!(extract_image_sources(&openai), vec![ImageSource::Base64("AAAA".into())]);

        let fal = json!({ "images": [{ "url": "https://fal.media/1.png" }] });
        assert_eq!(extract_image_sources(&fal), vec![ImageSource::Url("https://fal.media/1.png".into())]);

        let kling = json!({ "data": { "task_result": { "images": [{ "url": "https://kling/1.png" }] } } });
        assert_eq!(extract_image_sources(&kling), vec![ImageSource::Url("https://kling/1.png".into())]);

        let wan = json!({ "output": { "results": [{ "url": "https://wan/1.png" }] } });
        assert_eq!(extract_image_sources(&wan), vec![ImageSource::Url("https://wan/1.png".into())]);
    }

    #[tokio::test]
    async fn cloud_client_roundtrip_openai_and_custom_http() {
        let img = RgbaImage::from_pixel(16, 16, Rgba([255, 0, 128, 255]));
        let png = pipeline::encode(&img).unwrap();
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);

        let b64_oai = b64.clone();
        let b64_cust = b64;
        let app = Router::new()
            .route(
                "/images/generations",
                post(move || {
                    let b = b64_oai.clone();
                    async move { Json(json!({ "data": [{ "b64_json": b }] })) }
                }),
            )
            .route(
                "/custom",
                post(move || {
                    let b = b64_cust.clone();
                    async move { Json(json!({ "image_b64": b })) }
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = CloudClient::new();
        let mut cfg = CloudConfig {
            provider: "openai_compat".into(),
            api_key: "sk-test".into(),
            base_url: format!("http://{addr}"),
            image_model: "gpt-image-1".into(),
            ..Default::default()
        };
        let imgs = client.generate_images(&cfg, "wizard", "", 16, 16, 1, None, 1, None).await.unwrap();
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].dimensions(), (16, 16));

        cfg.provider = "custom_http".into();
        cfg.api_key.clear();
        cfg.base_url = format!("http://{addr}/custom");
        let imgs2 = client.generate_images(&cfg, "wizard", "", 16, 16, 1, None, 1, None).await.unwrap();
        assert_eq!(imgs2.len(), 1);
        assert_eq!(imgs2[0].dimensions(), (16, 16));
    }
}
