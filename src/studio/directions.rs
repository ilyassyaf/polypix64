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

fn read_png(dir: &Path, name: &str) -> Result<RgbaImage> {
    pipeline::decode(&std::fs::read(crate::asset_paths::stored_file_in(dir, name)?)
        .with_context(|| format!("Missing direction source {name}"))?)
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
        let raw = raw_files(meta)?;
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
                Ok(pipeline::trim(&pipeline::defringe_matte(&keyed, bk, 0.85), 0))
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

// Original raw_* files are shared and immutable. Appended poses are ordinary version
// assets: reactivating or branching from v1 must neither expose them nor overwrite v2.
pub(super) fn raw_files(meta: &Value) -> Result<Vec<String>> {
    let mut names: Vec<String> =
        field(meta, "raw_frame_files").context("Asset has no raw clip frames to repack")?;
    let extra: Vec<String> = if meta["spin_frame_files"].is_null() {
        vec![]
    } else {
        field(meta, "spin_frame_files")?
    };
    names.extend(extra);
    for name in &names {
        crate::asset_paths::validate_stored_filename(name)?;
    }
    Ok(names)
}

pub(super) fn revolution_frames(meta: &Value) -> Option<usize> {
    if let Some(bound) = meta.get("orbit_revolution_frames") {
        return bound.as_u64().map(|n| n as usize);
    }
    // An old version label isn't evidence of how many turns survive in its shared raw pool.
    // With history, reuse a measured bound if a later snapshot recorded it; otherwise require manual picks.
    if let Some(vs) = meta["versions"].as_array().filter(|vs| !vs.is_empty()) {
        return vs.iter().find_map(|v| {
            v.pointer("/params/orbit_revolution_frames")?
                .as_u64()
                .map(|n| n as usize)
        });
    }
    meta["raw_frame_files"].as_array().map(Vec::len)
}

pub(super) fn orbit_selection(meta: &Value, req: &RepackVideoReq, count: usize) -> Result<Vec<usize>> {
    let dirs: usize = field(meta, "directions")?;
    ensure!([4, 8].contains(&dirs), "Invalid number of direction slots");
    let picks = if let Some(indices) = &req.selected_indices {
        indices.clone()
    } else if let Some(n) = req.frames {
        ensure!(n as usize == dirs, "Turnaround requires {dirs} direction slots");
        let turn = revolution_frames(meta)
            .context("Original revolution length unknown; pick the direction frames manually")?;
        ensure!(
            turn <= count,
            "Original revolution exceeds available orbit frames"
        );
        pipeline::orbit_direction_indices(turn, dirs)?
    } else {
        field(meta, "selected_indices")?
    };
    ensure!(
        picks.len() == dirs && picks.iter().all(|&i| i < count),
        "Pick one valid frame per direction in this version's orbit"
    );
    Ok(picks)
}

pub(super) fn append_spin(draft: Draft, meta: &mut Value, frames: Vec<RgbaImage>) -> Result<()> {
    ensure!(frames.len() >= 2, "Spin returned no additional poses");
    let turn = revolution_frames(meta);
    let total = raw_files(meta)?.len() + frames.len() - 1;
    let mut extras: Vec<String> = if meta["spin_frame_files"].is_null() { vec![] } else { field(meta, "spin_frame_files")? };
    let mut files = Vec::new();
    let batch = Uuid::new_v4().simple();
    for (i, frame) in frames.into_iter().skip(1).enumerate() {
        let name = format!("spin_{batch}_{i:03}.png");
        extras.push(name.clone());
        files.push((name, pipeline::encode(&frame)?));
    }
    // The complete previous view (including unchanged picks/outputs) was pinned
    // before rendering. Publish only once against that same captured base.
    meta["spin_frame_files"] = json!(extras);
    meta["orbit_revolution_frames"] = json!(turn);
    commit_new_version(draft, meta, files, Some(&format!("spin {total}f")))?;
    Ok(())
}

pub(super) fn require_spin_inputs(dir: &Path, meta: &Value, raw: &[String]) -> Result<()> {
    let frames: Vec<String> = field(meta, "frame_files")?;
    ensure!(frames.len() == field::<usize>(meta, "directions")?, "Incomplete orbit output frame list");
    for name in raw.iter().chain(&frames).map(String::as_str).chain(["sheet.png", "anim.gif"]) {
        ensure!(crate::asset_paths::stored_file_in(dir, name)?.is_file(), "Missing captured orbit file {name}; existing version not changed");
    }
    Ok(())
}

pub(super) fn is_pack(meta: &Value) -> bool {
    meta["directional_pack"] == true || meta["grid_mode"] == true
}

#[derive(serde::Serialize, Deserialize)]
pub(super) struct Clip {
    count: usize,
    selected_indices: Vec<usize>,
}

#[derive(serde::Serialize, Deserialize)]
pub(super) struct PackSource {
    pub media: PackMedia,
    pub clips: Vec<Clip>,
}

#[derive(serde::Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum PackMedia {
    GridVideo,
    DirectionVideos,
    DirectionSheets,
}

pub(super) fn save_sheet(
    raw: &RgbaImage,
    direction: usize,
    slots: usize,
    actual: usize,
    files: &mut Vec<(String, Vec<u8>)>,
) -> Result<Clip> {
    ensure!(actual > 0, "No poses found in direction sheet");
    files.push((format!("raw_sheet_{direction:02}.png"), pipeline::encode(raw)?));
    Ok(Clip {
        count: slots,
        selected_indices: (0..actual).collect(),
    })
}

pub(super) fn sheet_poses(
    raw: &RgbaImage,
    slots: usize,
    tol: u32,
    erode: u32,
    key: Option<pipeline::Rgb>,
    mode: Option<&str>,
) -> (pipeline::Rgb, Vec<(RgbaImage, u32)>) {
    let bg = key.unwrap_or_else(|| pipeline::dominant_border_color(raw));
    let keyed = pipeline::chroma_key(raw, key, tol, erode, mode.unwrap_or("smart"));
    let work = pipeline::defringe_matte(&pipeline::strip_floor_line(&keyed), bg, 0.85);
    (bg, pipeline::frames_from_sheet_positioned(&work, slots))
}

fn clip_name(direction: Option<usize>, time: usize) -> String {
    match direction {
        None => format!("raw_grid_{time:03}.png"),
        Some(d) => format!("raw_dir_{d:02}_{time:03}.png"),
    }
}

pub(super) fn save_clip(
    frames: &[RgbaImage],
    picks: &[usize],
    direction: Option<usize>,
    files: &mut Vec<(String, Vec<u8>)>,
) -> Result<Clip> {
    ensure!(
        !picks.is_empty() && picks.iter().all(|&i| i < frames.len()),
        "Missing temporal frames for direction pack"
    );
    for (time, frame) in frames.iter().enumerate() {
        files.push((clip_name(direction, time), pipeline::encode(frame)?));
    }
    Ok(Clip {
        count: frames.len(),
        selected_indices: picks.to_vec(),
    })
}

impl PackSource {
    fn selected_tracks(
        &mut self,
        dir: &Path,
        dirs: usize,
        req: &ReprocessReq,
        loop_anim: bool,
        cyclic: bool,
    ) -> Result<Vec<Vec<RgbaImage>>> {
        let grid = self.media == PackMedia::GridVideo;
        ensure!(
            self.clips.len() == if grid { 1 } else { dirs },
            "Incomplete directional clip manifest"
        );
        let mut tracks = vec![Vec::new(); dirs];
        for (di, clip) in self.clips.iter_mut().enumerate() {
            // A resize must not publish a revision promising later reselection from an incomplete clip.
            for time in 0..clip.count {
                let name = clip_name((!grid).then_some(di), time);
                ensure!(
                    revision_view::data_file(dir, &name)?.is_file(),
                    "Missing temporal source {name}; existing version not changed"
                );
            }
            let read_time = |i| read_png(dir, &clip_name((!grid).then_some(di), i));
            if let Some(picks) = &req.selected_indices {
                clip.selected_indices = picks.clone();
            } else if let Some(n) = req.frames.filter(|&n| n as usize != clip.selected_indices.len()) {
                ensure!(
                    (3..=12).contains(&n) && n as usize <= clip.count,
                    "Not enough temporal frames for requested frames per direction (3–12)"
                );
                let raw = (0..clip.count).map(read_time).collect::<Result<Vec<_>>>()?;
                clip.selected_indices =
                    pipeline::pick_video_keyframe_indices(&raw, n as usize, loop_anim, cyclic);
            }
            ensure!(
                (1..=12).contains(&clip.selected_indices.len())
                    && clip.selected_indices.iter().all(|&i| i < clip.count),
                "Selected index outside this direction's temporal clip or invalid number of picks"
            );
            for &time in &clip.selected_indices {
                let raw = read_time(time)?;
                if grid {
                    push_grid_time(&mut tracks, &raw)?;
                } else {
                    tracks[di].push(raw);
                }
            }
        }
        Ok(tracks)
    }
}

pub(super) fn push_grid_time(tracks: &mut [Vec<RgbaImage>], raw: &RgbaImage) -> Result<()> {
    let cols = tracks.len() as u32 / 2;
    ensure!(
        raw.width() >= cols && raw.height() >= 2,
        "Temporal grid smaller than its layout"
    );
    for (track, cell) in tracks.iter_mut().zip(pipeline::slice_grid_cells(raw, cols, 2)) {
        track.push(cell);
    }
    Ok(())
}

pub(super) fn motion_flags(motion: &str) -> (bool, bool, bool) {
    let lower = motion.to_ascii_lowercase();
    let words = || lower.split(|c: char| !c.is_ascii_alphanumeric());
    let jump = ["jump", "leap", "hop", "bounce"]
        .iter()
        .any(|s| lower.contains(s));
    let destroy = words().any(|w| {
        matches!(
            w,
            "explode"
                | "explosion"
                | "blast"
                | "shatter"
                | "crumble"
                | "destroy"
                | "death"
                | "die"
                | "defeat"
                | "collapse"
        )
    });
    let cyclic = words().any(|w| {
        matches!(
            w,
            "walk"
                | "walking"
                | "stride"
                | "run"
                | "running"
                | "sprint"
                | "idle"
                | "breathing"
                | "fly"
                | "flying"
                | "hover"
                | "float"
                | "swim"
        )
    });
    (jump, destroy, cyclic)
}

fn reprocess_temporal(draft: Draft, meta: &mut Value, req: &ReprocessReq, cfg: &AppConfig) -> Result<()> {
    let dir = draft.path();
    ensure!(
        req.matte_mask_b64.is_none()
            && req.clear_matte_mask != Some(true)
            && req.ai_mask_b64.is_none()
            && req.ai_masks_b64.is_none()
            && req.key_mode.as_deref() != Some("ai_ben3"),
        "A single canvas mask cannot be applied to a directional clip; use a key colour instead"
    );
    let mut source: PackSource = field(meta, "pack_source")?;
    let dirs: u32 = field(meta, "directions")?;
    ensure!(
        [4, 8].contains(&dirs)
            && meta["grid_cols"] == dirs / 2
            && meta["grid_rows"] == 2
            && meta["grid_mode"] == (source.media == PackMedia::GridVideo),
        "Invalid direction pack layout"
    );
    let labels = labels(dirs, meta["iso_diagonals"] == true);
    check_order(&field::<Vec<String>>(meta, "direction_labels")?, labels)?;
    let motion: String = field(meta, "motion")?;
    let (jump, destroy, cyclic) = motion_flags(&motion);
    let loop_anim = req.loop_anim.unwrap_or(meta["loop"] == true);
    let tracks = if source.media == PackMedia::DirectionSheets {
        ensure!(source.clips.len() == dirs as usize, "Missing direction sheets");
        vec![]
    } else {
        source.selected_tracks(dir, dirs as usize, req, loop_anim && !destroy, cyclic)?
    };
    let size = req.size.unwrap_or(field(meta, "size")?).clamp(8, 512);
    let fps = req.fps.unwrap_or(field(meta, "fps")?).clamp(4, 30);
    let colors = req.colors.unwrap_or(field(meta, "colors")?).clamp(2, 64);
    let cs = req
        .color_space
        .as_deref()
        .or(meta["color_space"].as_str())
        .unwrap_or(&cfg.pipeline.color_space);
    let dm = req
        .dither_method
        .as_deref()
        .or(meta["dither_method"].as_str())
        .unwrap_or("none");
    let outline = req
        .outline_mode
        .as_deref()
        .or(req.outline.map(|b| if b { "dark" } else { "none" }))
        .or(meta["outline_mode"].as_str())
        .unwrap_or("none");
    let outline_col = req
        .outline_color
        .as_deref()
        .or(meta["outline_color"].as_str())
        .unwrap_or(&cfg.pipeline.outline_color);
    let anchor = prompt::resolve_anim_anchor(
        req.anchor
            .as_deref()
            .or(meta["anchor"].as_str())
            .unwrap_or("auto"),
        meta["style"].as_str().unwrap_or("character"),
        &motion,
    );
    let original = req
        .original_resolution
        .unwrap_or(meta["original_resolution"] == true);
    let stabilize = req.stabilize.unwrap_or(meta["stabilize"] == true);
    let impact = req.impact.unwrap_or(meta["impact"] == true);
    let anti_boil = req.anti_boil.unwrap_or(field(meta, "anti_boil")?).clamp(0.0, 1.0);
    let tol = req.key_tolerance.unwrap_or(field(meta, "key_tolerance")?);
    let erode = req.erode_px.unwrap_or(field(meta, "erode_px")?);
    let key_mode = req.key_mode.as_deref().or(meta["key_mode"].as_str());
    let key_color = req
        .key_color
        .as_deref()
        .or(meta["key_color"].as_str())
        .unwrap_or("auto");
    let major = req
        .majority_passes
        .unwrap_or(meta["majority_passes"].as_u64().unwrap_or(0) as u32);
    let despeckle = req
        .despeckle_strength
        .unwrap_or(meta["despeckle_strength"].as_u64().unwrap_or(0) as u32);
    let pal_name = req
        .palette
        .as_deref()
        .or(meta["palette_name"].as_str())
        .unwrap_or("auto");
    let mut palette = get_palette(&cfg.data_dir_path(), Some(pal_name));
    if palette.is_none() && req.keep_palette.unwrap_or(meta["palette_locked"] == true) {
        palette = palette_from_ref_image(&read_png(dir, &format!("plate_{}.png", labels[0]))?, colors, cs);
    }
    let locked = palette.is_some() && pal_name == "auto";
    let mut all = vec![];
    let mut tags = vec![];
    let key = parse_opt_key_color(Some(key_color));
    for (di, name) in labels.iter().enumerate() {
        let frames = if source.media == PackMedia::DirectionSheets {
            let raw = read_png(dir, &format!("raw_sheet_{di:02}.png"))?;
            let clip = &mut source.clips[di];
            let (bg, poses) = sheet_poses(&raw, clip.count, tol, erode, key, key_mode);
            if let Some(picks) = &req.selected_indices {
                clip.selected_indices = picks.clone();
            } else if let Some(n) = req
                .frames
                .map(|n| n as usize)
                .filter(|&n| n != clip.selected_indices.len())
            {
                ensure!(
                    (3..=12).contains(&n) && n <= poses.len(),
                    "Not enough saved sheet poses for requested frame count"
                );
                clip.selected_indices = (0..n).map(|i| i * (poses.len() - 1) / (n - 1)).collect();
            }
            ensure!(
                (1..=12).contains(&clip.selected_indices.len()),
                "Invalid number of selected sheet poses"
            );
            let picked: Vec<_> = clip
                .selected_indices
                .iter()
                .map(|&i| {
                    poses
                        .get(i)
                        .cloned()
                        .context("Saved direction sheet does not contain the selected poses")
                })
                .collect::<Result<_>>()?;
            let pieces = pipeline::stabilize_frames_with_elevations(
                &picked,
                stabilize && !jump && !destroy,
                anchor,
                jump,
                2,
            );
            finalize_anim_frames(
                pieces,
                size,
                colors,
                palette.clone(),
                cs,
                dm,
                outline,
                outline_col,
                bg,
                anchor,
                original,
                false,
                anti_boil,
                major,
                despeckle,
            )
            .0
        } else {
            let track = &tracks[di];
            let picks: Vec<_> = (0..track.len()).collect();
            pack_video_selection(
                track,
                &picks,
                &motion,
                fps,
                size,
                colors,
                palette.clone(),
                cs,
                dm,
                outline,
                outline_col,
                anchor,
                original,
                stabilize,
                impact,
                jump,
                destroy,
                tol,
                erode,
                anti_boil,
                key,
                key_mode,
                None,
                None,
                major,
                despeckle,
            )?
            .0
        };
        let from = all.len();
        all.extend(frames);
        ensure!(all.len() > from, "No frames rendered for {name}");
        tags.push(exporters::AnimTag {
            name: name.to_string(),
            from,
            to: all.len() - 1,
            direction: "forward".into(),
        });
    }
    let settings = json!({"pack_source":source,"frames_per_dir":tags[0].to+1,"tags":tags,"size":size,"fps":fps,"colors":colors,
        "palette":palette.unwrap_or_default(),"palette_name":pal_name,"palette_locked":locked,"color_space":cs,"dither_method":dm,"outline_mode":outline,"outline_color":outline_col,
        "anchor":anchor,"original_resolution":original,"stabilize":stabilize,"impact":impact,"anti_boil":anti_boil,"loop":loop_anim,"key_tolerance":tol,"erode_px":erode,
        "key_color":key_color,"key_mode":key_mode,"majority_passes":major,"despeckle_strength":despeckle});
    publish_pack(draft, meta, settings, &all, fps, req.label.as_deref())
}

pub(super) fn reprocess_pack(draft: Draft, mut meta: Value, req: ReprocessReq, cfg: &AppConfig) -> Result<Value> {
    if !meta["pack_source"].is_null() {
        reprocess_temporal(draft, &mut meta, &req, cfg)?;
        return Ok(meta);
    }
    // A legacy source.png is a STILL. Never pass it to the generic animation-sheet slicer.
    ensure!(req == (ReprocessReq {base_rev: req.base_rev, size: req.size, fps: req.fps, label: req.label.clone(), ..Default::default()}),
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
            let frame = read_png(draft.prior_frames()?, name)?;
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
    publish_pack(draft, &mut meta, settings, &frames, fps, req.label.as_deref())?;
    Ok(meta)
}

fn publish_pack(
    draft: Draft,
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
    let names: Vec<_> = (0..frames.len()).map(|i| format!("frame_{i:02}.png")).collect();
    for (name, frame) in names.iter().zip(frames) {
        files.push((name.clone(), pipeline::encode(frame)?));
    }
    let dirs: u32 = field(meta, "directions")?;
    ensure!([4, 8].contains(&dirs), "Invalid direction count");
    let expected = labels(dirs, meta["iso_diagonals"] == true);
    check_order(&field::<Vec<String>>(meta, "direction_labels")?, expected)?;
    for dir_label in expected {
        let name = format!("plate_{dir_label}.png");
        ensure!(revision_view::data_file(draft.path(), &name)?.is_file(), "Missing direction plate {name}; existing version not changed");
    }

    meta.as_object_mut()
        .context("Invalid pack metadata")?
        .extend(settings.as_object().unwrap().clone());
    meta["frame_files"] = json!(names);
    meta["frames"] = json!(frames.len());
    meta["frame_width"] = json!(first.width());
    meta["frame_height"] = json!(first.height());
    meta["width"] = json!(sheet.width());
    meta["height"] = json!(sheet.height());
    commit_new_version(draft, meta, files, label)?;
    Ok(())
}
