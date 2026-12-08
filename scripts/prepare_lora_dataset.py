#!/usr/bin/env python3
"""Export PolyPix64 animated assets into a Wan 2.2 LoRA training dataset.

Usage:
    uv run --with pillow python scripts/prepare_lora_dataset.py --assets data/assets --out lora_dataset
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
from PIL import Image


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(
        description="Prepare a Wan 2.2 I2V pixel-art LoRA dataset from PolyPix64 assets."
    )
    p.add_argument("--assets", type=Path, default=Path("data/assets"), help="PolyPix64 assets directory")
    p.add_argument("--out", type=Path, default=Path("lora_dataset"), help="Output dataset directory")
    p.add_argument("--min-frames", type=int, default=6, help="Minimum frame count per clip")
    p.add_argument("--size", type=int, default=480, help="Target square resolution (nearest-neighbor)")
    p.add_argument(
        "--trigger",
        default="polypix64_anim",
        help="Trigger token prepended to each clip caption .txt",
    )
    p.add_argument(
        "--prefer-raw",
        action="store_true",
        help="Prefer raw_XX.png frames over quantized frame_XX.png",
    )
    p.add_argument("--filter", default="", help="Optional substring filter on prompt/title")
    return p.parse_args()


def main() -> int:
    args = parse_args()
    if not args.assets.exists():
        print(f"Assets directory not found: {args.assets}")
        return 1

    args.out.mkdir(parents=True, exist_ok=True)
    manifest: list[dict] = []
    filt = args.filter.strip().lower()

    for asset_dir in sorted(args.assets.iterdir()):
        if not asset_dir.is_dir():
            continue
        meta_path = asset_dir / "meta.json"
        if not meta_path.exists():
            continue
        try:
            meta = json.loads(meta_path.read_text(encoding="utf-8"))
        except Exception:
            continue

        if meta.get("kind") != "animation":
            continue
        title = str(meta.get("title") or meta.get("prompt") or asset_dir.name)
        if filt and filt not in title.lower():
            continue

        frame_list = (
            meta.get("raw_frame_files")
            if args.prefer_raw and meta.get("raw_frame_files")
            else meta.get("frame_files")
        ) or []
        if len(frame_list) < args.min_frames:
            continue

        clip_out = args.out / asset_dir.name
        clip_out.mkdir(parents=True, exist_ok=True)

        exported = 0
        for idx, fname in enumerate(frame_list):
            src = asset_dir / fname
            if not src.exists():
                continue
            with Image.open(src) as im:
                rgba = im.convert("RGBA")
                bg = Image.new("RGBA", rgba.size, (240, 0, 240, 255))
                comp = Image.alpha_composite(bg, rgba).convert("RGB")
                if args.size > 0 and comp.size != (args.size, args.size):
                    comp = comp.resize((args.size, args.size), Image.Resampling.NEAREST)
                comp.save(clip_out / f"{idx:04d}.png")
                exported += 1

        if exported < args.min_frames:
            continue

        motion = str(meta.get("motion_prompt") or meta.get("motion") or "smooth sprite animation")
        caption = (
            f"{args.trigger}, 2D pixel art sprite animation, {title}, {motion}, "
            "quantized stepped sprite cadence, crisp square pixels, no blur, solid #F000F0 chroma background"
        )
        (args.out / f"{asset_dir.name}.txt").write_text(caption, encoding="utf-8")
        manifest.append(
            {
                "id": asset_dir.name,
                "title": title,
                "frames": exported,
                "size": args.size,
                "caption": caption,
            }
        )

    manifest_path = args.out / "dataset_manifest.json"
    manifest_path.write_text(json.dumps({"clips": manifest}, indent=2), encoding="utf-8")
    print(f"Exported {len(manifest)} clip(s) -> {args.out} ({manifest_path})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
