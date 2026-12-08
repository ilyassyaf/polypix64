use super::*;
use std::fs;

// The revision service deliberately retains a stable OS-lock directory. Count
// everything else: in particular, do not hide leaked initial staging folders.
fn entries_except_locks(dir: &Path) -> usize {
    fs::read_dir(dir).unwrap().map(Result::unwrap).filter(|e| e.file_name() != ".revision-locks").count()
}

fn gallery() -> (tempfile::TempDir, AppConfig, StudioService) {
    let temp = tempfile::tempdir().unwrap();
    let mut cfg = AppConfig {
        data_dir: Some(temp.path().display().to_string()),
        ..Default::default()
    };
    cfg.comfy.mode = ConnectionMode::Mock;
    let shared = Arc::new(RwLock::new(cfg.clone()));
    let studio = StudioService::new(shared.clone(), ComfyManager::new(shared));
    (temp, cfg, studio)
}

#[tokio::test]
async fn stored_identity_precedes_gallery_reads_and_mutations() {
    let (_temp, cfg, studio) = gallery();
    let assets = cfg.assets_dir_path();
    let id = "PaperFox";
    let alias = "paperfox";
    let dir = assets.join(id);
    let source = pipeline::encode(&RgbaImage::from_pixel(8, 8, Rgba([8, 18, 28, 255]))).unwrap();
    studio
        .store(
            &cfg,
            id,
            "sprite",
            "Paper Fox",
            vec![("source.png", source.clone())],
            json!({"versions": [{"v": 1, "params": {}}, {"v": 2, "params": {}}], "active_version": 1}),
        )
        .unwrap();
    let snapshot = std::path::Path::new("versions").join("v2");
    fs::create_dir_all(dir.join(&snapshot)).unwrap();
    fs::write(dir.join(&snapshot).join("sprite.png"), &source).unwrap();
    assert_eq!(studio.get_asset(id).await.unwrap()["id"], id);
    let canvas = pipeline::encode(&RgbaImage::new(2, 2)).unwrap();
    let highres =
        |aid| source_or_canvas(&assets, Some(AssetId::parse(aid).unwrap()), Some(&canvas));
    assert_eq!(
        highres(id).unwrap().unwrap(),
        pipeline::decode(&source).unwrap()
    );

    // Both kinds of volume exercise the same mismatch. On a case-sensitive
    // volume, rename the ordinary fixture so the alias resolves to its record.
    if !assets.join(alias).exists() {
        fs::rename(&dir, assets.join(alias)).unwrap();
    }
    let alias_dir = assets.join(alias);
    let before = fs::read(alias_dir.join("meta.json")).unwrap();
    assert!(studio.get_asset(alias).await.is_none());
    let refusal = studio.delete_asset(alias, None).await.unwrap_err();
    assert!(refusal.is::<crate::asset_paths::AssetNotFound>());
    let expected = format!("Asset {alias} not found");
    for (op, result) in [
        ("activate", studio.activate_asset_version(alias, 2, None).await),
        (
            "delete version",
            studio.delete_asset_version(alias, 2, None).await,
        ),
        (
            "repack",
            studio.repack_video_asset(alias, Default::default()).await,
        ),
        (
            "continue",
            studio.continue_turntable_spin(alias, None).await,
        ),
        (
            "reprocess",
            studio.reprocess_asset(alias, Default::default()).await,
        ),
    ] {
        assert_eq!(result.unwrap_err().to_string(), expected, "{op}");
    }
    assert_eq!(highres(alias).unwrap_err().to_string(), expected);
    // A directional pack must not consume plates supplied by another record.
    let pack = studio
        .animate_directional_pack(DirectionalPackReq {
            source_asset_id: Some(alias.into()),
            ..Default::default()
        })
        .await;
    assert_eq!(pack.unwrap_err().to_string(), expected);
    assert_eq!(fs::read(alias_dir.join("meta.json")).unwrap(), before);
    assert_eq!(
        fs::read(alias_dir.join(snapshot).join("sprite.png")).unwrap(),
        source
    );
    assert_eq!(fs::read(alias_dir.join("source.png")).unwrap(), source);
    assert_eq!(entries_except_locks(&assets), 1);
}

#[test]
fn creation_rolls_back_and_the_same_id_can_be_retried() {
    let (_temp, cfg, studio) = gallery();
    let assets = cfg.assets_dir_path();
    fs::create_dir_all(&assets).unwrap();
    let other = assets.join(".another-operation");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("keep"), b"unrelated").unwrap();
    let id = AssetId::parse("Robin").unwrap();
    let dest = assets.join("Robin");
    let mut live_during_write = false;
    let error = gallery_create::publish_record(&assets, id, |stage| {
        fs::write(stage.join("first.png"), b"partial")?;
        live_during_write = dest.exists();
        Err(std::io::Error::other("injected write failure").into())
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "injected write failure");
    assert!(!dest.exists(), "a failed write left the final ID behind");
    assert!(
        !live_during_write,
        "an incomplete record was visible during the write"
    );
    assert_eq!(entries_except_locks(&assets), 1);
    assert_eq!(fs::read(other.join("keep")).unwrap(), b"unrelated");

    studio
        .store(
            &cfg,
            "Robin",
            "sprite",
            "Robin",
            vec![("source.png", b"complete".to_vec())],
            json!({}),
        )
        .unwrap();
    assert_eq!(id.record(&assets).unwrap().1["title"], "Robin");
    assert_eq!(fs::read(dest.join("source.png")).unwrap(), b"complete");
    assert!(studio
        .store(&cfg, "Robin", "sprite", "collision", vec![], json!({}))
        .is_err());
    assert_eq!(id.record(&assets).unwrap().1["title"], "Robin");
    assert_eq!(entries_except_locks(&assets), 2);
}

#[test]
fn creation_preserves_an_empty_destination_created_before_publication() {
    let (_temp, cfg, _) = gallery();
    let assets = cfg.assets_dir_path();
    let dest = assets.join("Robin");
    let mut staged = false;
    let result =
        gallery_create::publish_record(&assets, AssetId::parse("Robin").unwrap(), |stage| {
            fs::write(stage.join("meta.json"), br#"{"id":"Robin"}"#)?;
            fs::create_dir(&dest)?; // independent winner; must not be replaced, even when empty
            staged = true;
            Ok(())
        });
    assert!(
        staged && result.is_err(),
        "did not refuse a late name collision"
    );
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    assert_eq!(entries_except_locks(&assets), 1);
}

#[tokio::test]
async fn undecodable_cached_source_uses_supplied_canvas_in_both_generators() {
    let (_temp, cfg, studio) = gallery();
    let id = "Fox";
    studio
        .store(
            &cfg,
            id,
            "sprite",
            "Fox",
            vec![("source.png", b"not an image".to_vec())],
            json!({}),
        )
        .unwrap();
    let canvas = RgbaImage::from_fn(12, 12, |x, y| match (x, y) {
        (2..=5, 2..=9) => Rgba([183, 40, 90, 255]),
        (6..=9, 2..=9) => Rgba([48, 122, 160, 255]),
        _ => Rgba([0, 0, 0, 0]),
    });
    let png = pipeline::encode(&canvas).unwrap();
    let palette = palette_from_ref_image(&canvas, 2, &cfg.pipeline.color_space).unwrap();
    let video = studio
        .animate_video(VideoReq {
            prompt: "fox".into(),
            motion: "walk".into(),
            colors: 2,
            size: 16,
            frames: 3,
            video_size: 256,
            keep_palette: true,
            seed: Some(5),
            source_asset_id: Some(id.into()),
            init_bytes: Some(png.clone()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(video["palette_locked"], true);
    for color in &palette {
        assert!(video["palette"].as_array().unwrap().contains(&json!(color)));
    }
    let turn = studio
        .turnaround(TurnaroundReq {
            prompt: "fox".into(),
            colors: 2,
            size: 16,
            directions: 4,
            keep_palette: true,
            seed: Some(5),
            source_asset_id: Some(id.into()),
            image_bytes: Some(png),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(turn["reference_locked"], true);
    assert_eq!(turn["locked_palette"], json!(palette));
}

#[tokio::test]
async fn a_supplied_canvas_never_suppresses_an_invalid_source_id() {
    let (_temp, cfg, studio) = gallery();
    let png = pipeline::encode(&RgbaImage::from_pixel(8, 8, Rgba([8, 18, 28, 255]))).unwrap();
    let errors = [
        studio
            .animate_video(VideoReq {
                source_asset_id: Some("invalid id".into()),
                init_bytes: Some(png.clone()),
                ..Default::default()
            })
            .await
            .unwrap_err(),
        studio
            .turnaround(TurnaroundReq {
                source_asset_id: Some("invalid id".into()),
                image_bytes: Some(png),
                ..Default::default()
            })
            .await
            .unwrap_err(),
    ];
    for error in errors {
        assert!(error.is::<crate::asset_paths::PathPolicyError>());
    }
    assert!(!cfg.assets_dir_path().exists());
}
