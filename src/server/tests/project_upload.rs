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
}
