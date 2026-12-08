use super::*;
use anyhow::{ensure, Context};

pub(super) fn labels(dirs: u32, iso: bool) -> &'static [&'static str] {
    if dirs == 8 {
        &[
            "south",
            "south_east",
            "east",
            "north_east",
            "north",
            "north_west",
            "west",
            "south_west",
        ]
    } else if iso {
        &["south_east", "south_west", "north_west", "north_east"]
    } else {
        &["south", "east", "north", "west"]
    }
}

pub(super) fn check_order(actual: &[String], expected: &[&str]) -> Result<()> {
    let normalized = actual.iter().map(|s| match s.as_str() {
        "front" => "south",
        "right" => "east",
        "back" => "north",
        "left" => "west",
        other => other,
    });
    ensure!(
        normalized.eq(expected.iter().copied()),
        "Turnaround must contain poses in order: {}",
        expected.join(", ")
    );
    Ok(())
}

fn field<T: serde::de::DeserializeOwned>(meta: &Value, key: &str) -> Result<T> {
    serde_json::from_value(meta[key].clone())
        .with_context(|| format!("Invalid or missing {key} in directional asset"))
}

fn read_pose(view: &View, name: &str) -> Result<RgbaImage> {
    pipeline::decode(
        &std::fs::read(view.file(name)?)
            .with_context(|| format!("Missing direction source {name}"))?,
    )
}

/// Both freshly rendered and previously saved turnarounds go through the same selection.
/// The orbit's source.png is one start pose, never a grid. Only a matching image-grid source
/// can be passed through unsliced; otherwise the caller composes these selected poses.
pub(super) fn turnaround_plates(
    dir: &Path,
    meta: &Value,
    expected: &[&str],
    tol: u32,
    erode: u32,
) -> Result<(Vec<RgbaImage>, Option<RgbaImage>)> {
    // Pin all the source reads, including legacy archives with shared raw inputs.
    let hold = revisions::open_lock(dir)?;
    hold.lock_shared()?;
    let live = revisions::read_manifest(dir)?;
    revisions::check_revision(revisions::revision(meta), &live)?;
    let meta = &live;
    let view = View::select(dir, meta, revisions::active(meta))?;
    let labels: Vec<String> = field(meta, "direction_labels")?;
    check_order(&labels, expected)?;
    if meta["turntable_mode"] == "video_360" || meta["raw_frame_files"].is_array() {
        let raw: Vec<String> = field(meta, "raw_frame_files")?;
        let picks: Vec<usize> = field(meta, "selected_indices")?;
        ensure!(
            picks.len() == expected.len(),
            "Turnaround needs one selected orbit pose per direction"
        );
        let frames = picks
            .iter()
            .map(|&i| {
                let name = raw
                    .get(i)
                    .context("Orbit pose is outside this version's raw clip")?;
                let im = read_pose(&view, name)?;
                let bk = pipeline::dominant_border_color(&im);
                let keyed = pipeline::chroma_key(&im, Some(bk), tol, erode, "smart");
                Ok(pipeline::trim(
                    &pipeline::defringe_matte(&keyed, bk, 0.85),
                    0,
                ))
            })
            .collect::<Result<_>>()?;
        return Ok((frames, None));
    }
    let names: Vec<String> = field(meta, "frame_files")?;
    ensure!(
        names.len() == expected.len(),
        "Incomplete turnaround: one pose per direction is required"
    );
    let frames = names
        .iter()
        .map(|n| read_pose(&view, n))
        .collect::<Result<_>>()?;
    let raw_grid = if meta["grid_cols"] == expected.len() / 2
        && meta["grid_rows"] == 2
        && (meta["turntable_mode"].is_null() || meta["turntable_mode"] == "image_grid")
    {
        Some(read_pose(&view, "source.png")?)
    } else {
        None
    };
    Ok((frames, raw_grid))
}
