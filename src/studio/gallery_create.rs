//! Initial creation only. A record becomes addressable in one no-replace rename.
use crate::asset_paths::AssetId;
use anyhow::Result;
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

struct Staging {
    path: PathBuf,
    published: bool,
}

impl Drop for Staging {
    fn drop(&mut self) {
        if !self.published {
            if let Err(e) = fs::remove_dir_all(&self.path) {
                tracing::warn!(path = %self.path.display(), "could not remove gallery staging directory: {e}");
            }
        }
    }
}

pub(super) fn publish_record(
    assets: &Path,
    id: AssetId<'_>,
    populate: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    fs::create_dir_all(assets)?;
    // Canonicalize the configured root, not an untrusted leaf. This also gives
    // long-path-capable Win32 names when the gallery was configured relatively.
    let root = fs::canonicalize(assets)?;
    let dest = id.directory(&root)?;
    if dest.try_exists()? {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
    }
    let path = root.join(format!(".creating-{}", Uuid::new_v4().simple()));
    fs::create_dir(&path)?; // do not arm cleanup until this directory is ours
    let mut stage = Staging {
        path,
        published: false,
    };
    populate(&stage.path)?;
    super::revision_io::sync_dir(&stage.path)?;
    // Serialize publication and honor the permanent tombstone of a deleted ID.
    // Failed staging never consumes a public ID or touches an earlier record.
    let _claim = super::revisions::claim_new_asset(&dest)?;
    rename_exclusive(&stage.path, &dest)?;
    stage.published = true;
    super::revision_io::sync_dir(&root)?;
    Ok(())
}

// std::fs::rename can replace an existing empty directory. Never fall back to
// check-then-rename, even when the filesystem doesn't support exclusive rename.
#[cfg(windows)]
fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both are live NUL-terminated paths under the canonical gallery;
    // no REPLACE_EXISTING or COPY_ALLOWED flag, so collisions cannot overwrite.
    const MOVEFILE_WRITE_THROUGH: u32 = 8;
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(any(all(target_os = "linux", target_env = "gnu"), target_os = "macos"))]
fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    use std::{
        ffi::{c_char, CString},
        os::unix::ffi::OsStrExt,
    };
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    #[cfg(target_os = "linux")]
    let rc = {
        extern "C" {
            fn renameat2(
                old_fd: i32,
                old: *const c_char,
                new_fd: i32,
                new: *const c_char,
                flags: u32,
            ) -> i32;
        }
        const AT_FDCWD: i32 = -100;
        const RENAME_NOREPLACE: u32 = 1;
        // SAFETY: both C strings remain live throughout the call.
        unsafe {
            renameat2(
                AT_FDCWD,
                from.as_ptr(),
                AT_FDCWD,
                to.as_ptr(),
                RENAME_NOREPLACE,
            )
        }
    };
    #[cfg(target_os = "macos")]
    let rc = {
        extern "C" {
            fn renamex_np(old: *const c_char, new: *const c_char, flags: u32) -> i32;
        }
        const RENAME_EXCL: u32 = 4;
        // SAFETY: both C strings remain live throughout the call.
        unsafe { renamex_np(from.as_ptr(), to.as_ptr(), RENAME_EXCL) }
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(
    windows,
    all(target_os = "linux", target_env = "gnu"),
    target_os = "macos"
)))]
fn rename_exclusive(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "exclusive gallery directory publication is unavailable",
    ))
}
