# PolyPix64

> **9999-in-1 Local AI Pixel Cartridge** — A standalone Rust pixel-art studio, CLI, and 20-tool MCP server with a self-aware 1990s bootleg console aesthetic and decoupled ComfyUI backend.

[![Release v1.2.0](https://img.shields.io/badge/release-v1.2.0-ffd026?style=flat-square&labelColor=15141f)](https://github.com/ilyassyaf/polypix64/releases/latest)
[![Built with Rust](https://img.shields.io/badge/rust-axum%20%2B%20tokio-e62e3d?style=flat-square&labelColor=15141f)](https://github.com/ilyassyaf/polypix64)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-2980ff?style=flat-square&labelColor=15141f)](https://github.com/ilyassyaf/polypix64/releases)
[![Buy Me a Coffee](https://img.shields.io/badge/donate-Buy%20Me%20a%20Coffee-38d958?style=flat-square&labelColor=15141f)](https://sociabuzz.com/ilyassyaf/tribe)

**[Download `polypix64-v1.2.0-windows-x86_64.exe` from Releases](https://github.com/ilyassyaf/polypix64/releases/latest)** — single ~12.4 MB portable binary with the entire web Studio embedded (`rust-embed`), alongside prebuilt **macOS (`arm64` / `x86_64`)** and **Linux (`x86_64`)** `.tar.gz` archives. No Python runtime required unless you use Managed ComfyUI mode.

![PolyPix64 Studio — PolyPix 64 Dark Cartridge Theme](docs/screenshots/studio-dark.png)

---

## Highlights

| Surface | What it does |
|---|---|
| **Studio UI (`/`)** | 12 sprite styles, 10 retro eras, shading/lighting/facing controls, non-square grids, 1–4 variants, pixel editor (pencil, eraser, fill, colour replace, shade, line, rect, ellipse, symmetry, flip/rotate, onion skin), layers, frame timeline, 25+ palettes + `.gpl`/`.hex` import, and 5 console themes (**PolyPix 64**, **Fami Light**, **9999-in-1 Brick**, **Aseprite Slate**, **Pocket Boy**). |
| **Pixel Pipeline (`src/pipeline.rs`)** | Oklab & RGB k-means++ quantization, Bayer 2×2/4×4/8×8 + Floyd-Steinberg + Atkinson dithering, `smart` / `flood` / `global` chroma-key with enclosed-pocket removal, autocorrelation grid snapping, 5 outline modes (`dark`, `selective`, `custom`, `inline`, `none`), seamless tile wrapping + seam scoring, and valley-split sprite sheet slicing. |
| **Game Exports (`src/exporters.rs`)** | Animated GIF, lossless animated WebP, APNG, spec-compliant binary Aseprite (`.ase`), Phaser / Godot / generic Atlas JSON, and `.zip` game bundles. |
| **Decoupled ComfyUI (`src/comfy.rs`)** | Connect to any **External** ComfyUI URL (`http://127.0.0.1:8188`), let PolyPix64 launch a **Managed** local ComfyUI folder on demand, or run offline with the built-in **9999-in-1 Demo Chip** (`--mock`). |
| **CLI & 17-Tool MCP (`src/mcp.rs`)** | Full CLI subcommands (`serve`, `generate`, `animate`, `edit`, `tileset`, `pixelate`, `repalette`, `export`, `mcp`, …) and line-delimited JSON-RPC 2.0 MCP stdio server with `polypix64://guide`. |

---

## Real GPU Output Gallery

Generated locally on an **NVIDIA GeForce RTX 4060 Laptop GPU** via **ComfyUI + Z-Image-Turbo fp8 + Pixel Art LoRA**:

| Sprite (`64×64`) | Sprite Sheet (`6 frames, 384×64`) | Seamless Tile (`32×32`, 3×3) | Pixelate (`48×50`, PICO-8 + Floyd) |
| :---: | :---: | :---: | :---: |
| ![Wizard Sprite](docs/screenshots/sample-wizard.png) | ![Knight Walk Sheet](docs/screenshots/sample-knight-sheet.png) | ![Mossy Dungeon Tile](docs/screenshots/sample-tile.png) | ![Pixelate PICO-8](docs/screenshots/sample-pixelate-pico8.png) |

---

## Themes, Setup Wizard & Settings

| Fami Light Theme | Cartridge Setup Wizard | Tabbed Settings Modal |
| :---: | :---: | :---: |
| ![Fami Light Theme](docs/screenshots/studio-light.png) | ![Cartridge Setup Wizard](docs/screenshots/wizard-setup.png) | ![Settings Modal](docs/screenshots/settings-modal.png) |

- **Cartridge Setup Wizard** (`Help` button in the topbar): Auto-probes `127.0.0.1:8188` on first boot, lets you pick **Connect to Running ComfyUI URL**, **Point to Existing ComfyUI Folder**, or **Guided Setup / Offline Demo Chip**, and queries ComfyUI's `/object_info` API to verify required nodes and model folders (`diffusion_models/`, `text_encoders/`, `vae/`, `loras/`).
- **Settings Modal** (`⚙` button): **Engine Connection** tab (mode, URL, managed folder, Python executable, launch flags, **Test Connection**) and **Models & Defaults** tab (live UNet/GGUF, CLIP, VAE, LoRA, Sampler, and Scheduler selectors fetched from ComfyUI).
- Configuration persists to `polypix64.json` (checked beside `polypix64.exe` first for portable setups, otherwise `%APPDATA%\polypix64\polypix64.json`, or `POLYPIX_CONFIG`).

---

## Quick Start

### Option A: Prebuilt Portable Binary (Windows x86_64)

1. Download `polypix64-v1.2.0-windows-x86_64.exe` (or the macOS/Linux `.tar.gz` archive) from [Releases](https://github.com/ilyassyaf/polypix64/releases/latest).
2. Run it (double-click or from PowerShell):

```powershell
# Start Studio on http://127.0.0.1:8000 (opens browser automatically)
.\polypix64-v1.2.0-windows-x86_64.exe serve

# Or try offline without ComfyUI (9999-in-1 Demo Chip):
.\polypix64-v1.2.0-windows-x86_64.exe serve --mock
```

### Option B: Build from Source

```powershell
git clone https://github.com/ilyassyaf/polypix64.git
cd polypix64

cargo test
cargo build --release
.\target\release\polypix64.exe serve
```

---

## CLI Subcommands

```powershell
polypix64 serve [--host 127.0.0.1] [--port 8000] [--no-browser] [--mock]
polypix64 generate "a blue wizard holding a glowing staff" --size 64 --colors 24 -o wizard.png
polypix64 animate "a knight in silver armour" --motion "walking cycle" --frames 6 -o knight.gif
polypix64 edit wizard.png "give him a red cloak" --strength 0.55 -o wizard_red.png
polypix64 tileset "mossy dungeon stone floor" --size 32 --mode offset_blend -o tile.png
polypix64 pixelate photo.png --width 48 --palette pico8 --dither --outline -o sprite.png
polypix64 repalette sprite.png --palette gameboy -o gb.png
polypix64 export frame_00.png frame_01.png --format ase --fps 10 -o hero.ase
polypix64 palettes | styles | models | settings | gallery | health
polypix64 mcp [--mock]
```

---

## MCP Server (17 Tools + `polypix64://guide`)

Point any stdio MCP client (Claude Desktop, Claude Code, Cursor, Codex, Hermes) at the binary:

```json
{
  "mcpServers": {
    "polypix64": {
      "command": "E:\\path\\to\\polypix64.exe",
      "args": ["mcp"]
    }
  }
}
```

Exposed tools: `generate_sprite`, `make_tileset`, `animate_sprite`, `animate_with_video`, `edit_sprite`, `pixelate_image`, `recolour`, `export_asset`, `save_palette`, `list_palettes`, `list_styles`, `list_presets`, `list_models`, `get_settings`, `update_settings`, `recent_work`, `engine_status`, plus resource `polypix64://guide`.

---

## Project Layout

```text
src/
  main.rs       clap CLI entrypoint & subcommands
  config.rs     polypix64.json persistence & External/Managed/Mock modes
  comfy.rs      ComfyUI /system_stats, /object_info, process manager & WS runner
  meta.rs       Studio metadata payload builder
  palettes.rs   25 built-in palettes + custom palettes.json + .gpl/.hex
  prompt.rs     Sprite, sheet, tile, video, and edit prompt builders
  pipeline.rs   Chroma key, grid snap, Oklab quantization, dithering, outlines, tiles, GIF
  exporters.rs  Sheet packer, Atlas JSON, WebP, APNG, Aseprite (.ase), ZIP
  mock.rs       Offline 9999-in-1 procedural demo chip provider
  studio.rs     Shared Studio service & asset storage
  server.rs     Axum REST API (29 routes) + embedded web/ static assets
  mcp.rs        Line-delimited JSON-RPC 2.0 MCP stdio server
web/            Retro 90s Studio UI (vanilla ES modules + HTML5 Canvas)
docs/           Overhaul progress log & screenshots
Cargo.toml      Rust crate manifest
```

---

## Roadmap

### `v0.65.0` — Shipped (User Freedom, Advanced Settings & Editor Ergonomics)
- [x] **Prompt Customization & Raw Override**: Full editable prompt templates (prefix/suffix/style/era clauses), saved custom prompt presets, and one-click raw prompt mode for complete control.
- [x] **Export / Import Settings Profiles**: Shareable `.json` setup bundles (pipeline defaults, prompt templates, custom palettes, hotkeys, and workflow configs — with API keys stripped on export).
- [x] **Higher & Custom Resolutions**: Arbitrary `W×H` canvas & output sizing up to `1024×1024` (HD-2D sprites, portraits, tilesets, scenes) plus an **"Original (AI)"** passthrough mode (skip downscaling when full-res output is wanted).
- [x] **Right-Click Functionality**: Right-click erase / eyedropper / menu on canvas (`Shift+Right-Click` for menu), plus context menus on layers, timeline frames, and palette swatches.
- [x] **Customizable Hotkeys**: Full keyboard shortcut system (`B`, `E`, `G`, `L`, `I`, `Ctrl+Z/Y`, `[` / `]`, `Space` play/pause, frame step, `Ctrl+Enter` run tab) with remappable keybindings.
- [x] **Custom Pixel-Styled Scrollbars**: Theme-matched retro pixel scrollbars across side panels, tab strips, and modals.
- [x] **Live ComfyUI Progress & Polish**: Stream WebSocket step progress (`Step 4/9`) into the Studio UI, `"blend new colours"` option on Edit, full `animate_video` options in Rust, and `"Pixelate Current Canvas"` on the Pixelate tab.

### `v0.70.0` — Shipped (Cloud API Providers (BYOK) & Multi-Model Workflows)
- [x] **Pluggable Cloud APIs (BYOK)**: Run generation & animation against external cloud APIs alongside local ComfyUI — **Seedance**, **Kling**, **Wan (Cloud)**, fal.ai, Replicate, and custom OpenAI/HTTP endpoints configured in **Settings → Engine Connection**.
- [x] **Multi-Model ComfyUI Workflows**: Built-in profiles for **GGUF** (`UnetLoaderGGUF`), **SDXL + Pixel-Art LoRA**, **Flux**, and user-imported custom ComfyUI API workflow `.json` templates (`{{prompt}}`, `{{seed}}`, `{{width}}`, `{{height}}`).
- [x] **Character Turnarounds & Consistency**: Reference-locked multi-direction spritesheets (4-dir / 8-dir RPG sheets) and 4-step distilled video LoRA support.
- [x] **Guided Model Downloader**: Resumable HuggingFace downloads directly into your ComfyUI `models/` folders from the Cartridge Setup Wizard.

### `v0.80.0` — Shipped (Pro Pixel Editor & Game-Engine Pipeline)
- [x] **Selection & Masking Tools**: Marquee select, magic wand, freehand lasso mask selection, cut/copy/paste, and transform/nudge.
- [x] **Animation Tags & Frame Durations**: Named clip tags (`idle`, `walk`, `attack`) with per-frame timings exported to Aseprite `.ase` tags, Godot `SpriteFrames` (`.tres`), Phaser JSON, and Unity slices.
- [x] **Auto-Tile Sets (16-tile / 47-tile Blob)**: Generate full connected terrain tilesets from a single prompt.

### `v1.0.0` — Shipped (Cross-Platform CI & Packaging)
- [x] **GitHub Actions Release Pipeline**: Automated `cargo test` + prebuilt binaries for **Windows (`x86_64`)**, **macOS (`arm64` / `x86_64`)**, and **Linux (`x86_64`)**.
- [x] **Single-File Project Format (`.pp64`) & Batch CLI**: Portable project archives with embedded palette/layers/history and batch folder pixelation (`polypix64 pixelate ./raw/*.png --out-dir ./out`).

### `v1.1.0` — Shipped (Biome Tileset Sheets & Flat Terrain Auto-Tiling)
- [x] **Flat Ground Blend vs. Raised Ledge Auto-Tiling**: `FlatBlend` pixel-cluster terrain transitions without dark wall bevels, plus pre-quantization seamless blending & fixed `offset_blend`.
- [x] **Multi-Tile Biome Sheet Generator**: Single-workflow cohesive ground variants, 2-texture path auto-tile transitions, and scatter props with shared palette, batch progress/cancel (`POST /api/engine/cancel`), `polypix64 tileset --biome`, `make_biome_tileset` (20th MCP tool), `biome.json`, **Tiled `.tsx`**, and **Godot 4 `TileSet` `.tres`**.
- [x] **Interactive Multi-Brush Paint Grid**: Paint live ground, auto-tiled paths, and scatter props directly in the Studio `Tiles` tab.

### `v1.2.0` — Shipped (Wan 2.2 14B MoE Animation, Clip Frame Picker & Chroma Keying)
- [x] **Wan 2.2 I2V-A14B MoE 4-Step Pipeline & Multi-View Choreography**: Dual-stage High/Low `Q4_K_S` GGUF + `wan_2.1_vae` + LightX2V 4-step LoRAs + `Wan2-2-pixel-animate` LoRA with cyclic loop period locking (`21f`) and `style` / `view` (`side`, `top`, `iso`, `front`, `three_quarter`, `back`) choreography for character and destruction (`explode`, `shoot`, `fly`, `jump`, `walk`) animations.
- [x] **Interactive Post-Generation Clip Frame Picker**: Persists raw Wan clip frames (`raw_00..png`) per animated asset and adds `POST /api/assets/{aid}/repack` + `#clipPickerModal` in Studio to re-pick frames, change frame count (`4/6/8/12`), FPS, and loop/impact timing in ~200–300 ms without GPU re-generation.
- [x] **Chroma Greenscreen Auto-Backdrop & Hue-Band Keying**: Defaults Create to `chroma_auto` (`#00FF00` / `#FF00FF` contrasting backdrop), adds hue-band green/magenta shadow removal in `chroma_key`, spill suppression in `defringe_matte`, and a dark near-monochrome rubble guard in `strip_floor_line`.

---

## Support PolyPix64

PolyPix64 is free, local-first, and open source. If it saves you time on your game sprites or pixel-art workflow, consider supporting development:

- **[Buy Me a Coffee via SociaBuzz](https://sociabuzz.com/ilyassyaf/tribe)** — supports local & international payments.
