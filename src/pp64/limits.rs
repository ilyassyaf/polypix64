//! Archive budgets apply to both directions. ZIP size alone doesn't bound the
//! work of opening every referenced layer or the size of its editable RGBA.
use anyhow::{bail, Result};
use serde::Serialize;
use std::fmt;
use std::io::{self, Read, Write};
use zip::read::ZipFile;

const MIB: usize = 1024 * 1024;
pub(crate) const MAX_ARCHIVE_BYTES: usize = 64 * MIB;
pub(super) const MAX_SIDE: u32 = 2048;
pub(super) const MAX_LAYERS: usize = 4096;
pub(super) const MAX_LAYER_PNG: usize = 20 * MIB;

#[derive(Clone, Copy)]
pub(super) struct Budgets {
    pub file: usize,
    pub manifest: usize,
    pub layer_pngs: usize,
    pub rgba: usize,
}

pub(super) const BUDGETS: Budgets = Budgets {
    file: MAX_ARCHIVE_BYTES,
    manifest: 2 * MIB,
    layer_pngs: 64 * MIB,
    rgba: 48 * MIB, // about 64 MiB of base64, before project metadata
};

#[derive(Debug)]
pub(crate) struct LimitExceeded(pub(super) String);

impl fmt::Display for LimitExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for LimitExceeded {}

fn exceeded(label: &str, limit: usize) -> anyhow::Error {
    LimitExceeded(format!("{label}: limit of {limit} exceeded")).into()
}

pub(super) fn check(size: usize, limit: usize, label: &str) -> Result<()> {
    if size > limit {
        return Err(exceeded(label, limit));
    }
    Ok(())
}

pub(crate) fn check_file_size(size: usize, limit: usize) -> Result<()> {
    check(size, limit, ".pp64 file bytes")
}

/// Validate the complete layout before allocating images. Charge every layer
/// reference, even when two frames refer to the same ZIP member.
pub(super) fn layer_bytes(
    width: u64,
    height: u64,
    counts: impl ExactSizeIterator<Item = Result<usize>>,
    rgba_limit: usize,
) -> Result<usize> {
    if width == 0 || height == 0 || counts.len() == 0 {
        bail!("project requires nonzero dimensions and at least one frame");
    }
    if width.max(height) > u64::from(MAX_SIDE) {
        return Err(exceeded("canvas side in pixels", MAX_SIDE as usize));
    }
    check(counts.len(), MAX_LAYERS, "frame count")?;
    let bytes = (width * height * 4) as usize;
    let mut layers = 0;
    for count in counts {
        let count = count?;
        if count == 0 {
            bail!("frame has no layers");
        }
        if count > MAX_LAYERS - layers {
            return Err(exceeded("total layer count", MAX_LAYERS));
        }
        layers += count;
    }
    if layers > rgba_limit / bytes {
        return Err(exceeded("total layer RGBA bytes", rgba_limit));
    }
    Ok(bytes)
}

/// Check the declaration early, and independently bound the bytes actually read.
pub(super) fn read_member<R: Read>(
    mut file: ZipFile<'_, R>,
    limit: usize,
    label: &str,
) -> Result<Vec<u8>> {
    if file.size() > limit as u64 {
        return Err(exceeded(label, limit));
    }
    let mut data = Vec::new();
    file.by_ref().take(limit as u64).read_to_end(&mut data)?;
    if file.read(&mut [0])? != 0 {
        return Err(exceeded(label, limit));
    }
    Ok(data)
}

struct LimitedWriter<W>(W, usize);
impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > self.1 {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let n = self.0.write(buf)?;
        self.1 -= n;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

pub(super) fn write_json(
    out: impl Write,
    value: &impl Serialize,
    limit: usize,
    label: &str,
    pretty: bool,
) -> Result<()> {
    let out = LimitedWriter(out, limit);
    let result = if pretty {
        serde_json::to_writer_pretty(out, value)
    } else {
        serde_json::to_writer(out, value)
    };
    match result {
        Err(e) if e.io_error_kind() == Some(io::ErrorKind::FileTooLarge) => {
            Err(exceeded(label, limit))
        }
        other => Ok(other?),
    }
}
