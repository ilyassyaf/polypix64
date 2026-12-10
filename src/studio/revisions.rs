//! The manifest is the per-asset commit point. Lock files have a stable identity
//! outside the asset (including across a whole-asset deletion); never unlink one.
use super::revision_io::{durable_rename, switch_manifest, sync_dir};
use super::{
    apply_version_params, extract_version_params, make_version_label,
    revision_view::{carry_input, data_file, View},
};
use crate::asset_paths::{file_in, reject_link};
use anyhow::{anyhow, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

#[derive(Debug)]
pub(crate) struct RevisionConflict {
    pub expected: u64,
    pub actual: Option<u64>,
}

impl fmt::Display for RevisionConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let observed = self
            .actual
            .map(|n| n.to_string())
            .unwrap_or_else(|| "deleted asset".into());
        write!(
            f,
            "asset revision conflict: expected {}, found {observed}; reload before retrying",
            self.expected
        )
    }
}
impl std::error::Error for RevisionConflict {}

fn lock_path(asset: &Path) -> Result<PathBuf> {
    let locks = asset
        .parent()
        .context("missing gallery")?
        .join(".revision-locks");
    reject_link(&locks)?;
    fs::create_dir_all(&locks)?;
    file_in(
        &locks,
        asset
            .file_name()
            .and_then(|s| s.to_str())
            .context("missing asset id")?,
    )
}

pub(super) fn open_lock(asset: &Path) -> Result<fs::File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path(asset)?)?;
    Ok(file)
}

pub(super) fn asset_lock(asset: &Path) -> Result<fs::File> {
    let file = open_lock(asset)?;
    file.lock()?;
    Ok(file)
}

pub(super) fn claim_new_asset(asset: &Path) -> Result<fs::File> {
    // The stable OS lock serializes creation. Its mere existence does not mean
    // a creation committed: a process may have stopped after claiming it.
    let file = asset_lock(asset)?;
    ensure!(file.metadata()?.len() == 0, "Asset id has been retired");
    ensure!(!asset.try_exists()?, "Asset id already exists");
    Ok(file)
}

pub(super) fn read_manifest(asset: &Path) -> Result<Value> {
    let id = asset.file_name().and_then(|s| s.to_str()).context("missing asset identity")?;
    let (_, meta) = crate::asset_paths::AssetId::parse(id)?.record(asset.parent().context("missing gallery")?)?;
    ensure!(
        meta.get("rev")
            .is_none_or(|rev| rev.as_u64().is_some_and(|n| n > 0)),
        "invalid revision in manifest"
    );
    Ok(meta)
}

pub(super) fn revision(meta: &Value) -> u64 {
    meta["rev"].as_u64().unwrap_or(1)
}

pub(super) fn check_revision(expected: u64, live: &Value) -> Result<()> {
    let actual = revision(live);
    if actual != expected {
        return Err(RevisionConflict {
            expected,
            actual: Some(actual),
        }
        .into());
    }
    Ok(())
}

pub(crate) fn active(meta: &Value) -> u64 {
    meta["active_version"].as_u64().unwrap_or(1)
}
fn read_at(asset: &Path, expected: u64) -> Result<Value> {
    match read_manifest(asset) {
        Ok(live) => {
            check_revision(expected, &live)?;
            Ok(live)
        }
        Err(e)
            if e.downcast_ref::<crate::asset_paths::AssetNotFound>().is_some_and(|v| v.missing)
                || e.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::NotFound) =>
        {
            Err(RevisionConflict {
                expected,
                actual: None,
            }
            .into())
        }
        Err(e) => Err(e),
    }
}
fn next_rev(meta: &Value) -> Result<u64> {
    revision(meta)
        .checked_add(1)
        .context("asset revision exhausted")
}

pub(super) fn capture_revision(asset: &Path, expected: Option<u64>) -> Result<u64> {
    match expected {
        Some(n) => {
            read_at(asset, n)?;
            Ok(n)
        }
        None => Ok(revision(&read_manifest(asset)?)),
    }
}

// Only an edited asset gets a history. Root files stay in place and immutable.
fn prepare_history(meta: &mut Value) -> Result<()> {
    if meta["revision_layout"] == 1 {
        return Ok(());
    }
    ensure!(
        meta["revision_layout"].is_null(),
        "unsupported asset revision layout"
    );
    let params = extract_version_params(meta);
    let v = active(meta);
    if let Some(vs) = meta["versions"].as_array_mut().filter(|v| !v.is_empty()) {
        for entry in vs.iter_mut() {
            if entry["v"].as_u64() == Some(v) {
                entry["storage"] = json!("root");
                entry["params"] = params.clone(); // exactly the metadata paired with the frozen root
                continue;
            }
            // Preserve last known values, not invented historical choices.
            for &key in super::FORMERLY_SHARED {
                if let Some(value) = params.get(key) {
                    if entry["params"].get(key).is_none() {
                        entry["params"][key] = value.clone();
                    }
                }
            }
        }
    } else {
        let label = make_version_label(meta["kind"].as_str().unwrap_or(""), meta);
        meta["versions"] = json!([{"v":1,"storage":"root","label":label,"created":meta["created"],"params":params}]);
        meta["active_version"] = json!(1);
        meta["next_version"] = json!(2);
    }
    meta["revision_layout"] = json!(1);
    Ok(())
}

/// Private same-volume inputs for a render. Change masks or append raw frames
/// here, never in a published View. No writable hard links to older versions.
pub(super) struct Draft {
    asset: PathBuf,
    base_rev: u64,
    stage: tempfile::TempDir,
    // Legacy pack resize reads the prior outputs, but must not publish them
    // alongside the replacements. Pin them before releasing the shared lock.
    prior_frames: Option<tempfile::TempDir>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DraftInputs {
    Sources,
    ExtendSpin,
}

pub(super) async fn begin(
    asset: PathBuf,
    expected: Option<u64>,
    inputs: DraftInputs,
) -> Result<(Value, Draft)> {
    tokio::task::spawn_blocking(move || {
        let expected = capture_revision(&asset, expected)?;
        // Pin the input set while copying it; a delete may reclaim those files.
        // No lock survives into image processing.
        let lock = open_lock(&asset)?;
        lock.lock_shared()?;
        let base = read_at(&asset, expected)?;
        let draft = Draft::capture(&asset, &base, inputs)?;
        Ok((base, draft))
    })
    .await?
}
impl Draft {
    #[cfg(test)]
    pub(super) fn new(asset: &Path, base: &Value) -> Result<Self> {
        Self::capture(asset, base, DraftInputs::Sources)
    }
    fn capture(asset: &Path, base: &Value, inputs: DraftInputs) -> Result<Self> {
        let view = View::select(asset, base, active(base))?;
        // Sibling in the same gallery: deletion must not remove a renderer's
        // private inputs. The final rename forbids cross-volume moves.
        let work = asset
            .parent()
            .context("missing gallery")?
            .join(".revision-work");
        reject_link(&work)?;
        fs::create_dir_all(&work)?;
        let stage = tempfile::Builder::new()
            .prefix(".stage-")
            .tempdir_in(&work)?;
        // Follow declared raw inputs as well as conventional names. An old
        // asset need not have used today's raw_ prefix or ASCII-only slugs.
        let declared: std::collections::BTreeSet<&str> =
            ["raw_frame_files", "spin_frame_files", "raw_variant_files"]
                .iter()
                .filter_map(|key| base[*key].as_array())
                .flatten()
                .filter_map(Value::as_str)
                .collect();
        for name in view.names()?.into_iter().filter(|n| {
            inputs == DraftInputs::ExtendSpin || carry_input(n) || declared.contains(n.as_str())
        }) {
            fs::copy(
                view.file(&name)?,
                crate::asset_paths::stored_file_in(stage.path(), &name)?,
            )?;
        }
        let prior_frames = if inputs == DraftInputs::Sources
            && super::directions::is_pack(base)
            && base["pack_source"].is_null()
        {
            let prior = tempfile::Builder::new()
                .prefix(".frames-")
                .tempdir_in(&work)?;
            let names: Vec<String> = serde_json::from_value(base["frame_files"].clone())
                .context("missing legacy pack frames")?;
            for name in names {
                fs::copy(
                    view.file(&name)?,
                    crate::asset_paths::stored_file_in(prior.path(), &name)?,
                )?;
            }
            Some(prior)
        } else {
            None
        };
        Ok(Self {
            asset: asset.to_owned(),
            base_rev: revision(base),
            stage,
            prior_frames,
        })
    }
    pub(super) fn path(&self) -> &Path {
        self.stage.path()
    }
    pub(super) fn prior_frames(&self) -> Result<&Path> {
        self.prior_frames
            .as_ref()
            .map(|t| t.path())
            .context("missing captured legacy pack frames")
    }
}

/// Stage complete output and sync it before taking the per-asset commit lock.
pub(super) fn commit_new_version(
    draft: Draft,
    proposed: &mut Value,
    derived: Vec<(String, Vec<u8>)>,
    label: Option<&str>,
) -> Result<u32> {
    publish(draft, proposed, derived, label, switch_manifest)
}

pub(super) fn publish(
    draft: Draft,
    proposed: &mut Value,
    derived: Vec<(String, Vec<u8>)>,
    label: Option<&str>,
    switch: impl FnOnce(&Path, &Value) -> Result<()>,
) -> Result<u32> {
    for (name, bytes) in derived {
        fs::write(data_file(draft.path(), &name)?, bytes)?;
    }
    for entry in fs::read_dir(draft.path())? {
        let entry = entry?;
        ensure!(
            entry.file_type()?.is_file(),
            "unexpected staged directory or link"
        );
        fs::OpenOptions::new()
            .write(true)
            .open(entry.path())?
            .sync_all()?;
    }
    sync_dir(draft.path())?;
    let _lock = asset_lock(&draft.asset)?;
    let mut live = read_at(&draft.asset, draft.base_rev)?;
    let rev = next_rev(&live)?;
    prepare_history(&mut live)?;
    let new_v = u32::try_from(
        live["next_version"]
            .as_u64()
            .context("missing next version")?,
    )?;
    let next = new_v.checked_add(1).context("asset version exhausted")?;
    let params = extract_version_params(proposed);
    let label = label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| make_version_label(proposed["kind"].as_str().unwrap_or(""), proposed));
    let id = Uuid::new_v4().to_string();
    let versions = live["versions"]
        .as_array_mut()
        .context("missing versions")?;
    ensure!(
        !versions.iter().any(|v| v["v"] == new_v),
        "duplicate version number"
    );
    versions.push(json!({"v":new_v,"label":label,"created":chrono::Utc::now().timestamp_millis() as f64 / 1000.0,"params":params,"storage":id}));
    apply_version_params(&mut live, &params);
    live["active_version"] = json!(new_v);
    live["next_version"] = json!(next);
    live["rev"] = json!(rev);
    let parent = file_in(&draft.asset, "versions")?;
    let had_versions_dir = parent.try_exists()?;
    fs::create_dir_all(&parent)?;
    let candidate = file_in(&parent, &id)?;
    durable_rename(draft.path(), &candidate, false)?;
    let result = (|| {
        sync_dir(&parent)?;
        super::revision_view::record_files(&draft.asset, &mut live)?;
        switch(&draft.asset, &live)
    })();
    if let Err(error) = result {
        // Still exclusively locked. Don't unlink the candidate on an ambiguous
        // I/O error after replacement; the current manifest might name it.
        if read_manifest(&draft.asset).is_ok_and(|m| revision(&m) == draft.base_rev) {
            if let Err(cleanup) = fs::remove_dir_all(&candidate) {
                tracing::warn!(?candidate, %cleanup, "unpublished candidate retained");
            } else if !had_versions_dir {
                let _ = fs::remove_dir(&parent); // empty on a failed first edit
            }
        }
        return Err(error);
    }
    *proposed = live;
    Ok(new_v)
}

pub(super) fn update_history(asset: &Path, expected: u64, v: u32, delete: bool) -> Result<Value> {
    let _lock = asset_lock(asset)?;
    let mut meta = read_at(asset, expected)?;
    let rev = next_rev(&meta)?;
    prepare_history(&mut meta)?;
    let vs = meta["versions"].as_array().context("missing versions")?;
    let pos = vs
        .iter()
        .position(|e| e["v"] == v)
        .ok_or_else(|| anyhow!("Version v{v} not found"))?;
    let was_active = active(&meta) == u64::from(v);
    let mut remove_after_switch = None;
    let target = if delete {
        ensure!(vs.len() > 1, "Cannot delete the only remaining version");
        let old = View::select(asset, &meta, u64::from(v))?;
        if old.files != asset {
            remove_after_switch = Some(old.files);
        }
        let vs = meta["versions"].as_array_mut().unwrap();
        vs.remove(pos);
        if was_active {
            Some(vs[pos.saturating_sub(1)].clone())
        } else {
            None
        }
    } else {
        Some(vs[pos].clone())
    };
    if let Some(entry) = target {
        let v = entry["v"].as_u64().context("invalid version")?;
        View::select(asset, &meta, v)?;
        apply_version_params(
            &mut meta,
            entry.get("params").context("missing version settings")?,
        );
        meta["active_version"] = json!(v);
    }
    meta["rev"] = json!(rev);
    super::revision_view::record_files(asset, &mut meta)?;
    switch_manifest(asset, &meta)?;
    if let Some(path) = remove_after_switch {
        if let Err(error) = fs::remove_dir_all(&path) {
            tracing::warn!(?path, %error, "deleted version retained on disk");
        }
    }
    Ok(meta)
}

pub(super) fn remove_asset(asset: &Path, expected: u64) -> Result<()> {
    use std::io::Write;
    let mut lock = asset_lock(asset)?;
    read_at(asset, expected)?;
    let gallery = asset.parent().context("missing gallery")?;
    let trash = gallery.join(".revision-trash");
    reject_link(&trash)?;
    fs::create_dir_all(&trash)?;
    let deleted = trash.join(Uuid::new_v4().to_string());
    // Unpublish the asset directory while holding the exclusive lock. On Windows,
    // concurrent preview readers may briefly hold a sharing lock, so retry transiently
    // before giving up. Only retire the ID lock after the rename succeeds so a failed
    // delete never permanently bricks a live asset's lock file.
    let mut last_err = None;
    for attempt in 0..5 {
        match durable_rename(asset, &deleted, false) {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied && attempt < 4 => {
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(25 * (attempt + 1)));
            }
            Err(e) => return Err(e.into()),
        }
    }
    if let Some(e) = last_err {
        return Err(e.into());
    }
    lock.write_all(b"retired\n")?;
    lock.sync_all()?;
    sync_dir(&gallery.join(".revision-locks"))?;
    sync_dir(&trash)?;
    sync_dir(gallery)?;
    if let Err(error) = fs::remove_dir_all(&deleted) {
        tracing::warn!(?deleted, %error, "deleted asset retained on disk");
    }
    Ok(())
}
