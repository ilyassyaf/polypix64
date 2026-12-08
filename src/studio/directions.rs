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

pub(super) fn is_pack(meta: &Value) -> bool {
    meta["directional_pack"] == true || meta["grid_mode"] == true
}

pub(super) fn reprocess_pack(dir: &Path, mut meta: Value, req: ReprocessReq) -> Result<Value> {
    // A legacy source.png is a STILL. Never pass it to the generic animation-sheet slicer.
    ensure!(req == (ReprocessReq {size: req.size, fps: req.fps, label: req.label.clone(), ..Default::default()}),
        "This directional pack has no temporal source. Only resizing the saved frames or changing FPS is safe; the existing version can still be opened and exported.");
    let names: Vec<String> = field(&meta, "frame_files")?;
    let tags: Vec<exporters::AnimTag> = field(&meta, "tags")?;
    let mut next = 0;
    for tag in &tags {
        ensure!(
            tag.from == next && tag.to >= next && tag.to < names.len(),
            "Saved pack has incomplete direction ranges"
        );
        next = tag.to + 1;
    }
    ensure!(
        !names.is_empty() && next == names.len(),
        "Saved direction ranges do not cover all pack frames"
    );
    let size = req.size.unwrap_or(field(&meta, "size")?).clamp(8, 512);
    let fps = req.fps.unwrap_or(field(&meta, "fps")?).clamp(4, 30);
    let frames = names
        .iter()
        .map(|name| {
            let frame = read_png(dir, name)?;
            if req.size.is_none() {
                return Ok(frame);
            }
            let h = (frame.height() as f64 * size as f64 / frame.width() as f64)
                .round()
                .max(1.0) as u32;
            Ok(imageops::resize(&frame, size, h, FilterType::Nearest))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut settings = json!({"size": size, "fps": fps});
    if req.size.is_some() {
        settings["original_resolution"] = json!(false);
    }
    publish_pack(dir, &mut meta, settings, &frames, fps, req.label.as_deref())?;
    Ok(meta)
}

fn publish_pack(
    dir: &Path,
    meta: &mut Value,
    settings: Value,
    frames: &[RgbaImage],
    fps: u32,
    label: Option<&str>,
) -> Result<()> {
    let first = frames.first().context("Pack has no output frames")?;
    let sheet = pipeline::strip(frames, 0);
    let scale = (128 / first.width().max(first.height()).max(1)).max(1);
    let mut files = vec![
        ("sheet.png".into(), pipeline::encode(&sheet)?),
        ("anim.gif".into(), pipeline::make_gif(frames, fps, scale)?),
    ];
    let names: Vec<_> = (0..frames.len())
        .map(|i| format!("frame_{i:02}.png"))
        .collect();
    for (name, frame) in names.iter().zip(frames) {
        files.push((name.clone(), pipeline::encode(frame)?));
    }
    let dirs: u32 = field(meta, "directions")?;
    ensure!([4, 8].contains(&dirs), "Invalid direction count");
    let expected = labels(dirs, meta["iso_diagonals"] == true);
    check_order(&field::<Vec<String>>(meta, "direction_labels")?, expected)?;
    for dir_label in expected {
        let name = format!("plate_{dir_label}.png");
        let png = std::fs::read(dir.join(&name)).with_context(|| {
            format!("Missing direction plate {name}; existing version not changed")
        })?;
        files.push((name, png));
    }
    ensure_v1_snapshot(dir, meta)?;
    meta.as_object_mut()
        .context("Invalid pack metadata")?
        .extend(settings.as_object().unwrap().clone());
    meta["frame_files"] = json!(names);
    meta["frames"] = json!(frames.len());
    meta["frame_width"] = json!(first.width());
    meta["frame_height"] = json!(first.height());
    meta["width"] = json!(sheet.width());
    meta["height"] = json!(sheet.height());
    commit_new_version(dir, meta, files, label)?;
    Ok(())
}
