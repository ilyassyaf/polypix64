use super::*;

async fn fixture() -> (Router, tempfile::TempDir, PathBuf, String, Vec<u8>) {
    let (st, tmp) = test_state(ConnectionMode::Mock);
    let assets = st.config.read().await.assets_dir_path();
    let asset = assets.join("fixture");
    std::fs::create_dir_all(&asset).unwrap();
    let source = RgbaImage::from_fn(12, 12, |x, y| {
        if (3..9).contains(&x) && (2..10).contains(&y) {
            Rgba([80, 20, 160, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    });
    let original = pipeline::encode(&source).unwrap();
    std::fs::write(asset.join("sprite.png"), &original).unwrap();
    std::fs::write(asset.join("source.png"), &original).unwrap();
    std::fs::write(
        asset.join("meta.json"),
        serde_json::to_vec(&json!({
            "id":"fixture", "kind":"sprite", "size":12, "width":12, "height":12, "tags":["start"]
        }))
        .unwrap(),
    )
    .unwrap();
    (
        build_router(st),
        tmp,
        asset,
        "/api/assets/fixture".into(),
        original,
    )
}

async fn get(app: &Router, url: &str) -> (StatusCode, Vec<u8>) {
    let res = app
        .clone()
        .oneshot(Request::builder().uri(url).body(Body::empty()).unwrap())
        .await
        .unwrap();
    (
        res.status(),
        axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
}

#[cfg(windows)]
#[tokio::test]
async fn blocked_manifest_switch_preserves_served_png_mask_settings_and_history() {
    use std::os::windows::fs::OpenOptionsExt;
    let (app, _tmp, asset, api, _) = fixture().await;
    let uri = format!("{api}/reprocess");
    let (sc, old) = post_json(&app, &uri, json!({"size":16,"label":"accepted"})).await;
    assert_eq!(sc, StatusCode::OK);
    let old_manifest = std::fs::read(asset.join("meta.json")).unwrap();
    let version_dirs = || std::fs::read_dir(asset.join("versions")).unwrap()
        .map(|e| e.unwrap().file_name()).collect::<std::collections::BTreeSet<_>>();
    let old_dirs = version_dirs();
    let (_, old_pixels) = get(&app, old["url"].as_str().unwrap()).await;
    assert_eq!(pipeline::decode(&old_pixels).unwrap().width(), 16);
    // Real Windows sharing violation: read permitted, both in-place writes and
    // atomic replacement denied. Staging/publishing the version dir still works.
    let guard = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(asset.join("meta.json"))
        .unwrap();
    let mask = base64::engine::general_purpose::STANDARD.encode(&old_pixels);
    let (sc, _) = post_json(
        &app,
        &uri,
        json!({"size":24,"label":"unpublished","matte_mask_b64":mask}),
    )
    .await;
    assert_ne!(sc, StatusCode::OK);
    assert_ne!(
        post_json(&app, &format!("{api}/versions/1/activate"), json!({}))
            .await
            .0,
        StatusCode::OK
    );
    let del = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("{api}/versions/2"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_ne!(del.status(), StatusCode::OK);
    drop(guard);
    assert_eq!(version_dirs(), old_dirs, "a rejected switch left a staged version behind");
    assert_eq!(
        std::fs::read(asset.join("meta.json")).unwrap(),
        old_manifest
    );
    let (sc, reloaded) = get(&app, &api).await;
    assert_eq!(sc, StatusCode::OK);
    let reloaded: Value = serde_json::from_slice(&reloaded).unwrap();
    assert_eq!(reloaded["width"], 16);
    assert_eq!(reloaded["tags"], json!(["start"]));
    assert_eq!(reloaded["versions"], old["versions"]);
    assert_eq!(
        get(&app, reloaded["url"].as_str().unwrap()).await.1,
        old_pixels,
        "failed edit changed served PNG"
    );
    assert_eq!(
        get(&app, "/files/fixture/matte_mask.png").await.0,
        StatusCode::NOT_FOUND
    );
    let (sc, next) = post_json(&app, &uri, json!({"size":32,"label":"retry"})).await;
    assert_eq!(sc, StatusCode::OK);
    assert_eq!(next["active_version"], 3);
    assert_eq!(
        pipeline::decode(&get(&app, next["url"].as_str().unwrap()).await.1)
            .unwrap()
            .width(),
        32
    );
}

#[tokio::test]
async fn pinned_media_remains_consistent_across_activation_and_deletion() {
    let (app, _tmp, _asset, api, original) = fixture().await;
    let uri = format!("{api}/reprocess");
    let (sc, v2) = post_json(&app, &uri, json!({"size":16})).await;
    assert_eq!(sc, StatusCode::OK);
    let url2 = v2["url"].as_str().unwrap();
    let v2_png = get(&app, url2).await.1;
    assert_eq!(pipeline::decode(&v2_png).unwrap().width(), 16);
    let (sc, v1) = post_json(&app, &format!("{api}/versions/1/activate"), json!({})).await;
    assert_eq!(sc, StatusCode::OK);
    assert_eq!(get(&app, v1["url"].as_str().unwrap()).await.1, original);
    assert_eq!(
        get(&app, url2).await.1,
        v2_png,
        "v2 URL served a different version"
    );
    let del = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("{api}/versions/2"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del.status(), StatusCode::OK);
    let record: Value = serde_json::from_slice(&get(&app, &api).await.1).unwrap();
    assert_eq!(
        record["rev"], 4,
        "deleting an inactive version must invalidate in-flight writers"
    );
    assert_eq!(get(&app, url2).await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/files/fixture/sprite.png").await.1, original);
}

#[tokio::test]
async fn competing_reprocess_requests_return_one_reloadable_edit_and_one_explicit_conflict() {
    let (app, _tmp, _asset, api, _) = fixture().await;
    let uri = format!("{api}/reprocess");
    assert_eq!(
        post_json(&app, &uri, json!({"size":16})).await.0,
        StatusCode::OK
    );
    let (a, b) = tokio::join!(
        post_json(&app, &uri, json!({"size":24,"label":"a","base_rev":2})),
        post_json(&app, &uri, json!({"size":32,"label":"b","base_rev":2})),
    );
    let (winner, loser) = if a.0 == StatusCode::OK {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(winner.0, StatusCode::OK);
    assert_eq!(loser.0, StatusCode::CONFLICT, "{}", loser.1);
    assert_eq!(loser.1["code"], "revision_conflict");
    assert_eq!(loser.1["expected_rev"], 2);
    assert_eq!(loser.1["actual_rev"], 3);
    let live: Value = serde_json::from_slice(&get(&app, &api).await.1).unwrap();
    assert_eq!(live["versions"].as_array().unwrap().len(), 3);
    assert_eq!(live, winner.1);
    assert_eq!(
        u64::from(
            pipeline::decode(&get(&app, live["url"].as_str().unwrap()).await.1)
                .unwrap()
                .width()
        ),
        live["width"].as_u64().unwrap()
    );
    // Explicit stale bases must still fail after all in-flight work has ended.
    for route in [format!("{api}/repack"), uri] {
        assert_eq!(
            post_json(&app, &route, json!({"base_rev":2})).await.0,
            StatusCode::CONFLICT
        );
    }
    assert_eq!(
        post_json(
            &app,
            &format!("{api}/versions/1/activate?base_rev=2"),
            json!({})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let del = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("{api}/versions/2?base_rev=2"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn deleting_the_asset_requires_the_observed_revision() {
    let (app, _tmp, _asset, api, original) = fixture().await;
    let (sc, v2) = post_json(&app, &format!("{api}/reprocess"), json!({"size":16})).await;
    assert_eq!(sc, StatusCode::OK);
    for (rev, status) in [(1, StatusCode::CONFLICT), (2, StatusCode::OK)] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("{api}?base_rev={rev}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), status);
        if rev == 1 {
            assert_eq!(
                get(&app, "/files/fixture/sprite.png?version=1").await.1,
                original
            );
            assert_eq!(
                get(&app, v2["url"].as_str().unwrap()).await.0,
                StatusCode::OK
            );
        }
    }
    assert_eq!(get(&app, &api).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn repack_restores_the_original_picks_mask_and_frame_bytes_together() {
    let (st, _tmp) = test_state(ConnectionMode::Mock);
    let asset = st.config.read().await.assets_dir_path().join("orbit");
    std::fs::create_dir_all(&asset).unwrap();
    let mut names = Vec::new();
    let mut poses = Vec::new();
    for (i, color) in [
        [230, 20, 10, 255],
        [20, 40, 220, 255],
        [200, 120, 10, 255],
        [70, 90, 150, 255],
    ]
    .into_iter()
    .enumerate()
    {
        let img = RgbaImage::from_fn(12, 12, |x, y| {
            if (3..8).contains(&x) && (2..10).contains(&y) {
                Rgba(color)
            } else {
                Rgba([0, 255, 0, 255])
            }
        });
        let name = format!("raw_{i:02}.png");
        let bytes = pipeline::encode(&img).unwrap();
        std::fs::write(asset.join(&name), &bytes).unwrap();
        names.push(name);
        poses.push(bytes);
    }
    std::fs::write(asset.join("frame_00.png"), &poses[0]).unwrap();
    std::fs::write(asset.join("frame_01.png"), &poses[2]).unwrap();
    std::fs::write(asset.join("meta.json"), serde_json::to_vec(&json!({
        "id":"orbit","kind":"turnaround","frames":2,"fps":8,"size":12,"colors":8,
        "raw_frame_files":names,"selected_indices":[0,2],"frame_files":["frame_00.png","frame_01.png"],"tags":["east","west"]
    })).unwrap()).unwrap();
    let app = build_router(st);
    let mask = base64::engine::general_purpose::STANDARD.encode(&poses[1]);
    let (sc, v2) = post_json(
        &app,
        "/api/assets/orbit/repack",
        json!({"selected_indices":[1,3],"size":16,"palette":"pico8","matte_mask_b64":mask}),
    )
    .await;
    assert_eq!(sc, StatusCode::OK, "{v2}");
    assert_eq!(v2["selected_indices"], json!([1, 3]));
    assert_eq!(
        get(&app, "/files/orbit/matte_mask.png?version=2").await.1,
        poses[1]
    );
    let pick_url = v2["frame_urls"][0].as_str().unwrap();
    let pixels = get(&app, pick_url).await.1;
    assert_eq!(pipeline::decode(&pixels).unwrap().width(), 16);
    let (sc, v1) = post_json(&app, "/api/assets/orbit/versions/1/activate", json!({})).await;
    assert_eq!(sc, StatusCode::OK);
    assert_eq!(v1["selected_indices"], json!([0, 2]));
    assert_eq!(v1["tags"], json!(["east", "west"]));
    assert_eq!(
        get(&app, v1["frame_urls"][0].as_str().unwrap()).await.1,
        poses[0]
    );
    assert_eq!(
        get(&app, v1["frame_urls"][1].as_str().unwrap()).await.1,
        poses[2]
    );
    assert_eq!(
        get(&app, "/files/orbit/matte_mask.png").await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(get(&app, pick_url).await.1, pixels);
}
