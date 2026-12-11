use super::*;
use axum::{routing::post, Json, Router};
use base64::{engine::general_purpose::STANDARD, Engine};

const CARDINAL: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];
const ISO: [(i32, i32); 4] = [(1, 1), (-1, 1), (-1, -1), (1, -1)];
const EIGHT: [(i32, i32); 8] = [
    (0, 1),
    (1, 1),
    (1, 0),
    (1, -1),
    (0, -1),
    (-1, -1),
    (-1, 0),
    (-1, 1),
];

// Blue shaft, red head. The vector between the two colour centroids identifies the pose.
fn arrow((dx, dy): (i32, i32)) -> RgbaImage {
    RgbaImage::from_fn(48, 48, |x, y| {
        let (x, y) = (x as f32 - 23.5, y as f32 - 23.5);
        let norm = ((dx * dx + dy * dy) as f32).sqrt();
        let along = (x * dx as f32 + y * dy as f32) / norm;
        let across = (x * dy as f32 - y * dx as f32).abs() / norm;
        Rgba(
            if (0.0..=16.0).contains(&along) && across <= (17.0 - along) * 0.75 {
                [220, 32, 32, 255]
            } else if (-16.0..0.0).contains(&along) && across <= 4.0 {
                [32, 32, 220, 255]
            } else {
                [255; 4]
            },
        )
    })
}

fn read_arrow(cell: &RgbaImage) -> (i32, i32) {
    let mut sums = [[0_i64; 3]; 2];
    for (x, y, p) in cell.enumerate_pixels() {
        if p[3] < 128 {
            continue;
        }
        let i = if p[0] > 150 && p[1] < 90 && p[2] < 90 {
            0
        } else if p[0] < 90 && p[1] < 90 && p[2] > 150 {
            1
        } else {
            continue;
        };
        sums[i][0] += x as i64;
        sums[i][1] += y as i64;
        sums[i][2] += 1;
    }
    assert!(
        sums.iter().all(|s| s[2] > 0),
        "missing arrow head or shaft: {sums:?}"
    );
    let sign = |k: usize| {
        let delta = sums[0][k] / sums[0][2] - sums[1][k] / sums[1][2];
        if delta.abs() < 3 {
            0
        } else {
            delta.signum() as i32
        }
    };
    (sign(0), sign(1))
}

fn pack_req(n: usize, iso: bool) -> DirectionalPackReq {
    DirectionalPackReq {
        prompt: "arrow".into(),
        motion: "idle".into(),
        directions: n as u32,
        iso_diagonals: iso,
        size: 32,
        colors: 8,
        fps: 8,
        video_size: 384,
        frames_per_dir: 4,
        init_bytes: Some(pipeline::encode(&arrow(CARDINAL[0])).unwrap()),
        use_video: true,
        grid_mode: true,
        anchor: "center".into(),
        seed: Some(7),
        erode_px: Some(0),
        ..Default::default()
    }
}

// Real provider request/response boundary on loopback; nothing contacts a model or a real gallery.
async fn renderer_fixture(
    poses: &[(i32, i32)],
) -> (
    tempfile::TempDir,
    StudioService,
    tokio::sync::mpsc::UnboundedReceiver<RgbaImage>,
) {
    let dir = tempfile::tempdir().unwrap();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let orbit: Vec<_> = poses
        .iter()
        .chain(&poses[..1])
        .map(|p| STANDARD.encode(pipeline::encode(&arrow(*p)).unwrap()))
        .collect();
    let app = Router::new().route(
        "/render",
        post(move |Json(req): Json<Value>| {
            let orbit = orbit.clone();
            let tx = tx.clone();
            async move {
                // Four separate direction renders use adjacent seeds. Make each direction's
                // temporal source distinct so copying the first track cannot pass round-trip tests.
                if !req["prompt"].as_str().unwrap().contains("turntable rotation") && !req["prompt"].as_str().unwrap().contains("sprite sheet grid") {
                    let d = req["seed"].as_u64().unwrap() as usize % 4;
                    let track: Vec<_> = (0..4).map(|i| arrow(CARDINAL[(d+i)%4])).collect();
                    let images = if req.get("length").is_none() { vec![pipeline::strip(&track,0)] } else { track };
                    return Json(json!({"images":images.iter().map(|f| STANDARD.encode(pipeline::encode(f).unwrap())).collect::<Vec<_>>()}));
                }
                let encoded = req["image_b64"]
                    .as_str()
                    .unwrap()
                    .split_once(',')
                    .unwrap()
                    .1;
                let input = pipeline::decode(&STANDARD.decode(encoded).unwrap()).unwrap();
                if req["prompt"]
                    .as_str()
                    .unwrap()
                    .contains("sprite sheet grid")
                {
                    tx.send(input.clone()).unwrap();
                    let small = imageops::resize(
                        &input,
                        input.width() / 4,
                        input.height() / 4,
                        FilterType::Nearest,
                    );
                    let clip: Vec<_> = (0..5)
                        .map(|i| {
                            let mut frame = small.clone();
                            // Keep motion observable after keying/trimming: deform the lower half of every cell.
                            for y in 0..small.height() {
                                if y % (small.height() / 2) > small.height() / 4 {
                                    for x in 0..small.width() {
                                        frame.put_pixel(
                                            x,
                                            y,
                                            *small.get_pixel(x.saturating_sub(i * 2), y),
                                        );
                                    }
                                }
                            }
                            STANDARD.encode(pipeline::encode(&frame).unwrap())
                        })
                        .collect();
                    Json(json!({"images": clip}))
                } else {
                    Json(json!({"images": orbit}))
                }
            }
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/render", socket.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(socket, app).await.unwrap();
    });
    let mut cfg = AppConfig {
        data_dir: Some(dir.path().to_string_lossy().into_owned()),
        ..Default::default()
    };
    cfg.comfy.mode = ConnectionMode::Cloud;
    cfg.pipeline.video_workflow_profile = "custom".into();
    cfg.cloud.provider = "custom_http".into();
    cfg.cloud.base_url = url;
    let shared = Arc::new(RwLock::new(cfg));
    let studio = StudioService::new(shared.clone(), ComfyManager::new(shared));
    (dir, studio, rx)
}

#[tokio::test]
async fn incompatible_turnaround_source_is_not_regenerated_or_relabeled() {
    let (_dir, studio, mut inputs) = renderer_fixture(&ISO).await;
    let stored = studio
        .turnaround(TurnaroundReq {
            prompt: "arrow".into(),
            iso_diagonals: true,
            size: 32,
            mode: "video_360".into(),
            image_bytes: pack_req(4, true).init_bytes,
            ..Default::default()
        })
        .await
        .unwrap();
    let mut req = pack_req(4, false);
    req.source_asset_id = Some(stored["id"].as_str().unwrap().into());
    assert!(
        studio.animate_directional_pack(req).await.is_err(),
        "four iso poses do not form a cardinal turnaround"
    );
    assert!(inputs.try_recv().is_err());
}

#[tokio::test]
async fn partial_explicit_timeline_does_not_fall_back_to_prompt() {
    let (_dir, studio, mut inputs) = renderer_fixture(&CARDINAL).await;
    let mut req = pack_req(4, false);
    req.turnaround_frames = vec![pipeline::encode(&arrow(CARDINAL[0])).unwrap()];
    assert!(studio.animate_directional_pack(req).await.is_err());
    assert!(inputs.try_recv().is_err());
}

#[tokio::test]
async fn legacy_pack_refuses_raw_edits_without_touching_revision_or_masks() {
    let (dir, studio, _inputs) = renderer_fixture(&CARDINAL).await;
    // Write the v1.7.1 layout directly; there is no hidden clip or new-format snapshot.
    let id = "20250101-000000-abc123";
    let asset = dir.path().join("assets").join(id);
    std::fs::create_dir_all(&asset).unwrap();
    let labels = ["south", "east", "north", "west"];
    let mut frames = vec![];
    let mut names = vec![];
    for (d, name) in labels.iter().enumerate() {
        std::fs::write(
            asset.join(format!("plate_{name}.png")),
            pipeline::encode(&arrow(CARDINAL[d])).unwrap(),
        )
        .unwrap();
        for t in 0..4 {
            let f = arrow(CARDINAL[(d + t) % 4]);
            let n = format!("frame_{:02}.png", frames.len());
            std::fs::write(asset.join(&n), pipeline::encode(&f).unwrap()).unwrap();
            names.push(n);
            frames.push(f);
        }
    }
    let tags: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(d, name)| json!({"name":name,"from":4*d,"to":4*d+3,"direction":"forward"}))
        .collect();
    let source = json!({"id":id,"kind":"animation","directional_pack":true,"grid_mode":true,"grid_cols":2,"grid_rows":2,"directions":4,"direction_labels":labels,"frames_per_dir":4,"frames":16,"size":48,"fps":8,"tags":tags,"frame_files":names,
        "plate_urls":labels.map(|name|format!("/files/{id}/plate_{name}.png"))});
    let still = pipeline::compose_grid_plate(&frames[..4], 2, 2, 96, 96, [255; 3], 0.7, "center");
    std::fs::write(asset.join("source.png"), pipeline::encode(&still).unwrap()).unwrap();
    std::fs::write(
        asset.join("sheet.png"),
        pipeline::encode(&pipeline::strip(&frames, 0)).unwrap(),
    )
    .unwrap();
    std::fs::write(asset.join("anim.gif"), pipeline::make_gif(&frames, 8, 1).unwrap()).unwrap();
    let path = asset.join("meta.json");
    let before = serde_json::to_vec(&source).unwrap();
    std::fs::write(&path, &before).unwrap();
    let mask = pipeline::encode(&arrow(CARDINAL[0])).unwrap();
    std::fs::write(asset.join("matte_mask.png"), &mask).unwrap();
    let result = studio
        .reprocess_asset(
            id,
            ReprocessReq {
                key_tolerance: Some(32),
                clear_matte_mask: Some(true),
                ..Default::default()
            },
        )
        .await;
    assert!(result.is_err(), "raw edit was accepted for a legacy pack");
    assert!(result.unwrap_err().to_string().contains("temporal source"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(std::fs::read(asset.join("matte_mask.png")).unwrap(), mask);
    assert!(!asset.join("versions").exists());
    assert_eq!(studio.get_asset(id).await.unwrap()["can_reprocess"], false);
    assert!(studio
        .repack_video_asset(id, RepackVideoReq::default())
        .await
        .is_err());
    let resized = studio
        .reprocess_asset(
            id,
            ReprocessReq {
                size: Some(32),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(resized["frames"], 16);
    assert_eq!(resized["size"], 32);
    assert_eq!(resized["tags"], source["tags"]);
    let v1 = studio.activate_asset_version(id, 1, None).await.unwrap();
    assert_eq!(v1["frames"], source["frames"]);
    assert_eq!(v1["size"], source["size"]);
}

fn gallery_router(studio: &StudioService, root: &Path) -> Router {
    crate::server::build_router(crate::server::AppState {
        config: studio.config.clone(),
        config_path: root.join("config.json"),
        comfy: studio.comfy.clone(),
        studio: studio.clone(),
        downloads: crate::downloader::DownloadManager::new(),
        web_dir: None,
        game: Default::default(),
    })
}

async fn get_png(app: &Router, url: &Value) -> Vec<u8> {
    use tower::ServiceExt;
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get(url.as_str().unwrap())
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{url}");
    let data = axum::body::to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .unwrap();
    pipeline::decode(&data).unwrap();
    data.to_vec()
}

async fn bytes_for(app: &Router, urls: &Value) -> Vec<Vec<u8>> {
    let mut bytes = vec![];
    for u in urls.as_array().unwrap() {
        bytes.push(get_png(app, u).await);
    }
    bytes
}

#[tokio::test]
async fn separate_clip_and_sheet_packs_reprocess_each_directions_temporal_source() {
    for video in [true, false] {
        let (dir, studio, _inputs) = renderer_fixture(&CARDINAL).await;
        let mut req = pack_req(4, false);
        req.grid_mode = false;
        req.use_video = video;
        req.turnaround_frames = CARDINAL
            .iter()
            .map(|d| pipeline::encode(&arrow(*d)).unwrap())
            .collect();
        req.turnaround_labels = ["front", "right", "back", "left"].map(String::from).into();
        let pack = studio.animate_directional_pack(req).await.unwrap();
        let app = gallery_router(&studio, dir.path());
        let id = pack["id"].as_str().unwrap();
        let orig = bytes_for(&app, &pack["frame_urls"]).await;
        assert_eq!(orig.len(), 16, "video={video}");
        assert_ne!(orig[0], orig[12]);
        let resize = studio
            .reprocess_asset(
                id,
                ReprocessReq {
                    size: Some(48),
                    key_tolerance: Some(48),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(resize["tags"], pack["tags"]);
        let back = studio
            .reprocess_asset(
                id,
                ReprocessReq {
                    size: Some(32),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(bytes_for(&app, &back["frame_urls"]).await, orig, "video={video}");
    }
}

#[tokio::test]
async fn incomplete_temporal_source_cannot_publish_a_new_revision() {
    let (dir, studio, _inputs) = renderer_fixture(&CARDINAL).await;
    let pack = studio.animate_directional_pack(pack_req(4, false)).await.unwrap();
    let id = pack["id"].as_str().unwrap();
    let asset = dir.path().join("assets").join(id);
    let picks = pack
        .pointer("/pack_source/clips/0/selected_indices")
        .unwrap()
        .as_array()
        .unwrap();
    let unpicked = (0..5).find(|i| !picks.contains(&json!(i))).unwrap();
    std::fs::remove_file(asset.join(format!("raw_grid_{unpicked:03}.png"))).unwrap();
    let before = std::fs::read(asset.join("meta.json")).unwrap();
    assert!(
        studio
            .reprocess_asset(
                id,
                ReprocessReq {
                    size: Some(48),
                    ..Default::default()
                }
            )
            .await
            .is_err(),
        "a revision must not acknowledge an incomplete source"
    );
    assert_eq!(std::fs::read(asset.join("meta.json")).unwrap(), before);
}

#[test]
fn orbit_with_exactly_one_sample_per_slot_uses_all_samples() {
    assert_eq!(pipeline::orbit_direction_indices(4, 4).unwrap(), vec![0, 1, 2, 3]);
    assert!(pipeline::orbit_direction_indices(3, 4).is_err());
}

#[tokio::test]
async fn grid_pack_roundtrips_motion_picks_tags_and_served_plates() {
    let (dir, studio, _inputs) = renderer_fixture(&CARDINAL).await;
    let pack = studio.animate_directional_pack(pack_req(4, false)).await.unwrap();
    let id = pack["id"].as_str().unwrap();
    let app = gallery_router(&studio, dir.path());
    let frames = bytes_for(&app, &pack["frame_urls"]).await;
    let plates = bytes_for(&app, &pack["plate_urls"]).await;
    assert_eq!(
        plates
            .iter()
            .map(|p| read_arrow(&pipeline::decode(p).unwrap()))
            .collect::<Vec<_>>(),
        CARDINAL
    );
    assert_eq!(frames.len(), 16);
    assert!(
        frames[12..16].windows(2).any(|p| p[0] != p[1]),
        "fixture west poses must move"
    );
    let resized = studio
        .reprocess_asset(
            id,
            ReprocessReq {
                size: Some(48),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(resized["frames"], 16);
    assert_eq!(
        resized["tags"][3],
        json!({"name":"west","from":12,"to":15,"direction":"forward"})
    );
    let out = bytes_for(&app, &resized["frame_urls"]).await;
    assert!(out
        .iter()
        .all(|f| pipeline::decode(f).unwrap().dimensions() == (48, 48)));
    assert!(out[12..16].windows(2).any(|p| p[0] != p[1]));
    assert_eq!(bytes_for(&app, &resized["plate_urls"]).await, plates);
    // Resample the raw clip, not the resized/cropped output or the start grid. Version-local tags/picks must follow.
    let picked = studio
        .reprocess_asset(
            id,
            ReprocessReq {
                selected_indices: Some(vec![4, 2, 0]),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(picked["frames"], 12);
    assert_eq!(picked["tags"][3]["from"], 9);
    let v2 = studio.activate_asset_version(id, 2, None).await.unwrap();
    assert_eq!(v2["tags"], pack["tags"]);
    assert_eq!(v2["pack_source"], pack["pack_source"]);
    let back = studio
        .reprocess_asset(
            id,
            ReprocessReq {
                size: Some(32),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        bytes_for(&app, &back["frame_urls"]).await,
        frames,
        "back to original size renders original temporal samples"
    );
    assert_eq!(bytes_for(&app, &back["plate_urls"]).await, plates);
}

#[tokio::test]
async fn continue_spin_preserves_version_local_picks_raw_bound_and_repack() {
    let poses: Vec<_> = CARDINAL.iter().flat_map(|&p| std::iter::repeat_n(p, 8)).collect();
    let (dir, studio, _inputs) = renderer_fixture(&poses).await;
    let v1 = studio
        .turnaround(TurnaroundReq {
            prompt: "arrow".into(),
            mode: "video_360".into(),
            size: 32,
            image_bytes: pack_req(4, false).init_bytes,
            erode_px: Some(0),
            ..Default::default()
        })
        .await
        .unwrap();
    let id = v1["id"].as_str().unwrap();
    let app = gallery_router(&studio, dir.path());
    let frames = bytes_for(&app, &v1["frame_urls"]).await;
    let chosen = json!([0, 8, 16, 24]);
    assert_eq!(v1["selected_indices"], chosen);
    let spin = studio.continue_turntable_spin(id, Some(2)).await.unwrap();
    assert_eq!(
        spin["selected_indices"], chosen,
        "appending must not reselect directions"
    );
    assert_eq!(spin["raw_frame_urls"].as_array().unwrap().len(), 65);
    assert_eq!(bytes_for(&app, &spin["frame_urls"]).await, frames);
    let extra = get_png(&app, &spin["raw_frame_urls"][40]).await;
    let manual = studio
        .repack_video_asset(
            id,
            RepackVideoReq {
                selected_indices: Some(vec![0, 40, 16, 24]),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(manual["selected_indices"], json!([0, 40, 16, 24]));
    assert_eq!(get_png(&app, &manual["raw_frame_urls"][40]).await, extra);
    let another = studio.continue_turntable_spin(id, Some(3)).await.unwrap();
    assert_eq!(another["selected_indices"], manual["selected_indices"]);
    let even = studio
        .repack_video_asset(
            id,
            RepackVideoReq {
                frames: Some(4),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        even["selected_indices"], chosen,
        "explicit auto-even spans only one revolution"
    );
    let old = studio.activate_asset_version(id, 1, None).await.unwrap();
    assert_eq!(old["selected_indices"], chosen);
    assert_eq!(old["raw_frame_urls"].as_array().unwrap().len(), 33);
    assert!(!old["files"]
        .as_array()
        .unwrap()
        .contains(&spin["raw_frame_files"][40]));
    assert_eq!(bytes_for(&app, &old["frame_urls"]).await, frames);
    assert!(studio
        .repack_video_asset(
            id,
            RepackVideoReq {
                selected_indices: Some(vec![0, 40, 16, 24]),
                ..Default::default()
            }
        )
        .await
        .is_err());
    let rebuilt = studio
        .repack_video_asset(id, RepackVideoReq::default())
        .await
        .unwrap();
    assert_eq!(rebuilt["selected_indices"], chosen);
    assert_eq!(bytes_for(&app, &rebuilt["frame_urls"]).await, frames);
    let restored = studio.activate_asset_version(id, 2, None).await.unwrap();
    assert_eq!(get_png(&app, &restored["raw_frame_urls"][40]).await, extra);
}

#[test]
fn old_orbit_with_unknown_history_never_auto_selects_over_the_entire_pool() {
    // Old history entries didn't record a raw bound. The spin version might even have been deleted.
    let old = json!({"directions":4, "raw_frame_files":vec!["raw.png";65], "selected_indices":[3,7,12,20],
        "versions":[{"v":1,"label":"base"},{"v":3,"label":"edited"}]});
    assert!(directions::revolution_frames(&old).is_none());
    assert!(directions::orbit_selection(
        &old,
        &RepackVideoReq {
            frames: Some(4),
            ..Default::default()
        },
        65
    )
    .is_err());
    assert_eq!(
        directions::orbit_selection(&old, &RepackVideoReq::default(), 65).unwrap(),
        [3, 7, 12, 20]
    );
}

#[tokio::test]
async fn grid_renderer_reads_picked_appended_pose_from_the_captured_version() {
    let (_dir, studio, mut inputs) = renderer_fixture(&CARDINAL).await;
    let orbit = studio.turnaround(TurnaroundReq {
        prompt: "arrow".into(), mode: "video_360".into(), size: 32,
        image_bytes: pack_req(4, false).init_bytes, erode_px: Some(0), ..Default::default()
    }).await.unwrap();
    let id = orbit["id"].as_str().unwrap();
    let spin = studio.continue_turntable_spin(id, Some(2)).await.unwrap();
    assert_eq!(spin["raw_frame_count"], 9);
    // Index 5 is the first appended (east) pose. It does not exist at the root.
    studio.repack_video_asset(id, RepackVideoReq {
        selected_indices: Some(vec![5, 1, 2, 3]), ..Default::default()
    }).await.unwrap();
    let mut req = pack_req(4, false);
    req.source_asset_id = Some(id.into());
    for expected in [[CARDINAL[1], CARDINAL[1], CARDINAL[2], CARDINAL[3]], CARDINAL] {
        studio.animate_directional_pack(req.clone()).await.unwrap();
        let grid = inputs.try_recv().expect("actual grid renderer input");
        assert_eq!(pipeline::slice_grid_cells(&grid, 2, 2).iter().map(read_arrow).collect::<Vec<_>>(), expected);
        if expected != CARDINAL { studio.activate_asset_version(id, 1, None).await.unwrap(); }
    }
}

#[tokio::test]
async fn stored_image_grid_requires_matching_layout_and_order() {
    let (dir, studio, mut inputs) = renderer_fixture(&CARDINAL).await;
    let aid = "20250101-010101-eed123";
    let root = dir.path().join("assets").join(aid);
    std::fs::create_dir_all(&root).unwrap();
    let images: Vec<_> = CARDINAL.iter().map(|d| arrow(*d)).collect();
    let names: Vec<_> = images
        .iter()
        .enumerate()
        .map(|(i, im)| {
            let name = format!("frame_{i:02}.png");
            std::fs::write(root.join(&name), pipeline::encode(im).unwrap()).unwrap();
            name
        })
        .collect();
    // Mark the original high-resolution grid so we can distinguish pass-through from recomposition.
    let grid = pipeline::compose_grid_plate(&images, 2, 2, 512, 512, [14, 98, 126], 0.7, "center");
    std::fs::write(root.join("source.png"), pipeline::encode(&grid).unwrap()).unwrap();
    let mut meta = json!({"id":aid,"kind":"turnaround","direction_labels":["front","right","back","left"],"grid_cols":2,"grid_rows":2,"frame_files":names});
    let mut req = pack_req(4, false);
    req.source_asset_id = Some(aid.into());
    for (cols, reuse) in [(2, true), (4, false)] {
        meta["grid_cols"] = json!(cols);
        std::fs::write(root.join("meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
        studio.animate_directional_pack(req.clone()).await.unwrap();
        let actual = inputs.try_recv().unwrap();
        assert_eq!(actual == grid, reuse);
        assert_eq!(
            pipeline::slice_grid_cells(&actual, 2, 2)
                .iter()
                .map(read_arrow)
                .collect::<Vec<_>>(),
            CARDINAL
        );
    }
    meta["grid_cols"] = json!(2);
    meta["direction_labels"] = json!(["right", "front", "back", "left"]);
    std::fs::write(root.join("meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
    assert!(studio.animate_directional_pack(req).await.is_err());
    assert!(inputs.try_recv().is_err());
}

#[tokio::test]
async fn fresh_orbit_conditions_actual_grid_renderer_with_ordered_arrows() {
    for (expected, iso) in [(&CARDINAL[..], false), (&EIGHT[..], false), (&ISO[..], true)] {
        let (_dir, studio, mut inputs) = renderer_fixture(expected).await;
        studio
            .animate_directional_pack(pack_req(expected.len(), iso))
            .await
            .unwrap();
        let input = inputs.try_recv().expect("grid render request");
        let cells = pipeline::slice_grid_cells(&input, expected.len() as u32 / 2, 2);
        let actual: Vec<_> = cells.iter().map(read_arrow).collect();
        assert_eq!(actual, expected, "grid renderer input, iso={iso}");
    }
}
