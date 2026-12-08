# Custom Wan 2.2 Pixel-Art LoRA Training Guide

PolyPix64 ships with a dedicated **`Video LoRA`** slot in **Settings → Models & Defaults**, allowing you to plug in a custom-trained Wan 2.2 LoRA tuned specifically for stepped 2D pixel-art sprite motion.

## 1. Curate & Export Your Dataset

1. Generate and refine animations in PolyPix64 (keeping clean, crisp loops via `WanFirstLastFrameToVideo`, **Clip Picker**, and **⚡ Pixel Lab**).
2. Run the dataset preparation script to export crisp, nearest-neighbor `480×480` frame sequences and matching `.txt` captions:

```powershell
uv run --with pillow python scripts/prepare_lora_dataset.py `
  --assets E:\PolyPix64\data\assets `
  --out E:\PolyPix64\lora_dataset `
  --min-frames 6 `
  --size 480 `
  --trigger polypix64_anim
```

Each clip is exported to `lora_dataset/<asset_id>/0000.png..` alongside `lora_dataset/<asset_id>.txt` and `dataset_manifest.json`.
- Use `--prefer-raw` if you want to train on the unquantized `480×480` raw frames (`raw_00..png`).
- Omit `--prefer-raw` (default) to train on the post-processed quantized pixel-art frames upscaled with nearest-neighbor.

## 2. Recommended Training Hyperparameters

For **Wan 2.2 I2V-A14B MoE** (dual High/Low noise) or **Wan 2.2 TI2V-5B** using `musubi-tuner` or `ai-toolkit` on a cloud GPU (24 GB+ VRAM recommended for 14B, 16 GB+ for 5B):

| Parameter | Recommended Value | Notes |
| :--- | :--- | :--- |
| **Resolution** | `480 × 480` | Matches PolyPix64's default Wan 2.2 video size |
| **Frame Bucket** | `21` frames | Matches PolyPix64's cyclic loop period (`21f`) |
| **LoRA Rank / Alpha** | `16` / `16` | Keeps file size small (~40–80 MB) without overfitting |
| **Learning Rate** | `1e-4` (AdamW8bit / Cosine) | `5e-5` if dataset has < 20 clips |
| **Steps / Epochs** | `1,500–2,500` steps | Save checkpoints every 250 steps and visually compare |
| **Trigger Token** | `polypix64_anim` | Include in **Prompt Prefix** or **Motion** if desired |

## 3. Load in PolyPix64

1. Copy your trained `.safetensors` file into your ComfyUI `models/loras/` folder.
2. Open **Settings → Models & Defaults** in PolyPix64 and click **Refresh Models**.
3. Select your new LoRA under **Video LoRA** and set **Video LoRA Strength** (`0.75–1.0`).
4. Run **Animate Cart** with **Wan 2.2 Video** enabled!
