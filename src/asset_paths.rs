//! Names persisted in a gallery are not paths or user-facing titles.
use anyhow::Result;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn reserved_stem(name: &str) -> bool {
    let s = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(s.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (s.len() == 4
            && (s.starts_with("COM") || s.starts_with("LPT"))
            && s.as_bytes()[3].is_ascii_digit())
}

#[derive(Copy, Clone)]
pub(crate) struct AssetId<'a>(&'a str);

#[derive(Debug)]
pub(crate) struct PathPolicyError(&'static str);

impl std::fmt::Display for PathPolicyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for PathPolicyError {}

impl<'a> AssetId<'a> {
    pub(crate) fn parse(value: &'a str) -> Result<Self> {
        if value.is_empty()
            || value.len() > 128
            || reserved_stem(value)
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(PathPolicyError("Invalid asset id").into());
        }
        Ok(Self(value))
    }

    pub(crate) fn directory(self, assets: &Path) -> Result<PathBuf> {
        let path = assets.join(self.0);
        reject_link(&path)?;
        Ok(path)
    }
}

// Do not follow existing links (including Windows junctions) underneath the chosen root.
pub(crate) fn reject_link(path: &Path) -> Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0 {
            return Err(PathPolicyError("Gallery links are not supported").into());
        }
    }
    if meta.file_type().is_symlink() {
        return Err(PathPolicyError("Gallery links are not supported").into());
    }
    Ok(())
}

pub(crate) fn validate_filename(filename: &str) -> Result<()> {
    // All generated artifacts use portable filenames. Titles are stored separately.
    if filename.is_empty()
        || filename.len() > 200
        || filename.starts_with('.')
        || filename.ends_with('.')
        || !filename
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        || reserved_stem(filename)
    {
        return Err(PathPolicyError("Invalid gallery filename").into());
    }
    Ok(())
}

pub(crate) fn file_in(dir: &Path, filename: &str) -> Result<PathBuf> {
    validate_filename(filename)?;
    checked_child(dir, filename)
}

// Before titles were separated from generated slugs, existing exports could
// have spaces, Unicode and punctuation in their filenames. Only use this policy
// to read/copy a stored leaf; new files still go through validate_filename.
pub(crate) fn validate_stored_filename(n: &str) -> Result<()> {
    let stem = n.split('.').next().unwrap_or("").trim_end_matches(' ');
    let device = stem.to_ascii_uppercase();
    if n.is_empty()
        || n.encode_utf16().count() > 255
        || n.starts_with('.')
        || n.ends_with([' ', '.'])
        || n.chars().any(|c| {
            c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        || reserved_stem(stem)
        || matches!(device.as_str(), "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| {
            device
                .strip_prefix(prefix)
                .is_some_and(|s| matches!(s, "¹" | "²" | "³"))
        })
    {
        return Err(PathPolicyError("Invalid stored gallery filename").into());
    }
    Ok(())
}

pub(crate) fn stored_file_in(dir: &Path, filename: &str) -> Result<PathBuf> {
    validate_stored_filename(filename)?;
    checked_child(dir, filename)
}

fn checked_child(dir: &Path, filename: &str) -> Result<PathBuf> {
    let out = dir.join(filename);
    reject_link(dir)?;
    reject_link(&out)?;
    Ok(out)
}

pub(crate) fn export_slug(title: &str, longest_suffix: &str) -> String {
    let title = title.trim();
    if title.is_empty() {
        return "sprite".into();
    }
    // Names are file stems, not gallery IDs. Keep portable historical names (including
    // internal dots) provided the final leaf still fits the destination's filename policy.
    if validate_filename(title).is_ok() && validate_filename(&format!("{title}{longest_suffix}")).is_ok() {
        return title.to_owned();
    }
    // Keep similarly sanitized names (and all-non-ASCII names) distinct during live sync.
    let mut stem = String::new();
    for c in title.chars() {
        if stem.len() >= 64 {
            break;
        }
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
            stem.push(c);
        } else if !stem.is_empty() && !stem.ends_with('-') {
            stem.push('-');
        }
    }
    let stem = stem.trim_matches(|c| c == '-' || c == '_');
    let hash = Sha256::digest(title.as_bytes());
    format!(
        "{}-{}",
        if stem.is_empty() { "sprite" } else { stem },
        &format!("{hash:x}")[..16]
    )
}
