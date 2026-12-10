use anyhow::Result;
use serde_json::Value;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

pub(super) fn switch_manifest(asset: &Path, meta: &Value) -> Result<()> {
    let mut tmp = tempfile::Builder::new()
        .prefix(".manifest-")
        .tempfile_in(asset)?;
    serde_json::to_writer_pretty(&mut tmp, meta)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    let path = tmp.into_temp_path(); // close the handle before replacement on Windows
    durable_rename(&path, &crate::asset_paths::file_in(asset, "meta.json")?, true)?;
    sync_dir(asset)?;
    Ok(())
}

#[cfg(unix)]
pub(super) fn sync_dir(dir: &Path) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}
#[cfg(windows)]
pub(super) fn sync_dir(_: &Path) -> io::Result<()> {
    Ok(())
} // use write-through rename below instead
#[cfg(unix)]
pub(crate) fn durable_rename(from: &Path, to: &Path, replace: bool) -> io::Result<()> {
    if !replace && to.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}
#[cfg(windows)]
pub(crate) fn durable_rename(from: &Path, to: &Path, replace: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let wide = |p: &Path| -> io::Result<Vec<u16>> {
        let p = fs::canonicalize(p.parent().ok_or(io::ErrorKind::InvalidInput)?)?
            .join(p.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        Ok(p.as_os_str().encode_wide().chain(Some(0)).collect())
    };
    let (from, to) = (wide(from)?, wide(to)?);
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    // SAFETY: both buffers are live, NUL-terminated UTF-16 paths. Same volume only.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
