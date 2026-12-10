//! Names persisted in a gallery are not paths or user-facing titles.
use anyhow::Result;
use serde_json::Value;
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
            && matches!(s.as_bytes()[3], b'1'..=b'9'))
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

#[derive(Debug)]
pub(crate) struct AssetNotFound { id: String, pub(crate) missing: bool }

impl std::fmt::Display for AssetNotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Asset {} not found", self.id)
    }
}
impl std::error::Error for AssetNotFound {}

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

    /// The persisted ID, not the filesystem's case folding, determines identity.
    pub(crate) fn optional_record(self, assets: &Path) -> Result<Option<(PathBuf, Value)>> {
        let dir = self.directory(assets)?;
        let bytes = match fs::read(file_in(&dir, "meta.json")?) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let meta: Value = serde_json::from_slice(&bytes)?;
        if meta["id"].as_str() != Some(self.0) {
            return Err(AssetNotFound { id: self.0.to_owned(), missing: false }.into());
        }
        Ok(Some((dir, meta)))
    }

    pub(crate) fn record(self, assets: &Path) -> Result<(PathBuf, Value)> {
        self.optional_record(assets)?
            .ok_or_else(|| AssetNotFound { id: self.0.to_owned(), missing: true }.into())
    }
}

#[cfg(any(windows, test))]
fn allowed_reparse_tag(tag: u32) -> bool {
    // MS-FSCC: IO_REPARSE_TAG_CLOUD and CLOUD_1 .. CLOUD_F differ only in
    // this nibble. Don't infer safety just from an unset name-surrogate bit.
    const CLOUD: u32 = 0x9000_001a;
    const CLOUD_MASK: u32 = 0x0000_f000;
    tag & !CLOUD_MASK == CLOUD
}

#[cfg(windows)]
fn reparse_tag(path: &Path) -> io::Result<u32> {
    use std::{
        ffi::c_void,
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    };

    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_ATTRIBUTE_TAG_INFO_CLASS: i32 = 9;
    #[repr(C)]
    #[derive(Default)]
    struct AttributeTagInfo {
        attributes: u32,
        tag: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            info: *mut c_void,
            size: u32,
        ) -> i32;
    }

    // Query the entry itself, including directories, without reading file data.
    let file = fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let mut info = AttributeTagInfo::default();
    // SAFETY: file owns a live handle; the writable buffer has the size and C
    // layout required by FileAttributeTagInfo and lives until the call returns.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FILE_ATTRIBUTE_TAG_INFO_CLASS,
            (&mut info as *mut AttributeTagInfo).cast(),
            std::mem::size_of::<AttributeTagInfo>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info.tag)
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
        if meta.file_attributes() & REPARSE_POINT != 0 && !allowed_reparse_tag(reparse_tag(path)?) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_device_numbers_start_at_one() {
        for (name, valid) in [
            ("COM0", true),
            ("lpt0", true),
            ("com1", false),
            ("LPT9", false),
        ] {
            assert_eq!(AssetId::parse(name).is_ok(), valid, "{name}");
            assert_eq!(
                validate_filename(&format!("{name}.png")).is_ok(),
                valid,
                "{name}.png"
            );
        }
    }

    #[test]
    fn gallery_reparse_policy_allows_only_known_placeholders() {
        for family in 0..=15 {
            let tag = 0x9000_001a | (family << 12);
            assert!(allowed_reparse_tag(tag), "Cloud Files tag {tag:#x}");
        }
        for tag in [0xa000_000c, 0xa000_0003, 0xb000_001a, 0x8000_fffe, 0] {
            assert!(!allowed_reparse_tag(tag), "unexpectedly admitted {tag:#x}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn gallery_windows_tag_query_handles_ordinary_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("frame.png");
        fs::write(&file, b"sample").unwrap();
        for path in [tmp.path(), file.as_path()] {
            assert_eq!(reparse_tag(path).unwrap(), 0);
            reject_link(path).unwrap();
        }
    }
}
