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
    let source = studio
        .animate_directional_pack(pack_req(4, false))
        .await
        .unwrap();
    let id = source["id"].as_str().unwrap();
    let asset = dir.path().join("assets").join(id);
    let path = asset.join("meta.json");
    let mut legacy: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    legacy.as_object_mut().unwrap().remove("pack_source");
    let before = serde_json::to_vec(&legacy).unwrap();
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
    assert_eq!(resized["tags"], source["tags"]);
    let v1 = studio.activate_asset_version(id, 1).await.unwrap();
    assert_eq!(v1["frames"], source["frames"]);
    assert_eq!(v1["size"], source["size"]);
}

#[tokio::test]
async fn fresh_orbit_conditions_actual_grid_renderer_with_ordered_arrows() {
    for (expected, iso) in [
        (&CARDINAL[..], false),
        (&EIGHT[..], false),
        (&ISO[..], true),
    ] {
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
