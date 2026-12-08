use super::*;
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use tokio::sync::{Notify, Semaphore};

async fn media(app: &Router, uri: &str) -> Vec<u8> {
    let response = app
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{uri}");
    axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec()
}

async fn frames(app: &Router, record: &Value) -> Vec<Vec<u8>> {
    let mut images = Vec::new();
    for url in record["frame_urls"].as_array().unwrap() {
        images.push(media(app, url.as_str().unwrap()).await);
    }
    images
}

#[tokio::test]
async fn concurrent_spin_uses_one_base_and_rolls_back_after_its_source_version_is_deleted() {
    let (st, _temp) = test_state(ConnectionMode::Mock);
    let asset = st.config.read().await.assets_dir_path().join("orbit");
    fs::create_dir_all(&asset).unwrap();
    let pose = |i: u8| {
        pipeline::encode(&RgbaImage::from_fn(16, 16, |x, y| {
            if (3..11).contains(&x) && (4..12).contains(&y) {
                Rgba([180, i * 20, 80, 255])
            } else {
                Rgba([0, 255, 0, 255])
            }
        }))
        .unwrap()
    };
    let raw: Vec<_> = (0..5)
        .map(|i| {
            let n = if i == 4 {
                "pose 月 four.png".into()
            } else {
                format!("raw_{i:02}.png")
            };
            fs::write(asset.join(&n), pose(i)).unwrap();
            n
        })
        .collect();
    let names: Vec<_> = (0..4)
        .map(|i| {
            let n = format!("frame_{i:02}.png");
            fs::write(asset.join(&n), pose(i)).unwrap();
            n
        })
        .collect();
    fs::write(asset.join("sheet.png"), pose(0)).unwrap();
    fs::write(
        asset.join("anim.gif"),
        pipeline::make_gif(&[pipeline::decode(&pose(0)).unwrap()], 8, 1).unwrap(),
    )
    .unwrap();
    fs::write(asset.join("meta.json"), serde_json::to_vec(&json!({"id":"orbit","kind":"turnaround","turntable_mode":"video_360","directions":4,
        "direction_labels":["front","right","back","left"],"selected_indices":[0,1,2,3],"orbit_revolution_frames":5,"raw_frame_files":raw,
        "frame_files":names,"frames":4,"fps":8,"size":16,"colors":8,"palette_name":"pico8"})).unwrap()).unwrap();

    // A gated, in-memory image renderer on loopback only. Wait until the writer
    // has actually captured v2; delete that version before returning its poses.
    let began = Arc::new(Notify::new());
    let gate = Arc::new(Semaphore::new(0));
    let calls = Arc::new(AtomicUsize::new(0));
    let images = json!({"images":[base64::engine::general_purpose::STANDARD.encode(pose(4)),base64::engine::general_purpose::STANDARD.encode(pose(7))]});
    let renderer = Router::new().route(
        "/render",
        post({
            let (began, gate, calls) = (began.clone(), gate.clone(), calls.clone());
            move || {
                let (began, gate, calls, images) =
                    (began.clone(), gate.clone(), calls.clone(), images.clone());
                async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    began.notify_one();
                    gate.acquire().await.unwrap().forget();
                    Json(images)
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    {
        let mut cfg = st.config.write().await;
        cfg.comfy.mode = ConnectionMode::Cloud;
        cfg.cloud.provider = "custom_http".into();
        cfg.cloud.base_url = format!("http://{}/render", listener.local_addr().unwrap());
    }
    let server = tokio::spawn(async move {
        axum::serve(listener, renderer).await.unwrap();
    });
    let app = build_router(st);
    let (repack, spin) = (
        "/api/assets/orbit/repack",
        "/api/assets/orbit/continue-spin",
    );
    let (sc, first) = post_json(
        &app,
        repack,
        json!({"base_rev":1,"size":24,"selected_indices":[3,1,2,0]}),
    )
    .await;
    assert_eq!(sc, StatusCode::OK, "{first}");
    assert_eq!(
        media(&app, first["raw_frame_urls"][4].as_str().unwrap()).await,
        pose(4)
    );
    let job = tokio::spawn({
        let app = app.clone();
        async move { post_json(&app, spin, json!({"base_rev":2,"seed":3})).await }
    });
    tokio::time::timeout(Duration::from_secs(10), began.notified())
        .await
        .expect("writer reached loopback renderer");
    let (sc, winner) = post_json(
        &app,
        repack,
        json!({"base_rev":2,"size":32,"selected_indices":[2,3,1,0]}),
    )
    .await;
    assert_eq!(sc, StatusCode::OK, "{winner}");
    let saved = frames(&app, &winner).await;
    let deleted = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/assets/orbit/versions/2?base_rev=3")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::OK);
    let before = fs::read(asset.join("meta.json")).unwrap();
    let dirs = || {
        fs::read_dir(asset.join("versions"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let before_dirs = dirs();
    gate.add_permits(3);
    let (sc, error) = job.await.unwrap();
    assert_eq!(sc, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["expected_rev"], 2);
    assert_eq!(error["actual_rev"], 4);
    let (sc, stale) = post_json(&app, spin, json!({"base_rev":2,"seed":4})).await;
    assert_eq!(
        sc,
        StatusCode::CONFLICT,
        "a stale tab must fail before rendering: {stale}"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(fs::read(asset.join("meta.json")).unwrap(), before);
    assert_eq!(dirs(), before_dirs, "no rejected file set published");
    assert_eq!(frames(&app, &winner).await, saved);
    let (sc, extended) = post_json(&app, spin, json!({"base_rev":4,"seed":5})).await;
    assert_eq!(sc, StatusCode::OK, "{extended}");
    assert_eq!(extended["rev"], 5);
    assert_eq!(extended["selected_indices"], winner["selected_indices"]);
    assert_eq!(frames(&app, &extended).await, saved);
    assert_eq!(extended["raw_frame_urls"].as_array().unwrap().len(), 6);
    let extra = extended["raw_frame_urls"][5].as_str().unwrap();
    assert_eq!(media(&app, extra).await, pose(7));
    let (sc, restored) = post_json(
        &app,
        "/api/assets/orbit/versions/1/activate?base_rev=5",
        json!({}),
    )
    .await;
    assert_eq!(sc, StatusCode::OK);
    assert_eq!(restored["raw_frame_count"], 5);
    assert_eq!(restored["selected_indices"], json!([0, 1, 2, 3]));
    assert_eq!(
        frames(&app, &restored).await,
        (0..4).map(pose).collect::<Vec<_>>()
    );
    assert_eq!(
        media(&app, extra).await,
        pose(7),
        "old version URL must still return the appended pose"
    );
    // An incomplete captured clip is not a valid base for another spin, even
    // if its last frame can seed the renderer. Detect loss before submission.
    fs::remove_file(asset.join("raw_01.png")).unwrap();
    let before = fs::read(asset.join("meta.json")).unwrap();
    let (sc, _) = post_json(&app, spin, json!({"base_rev":6})).await;
    assert_ne!(
        sc,
        StatusCode::OK,
        "spin acknowledged missing retained raw pose"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(fs::read(asset.join("meta.json")).unwrap(), before);
    server.abort();
}

#[tokio::test]
async fn existing_safe_legacy_export_leaf_is_served_without_renaming() {
    let (st, _tmp) = test_state(ConnectionMode::Mock);
    let asset = st.config.read().await.assets_dir_path().join("legacy");
    fs::create_dir_all(&asset).unwrap();
    let title = "月 Knight (idle)";
    let name = format!("{title}.ase");
    fs::write(asset.join(&name), b"old project bytes").unwrap();
    fs::write(
        asset.join("meta.json"),
        serde_json::to_vec(&json!({"id":"legacy", "kind":"export", "title":title})).unwrap(),
    )
    .unwrap();
    let app = build_router(st);
    assert_eq!(
        media(
            &app,
            "/files/legacy/%E6%9C%88%20Knight%20%28idle%29.ase?version=1"
        )
        .await,
        b"old project bytes"
    );
    let record: Value = serde_json::from_slice(&media(&app, "/api/assets/legacy").await).unwrap();
    assert_eq!(record["files"], json!([name]));
    assert_eq!(record["title"], title);
    let (bad_path, _) = post_json(
        &app,
        "/api/assets/bad%3Aid/continue-spin",
        json!({"base_rev":9}),
    )
    .await;
    let (stale, detail) = post_json(
        &app,
        "/api/assets/legacy/continue-spin",
        json!({"base_rev":9}),
    )
    .await;
    assert_eq!(bad_path, StatusCode::BAD_REQUEST);
    assert_eq!(stale, StatusCode::CONFLICT);
    assert_eq!(detail["code"], "revision_conflict");
    assert!(!asset.join("versions").exists());
}
