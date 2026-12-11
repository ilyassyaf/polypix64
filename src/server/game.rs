//! Studio endpoints for the game manifest (`game.yaml`): read it with each
//! entry's build state, save edits, run a build in the background and serve
//! the built files.

use axum::{
    extract::{Path as AxumPath, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::AppState;
use crate::manifest;

type ApiError = (StatusCode, Json<Value>);

fn bad(msg: impl std::fmt::Display) -> ApiError {
    (StatusCode::BAD_REQUEST, Json(json!({ "detail": msg.to_string() })))
}

fn conflict(msg: impl std::fmt::Display) -> ApiError {
    (StatusCode::CONFLICT, Json(json!({ "detail": msg.to_string() })))
}

/// Progress of the current (or last) background build.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct BuildProgress {
    pub running: bool,
    /// Entry key ("kind:id") being generated right now.
    pub current: Option<String>,
    /// Entries finished so far, in order: {key, phase}.
    pub done: Vec<Value>,
    pub total: usize,
    pub error: Option<String>,
    pub report: Option<Value>,
}

#[derive(Debug)]
pub struct GameInner {
    pub path: PathBuf,
    pub build: BuildProgress,
}

/// Shared handle to the game manifest the Studio has open.
#[derive(Debug, Clone)]
pub struct GameSlot(pub Arc<Mutex<GameInner>>);

impl GameSlot {
    pub fn new(path: PathBuf) -> Self {
        Self(Arc::new(Mutex::new(GameInner { path, build: BuildProgress::default() })))
    }
    fn path(&self) -> PathBuf {
        self.0.lock().unwrap().path.clone()
    }
    fn progress(&self) -> BuildProgress {
        self.0.lock().unwrap().build.clone()
    }
}

impl Default for GameSlot {
    fn default() -> Self {
        Self::new(PathBuf::from("game.yaml"))
    }
}

fn manifest_dir(path: &Path) -> PathBuf {
    path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Everything the Studio shows about the open manifest.
fn view(slot: &GameSlot) -> Value {
    let path = slot.path();
    let build = serde_json::to_value(slot.progress()).unwrap_or(Value::Null);
    let shown = absolute(&path).display().to_string();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return json!({ "path": shown, "exists": false, "build": build });
    };
    let m = match manifest::parse(&text) {
        Ok(m) => m,
        Err(e) => return json!({ "path": shown, "exists": true, "yaml": text, "error": format!("{e:#}"), "build": build }),
    };
    let (out, entries) = match manifest::status(&m, &manifest_dir(&path), None) {
        Ok(v) => v,
        Err(e) => return json!({ "path": shown, "exists": true, "yaml": text, "error": format!("{e:#}"), "build": build }),
    };
    json!({
        "path": shown,
        "exists": true,
        "yaml": text,
        "manifest": m,
        "out_dir": absolute(&out).display().to_string(),
        "entries": entries,
        "build": build,
    })
}

pub async fn api_get_game(State(st): State<AppState>) -> Json<Value> {
    Json(view(&st.game))
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct SaveGameIn {
    /// Structured manifest, as returned in `manifest`. Written back as plain YAML.
    pub manifest: Option<Value>,
    /// Raw YAML text. Kept as written, comments included.
    pub yaml: Option<String>,
}

pub async fn api_save_game(State(st): State<AppState>, Json(body): Json<SaveGameIn>) -> Result<Json<Value>, ApiError> {
    if st.game.progress().running {
        return Err(conflict("a build is running; wait for it to finish before editing game.yaml"));
    }
    let text = match (body.yaml, body.manifest) {
        (Some(y), _) => {
            manifest::parse(&y).map_err(|e| bad(format!("{e:#}")))?;
            y
        }
        (None, Some(v)) => {
            let m: manifest::GameManifest = serde_json::from_value(v).map_err(|e| bad(format!("invalid manifest: {e}")))?;
            manifest::validate(&m).map_err(|e| bad(format!("{e:#}")))?;
            manifest::to_yaml(&m).map_err(|e| bad(format!("{e:#}")))?
        }
        (None, None) => return Err(bad("send `manifest` or `yaml`")),
    };
    let path = st.game.path();
    std::fs::write(&path, text).map_err(|e| bad(format!("writing {}: {e}", path.display())))?;
    Ok(Json(view(&st.game)))
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct OpenGameIn {
    pub path: String,
}

fn check_yaml_path(raw: &str) -> Result<PathBuf, ApiError> {
    let p = PathBuf::from(raw.trim());
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext != "yaml" && ext != "yml" {
        return Err(bad("the game file must end in .yaml or .yml"));
    }
    Ok(p)
}

pub async fn api_open_game(State(st): State<AppState>, Json(body): Json<OpenGameIn>) -> Result<Json<Value>, ApiError> {
    let p = check_yaml_path(&body.path)?;
    if st.game.progress().running {
        return Err(conflict("a build is running; wait for it to finish before switching games"));
    }
    let mut g = st.game.0.lock().unwrap();
    g.path = p;
    g.build = BuildProgress::default();
    drop(g);
    Ok(Json(view(&st.game)))
}

pub async fn api_init_game(State(st): State<AppState>, Json(body): Json<OpenGameIn>) -> Result<Json<Value>, ApiError> {
    let p = if body.path.trim().is_empty() { st.game.path() } else { check_yaml_path(&body.path)? };
    if st.game.progress().running {
        return Err(conflict("a build is running; wait for it to finish before creating a new game"));
    }
    if p.exists() {
        return Err(conflict(format!("{} already exists", p.display())));
    }
    if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| bad(format!("creating {}: {e}", dir.display())))?;
    }
    std::fs::write(&p, manifest::TEMPLATE).map_err(|e| bad(format!("writing {}: {e}", p.display())))?;
    let mut g = st.game.0.lock().unwrap();
    g.path = p;
    g.build = BuildProgress::default();
    drop(g);
    Ok(Json(view(&st.game)))
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct BuildGameIn {
    pub only: Option<Vec<String>>,
    pub force: bool,
}

pub async fn api_build_game(State(st): State<AppState>, Json(body): Json<BuildGameIn>) -> Result<Json<Value>, ApiError> {
    let path = st.game.path();
    let m = manifest::load(&path).map_err(|e| bad(format!("{e:#}")))?;
    let (_, entries) = manifest::status(&m, &manifest_dir(&path), None).map_err(|e| bad(format!("{e:#}")))?;
    {
        let mut g = st.game.0.lock().unwrap();
        if g.build.running {
            return Err(conflict("a build is already running"));
        }
        g.build = BuildProgress { running: true, total: entries.len(), ..Default::default() };
    }
    let slot = st.game.clone();
    let studio = st.studio.clone();
    let (assets_dir, vfx_dir) = {
        let cfg = st.config.read().await;
        (cfg.assets_dir_path(), cfg.vfx_dir_path())
    };
    let opts = manifest::BuildOpts { force: body.force, only: body.only.filter(|o| !o.is_empty()), out_dir: None };
    tokio::spawn(async move {
        let env = manifest::BuildEnv { studio: &studio, assets_dir, vfx_dir };
        let progress_slot = slot.clone();
        let on = move |phase: &str, key: &str| {
            let mut g = progress_slot.0.lock().unwrap();
            if phase == "start" {
                g.build.current = Some(key.to_string());
            } else {
                if g.build.current.as_deref() == Some(key) {
                    g.build.current = None;
                }
                g.build.done.push(json!({ "key": key, "phase": phase }));
            }
        };
        let res = manifest::build_with_progress(&m, &manifest_dir(&path), &env, &opts, &on).await;
        let mut g = slot.0.lock().unwrap();
        g.build.running = false;
        g.build.current = None;
        match res {
            Ok(r) => g.build.report = serde_json::to_value(&r).ok(),
            Err(e) => g.build.error = Some(format!("{e:#}")),
        }
    });
    Ok(Json(serde_json::to_value(st.game.progress()).unwrap_or(Value::Null)))
}

pub async fn api_build_progress(State(st): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(st.game.progress()).unwrap_or(Value::Null))
}

/// Serve one file from the build output folder.
pub async fn api_game_file(State(st): State<AppState>, AxumPath(rel): AxumPath<String>) -> Response {
    let path = st.game.path();
    let Ok(m) = manifest::load(&path) else {
        return (StatusCode::NOT_FOUND, "no game manifest").into_response();
    };
    let out = manifest_dir(&path).join(&m.game.out_dir);
    let rel_path = Path::new(&rel);
    if rel_path.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return (StatusCode::BAD_REQUEST, "invalid file path").into_response();
    }
    let (Ok(root), Ok(target)) = (out.canonicalize(), out.join(rel_path).canonicalize()) else {
        return (StatusCode::NOT_FOUND, "file not found").into_response();
    };
    if !target.starts_with(&root) {
        return (StatusCode::BAD_REQUEST, "invalid file path").into_response();
    }
    match tokio::fs::read(&target).await {
        Ok(bytes) => {
            let mime = mime_guess::from_path(&target).first_or_octet_stream().to_string();
            ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "no-store".to_string())], bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "file not found").into_response(),
    }
}
