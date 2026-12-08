use crate::config::{http_origin, AppConfig, CloudConfig};
use crate::pipeline;
use anyhow::{anyhow, bail, Result};
use base64::Engine as _;
use image::RgbaImage;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION};
use serde_json::{json, Value};
use std::time::Duration;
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

#[derive(Clone)]
pub struct CloudClient {
    api: reqwest::Client,
    http: reqwest::Client,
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
        Self { api, http }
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
        let base = cfg.base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            bail!("Cloud base URL is empty");
        }
        if cfg.active_key().trim().is_empty() && cfg.provider != "custom_http" {
            bail!("Cloud API key is missing for provider '{}'", cfg.provider);
        }

        let headers = self.build_headers(cfg);
        let init_b64 = match init_image {
            Some(img) => {
                let bytes = pipeline::encode(img)?;
                Some(format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                ))
            }
            None => None,
        };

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
                if let Some(ref b64) = init_b64 {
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
                let mut h2 = headers.clone();
                h2.insert(HeaderName::from_static("prefer"), HeaderValue::from_static("wait"));
                let created = self.post_json(&endpoint, &h2, &json!({ "input": input })).await?;
                self.poll_replicate_if_needed(created, &headers, base).await?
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
        self.decode_sources(sources).await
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
                self.poll_replicate_if_needed(created, &headers, base).await?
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
            return self.decode_sources(sources).await;
        }
        if let Some(vurl) = extract_video_url(&resp_val) {
            return self.extract_frames_from_video_url(&vurl, length).await;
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

    async fn poll_replicate_if_needed(&self, created: Value, headers: &HeaderMap, base: &str) -> Result<Value> {
        let st = created.get("status").and_then(|s| s.as_str()).unwrap_or("");
        if st == "succeeded" || created.get("output").is_some() {
            return Ok(created);
        }
        let get_url = replicate_poll_url(&created, base)?;
        self.poll_until(get_url, headers, |v| {
            let st = v.get("status").and_then(|s| s.as_str()).unwrap_or("");
            match st {
                "succeeded" => Ok(true),
                "failed" | "canceled" => Err(anyhow!("Replicate prediction failed: {v}")),
                _ => Ok(false),
            }
        })
        .await
    }

    async fn poll_until<F>(&self, url: &str, headers: &HeaderMap, mut done: F) -> Result<Value>
    where
        F: FnMut(&Value) -> Result<bool>,
    {
        for _ in 0..120 {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let resp = self.api.get(url).headers(headers.clone()).send().await?;
            let status = resp.status();
            let v: Value = resp.json().await?;
            if !status.is_success() {
                bail!("Cloud poll HTTP {status}: {v}");
            }
            if done(&v)? {
                return Ok(v);
            }
        }
        bail!("Cloud task timed out after 240s")
    }

    async fn decode_sources(&self, sources: Vec<ImageSource>) -> Result<Vec<RgbaImage>> {
        let mut out = Vec::with_capacity(sources.len());
        for src in sources {
            let bytes = match src {
                ImageSource::Base64(b64) => {
                    let clean = b64.split(',').next_back().unwrap_or(&b64).trim();
                    base64::engine::general_purpose::STANDARD.decode(clean)?
                }
                ImageSource::Url(url) => {
                    let resp = self.http.get(&url).send().await?;
                    if !resp.status().is_success() {
                        bail!("Failed downloading cloud image {url}: HTTP {}", resp.status());
                    }
                    resp.bytes().await?.to_vec()
                }
            };
            out.push(pipeline::decode(&bytes)?);
        }
        Ok(out)
    }

    async fn extract_frames_from_video_url(&self, url: &str, count: u32) -> Result<Vec<RgbaImage>> {
        let resp = self.http.get(url).send().await?;
        if !resp.status().is_success() {
            bail!("Failed downloading cloud video {url}: HTTP {}", resp.status());
        }
        let bytes = resp.bytes().await?;
        let tmp = std::env::temp_dir().join(format!("polypix64_vid_{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp)?;
        let vid_path = tmp.join("clip.mp4");
        std::fs::write(&vid_path, &bytes)?;

        let out_pat = tmp.join("frame_%03d.png");
        let status = tokio::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-i",
                &vid_path.to_string_lossy(),
                "-vframes",
                &count.max(2).to_string(),
                &out_pat.to_string_lossy(),
            ])
            .status()
            .await
            .map_err(|_| anyhow!("Cloud provider returned a video URL (.mp4); install ffmpeg on PATH to extract frames"))?;
        if !status.success() {
            let _ = std::fs::remove_dir_all(&tmp);
            bail!("ffmpeg failed extracting frames from cloud video");
        }
        let mut frames = Vec::new();
        for idx in 1..=count.max(2) {
            let fp = tmp.join(format!("frame_{idx:03}.png"));
            if fp.is_file() {
                if let Ok(b) = std::fs::read(&fp) {
                    if let Ok(im) = pipeline::decode(&b) {
                        frames.push(im);
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
        if frames.is_empty() {
            bail!("No frames extracted from cloud video");
        }
        Ok(frames)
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

pub fn extract_image_sources(v: &Value) -> Vec<ImageSource> {
    let mut out = Vec::new();
    let push_val = |item: &Value, dst: &mut Vec<ImageSource>| {
        if let Some(s) = item.as_str() {
            if s.starts_with("http://") || s.starts_with("https://") {
                dst.push(ImageSource::Url(s.to_string()));
            } else if !s.trim().is_empty() {
                dst.push(ImageSource::Base64(s.to_string()));
            }
        } else if let Some(obj) = item.as_object() {
            if let Some(b) = obj.get("b64_json").and_then(|x| x.as_str()) {
                dst.push(ImageSource::Base64(b.to_string()));
            } else if let Some(b) = obj.get("image_b64").and_then(|x| x.as_str()) {
                dst.push(ImageSource::Base64(b.to_string()));
            } else if let Some(u) = obj.get("url").and_then(|x| x.as_str()) {
                dst.push(ImageSource::Url(u.to_string()));
            }
        }
    };

    if let Some(arr) = v.get("data").and_then(|x| x.as_array()) {
        for item in arr {
            push_val(item, &mut out);
        }
    }
    if let Some(arr) = v.get("images").and_then(|x| x.as_array()) {
        for item in arr {
            push_val(item, &mut out);
        }
    }
    if let Some(img) = v.get("image") {
        push_val(img, &mut out);
    }
    if let Some(b) = v.get("image_b64").and_then(|x| x.as_str()) {
        out.push(ImageSource::Base64(b.to_string()));
    }
    if let Some(u) = v.get("url").and_then(|x| x.as_str()) {
        out.push(ImageSource::Url(u.to_string()));
    }
    if let Some(arr) = v.pointer("/data/task_result/images").and_then(|x| x.as_array()) {
        for item in arr {
            push_val(item, &mut out);
        }
    }
    if let Some(arr) = v.pointer("/output/results").and_then(|x| x.as_array()) {
        for item in arr {
            push_val(item, &mut out);
        }
    }
    if let Some(rep) = v.get("output") {
        if let Some(arr) = rep.as_array() {
            for item in arr {
                push_val(item, &mut out);
            }
        } else {
            push_val(rep, &mut out);
        }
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
    use axum::{routing::post, Json, Router};
    use image::Rgba;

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
