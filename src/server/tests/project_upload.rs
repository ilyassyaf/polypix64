use super::*;

#[tokio::test]
async fn large_project_save_and_pp64_roundtrip() {
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;

    let (st, _dir) = test_state(ConnectionMode::Mock);
    let app = build_router(st);
    let frames: Vec<_> = (0..25u8)
        .map(|i| {
            let mut raw = vec![0; 512 * 512 * 4];
            raw[..4].copy_from_slice(&[i, 15, 90, 255]);
            let end = raw.len() - 4;
            raw[end..].copy_from_slice(&[8, i, 42, 128]);
            json!({"duration_ms": 60 + i, "layers": [{"name": "Ink", "visible": true,
            "opacity": 1.0, "pixels": base64::engine::general_purpose::STANDARD.encode(raw)}]})
        })
        .collect();
    let mut save = json!({"name": "Large", "data": {"format": "polypix64-project", "version": 1, "name": "Large",
        "width": 512, "height": 512, "fps": 10, "palette": [], "tags": [], "history": []}});
    save["data"]["frames"] = Value::Array(frames);
    let legacy = Request::post("/api/projects")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&save).unwrap()))
        .unwrap();
    assert_eq!(
        app.clone().oneshot(legacy).await.unwrap().status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let post = |uri, json: &Value| {
        let plain = serde_json::to_vec(json).unwrap();
        assert!(plain.len() > 32 * 1024 * 1024);
        let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
        gzip.write_all(&plain).unwrap();
        let body = gzip.finish().unwrap();
        eprintln!(
            "{uri}: {} JSON bytes, {} gzip bytes",
            plain.len(),
            body.len()
        );
        app.clone().oneshot(
            Request::post(uri)
                .header("content-type", "application/json")
                .header("content-encoding", "gzip")
                .body(Body::from(body))
                .unwrap(),
        )
    };
    let saved = post("/api/projects", &save).await.unwrap();
    let exported = post("/api/projects/export-pp64", &save["data"])
        .await
        .unwrap();
    assert_eq!(
        (saved.status(), exported.status()),
        (StatusCode::OK, StatusCode::OK)
    );
    let receipt: Value =
        serde_json::from_slice(&axum::body::to_bytes(saved.into_body(), 4096).await.unwrap())
            .unwrap();
    let read = app
        .clone()
        .oneshot(
            Request::get(format!("/api/projects/{}", receipt["id"].as_str().unwrap()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(read.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(read.into_body(), 64 * 1024 * 1024)
        .await
        .unwrap();
    let reopened: Value = serde_json::from_slice(&bytes).unwrap();
    drop(bytes);
    let original = save["data"].take();
    assert!(
        reopened["data"] == original,
        "server Save must restore every frame and its metadata"
    );
    drop(reopened);
    let archive = axum::body::to_bytes(exported.into_body(), 32 * 1024 * 1024)
        .await
        .unwrap();
    let imported = import_archive(app, &archive).await;
    for field in [
        "frames", "name", "width", "height", "fps", "tags", "palette", "history",
    ] {
        assert!(
            imported["data"][field] == original[field],
            "archive changed {field}"
        );
    }
}

// Opt in: this exercises the real wire boundary, not a padded ZIP or a mock codec.
#[tokio::test]
#[ignore = "encodes eight 1024x1024 grain frames; run explicitly for the archive roundtrip"]
async fn grain_archive_over_32_mib_reopens_unchanged() {
    use flate2::{write::GzEncoder, Compression};
    use rand::{rngs::StdRng, RngCore, SeedableRng};
    use sha2::{Digest, Sha256};
    use std::io::Write;

    let (st, _dir) = test_state(ConnectionMode::Mock);
    let app = build_router(st);
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut rng = StdRng::seed_from_u64(64);
    let mut before = Sha256::new();
    let mut project = json!({"format": "polypix64-project", "version": 1, "name": "Film grain",
        "width": 1024, "height": 1024, "fps": 12, "current": 3, "layer": 0,
        "palette": ["#f8f0c0"], "tags": [{"name": "shimmer", "from": 0, "to": 7}], "history": []});
    project["frames"] = Value::Array(
        (0..8)
            .map(|i| {
                let mut rgba = vec![0; 1024 * 1024 * 4];
                rng.fill_bytes(&mut rgba);
                for alpha in rgba.iter_mut().skip(3).step_by(4) {
                    *alpha |= 0xc0; // translucent grain, with detail in all four channels
                }
                // Transparent top/bottom margins around the grain strip, as on a sprite sheet.
                rgba[..16 * 1024 * 4].fill(0);
                rgba[(1024 - 16) * 1024 * 4..].fill(0);
                before.update(&rgba);
                json!({"duration_ms": 80 + i, "layers": [
                    {"name": "Grain", "visible": true, "opacity": 1.0, "pixels": b64.encode(rgba)}
                ]})
            })
            .collect(),
    );
    let plain = serde_json::to_vec(&project).unwrap();
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&plain).unwrap();
    let wire = gz.finish().unwrap();
    eprintln!(
        "export: {} JSON bytes, {} gzip bytes",
        plain.len(),
        wire.len()
    );
    assert!(plain.len() > 32 * 1024 * 1024 && wire.len() <= 32 * 1024 * 1024);
    drop(plain);
    let exported = app
        .clone()
        .oneshot(
            Request::post("/api/projects/export-pp64")
                .header("content-type", "application/json")
                .header("content-encoding", "gzip")
                .body(Body::from(wire))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exported.status(), StatusCode::OK);
    let archive = axum::body::to_bytes(exported.into_body(), 64 * 1024 * 1024)
        .await
        .unwrap();
    eprintln!(
        "export: {} .pp64 bytes, source RGBA SHA-256 {:x}",
        archive.len(),
        before.clone().finalize()
    );
    assert!(
        archive.len() > 32 * 1024 * 1024,
        "fixture must cross the old import limit"
    );

    let imported = import_archive(app, &archive).await;
    let reopened = &imported["data"];
    assert!(
        reopened == &project,
        "frame order, channels or project metadata changed"
    );
    let mut after = Sha256::new();
    for frame in reopened["frames"].as_array().unwrap() {
        after.update(
            b64.decode(frame["layers"][0]["pixels"].as_str().unwrap())
                .unwrap(),
        );
    }
    let digest = after.finalize();
    assert_eq!(digest, before.finalize());
    eprintln!("import: eight RGBA frames and metadata unchanged, readback SHA-256 {digest:x}");
}

#[tokio::test]
async fn pp64_multipart_file_and_wire_budgets_are_independent() {
    use axum::body::HttpBody;

    let (st, _dir) = test_state(ConnectionMode::Mock);
    let p = json!({"width": 1, "height": 1, "frames": [{"layers": [{"pixels": "AQIDBA=="}]}]});
    let archive = crate::pp64::encode_pp64(&p).unwrap();
    let size = archive.len();
    let framing = archive_request(&[], "rom")
        .body()
        .size_hint()
        .exact()
        .unwrap() as usize;
    let upload = |bytes: &[u8], file_limit, allowance| {
        let app = Router::new()
            .route(
                "/api/projects/import-pp64",
                archive_upload::route(file_limit, allowance),
            )
            .with_state(st.clone());
        app.oneshot(archive_request(bytes, "rom")) // one nonempty part under a legacy name
    };
    let accepted = upload(&archive, size, framing).await.unwrap();
    assert_eq!(accepted.status(), StatusCode::OK);
    let data: Value = serde_json::from_slice(
        &axum::body::to_bytes(accepted.into_body(), 4096)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(data["data"]["frames"][0]["layers"][0]["pixels"], "AQIDBA==");
    for (file_limit, allowance) in [
        (size - 1, framing + 1), // file over, wire fits
        (size + 1, framing - 1), // framing over, wire fits
        (size, framing - 1),     // whole wire over, with no Content-Length header
    ] {
        assert_eq!(
            upload(&archive, file_limit, allowance)
                .await
                .unwrap()
                .status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }
    let invalid = upload(b"not a project", size, framing).await.unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    let data: Value = serde_json::from_slice(
        &axum::body::to_bytes(invalid.into_body(), 4096)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(data["detail"]
        .as_str()
        .unwrap()
        .contains("invalid .pp64 archive"));
    assert_eq!(
        upload(&[], size, framing).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn project_wire_limit_and_legacy_json_are_unchanged() {
    let (st, _dir) = test_state(ConnectionMode::Mock);
    let app = build_router(st);
    let legacy = json!({"name": "legacy", "data": {"version": 1}});
    assert_eq!(
        post_json(&app, "/api/projects", legacy.clone()).await.0,
        StatusCode::OK
    );
    let req = |uri, encoding, body| {
        Request::post(uri)
            .header("content-type", "application/json")
            .header("content-encoding", encoding)
            .body(body)
            .unwrap()
    };
    let unknown = req("/api/projects", "unknown", Body::from(legacy.to_string()));
    assert_eq!(
        app.clone().oneshot(unknown).await.unwrap().status(),
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    // Even the gzip extractor is bounded before attempting to inflate.
    let over_wire = req(
        "/api/projects",
        "gzip",
        Body::from(vec![0; 32 * 1024 * 1024 + 1]),
    );
    assert_eq!(
        app.clone().oneshot(over_wire).await.unwrap().status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );

    // Reserved Windows device IDs must be rejected on project save.
    assert_eq!(
        post_json(&app, "/api/projects", json!({"id": "CON", "name": "bad", "data": {"version": 1}})).await.0,
        StatusCode::BAD_REQUEST
    );

    // Multipart .pp64 import must prefer the file field even if a text field arrives first.
    let valid_zip = crate::pp64::encode_pp64(&json!({
        "name": "meta-first",
        "width": 2,
        "height": 2,
        "fps": 10,
        "palette": ["#000000"],
        "tags": [],
        "frames": [{
            "layers": [{
                "name": "Layer 1",
                "visible": true,
                "opacity": 1.0,
                "pixels": base64::engine::general_purpose::STANDARD.encode(vec![255u8; 16])
            }]
        }]
    }))
    .unwrap();
    let boundary = "pp64-meta-first-boundary";
    let mut mp_body = Vec::new();
    mp_body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\nmetadata\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"test.pp64\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
    mp_body.extend_from_slice(&valid_zip);
    mp_body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mp_req = Request::post("/api/projects/import-pp64")
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .body(Body::from(mp_body))
        .unwrap();
    assert_eq!(app.oneshot(mp_req).await.unwrap().status(), StatusCode::OK);
}
