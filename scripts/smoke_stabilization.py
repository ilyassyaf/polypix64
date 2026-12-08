"""Exercise a built PolyPix64 binary with disposable galleries. Standard library only.

    python scripts/smoke_stabilization.py --binary target/release/polypix64.exe

No real config, provider, model, or gallery is used. Rust tests independently decode
all three animation formats; this checks the public HTTP, filesystem and restart contracts.
"""

import argparse
import base64
import concurrent.futures
import contextlib
import hashlib
import io
import json
import os
import shutil
import socket
import struct
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request
import zipfile
import zlib
from pathlib import Path


def png(rgb):
    def chunk(kind, data):
        return (
            struct.pack(">I", len(data))
            + kind
            + data
            + struct.pack(">I", zlib.crc32(kind + data))
        )

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", 4, 4, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress((b"\0" + bytes(rgb) * 4) * 4))
        + chunk(b"IEND", b"")
    )


@contextlib.contextmanager
def server(binary, config_dir, data):
    config_dir.mkdir(parents=True, exist_ok=True)
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.upper().startswith(("POLYPIX_", "PIXART_"))
    }
    env.update(
        POLYPIX_CONFIG=str(config_dir / "config.json"),
        POLYPIX_DATA=str(data),
        POLYPIX_COMFY_URL="http://127.0.0.1:1",
        TEMP=str(config_dir),
        TMP=str(config_dir),
        TMPDIR=str(config_dir),
    )
    client = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def request(path, body=None):
        assert path.startswith("/") and not path.startswith("//")
        req = urllib.request.Request(
            f"http://127.0.0.1:{port}{path}",
            data=None if body is None else json.dumps(body).encode(),
            headers={"Content-Type": "application/json"},
        )
        with client.open(req, timeout=45) as res:
            return res.read()

    with (config_dir / "server.log").open("wb") as log:
        proc = subprocess.Popen(
            [
                str(binary),
                "serve",
                "--mock",
                "--no-browser",
                "--host",
                "127.0.0.1",
                "--port",
                str(port),
            ],
            cwd=config_dir,
            env=env,
            stdout=log,
            stderr=subprocess.STDOUT,
        )
        try:
            deadline = time.monotonic() + 12
            while time.monotonic() < deadline and proc.poll() is None:
                try:
                    if json.loads(request("/api/health"))["provider"] == "mock":
                        break
                except OSError:
                    pass
                time.sleep(0.08)
            else:
                raise RuntimeError("isolated mock server did not become ready")
            yield request
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait(timeout=10)


def export_probe(api, root):
    sync = root / "game"
    frames = [
        base64.b64encode(png(c)).decode()
        for c in [(255, 0, 0), (0, 255, 0), (0, 0, 255)]
    ]
    durations = [60, 180, 360]
    asset = json.loads(
        api(
            "/api/export",
            {
                "name": "hero",
                "frames_b64": frames,
                "frame_durations": durations,
                "fps": 10,
                "format": "all",
                "atlas_format": "phaser",
                "ping_pong": True,
                "sync_dir": str(sync),
            },
        )
    )
    lookup = json.loads(api("/api/assets/" + asset["id"]))
    assert lookup["id"] == asset["id"]
    synced = json.loads((sync / "hero_atlas.json").read_text(encoding="utf8"))
    filename = synced["meta"]["image"]
    assert filename == "hero_sheet.png" and (sync / filename).read_bytes() == api(
        asset["sheet_url"]
    )
    assert [f["duration"] for f in synced["frames"].values()] == durations
    with zipfile.ZipFile(io.BytesIO(api(asset["zip_url"]))) as z:
        assert json.loads(z.read("atlas.json"))["meta"]["image"] == "sheet.png"
        assert z.read("sheet.png") == (sync / filename).read_bytes()
    buf = api(asset["apng_url"])
    pos = 8
    delays = []
    while pos + 12 <= len(buf):
        n, kind = struct.unpack_from(">I4s", buf, pos)
        if kind == b"fcTL":
            num, den = struct.unpack_from(">HH", buf, pos + 8 + 20)
            delays.append(num * 1000 // (den or 100))
        pos += n + 12
    assert delays == [60, 180, 360, 180], delays
    print(
        "release export: APNG frame/return-leg delays (ms)",
        delays,
        "; sync + ZIP textures match",
    )


def revision_probe(left, right):
    asset = json.loads(
        left(
            "/api/generate",
            {
                "prompt": "blue gemstone",
                "style": "item",
                "seed": 121,
                "size": 32,
                "colors": 8,
            },
        )
    )
    route = "/api/assets/" + asset["id"]
    base = json.loads(left(route + "/reprocess", {"size": 32, "label": "base"}))
    gate = threading.Barrier(2)

    def change(args):
        api, name, sz = args
        gate.wait(timeout=5)
        try:
            rec = json.loads(
                api(
                    route + "/reprocess",
                    {"size": sz, "label": name, "base_rev": base["rev"]},
                )
            )
            return name, 200, rec["active_version"]
        except urllib.error.HTTPError as error:
            if error.code != 409:
                raise
            return name, error.code, None

    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
        updates = list(
            pool.map(change, [(left, "sprite-A", 48), (right, "sprite-B", 64)])
        )
    new = json.loads(left(route))
    accepted = [r for r in updates if r[1] == 200]
    assert accepted and len({r[2] for r in accepted}) == len(accepted), updates
    found = {(v["label"], v["v"]) for v in new["versions"]}
    assert all((name, v) in found for name, _, v in accepted), (updates, found)
    for name, _, version in accepted:
        active = json.loads(left(route + f"/versions/{version}/activate", {}))
        assert active["active_version"] == version
        size = 48 if name == "sprite-A" else 64
        raw_png = left(active["url"])
        assert struct.unpack_from(">II", raw_png, 16) == (size, size), (
            name,
            version,
            size,
        )
    if accepted[-1][2] != new["active_version"]:
        left(route + f"/versions/{new['active_version']}/activate", {})
    current = json.loads(left(route))
    digest = hashlib.sha256(left(current["url"])).hexdigest()
    print(
        "release revisions: two independent processes:",
        updates,
        "; stored:",
        sorted(found),
    )
    return route, new["active_version"], digest


def directional_probe(api):
    # Public-API contract; never call the real user engine. Refuse to treat a still
    # grid with correct labels as proof of animation retention.
    sprite = json.loads(
        api(
            "/api/generate",
            {"prompt": "ranger with one blue glove", "size": 32, "seed": 77},
        )
    )
    reference = base64.b64encode(api(sprite["url"])).decode()
    orbit = json.loads(
        api(
            "/api/turnaround",
            {
                "prompt": "ranger with one blue glove",
                "directions": 4,
                "mode": "video_360",
                "size": 32,
                "colors": 16,
                "seed": 7,
                "video_size": 384,
                "image_b64": reference,
            },
        )
    )
    route = "/api/assets/" + orbit["id"]
    picks = orbit["selected_indices"]
    assert len(set(picks)) == 4
    original = [hashlib.sha256(api(url)).digest() for url in orbit["frame_urls"]]
    longer = json.loads(api(route + "/continue-spin", {"seed": 9}))
    assert len(longer["raw_frame_urls"]) > len(orbit["raw_frame_urls"])
    recovered = json.loads(api(route + "/versions/1/activate", {}))
    assert [
        hashlib.sha256(api(url)).digest() for url in recovered["frame_urls"]
    ] == original

    pack = json.loads(
        api(
            "/api/animate-pack",
            {
                "prompt": "ranger with one blue glove",
                "directions": 4,
                "source_asset_id": orbit["id"],
                "image_b64": reference,
                "grid_mode": True,
                "use_video": True,
                "frames_per_dir": 4,
                "fps": 10,
                "size": 32,
                "colors": 16,
                "video_size": 384,
                "seed": 10,
            },
        )
    )
    assert pack["frames"] == 16 and len(pack["plate_urls"]) == 4
    pack_route = "/api/assets/" + pack["id"]
    api(pack_route + "/reprocess", {"size": 24, "label": "resize the same motion"})
    resized = json.loads(api(pack_route))
    tags = [(v["name"], v["from"], v["to"]) for v in resized["tags"]]
    print(
        "release orbit: picks before, extended, restored:",
        picks,
        longer["selected_indices"],
        recovered["selected_indices"],
    )
    print(
        "release grid: frames before/after resize:",
        pack["frames"],
        resized["frames"],
        "; tags:",
        tags,
    )
    assert longer["selected_indices"] == recovered["selected_indices"] == picks
    assert (
        resized["frames"] == 16
        and len(resized["frame_urls"]) == 16
        and ("west", 12, 15) in tags
    )
    assert all(0 <= a <= b < 16 for _, a, b in tags)
    assert len(resized.get("plate_urls", [])) == 4 and all(
        api(u).startswith(b"\x89PNG") for u in resized["plate_urls"]
    )
    assert all(
        struct.unpack_from(">II", api(u), 16) == (24, 24) for u in resized["frame_urls"]
    )


def main():
    cli = argparse.ArgumentParser()
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--scratch", type=Path)
    only = cli.add_mutually_exclusive_group()
    only.add_argument("--exports-only", action="store_true")
    only.add_argument("--directional-only", action="store_true")
    args = cli.parse_args()
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(
        prefix="pp64-stability-", dir=args.scratch
    ) as temp:
        root = Path(temp).resolve()
        data = root / "gallery"
        with server(binary, root / "first", data) as left:
            if args.directional_only:
                directional_probe(left)
                return
            export_probe(left, root)
            if args.exports_only:
                return
            with server(binary, root / "second", data) as right:
                route, ver, digest = revision_probe(left, right)
            directional_probe(left)
        # Back up only the disposable gallery, then reopen the restored copy in a new process.
        restored = root / "restored"
        shutil.copytree(data, restored)
        with server(binary, root / "fresh", restored) as after:
            active = json.loads(after(route))
            assert active["active_version"] == ver
            assert hashlib.sha256(after(active["url"])).hexdigest() == digest
            print(
                "release restore: active revision and PNG hash match the original fixture"
            )


if __name__ == "__main__":
    main()
