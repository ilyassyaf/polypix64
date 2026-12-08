//! Only published versions are addressable. Old derived-only archives share
//! their original root inputs; a new snapshot never falls back to stale files.
use super::revisions::{active, read_manifest};
use crate::asset_paths::{file_in, AssetId};
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub(super) fn data_name(n: &str) -> bool {
    crate::asset_paths::validate_stored_filename(n).is_ok() && !n.eq_ignore_ascii_case("meta.json")
}
pub(super) fn data_file(dir: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !name.eq_ignore_ascii_case("meta.json"),
        "Manifest is not an asset data file"
    );
    file_in(dir, name)
}
fn legacy_input(n: &str) -> bool {
    matches!(
        n,
        "source.png"
            | "before.png"
            | "mask.png"
            | "start_plate.png"
            | "ai_mask.png"
            | "matte_mask.png"
    ) || ((n.starts_with("raw_") || n.starts_with("ai_mask_")) && n.ends_with(".png"))
}
pub(super) fn carry_input(n: &str) -> bool {
    legacy_input(n) || ((n.starts_with("plate_") || n.starts_with("spin_")) && n.ends_with(".png"))
}

pub(crate) struct View {
    pub(super) files: PathBuf,
    legacy_inputs: Option<PathBuf>,
}
impl View {
    pub(crate) fn select(asset: &Path, meta: &Value, v: u64) -> Result<Self> {
        let versions = meta["versions"].as_array().filter(|vs| !vs.is_empty());
        let entry = match versions {
            None if v == 1 => None,
            Some(vs) => Some(
                vs.iter()
                    .find(|x| x["v"].as_u64() == Some(v))
                    .with_context(|| format!("Version v{v} not found"))?,
            ),
            _ => bail!("Version v{v} not found"),
        };
        let (files, legacy_inputs) = match entry.and_then(|e| e["storage"].as_str()) {
            Some("root") => (asset.to_owned(), None),
            Some(id) => (
                file_in(
                    &file_in(asset, "versions")?,
                    &Uuid::parse_str(id)?.to_string(),
                )?,
                None,
            ),
            None if versions.is_none()
                || (meta["revision_layout"].is_null() && active(meta) == v) =>
            {
                (asset.to_owned(), None)
            }
            None => (
                file_in(&file_in(asset, "versions")?, &format!("v{v}"))?,
                Some(asset.to_owned()),
            ),
        };
        ensure!(files.is_dir(), "Version directory v{v} missing on disk");
        Ok(Self {
            files,
            legacy_inputs,
        })
    }
    pub(crate) fn file(&self, name: &str) -> Result<PathBuf> {
        let dir = self
            .legacy_inputs
            .as_ref()
            .filter(|_| legacy_input(name))
            .unwrap_or(&self.files);
        ensure!(
            !name.eq_ignore_ascii_case("meta.json"),
            "Manifest is not an asset data file"
        );
        crate::asset_paths::stored_file_in(dir, name)
    }
    pub(super) fn names(&self) -> Result<Vec<String>> {
        let mut names = BTreeSet::new();
        let mut add = |dir: &Path, raw_only: bool| -> Result<()> {
            for ent in fs::read_dir(dir)? {
                let ent = ent?;
                if !ent.file_type()?.is_file() {
                    continue;
                }
                if let Some(n) = ent.file_name().to_str() {
                    if data_name(n) && (!raw_only || legacy_input(n)) {
                        names.insert(n.to_owned());
                    }
                }
            }
            Ok(())
        };
        add(&self.files, false)?;
        if let Some(raw) = &self.legacy_inputs {
            add(raw, true)?;
        }
        Ok(names.into_iter().collect())
    }
}

/// Record the inventory in the same manifest as the settings. Serializing an
/// acknowledged edit must not enumerate a later (possibly deleted) version.
pub(super) fn record_files(asset: &Path, meta: &mut Value) -> Result<()> {
    meta["files"] = serde_json::json!(View::select(asset, meta, active(meta))?.names()?);
    Ok(())
}

pub(crate) fn resolve_file(
    assets: &Path,
    aid: &str,
    name: &str,
    version: Option<u64>,
) -> Result<PathBuf> {
    let asset = AssetId::parse(aid)?.directory(assets)?;
    if version.is_none() && name == "meta.json" {
        return file_in(&asset, name);
    }
    let meta = read_manifest(&asset)?;
    View::select(&asset, &meta, version.unwrap_or_else(|| active(&meta)))?.file(name)
}

pub(super) fn media_url(aid: &str, name: &str, query: &str) -> String {
    // Preserve unreserved ASCII. Encode historical display-name leaves as a
    // single URL segment; neither fragments nor literal '%' are filenames here.
    const ESCAPE: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');
    format!(
        "/files/{aid}/{}{query}",
        percent_encoding::utf8_percent_encode(name, ESCAPE)
    )
}

pub(crate) fn resolve_url(assets: &Path, url: &str) -> Result<PathBuf> {
    let relative = url.strip_prefix("/files/").context("not an asset URL")?;
    let (path, query) = relative.split_once('?').unwrap_or((relative, ""));
    let (aid, name) = path.split_once('/').context("missing asset filename")?;
    let version = query
        .split('&')
        .find_map(|arg| arg.strip_prefix("version="))
        .map(str::parse)
        .transpose()?;
    resolve_file(
        assets,
        aid,
        &percent_encoding::percent_decode_str(name).decode_utf8()?,
        version,
    )
}
