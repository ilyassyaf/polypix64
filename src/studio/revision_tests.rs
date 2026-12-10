use super::*;
use std::{fs, process::Command, time::Duration};

fn manifest(asset: &Path) -> Value {
    serde_json::from_slice(&fs::read(asset.join("meta.json")).unwrap()).unwrap()
}

fn png(color: u8) -> Vec<u8> {
    pipeline::encode(&RgbaImage::from_pixel(3, 2, Rgba([color, 0, 0, 255]))).unwrap()
}

fn fixture(asset: &Path) {
    fs::create_dir(asset).unwrap();
    fs::write(asset.join("sprite.png"), png(1)).unwrap();
    fs::write(asset.join("source.png"), png(10)).unwrap();
    fs::write(
        asset.join("meta.json"),
        serde_json::to_vec(&json!({
            "id":"fixture", "kind":"sprite", "width":3, "height":2, "tags":["one"]
        }))
        .unwrap(),
    )
    .unwrap();
}

fn edit(asset: &Path, meta: &mut Value, color: u8, label: &str) -> anyhow::Result<u32> {
    meta["tags"] = json!([label]);
    commit_new_version(
        Draft::new(asset, meta)?,
        meta,
        vec![("sprite.png".into(), png(color))],
        Some(label),
    )
}

fn wait_for(path: &Path) {
    let start = Instant::now();
    while !path.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "timeout waiting for {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "helper spawned by competing_processes_cannot_acknowledge_the_same_revision"]
fn other_writer() {
    let tmp = std::path::PathBuf::from(std::env::var_os("POLYPIX_TEST_GALLERY").unwrap());
    let asset = tmp.join("fixture");
    let mut base = manifest(&asset);
    assert_eq!(base["rev"], 2);
    let draft = Draft::new(&asset, &base).unwrap();
    base["tags"] = json!(["other"]);
    fs::write(tmp.join("ready"), []).unwrap();
    wait_for(&tmp.join("commit"));
    let probe = revisions::open_lock(&asset).unwrap();
    assert!(
        matches!(probe.try_lock(), Err(fs::TryLockError::WouldBlock)),
        "parent must hold a real OS file lock"
    );
    fs::write(tmp.join("contending"), []).unwrap();
    let result = match commit_new_version(
        draft,
        &mut base,
        vec![("sprite.png".into(), png(4))],
        Some("other"),
    ) {
        Ok(v) => format!("accepted v{v}"),
        Err(e) => e
            .downcast::<revisions::RevisionConflict>()
            .unwrap()
            .to_string(),
    };
    fs::write(tmp.join("result"), result).unwrap();
}

#[test]
fn competing_processes_cannot_acknowledge_the_same_revision() {
    let tmp = tempfile::tempdir().unwrap();
    let asset = tmp.path().join("fixture");
    fixture(&asset);
    assert_eq!(edit(&asset, &mut manifest(&asset), 2, "two").unwrap(), 2);
    let mut base = manifest(&asset);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "studio::revision_tests::other_writer",
        ])
        .env("POLYPIX_TEST_GALLERY", tmp.path())
        .spawn()
        .unwrap();
    wait_for(&tmp.path().join("ready"));
    let draft = Draft::new(&asset, &base).unwrap();
    base["tags"] = json!(["winner"]);
    assert_eq!(
        revisions::publish(
            draft,
            &mut base,
            vec![("sprite.png".into(), png(3))],
            Some("winner"),
            |asset, candidate| {
                fs::write(tmp.path().join("commit"), [])?;
                wait_for(&tmp.path().join("contending"));
                revision_io::switch_manifest(asset, candidate)
            }
        )
        .unwrap(),
        3
    );
    assert!(child.wait().unwrap().success());
    let result = fs::read_to_string(tmp.path().join("result")).unwrap();
    assert!(
        result.contains("conflict"),
        "stale writer returned {result}"
    );
    let live = manifest(&asset);
    assert_eq!(live["rev"], 3);
    assert_eq!(live["versions"][2]["label"], "winner");
    assert_eq!(live["tags"], json!(["winner"]));
    let view = View::select(&asset, &live, 3).unwrap();
    assert_eq!(fs::read(view.file("sprite.png").unwrap()).unwrap(), png(3));
    assert_eq!(
        fs::read(
            View::select(&asset, &live, 2)
                .unwrap()
                .file("sprite.png")
                .unwrap()
        )
        .unwrap(),
        png(2)
    );
}

#[test]
fn legacy_archives_restore_shared_sources_and_their_own_derived_pixels() {
    let tmp = tempfile::tempdir().unwrap();
    let asset = tmp.path().join("fixture");
    fixture(&asset);
    let mut meta = manifest(&asset);
    meta["rev"] = json!(7);
    meta["active_version"] = json!(2);
    meta["next_version"] = json!(3);
    meta["versions"] = json!([{"v":1,"params":{"width":12}}, {"v":2,"params":{"width":3}}]);
    for v in [1, 2] {
        let dir = asset.join(format!("versions/v{v}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("sprite.png"), png(v)).unwrap();
    }
    fs::write(asset.join("sprite.png"), png(2)).unwrap();
    fs::write(asset.join("meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
    edit(&asset, &mut meta, 3, "new").unwrap();
    assert_eq!(meta["rev"], 8);
    let old = revisions::update_history(&asset, 8, 1, false).unwrap();
    let old_view = View::select(&asset, &old, 1).unwrap();
    assert_eq!(old["tags"], json!(["one"]));
    assert_eq!(old["width"], 12);
    assert_eq!(
        fs::read(old_view.file("sprite.png").unwrap()).unwrap(),
        png(1)
    );
    assert_eq!(
        fs::read(old_view.file("source.png").unwrap()).unwrap(),
        png(10)
    );
    let fallback = revisions::update_history(&asset, 9, 1, true).unwrap();
    assert_eq!(fallback["active_version"], 2);
    assert_eq!(
        fs::read(
            View::select(&asset, &fallback, 2)
                .unwrap()
                .file("sprite.png")
                .unwrap()
        )
        .unwrap(),
        png(2)
    );
}

#[test]
#[ignore = "run as a subprocess by crash_before_switch_leaves_complete_previous_revision"]
fn crash_writer() {
    let asset =
        std::path::PathBuf::from(std::env::var_os("POLYPIX_TEST_GALLERY").unwrap()).join("fixture");
    let mut base = manifest(&asset);
    let draft = Draft::new(&asset, &base).unwrap();
    base["tags"] = json!(["unpublished"]);
    base["width"] = json!(144);
    revisions::publish(
        draft,
        &mut base,
        vec![("sprite.png".into(), png(144))],
        Some("unpublished"),
        |asset, candidate| {
            assert_eq!(candidate["active_version"], 3);
            assert_eq!(
                fs::read(View::select(asset, candidate, 3)?.file("sprite.png")?)?,
                png(144)
            );
            // Neither Rust destructors nor normal cleanup run. The OS releases the lock.
            std::process::exit(86);
        },
    )
    .unwrap();
    panic!("unexpected successful publication");
}

#[test]
fn crash_before_switch_leaves_complete_previous_revision() {
    let tmp = tempfile::tempdir().unwrap();
    let asset = tmp.path().join("fixture");
    fixture(&asset);
    edit(&asset, &mut manifest(&asset), 2, "two").unwrap();
    let old = fs::read(asset.join("meta.json")).unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "studio::revision_tests::crash_writer",
        ])
        .env("POLYPIX_TEST_GALLERY", tmp.path())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(86));
    assert_eq!(fs::read(asset.join("meta.json")).unwrap(), old);
    assert_eq!(
        fs::read(revision_view::resolve_file(tmp.path(), "fixture", "sprite.png", None).unwrap())
            .unwrap(),
        png(2)
    );
    assert!(revision_view::resolve_file(tmp.path(), "fixture", "sprite.png", Some(3)).is_err());
    let mut live = manifest(&asset);
    assert_eq!(live["tags"], json!(["two"]));
    assert_eq!(edit(&asset, &mut live, 4, "retry").unwrap(), 3);
    assert_eq!(
        fs::read(
            View::select(&asset, &live, 3)
                .unwrap()
                .file("sprite.png")
                .unwrap()
        )
        .unwrap(),
        png(4)
    );
}

#[tokio::test]
async fn store_cannot_overwrite_an_existing_asset_on_id_collision() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = AppConfig {
        data_dir: Some(tmp.path().display().to_string()),
        ..AppConfig::default()
    };
    let shared = Arc::new(RwLock::new(cfg.clone()));
    let studio = StudioService::new(shared.clone(), ComfyManager::new(shared));
    let put = |color| {
        studio.store(
            &cfg,
            "fixture",
            "sprite",
            "name",
            vec![("sprite.png", png(color))],
            json!({}),
        )
    };
    put(1).unwrap();
    assert!(put(2).is_err(), "colliding id acknowledged");
    assert_eq!(
        fs::read(
            revision_view::resolve_file(&cfg.assets_dir_path(), "fixture", "sprite.png", None)
                .unwrap()
        )
        .unwrap(),
        png(1)
    );
}

#[test]
fn abandoned_initial_claim_is_retryable_but_a_deleted_id_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let asset = dir.path().join("fixture");
    // Simulate stopping after taking the cross-process claim but before publishing any files.
    drop(revisions::claim_new_asset(&asset).unwrap());
    let retry = revisions::claim_new_asset(&asset).expect("nothing was published; the same ID must remain available");
    fixture(&asset);
    drop(retry);
    assert!(revisions::claim_new_asset(&asset).is_err(), "must not replace a live record");
    revisions::remove_asset(&asset, 1).unwrap();
    assert!(!asset.exists());
    assert!(revisions::claim_new_asset(&asset).is_err(), "reusing a retired ID could revive a stale render");
}

#[test]
fn render_finishing_after_whole_asset_delete_reports_conflict_without_resurrection() {
    let tmp = tempfile::tempdir().unwrap();
    let asset = tmp.path().join("fixture");
    fixture(&asset);
    let mut base = manifest(&asset);
    let draft = Draft::new(&asset, &base).unwrap();
    revisions::remove_asset(&asset, 1).unwrap();
    let result = commit_new_version(draft, &mut base, vec![("sprite.png".into(), png(2))], None);
    assert!(
        result.unwrap_err().is::<revisions::RevisionConflict>(),
        "deletion is a stale base"
    );
    assert!(!asset.exists());
}

#[test]
fn a_committed_receipt_does_not_list_files_from_a_later_state() {
    let tmp = tempfile::tempdir().unwrap();
    let asset = tmp.path().join("fixture");
    fixture(&asset);
    let mut receipt = manifest(&asset);
    edit(&asset, &mut receipt, 2, "two").unwrap();
    // Another process deletes v2 between our commit and response serialization.
    revisions::update_history(&asset, 2, 2, true).unwrap();
    let response = to_public(tmp.path(), receipt);
    assert_eq!(response["rev"], 2);
    assert_eq!(response["files"], json!(["source.png", "sprite.png"]));
    assert!(response["url"].as_str().unwrap().contains("version=2"));
}

#[test]
fn failed_remove_does_not_retire_lock_and_retry_can_proceed() {
    let tmp = tempfile::tempdir().unwrap();
    let asset = tmp.path().join("fixture");
    fixture(&asset);
    // Stale expected revision must fail without retiring the lock file.
    let err = revisions::remove_asset(&asset, 99).unwrap_err();
    assert!(err.is::<revisions::RevisionConflict>());
    let lock_path = tmp.path().join(".revision-locks").join("fixture");
    assert_eq!(fs::metadata(&lock_path).unwrap().len(), 0);
    // Actual delete succeeds and retires the lock file.
    revisions::remove_asset(&asset, 1).unwrap();
    assert!(fs::metadata(&lock_path).unwrap().len() > 0);
}
