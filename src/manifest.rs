//! Per-game asset manifest: one `game.yaml` describes every character, sprite,
//! tileset, VFX and SFX a game needs. `polypix64 build game.yaml` generates
//! them into one output folder, skips entries whose spec hasn't changed, and
//! writes `game_index.json` that ties SFX/VFX to animation frames.

use anyhow::{anyhow, bail, Context as _, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use crate::studio::StudioService;

pub const INDEX_FORMAT: &str = "polypix64.game.v1";
const CACHE_FILE: &str = ".polypix64-build.json";
const INDEX_FILE: &str = "game_index.json";

fn is_false(b: &bool) -> bool {
    !*b
}

// ---------------------------------------------------------------------------
// Manifest schema
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GameManifest {
    pub game: GameDefaults,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<CharacterSpec>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sprites: Vec<SpriteSpec>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tilesets: Vec<TilesetSpec>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vfx: Vec<VfxSpec>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sfx: Vec<SfxSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GameDefaults {
    pub name: String,
    /// Default pixel size for characters, sprites and tiles.
    pub size: u32,
    /// Palette id (see `polypix64 palettes`) or "auto".
    pub palette: String,
    pub colors: usize,
    pub era: String,
    /// Base seed. Every entry gets a stable seed derived from this and its id.
    pub seed: u64,
    /// Output folder, relative to the manifest. Default "build".
    pub out_dir: String,
}

impl Default for GameDefaults {
    fn default() -> Self {
        Self {
            name: "Untitled Game".into(),
            size: 32,
            palette: "auto".into(),
            colors: 24,
            era: "16bit".into(),
            seed: 1,
            out_dir: "build".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FrameEvent {
    /// 0-based frame index within the animation.
    pub frame: u32,
    /// Id of a `vfx` entry to spawn on this frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vfx: Option<String>,
    /// Id of an `sfx` entry to play on this frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sfx: Option<String>,
    /// Free-form gameplay tag, e.g. "hitbox_on", "footstep".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CharacterSpec {
    pub id: String,
    pub prompt: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub attack_prompt: String,
    /// Default ["idle", "walk", "attack"].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<String>>,
    /// 1, 4 or 8. Default 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directions: Option<u32>,
    #[serde(skip_serializing_if = "is_false")]
    pub flip_east: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub iso: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// Use Wan video for the walk cycle (default true; needs a video model).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_walk: Option<bool>,
    #[serde(skip_serializing_if = "is_false")]
    pub non_humanoid: bool,
    /// animation name -> frame events
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<String, Vec<FrameEvent>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpriteSpec {
    pub id: String,
    pub prompt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TilesetSpec {
    pub id: String,
    pub prompt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<usize>,
    /// Seamless mode, e.g. "offset_blend" (default) or "none".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VfxSpec {
    pub id: String,
    /// Built-in effect id ("impacts/hit-spark") or custom script id.
    pub effect: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SfxSpec {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variation: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// Parse YAML (or JSON, which is valid YAML) and validate references.
pub fn parse(text: &str) -> Result<GameManifest> {
    let m: GameManifest = serde_yaml_ng::from_str(text).context("game manifest is not valid YAML for the expected format")?;
    validate(&m)?;
    Ok(m)
}

/// Write a manifest back as YAML, leaving out fields that are unset.
pub fn to_yaml(m: &GameManifest) -> Result<String> {
    Ok(serde_yaml_ng::to_string(m)?)
}

pub fn load(path: &Path) -> Result<GameManifest> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    parse(&text).with_context(|| format!("in {}", path.display()))
}

fn check_id(kind: &str, id: &str, seen: &mut BTreeSet<String>) -> Result<()> {
    crate::sfx::validate_sfx_id(id).with_context(|| format!("{kind} id '{id}'"))?;
    if !seen.insert(id.to_string()) {
        bail!("duplicate {kind} id '{id}'");
    }
    Ok(())
}

pub fn validate(m: &GameManifest) -> Result<()> {
    if m.game.size < 8 || m.game.size > 512 {
        bail!("game.size must be 8-512");
    }
    if m.game.out_dir.trim().is_empty() {
        bail!("game.out_dir must not be empty");
    }
    let (mut c, mut s, mut t, mut v, mut a) = Default::default();
    for e in &m.characters {
        check_id("character", &e.id, &mut c)?;
        if e.prompt.trim().is_empty() {
            bail!("character '{}' needs a prompt", e.id);
        }
        if let Some(d) = e.directions {
            if ![1, 4, 8].contains(&d) {
                bail!("character '{}': directions must be 1, 4 or 8", e.id);
            }
        }
    }
    for e in &m.sprites {
        check_id("sprite", &e.id, &mut s)?;
        if e.prompt.trim().is_empty() {
            bail!("sprite '{}' needs a prompt", e.id);
        }
    }
    for e in &m.tilesets {
        check_id("tileset", &e.id, &mut t)?;
        if e.prompt.trim().is_empty() {
            bail!("tileset '{}' needs a prompt", e.id);
        }
    }
    for e in &m.vfx {
        check_id("vfx", &e.id, &mut v)?;
        if e.effect.trim().is_empty() {
            bail!("vfx '{}' needs an effect (see `polypix64 vfx list`)", e.id);
        }
    }
    for e in &m.sfx {
        check_id("sfx", &e.id, &mut a)?;
        if e.prompt.as_deref().unwrap_or("").trim().is_empty() && e.preset.is_none() && e.params.is_none() {
            bail!("sfx '{}' needs a prompt, preset or params", e.id);
        }
    }
    for ch in &m.characters {
        let actions = character_actions(ch);
        for (anim, events) in &ch.events {
            if !actions.contains(anim) {
                bail!("character '{}': events for '{anim}', which is not one of its actions {:?}", ch.id, actions);
            }
            for ev in events {
                if let Some(id) = &ev.vfx {
                    if !v.contains(id) {
                        bail!("character '{}' {anim} frame {}: unknown vfx '{id}'", ch.id, ev.frame);
                    }
                }
                if let Some(id) = &ev.sfx {
                    if !a.contains(id) {
                        bail!("character '{}' {anim} frame {}: unknown sfx '{id}'", ch.id, ev.frame);
                    }
                }
            }
        }
    }
    Ok(())
}

fn character_actions(ch: &CharacterSpec) -> Vec<String> {
    ch.actions
        .clone()
        .unwrap_or_else(|| vec!["idle".into(), "walk".into(), "attack".into()])
        .into_iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .collect()
}

/// Stable per-entry seed: explicit seed wins, else derived from game seed + kind + id.
fn entry_seed(game_seed: u64, kind: &str, id: &str, explicit: Option<u64>) -> u64 {
    if let Some(s) = explicit {
        return s;
    }
    let h = Sha256::digest(format!("{game_seed}:{kind}:{id}").as_bytes());
    // Keep it in u32 range: some backends (ComfyUI widgets) dislike huge seeds.
    u32::from_le_bytes([h[0], h[1], h[2], h[3]]) as u64
}

// ---------------------------------------------------------------------------
// Build
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct BuildOpts {
    /// Rebuild everything, ignoring the cache.
    pub force: bool,
    /// Only (re)build these ids; others are reused from the cache if present.
    pub only: Option<Vec<String>>,
    /// Override the manifest's out_dir.
    pub out_dir: Option<PathBuf>,
}

pub struct BuildEnv<'a> {
    pub studio: &'a StudioService,
    pub assets_dir: PathBuf,
    pub vfx_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CacheEntry {
    hash: String,
    outputs: Vec<String>,
    meta: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Cache {
    entries: BTreeMap<String, CacheEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildReport {
    pub out_dir: PathBuf,
    pub index: PathBuf,
    pub built: Vec<String>,
    pub cached: Vec<String>,
    pub skipped: Vec<String>,
}

fn spec_hash(kind: &str, spec: &Value) -> String {
    let mut h = Sha256::new();
    h.update(env!("CARGO_PKG_VERSION").as_bytes());
    h.update(kind.as_bytes());
    h.update(serde_json::to_vec(spec).unwrap_or_default());
    format!("{:x}", h.finalize())
}

fn rel(out: &Path, p: &Path) -> String {
    p.strip_prefix(out).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

/// One build job per manifest entry: (kind, id, resolved spec used for hashing).
fn jobs(m: &GameManifest) -> Result<Vec<(&'static str, String, Value)>> {
    let g = &m.game;
    let mut jobs: Vec<(&'static str, String, Value)> = Vec::new();
    for e in &m.sfx {
        let mut s = serde_json::to_value(e)?;
        s["seed"] = json!(entry_seed(g.seed, "sfx", &e.id, e.seed));
        jobs.push(("sfx", e.id.clone(), s));
    }
    for e in &m.vfx {
        let mut s = serde_json::to_value(e)?;
        s["seed"] = json!(entry_seed(g.seed, "vfx", &e.id, e.seed));
        jobs.push(("vfx", e.id.clone(), s));
    }
    for e in &m.sprites {
        let mut s = serde_json::to_value(e)?;
        s["seed"] = json!(entry_seed(g.seed, "sprite", &e.id, e.seed));
        s["size"] = json!(e.size.unwrap_or(g.size));
        s["palette"] = json!(e.palette.clone().unwrap_or_else(|| g.palette.clone()));
        s["colors"] = json!(e.colors.unwrap_or(g.colors));
        s["era"] = json!(g.era);
        jobs.push(("sprite", e.id.clone(), s));
    }
    for e in &m.tilesets {
        let mut s = serde_json::to_value(e)?;
        s["seed"] = json!(entry_seed(g.seed, "tileset", &e.id, e.seed));
        s["size"] = json!(e.size.unwrap_or(g.size));
        s["palette"] = json!(e.palette.clone().unwrap_or_else(|| g.palette.clone()));
        s["colors"] = json!(e.colors.unwrap_or(g.colors));
        s["era"] = json!(g.era);
        jobs.push(("tileset", e.id.clone(), s));
    }
    for e in &m.characters {
        let mut s = serde_json::to_value(e)?;
        // Events don't change the art, so editing them must not trigger a regeneration.
        s.as_object_mut().map(|o| o.remove("events"));
        s["seed"] = json!(entry_seed(g.seed, "character", &e.id, e.seed));
        s["size"] = json!(e.size.unwrap_or(g.size));
        s["palette"] = json!(e.palette.clone().unwrap_or_else(|| g.palette.clone()));
        s["colors"] = json!(e.colors.unwrap_or(g.colors));
        s["era"] = json!(g.era);
        jobs.push(("character", e.id.clone(), s));
    }

    Ok(jobs)
}

fn out_dir_for(m: &GameManifest, manifest_dir: &Path, out_override: Option<&Path>) -> PathBuf {
    match out_override {
        Some(p) => p.to_path_buf(),
        None => manifest_dir.join(&m.game.out_dir),
    }
}

fn read_cache(out: &Path) -> Cache {
    std::fs::read(out.join(CACHE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Where one manifest entry stands relative to the last build.
#[derive(Debug, Clone, Serialize)]
pub struct EntryStatus {
    pub kind: &'static str,
    pub id: String,
    /// "built" (cached output matches the spec), "changed" (built from an older spec) or "new".
    pub state: &'static str,
    /// Output files of the last build, relative to the output folder.
    pub outputs: Vec<String>,
    pub meta: Value,
    /// The entry as the build sees it: game defaults filled in, seed resolved.
    pub spec: Value,
}

/// Compare every entry with the build cache without building anything.
pub fn status(m: &GameManifest, manifest_dir: &Path, out_override: Option<&Path>) -> Result<(PathBuf, Vec<EntryStatus>)> {
    let out = out_dir_for(m, manifest_dir, out_override);
    let cache = read_cache(&out);
    let mut list = Vec::new();
    for (kind, id, spec) in jobs(m)? {
        let key = format!("{kind}:{id}");
        let cached = cache.entries.get(&key).filter(|c| c.outputs.iter().all(|o| out.join(o).exists()));
        let state = match cached {
            Some(c) if c.hash == spec_hash(kind, &spec) => "built",
            Some(_) => "changed",
            None => "new",
        };
        let (outputs, meta) = cached.map(|c| (c.outputs.clone(), c.meta.clone())).unwrap_or_default();
        list.push(EntryStatus { kind, id, state, outputs, meta, spec });
    }
    Ok((out, list))
}

/// Progress notice from a running build: `phase` is "start", "built", "cached" or "skipped".
pub type Progress<'a> = &'a (dyn Fn(&str, &str) + Send + Sync);

/// Build every entry of the manifest at `manifest_dir` into the output folder.
pub async fn build(m: &GameManifest, manifest_dir: &Path, env: &BuildEnv<'_>, opts: &BuildOpts) -> Result<BuildReport> {
    build_with_progress(m, manifest_dir, env, opts, &|_, _| {}).await
}

/// Like [`build`], reporting each entry as it starts and finishes.
pub async fn build_with_progress(
    m: &GameManifest,
    manifest_dir: &Path,
    env: &BuildEnv<'_>,
    opts: &BuildOpts,
    progress: Progress<'_>,
) -> Result<BuildReport> {
    validate(m)?;
    let out = out_dir_for(m, manifest_dir, opts.out_dir.as_deref());
    std::fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;
    let cache_path = out.join(CACHE_FILE);
    let mut cache = read_cache(&out);

    let wanted = |id: &str| opts.only.as_ref().map(|o| o.iter().any(|x| x == id)).unwrap_or(true);
    let mut report = BuildReport { out_dir: out.clone(), index: out.join(INDEX_FILE), built: vec![], cached: vec![], skipped: vec![] };
    let mut metas: BTreeMap<String, Value> = BTreeMap::new();

    for (kind, id, spec) in jobs(m)? {
        let key = format!("{kind}:{id}");
        let hash = spec_hash(kind, &spec);
        let cached = cache.entries.get(&key).filter(|c| c.outputs.iter().all(|o| out.join(o).exists())).cloned();
        let up_to_date = cached.as_ref().map(|c| c.hash == hash).unwrap_or(false);
        if !wanted(&id) {
            if let Some(c) = cached {
                metas.insert(key.clone(), c.meta);
                progress("skipped", &key);
                report.skipped.push(key);
                continue;
            }
            bail!("'{id}' was excluded by --only but has never been built; build it once first");
        }
        if up_to_date && !opts.force {
            metas.insert(key.clone(), cached.unwrap().meta);
            progress("cached", &key);
            report.cached.push(key);
            continue;
        }
        progress("start", &key);
        let (outputs, meta) = match kind {
            "sfx" => build_sfx(&out, &id, &spec),
            "vfx" => build_vfx(&out, &id, &spec, &env.vfx_dir),
            "sprite" => build_sprite(&out, &id, &spec, env).await,
            "tileset" => build_tileset(&out, &id, &spec, env).await,
            "character" => build_character(&out, &id, &spec, env).await,
            _ => unreachable!(),
        }
        .with_context(|| format!("building {kind} '{id}'"))?;
        cache.entries.insert(key.clone(), CacheEntry { hash, outputs, meta: meta.clone() });
        // Save after every entry so an interrupted build keeps its progress.
        std::fs::write(&cache_path, serde_json::to_vec_pretty(&cache)?)?;
        metas.insert(key.clone(), meta);
        progress("built", &key);
        report.built.push(key);
    }

    let index = make_index(m, &metas)?;
    std::fs::write(&report.index, serde_json::to_vec_pretty(&index)?)?;
    Ok(report)
}

fn build_sfx(out: &Path, id: &str, spec: &Value) -> Result<(Vec<String>, Value)> {
    let req = crate::sfx::SfxRequest {
        prompt: spec["prompt"].as_str().map(String::from),
        preset: spec["preset"].as_str().map(String::from),
        seed: spec["seed"].as_u64(),
        variants: Some(1),
        variation: spec["variation"].as_f64().map(|v| v as f32),
        sample_rate: spec["sample_rate"].as_u64().map(|v| v as u32),
        params: spec.get("params").filter(|v| !v.is_null()).cloned(),
    };
    let r = crate::sfx::generate(&req)?.remove(0);
    let dir = out.join("sfx");
    std::fs::create_dir_all(&dir)?;
    let wav = dir.join(format!("{id}.wav"));
    let params = dir.join(format!("{id}.json"));
    std::fs::write(&wav, &r.wav)?;
    std::fs::write(&params, serde_json::to_vec_pretty(&json!({ "preset": r.preset, "params": r.params }))?)?;
    let meta = json!({ "wav": rel(out, &wav), "params": rel(out, &params), "duration_s": r.duration_s, "preset": r.preset });
    Ok((vec![rel(out, &wav), rel(out, &params)], meta))
}

fn build_vfx(out: &Path, id: &str, spec: &Value, vfx_dir: &Path) -> Result<(Vec<String>, Value)> {
    let effect = spec["effect"].as_str().unwrap_or_default().to_string();
    let opts: crate::vfx_render::VfxRenderOpts = serde_json::from_value(spec.clone())?;
    let rendered = crate::vfx_render::render(&effect, vfx_dir, &opts)?;
    let info = crate::vfx_render::export(&rendered, &out.join("vfx").join(format!("{id}.png")), 0, false)?;
    let mut outputs = Vec::new();
    let mut meta = json!({
        "effect": effect,
        "frames": info["frame_count"],
        "frame_size": info["frame_size"],
        "fps": info["fps"],
        "loop": info["loop"],
    });
    for k in ["sheet", "atlas", "webp", "gif"] {
        let p = PathBuf::from(info[k].as_str().ok_or_else(|| anyhow!("missing {k}"))?);
        let r = rel(out, &p);
        meta[k] = json!(r);
        outputs.push(r);
    }
    Ok((outputs, meta))
}

fn active_file(env: &BuildEnv<'_>, rec: &Value, name: &str) -> Result<PathBuf> {
    let aid = rec["id"].as_str().ok_or_else(|| anyhow!("generator returned no asset id"))?;
    crate::studio::revision_view::resolve_file(&env.assets_dir, aid, name, Some(crate::studio::revisions::active(rec)))
}

async fn build_sprite(out: &Path, id: &str, spec: &Value, env: &BuildEnv<'_>) -> Result<(Vec<String>, Value)> {
    let d = crate::studio::GenerateReq::default();
    let rec = env
        .studio
        .generate_sprite(crate::studio::GenerateReq {
            prompt: spec["prompt"].as_str().unwrap_or_default().into(),
            size: spec["size"].as_u64().unwrap_or(32) as u32,
            palette: spec["palette"].as_str().map(String::from),
            colors: spec["colors"].as_u64().unwrap_or(24) as usize,
            seed: spec["seed"].as_u64(),
            era: spec["era"].as_str().unwrap_or("16bit").into(),
            style: spec["style"].as_str().map(String::from).unwrap_or(d.style.clone()),
            view: spec["view"].as_str().map(String::from).unwrap_or(d.view.clone()),
            ..d
        })
        .await?;
    let src = active_file(env, &rec, "sprite.png")?;
    let dir = out.join("sprites");
    std::fs::create_dir_all(&dir)?;
    let dst = dir.join(format!("{id}.png"));
    std::fs::copy(&src, &dst)?;
    let (w, h) = image::image_dimensions(&dst)?;
    Ok((vec![rel(out, &dst)], json!({ "image": rel(out, &dst), "size": [w, h], "asset_id": rec["id"] })))
}

async fn build_tileset(out: &Path, id: &str, spec: &Value, env: &BuildEnv<'_>) -> Result<(Vec<String>, Value)> {
    let d = crate::studio::TileReq::default();
    let rec = env
        .studio
        .tileset(crate::studio::TileReq {
            prompt: spec["prompt"].as_str().unwrap_or_default().into(),
            size: spec["size"].as_u64().unwrap_or(32) as u32,
            palette: spec["palette"].as_str().map(String::from),
            colors: spec["colors"].as_u64().unwrap_or(24) as usize,
            seed: spec["seed"].as_u64(),
            era: spec["era"].as_str().unwrap_or("16bit").into(),
            mode: spec["mode"].as_str().map(String::from).unwrap_or(d.mode.clone()),
            ..d
        })
        .await?;
    let src = active_file(env, &rec, "tile.png")?;
    let dir = out.join("tilesets");
    std::fs::create_dir_all(&dir)?;
    let dst = dir.join(format!("{id}.png"));
    std::fs::copy(&src, &dst)?;
    let (w, h) = image::image_dimensions(&dst)?;
    Ok((vec![rel(out, &dst)], json!({ "image": rel(out, &dst), "size": [w, h], "asset_id": rec["id"] })))
}

async fn build_character(out: &Path, id: &str, spec: &Value, env: &BuildEnv<'_>) -> Result<(Vec<String>, Value)> {
    let d = crate::studio::CharacterPackReq::default();
    let actions: Vec<String> = spec["actions"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).map(|s| s.trim().to_ascii_lowercase()).collect())
        .unwrap_or(d.actions.clone());
    let rec = env
        .studio
        .generate_character_pack(crate::studio::CharacterPackReq {
            prompt: spec["prompt"].as_str().unwrap_or_default().into(),
            attack_prompt: spec["attack_prompt"].as_str().unwrap_or_default().into(),
            actions,
            directions: spec["directions"].as_u64().map(|v| v as u32).unwrap_or(d.directions),
            iso_diagonals: spec["iso"].as_bool().unwrap_or(false),
            flip_east: spec["flip_east"].as_bool().unwrap_or(false),
            size: spec["size"].as_u64().unwrap_or(32) as u32,
            palette: spec["palette"].as_str().map(String::from),
            colors: spec["colors"].as_u64().unwrap_or(24) as usize,
            style: spec["style"].as_str().map(String::from).unwrap_or(d.style.clone()),
            view: spec["view"].as_str().map(String::from).unwrap_or(d.view.clone()),
            era: spec["era"].as_str().unwrap_or("16bit").into(),
            seed: spec["seed"].as_u64(),
            use_video_for_walk: spec["video_walk"].as_bool().unwrap_or(d.use_video_for_walk),
            non_humanoid: spec["non_humanoid"].as_bool().unwrap_or(false),
            ..d
        })
        .await?;
    let zip_path = active_file(env, &rec, "character_pack.zip")?;
    let dir = out.join("characters").join(id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).with_context(|| format!("clearing {}", dir.display()))?;
    }
    std::fs::create_dir_all(&dir)?;
    let outputs = extract_zip(&zip_path, &dir)?.into_iter().map(|p| rel(out, &p)).collect::<Vec<_>>();

    // Re-describe the pack with paths relative to the build folder.
    let pack: Value = serde_json::from_slice(&std::fs::read(dir.join("index.json"))?).context("character pack index.json")?;
    let mut animations = serde_json::Map::new();
    if let Some(anims) = pack["animations"].as_object() {
        for (name, a) in anims {
            let sheet = dir.join("animations").join(format!("{name}_sheet.png"));
            let gif = dir.join("animations").join(format!("{name}.gif"));
            animations.insert(
                name.clone(),
                json!({
                    "sheet": if sheet.exists() { Some(rel(out, &sheet)) } else { None },
                    "gif": if gif.exists() { Some(rel(out, &gif)) } else { None },
                    "frames": a["frames"],
                    "fps": a["fps"],
                    "loop": a["loop"],
                    "frame_size": [a["frame_size"]["w"], a["frame_size"]["h"]],
                }),
            );
        }
    }
    let file = |n: &str| {
        let p = dir.join(n);
        if p.exists() { Some(rel(out, &p)) } else { None }
    };
    let meta = json!({
        "dir": rel(out, &dir),
        "anchor": file("anchor.png"),
        "turnaround": file("turnaround.png"),
        "pack_index": file("index.json"),
        "directions": pack["directions"],
        "animations": animations,
        "asset_id": rec["id"],
    });
    Ok((outputs, meta))
}

/// Extract a zip into `dest`, refusing entries that would escape it.
fn extract_zip(zip_path: &Path, dest: &Path) -> Result<Vec<PathBuf>> {
    let f = std::fs::File::open(zip_path)?;
    let mut z = zip::ZipArchive::new(f)?;
    let mut written = Vec::new();
    for i in 0..z.len() {
        let mut entry = z.by_index(i)?;
        let Some(name) = entry.enclosed_name() else { bail!("unsafe path in character pack zip") };
        if name.components().any(|c| !matches!(c, Component::Normal(_))) {
            bail!("unsafe path in character pack zip");
        }
        let target = dest.join(&name);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut outf = std::fs::File::create(&target)?;
        std::io::copy(&mut entry, &mut outf)?;
        written.push(target);
    }
    Ok(written)
}

/// Assemble game_index.json: every asset with relative paths, plus per-frame
/// events with their VFX/SFX resolved, so engines need just one file.
fn make_index(m: &GameManifest, metas: &BTreeMap<String, Value>) -> Result<Value> {
    let get = |k: &str| metas.get(k).cloned().unwrap_or(Value::Null);
    let mut characters = serde_json::Map::new();
    for ch in &m.characters {
        let mut meta = get(&format!("character:{}", ch.id));
        for (anim, events) in &ch.events {
            let frames = meta["animations"][anim]["frames"].as_u64();
            let Some(frames) = frames else {
                bail!("character '{}' has no '{anim}' animation in its generated pack", ch.id);
            };
            let mut list = Vec::new();
            for ev in events {
                if u64::from(ev.frame) >= frames {
                    bail!("character '{}' {anim}: event frame {} but the animation has {frames} frames (0-{})", ch.id, ev.frame, frames - 1);
                }
                list.push(json!({
                    "frame": ev.frame,
                    "vfx": ev.vfx,
                    "sfx": ev.sfx,
                    "tag": ev.tag,
                }));
            }
            meta["animations"][anim]["events"] = Value::Array(list);
        }
        characters.insert(ch.id.clone(), meta);
    }
    let collect = |kind: &str, ids: Vec<&String>| -> serde_json::Map<String, Value> {
        ids.into_iter().map(|id| (id.clone(), get(&format!("{kind}:{id}")))).collect()
    };
    Ok(json!({
        "format": INDEX_FORMAT,
        "name": m.game.name,
        "generated_by": format!("polypix64 {}", env!("CARGO_PKG_VERSION")),
        "palette": m.game.palette,
        "characters": characters,
        "sprites": collect("sprite", m.sprites.iter().map(|e| &e.id).collect()),
        "tilesets": collect("tileset", m.tilesets.iter().map(|e| &e.id).collect()),
        "vfx": collect("vfx", m.vfx.iter().map(|e| &e.id).collect()),
        "sfx": collect("sfx", m.sfx.iter().map(|e| &e.id).collect()),
    }))
}

/// A commented starter manifest for `polypix64 build --init`.
pub const TEMPLATE: &str = r#"# PolyPix64 game asset manifest. Build with: polypix64 build game.yaml
game:
  name: "My Pixel Game"
  size: 48            # default pixel size for characters, sprites and tiles
  palette: auto       # or a palette id from `polypix64 palettes`, e.g. pico8
  colors: 24
  era: 16bit
  seed: 7             # every entry gets a stable seed derived from this
  out_dir: build      # relative to this file

characters:
  - id: hero
    prompt: "young knight with a blue cape and a short sword"
    attack_prompt: "quick forward sword slash"
    directions: 4
    events:            # 0-based frames; vfx/sfx refer to ids below
      attack:
        - { frame: 3, vfx: slash, sfx: swing, tag: hitbox_on }
      walk:
        - { frame: 1, sfx: step }
        - { frame: 5, sfx: step }

sprites:
  - id: chest
    prompt: "wooden treasure chest with iron bands"
    style: prop

tilesets:
  - id: dungeon-floor
    prompt: "mossy dungeon stone floor"

vfx:
  - id: slash
    effect: melee/sword-slash
    frames: 8
  - id: coin-spin
    effect: pickups/coin-spin

sfx:
  - id: swing
    preset: swing
  - id: step
    prompt: "soft short footstep"
  - id: coin
    preset: coin
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comfy::ComfyManager;
    use crate::config::{AppConfig, ConnectionMode};
    use std::sync::Arc;
    use tokio::sync::RwLock;

    fn mock_studio(dir: &Path) -> (StudioService, PathBuf, PathBuf) {
        let mut cfg = AppConfig::default();
        cfg.comfy.mode = ConnectionMode::Mock;
        cfg.data_dir = Some(dir.join("data").display().to_string());
        let assets = cfg.assets_dir_path();
        let vfx = cfg.vfx_dir_path();
        let shared = Arc::new(RwLock::new(cfg));
        let comfy = ComfyManager::new(shared.clone());
        (StudioService::new(shared, comfy), assets, vfx)
    }

    #[test]
    fn template_parses_and_validates() {
        let m = parse(TEMPLATE).unwrap();
        assert_eq!(m.characters.len(), 1);
        assert_eq!(m.sfx.len(), 3);
        assert_eq!(m.game.size, 48);
    }

    #[test]
    fn validation_catches_mistakes() {
        let bad_ref = "sfx: [{id: a, preset: coin}]\ncharacters: [{id: h, prompt: x, events: {attack: [{frame: 1, sfx: nope}]}}]";
        assert!(parse(bad_ref).unwrap_err().to_string().contains("unknown sfx 'nope'"));
        let dup = "sfx: [{id: a, preset: coin}, {id: a, preset: jump}]";
        assert!(format!("{:#}", parse(dup).unwrap_err()).contains("duplicate sfx id 'a'"));
        let typo = "sfx: [{id: a, presett: coin}]";
        assert!(parse(typo).is_err());
        let bad_anim = "characters: [{id: h, prompt: x, actions: [idle], events: {attack: [{frame: 1}]}}]";
        assert!(parse(bad_anim).unwrap_err().to_string().contains("not one of its actions"));
        let bad_id = "vfx: [{id: '../x', effect: fire/torch}]";
        assert!(parse(bad_id).is_err());
        assert!(parse("sfx: [{id: a}]").is_err());
    }

    #[test]
    fn seeds_are_stable_and_distinct() {
        assert_eq!(entry_seed(7, "sfx", "a", None), entry_seed(7, "sfx", "a", None));
        assert_ne!(entry_seed(7, "sfx", "a", None), entry_seed(7, "sfx", "b", None));
        assert_ne!(entry_seed(7, "sfx", "a", None), entry_seed(8, "sfx", "a", None));
        assert_eq!(entry_seed(7, "sfx", "a", Some(99)), 99);
    }

    #[tokio::test]
    async fn full_build_with_cache_and_events() {
        let dir = tempfile::tempdir().unwrap();
        let (studio, assets_dir, vfx_dir) = mock_studio(dir.path());
        let env = BuildEnv { studio: &studio, assets_dir, vfx_dir };
        let yaml = r#"
game: { name: Test, size: 32, seed: 3 }
characters:
  - id: hero
    prompt: "arcane ranger"
    video_walk: false
    events:
      attack: [{ frame: 2, vfx: spark, sfx: hit, tag: hitbox_on }]
sprites: [{ id: chest, prompt: "treasure chest" }]
tilesets: [{ id: floor, prompt: "stone floor" }]
vfx: [{ id: spark, effect: impacts/hit-spark, frames: 4 }]
sfx: [{ id: hit, preset: hit }]
"#;
        let m = parse(yaml).unwrap();
        let r = build(&m, dir.path(), &env, &BuildOpts::default()).await.unwrap();
        assert_eq!(r.built.len(), 5, "{:?}", r.built);
        let out = dir.path().join("build");
        let idx: Value = serde_json::from_slice(&std::fs::read(out.join("game_index.json")).unwrap()).unwrap();
        assert_eq!(idx["format"], INDEX_FORMAT);
        let ev = &idx["characters"]["hero"]["animations"]["attack"]["events"][0];
        assert_eq!(ev["vfx"], "spark");
        assert_eq!(ev["sfx"], "hit");
        for p in [
            idx["sfx"]["hit"]["wav"].as_str().unwrap(),
            idx["vfx"]["spark"]["sheet"].as_str().unwrap(),
            idx["vfx"]["spark"]["webp"].as_str().unwrap(),
            idx["sprites"]["chest"]["image"].as_str().unwrap(),
            idx["tilesets"]["floor"]["image"].as_str().unwrap(),
            idx["characters"]["hero"]["animations"]["attack"]["sheet"].as_str().unwrap(),
        ] {
            assert!(out.join(p).exists(), "missing {p}");
        }

        // Second build: everything cached.
        let r2 = build(&m, dir.path(), &env, &BuildOpts::default()).await.unwrap();
        assert!(r2.built.is_empty(), "{:?}", r2.built);
        assert_eq!(r2.cached.len(), 5);

        // Editing only events doesn't regenerate the character.
        let m3 = parse(&yaml.replace("frame: 2", "frame: 1")).unwrap();
        let r3 = build(&m3, dir.path(), &env, &BuildOpts::default()).await.unwrap();
        assert!(r3.built.is_empty(), "{:?}", r3.built);

        // Changing an sfx rebuilds just that entry.
        let m4 = parse(&yaml.replace("preset: hit", "preset: crit")).unwrap();
        let r4 = build(&m4, dir.path(), &env, &BuildOpts::default()).await.unwrap();
        assert_eq!(r4.built, vec!["sfx:hit".to_string()]);

        // Out-of-range event frame fails with a clear message.
        let m5 = parse(&yaml.replace("frame: 2", "frame: 99")).unwrap();
        let err = build(&m5, dir.path(), &env, &BuildOpts::default()).await.unwrap_err().to_string();
        assert!(err.contains("event frame 99"), "{err}");

        // --only rebuilds just the named entry.
        let r6 = build(&m, dir.path(), &env, &BuildOpts { only: Some(vec!["spark".into()]), force: true, ..Default::default() }).await.unwrap();
        assert_eq!(r6.built, vec!["vfx:spark".to_string()]);
        assert_eq!(r6.skipped.len(), 4);
    }
}
