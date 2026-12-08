use super::*;
use std::fs;

fn gallery() -> (tempfile::TempDir, AppConfig, StudioService) {
    let temp = tempfile::tempdir().unwrap();
    let mut cfg = AppConfig::default();
    cfg.data_dir = Some(temp.path().display().to_string());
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
            json!({}),
        )
        .unwrap();
    assert_eq!(studio.get_asset(id).await.unwrap()["id"], id);
    assert!(load_highres_source_asset(&assets, id).unwrap().is_some());

    // Both kinds of volume exercise the same mismatch. On a case-sensitive
    // volume, rename the ordinary fixture so the alias resolves to its record.
    if !assets.join(alias).exists() {
        fs::rename(&dir, assets.join(alias)).unwrap();
    }
    let alias_dir = assets.join(alias);
    let before = fs::read(alias_dir.join("meta.json")).unwrap();
    assert!(studio.get_asset(alias).await.is_none());
    assert!(!studio.delete_asset(alias).await);
    let expected = format!("Asset {alias} not found");
    for (op, result) in [
        ("activate", studio.activate_asset_version(alias, 1).await),
        (
            "delete version",
            studio.delete_asset_version(alias, 1).await,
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
    assert_eq!(
        load_highres_source_asset(&assets, alias)
            .unwrap_err()
            .to_string(),
        expected
    );
    // A directional pack must not consume plates supplied by another record.
    let pack = studio
        .animate_directional_pack(DirectionalPackReq {
            source_asset_id: Some(alias.into()),
            ..Default::default()
        })
        .await;
    assert_eq!(pack.unwrap_err().to_string(), expected);
    assert_eq!(fs::read(alias_dir.join("meta.json")).unwrap(), before);
    assert_eq!(fs::read(alias_dir.join("source.png")).unwrap(), source);
    assert_eq!(fs::read_dir(&assets).unwrap().count(), 1);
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
    assert_eq!(fs::read_dir(&assets).unwrap().count(), 1);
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
    assert_eq!(fs::read_dir(&assets).unwrap().count(), 2);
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
    assert_eq!(fs::read_dir(&assets).unwrap().count(), 1);
}
