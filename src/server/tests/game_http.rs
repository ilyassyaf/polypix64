use super::*;

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(b) => {
            req = req.header("content-type", "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let resp = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({})))
}

fn state_of<'a>(view: &'a Value, key: &str) -> &'a str {
    view["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| format!("{}:{}", e["kind"].as_str().unwrap(), e["id"].as_str().unwrap()) == key)
        .and_then(|e| e["state"].as_str())
        .unwrap_or("missing")
}

#[tokio::test]
async fn game_manifest_round_trip_and_build() {
    let (mut st, dir) = test_state(ConnectionMode::Mock);
    let path = dir.path().join("game.yaml");
    st.game = crate::server::game::GameSlot::new(path.clone());
    let app = build_router(st);

    let (s, v) = send(&app, "GET", "/api/game", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["exists"], false);

    // Raw YAML keeps comments.
    let yaml = "# my game\ngame: { name: Test, size: 32, seed: 3 }\nsfx: [{ id: hit, preset: hit }]\nvfx: [{ id: spark, effect: impacts/hit-spark, frames: 4 }]\n";
    let (s, v) = send(&app, "PUT", "/api/game", Some(json!({ "yaml": yaml }))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("# my game"));
    assert_eq!(state_of(&v, "sfx:hit"), "new");

    // Invalid manifests are refused and the file is left alone.
    let (s, _) = send(&app, "PUT", "/api/game", Some(json!({ "yaml": "sfx: [{ id: a, presett: x }]" }))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("# my game"));

    // Build in the background and wait for it.
    let (s, _) = send(&app, "POST", "/api/game/build", Some(json!({}))).await;
    assert_eq!(s, StatusCode::OK);
    let mut progress = json!({});
    for _ in 0..200 {
        let (_, p) = send(&app, "GET", "/api/game/build", None).await;
        progress = p;
        if progress["running"] == false {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(progress["running"], false);
    assert!(progress["error"].is_null(), "{progress}");
    assert_eq!(progress["done"].as_array().unwrap().len(), 2);

    let (_, v) = send(&app, "GET", "/api/game", None).await;
    assert_eq!(state_of(&v, "sfx:hit"), "built");
    assert_eq!(state_of(&v, "vfx:spark"), "built");

    // Built files are served, paths outside the output folder are not.
    let wav = v["entries"].as_array().unwrap().iter().find(|e| e["id"] == "hit").unwrap()["outputs"][0].as_str().unwrap().to_string();
    let resp = app.clone().oneshot(Request::builder().uri(format!("/api/game/files/{wav}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = app.clone().oneshot(Request::builder().uri("/api/game/files/..%2Fgame.yaml").body(Body::empty()).unwrap()).await.unwrap();
    assert_ne!(resp.status(), StatusCode::OK);

    // Structured edits are saved as YAML and mark only that entry as changed.
    let mut m = v["manifest"].clone();
    m["sfx"][0]["preset"] = json!("crit");
    let (s, v) = send(&app, "PUT", "/api/game", Some(json!({ "manifest": m }))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(state_of(&v, "sfx:hit"), "changed");
    assert_eq!(state_of(&v, "vfx:spark"), "built");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("crit") && !saved.contains("null"), "{saved}");

    // init refuses to overwrite; open needs a yaml path.
    let (s, _) = send(&app, "POST", "/api/game/init", Some(json!({ "path": path.display().to_string() }))).await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (s, _) = send(&app, "POST", "/api/game/open", Some(json!({ "path": "notes.txt" }))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let other = dir.path().join("sub").join("other.yaml");
    let (s, v) = send(&app, "POST", "/api/game/init", Some(json!({ "path": other.display().to_string() }))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["exists"], true);
    assert!(v["error"].is_null(), "{v}");
}

#[tokio::test]
async fn game_init_and_open_refused_while_building() {
    let (mut st, dir) = test_state(ConnectionMode::Mock);
    st.game = crate::server::game::GameSlot::new(dir.path().join("game.yaml"));
    st.game.0.lock().unwrap().build.running = true;
    let app = build_router(st.clone());

    let other = dir.path().join("new.yaml").display().to_string();
    let (s, _) = send(&app, "POST", "/api/game/init", Some(json!({ "path": other }))).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert!(!dir.path().join("new.yaml").exists());
    let (s, _) = send(&app, "POST", "/api/game/open", Some(json!({ "path": other }))).await;
    assert_eq!(s, StatusCode::CONFLICT);
    // The running build's progress is left alone.
    assert!(st.game.0.lock().unwrap().build.running);
}
