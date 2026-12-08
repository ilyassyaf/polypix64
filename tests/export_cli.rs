use image::{Rgba, RgbaImage};
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn export(root: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new(env!("CARGO_BIN_EXE_polypix64"))
        .current_dir(root)
        .env("POLYPIX_CONFIG", root.join("config.json"))
        .env("POLYPIX_DATA", root.join("data"))
        .env("POLYPIX_PROVIDER", "mock")
        .args(["export", "frame_00.png", "frame_01.png"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[test]
fn mcp_stdio_exports_an_ordinary_named_archive() {
    use std::io::Write;
    use std::process::Stdio;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let source = root.join("one.png");
    RgbaImage::from_pixel(4, 4, Rgba([20, 80, 140, 255]))
        .save(&source)
        .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_polypix64"))
        .current_dir(root)
        .env("POLYPIX_CONFIG", root.join("config.json"))
        .env("POLYPIX_DATA", root.join("data"))
        .env("POLYPIX_PROVIDER", "mock")
        .args(["mcp", "--mock"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let msg = serde_json::json!({"jsonrpc":"2.0", "id":2, "method":"tools/call", "params":{
        "name":"export_asset", "arguments":{"name":"walk.v2", "format":"zip", "frame_paths":[source]}
    }});
    {
        let mut input = child.stdin.take().unwrap();
        writeln!(
            input,
            "{}",
            serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}})
        )
        .unwrap();
        writeln!(input, "{msg}").unwrap();
    }
    let got = child.wait_with_output().unwrap();
    assert!(
        got.status.success(),
        "stdio exit {} after {} replies: {}",
        got.status,
        got.stdout.iter().filter(|&&b| b == b'\n').count(),
        String::from_utf8_lossy(&got.stderr)
    );
    let rows: Vec<Value> = String::from_utf8(got.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let reply = rows
        .iter()
        .find(|v| v["id"] == 2)
        .expect("missing tools/call reply");
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let asset: Value =
        serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let zip = root
        .join("data/assets")
        .join(asset["id"].as_str().unwrap())
        .join("bundle.zip");
    let mut z = zip::ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
    assert!(z.by_name("walk.v2.ase").is_ok());
}

#[test]
fn old_export_commands_preserve_named_outputs_and_sync_references() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for (i, color) in [[240, 0, 0, 255], [0, 80, 200, 255]]
        .into_iter()
        .enumerate()
    {
        RgbaImage::from_pixel(2, 2, Rgba(color))
            .save(root.join(format!("frame_{i:02}.png")))
            .unwrap();
    }

    // Documented CLI form: the explicit -o remains independent of the logical name.
    export(root, &["--format", "ase", "--fps", "10", "-o", "hero.ase"]);
    assert_eq!(
        &fs::read(root.join("hero.ase")).unwrap()[4..6],
        &0xA5E0u16.to_le_bytes()
    );

    export(root, &["--fps", "15", "-o", "loop.gif"]);
    let mut gif = gif::DecodeOptions::new()
        .read_info(fs::File::open(root.join("loop.gif")).unwrap())
        .unwrap();
    for _ in 0..2 {
        assert_eq!(gif.read_next_frame().unwrap().unwrap().delay, 6);
    }
    assert!(gif.read_next_frame().unwrap().is_none());

    let rec: Value = serde_json::from_slice(&export(
        root,
        &["--format", "zip", "--name", "walk.v2", "--sync-dir", "game"],
    ))
    .unwrap();
    let id = rec["id"].as_str().unwrap();
    let gallery = root.join("data/assets").join(id);
    let mut zip =
        zip::ZipArchive::new(fs::File::open(gallery.join("bundle.zip")).unwrap()).unwrap();
    for (key, file) in [("ase_url", "walk.v2.ase"), ("godot_url", "walk.v2.tres")] {
        assert_eq!(rec[key], format!("/files/{id}/{file}"));
        assert!(gallery.join(file).is_file());
        assert!(zip.by_name(file).is_ok());
    }
    let game = root.join("game");
    let atlas: Value =
        serde_json::from_slice(&fs::read(game.join("walk_v2_atlas.json")).unwrap()).unwrap();
    assert_eq!(atlas["name"], "walk.v2");
    assert_eq!(atlas["image"], "walk_v2_sheet.png");
    assert_eq!(
        image::open(game.join(atlas["image"].as_str().unwrap()))
            .unwrap()
            .width(),
        4
    );
    let tres = fs::read_to_string(game.join("walk_v2.tres")).unwrap();
    assert!(tres.contains("path=\"res://walk_v2_sheet.png\""));
    assert!(tres.contains("\"name\": &\"walk.v2\""));

    let title = "月の Knight 💫";
    export(
        root,
        &["--format", "godot", "--name", title, "-o", "character.tres"],
    );
    let tres = fs::read_to_string(root.join("character.tres")).unwrap();
    assert!(tres.contains(&format!("\"name\": &\"{title}\"")));
    export(
        root,
        &["--format", "ase", "--name", title, "-o", "character.ase"],
    );
    assert_eq!(
        &fs::read(root.join("character.ase")).unwrap()[4..6],
        &0xA5E0u16.to_le_bytes()
    );
}
