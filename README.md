# PolyPix64

> **9999-in-1 Local AI Pixel Cartridge** — A standalone Rust pixel-art studio, CLI, and 33-tool MCP server with a self-aware 1990s bootleg console aesthetic. Describe a whole game in one `game.yaml` and build its characters, sprites, tiles, VFX and SFX in one command, with sounds and effects bound to animation frames. Runs on local ComfyUI or Cloud BYOK backends.

[![Release v1.12.0](https://img.shields.io/badge/release-v1.12.0-ffd026?style=flat-square&labelColor=15141f)](https://github.com/ilyassyaf/polypix64/releases/latest)
[![Landing Page](https://img.shields.io/badge/site-GitHub%20Pages-38d958?style=flat-square&labelColor=15141f)](https://ilyassyaf.github.io/polypix64/)
[![Docs](https://img.shields.io/badge/docs-Guide-2980ff?style=flat-square&labelColor=15141f)](https://ilyassyaf.github.io/polypix64/guide.html)
[![Built with Rust](https://img.shields.io/badge/rust-axum%20%2B%20tokio-e62e3d?style=flat-square&labelColor=15141f)](https://github.com/ilyassyaf/polypix64)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-2980ff?style=flat-square&labelColor=15141f)](https://github.com/ilyassyaf/polypix64/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-38d958?style=flat-square&labelColor=15141f)](LICENSE)
[![Buy Me a Coffee](https://img.shields.io/badge/donate-Buy%20Me%20a%20Coffee-38d958?style=flat-square&labelColor=15141f)](https://sociabuzz.com/ilyassyaf/tribe)

**[Download `polypix64-v1.12.0-windows-x86_64.exe` from Releases](https://github.com/ilyassyaf/polypix64/releases/latest)** — single ~15 MB portable binary with the entire web Studio embedded (`rust-embed`), alongside prebuilt **macOS (`arm64` / `x86_64`)** and **Linux (`x86_64`)** `.tar.gz` archives. No Python runtime required unless you use Managed ComfyUI mode. Visit the **[PolyPix64 Landing Page](https://ilyassyaf.github.io/polypix64/)** for the full interactive gallery.

![Ember Keep: the knight's slash fires the slash VFX and the swing sound on its event frame](docs/screenshots/anim-ember-keep-scene.gif)

<sub>**Ember Keep**, the v1.11.0 showcase. The knight, golem, chest, brazier, potion, VFX and SFX come from one [`game.yaml`](docs/showcase/game.yaml) built locally on an RTX 4060 Laptop GPU. The side-view slash is a Wan 2.2 take of the same knight and the backdrop is a `--style scene` generation. [Watch it with sound](docs/media/ember-keep-scene.mp4).</sub>

---

## New in v1.11.0: build a whole game from one `game.yaml`

List every asset your game needs in one file, then build it with `polypix64 build` (or the `build_game` MCP tool, or **Build game** in the Studio). Unchanged entries are cached and seeds are stable, so a rebuild only regenerates what you edited. `game_index.json` ties VFX and SFX to animation frames for Phaser or Godot.

```yaml
game: { name: "Ember Keep", size: 96, colors: 32, era: 16bit, seed: 64 }
characters:
  - id: ember-knight
    prompt: "ember knight in dark steel armor with a glowing orange visor, red tattered cape and a flaming longsword"
    directions: 4
    events:
      attack: [{ frame: 3, vfx: slash, sfx: swing, tag: hitbox_on }]
      walk:   [{ frame: 1, sfx: step }, { frame: 5, sfx: step }]
sprites: [{ id: treasure-chest, prompt: "ornate iron-bound treasure chest overflowing with gold coins", style: prop, size: 64 }]
vfx:     [{ id: slash, effect: melee/sword-slash, frames: 10, palette: ["#2a0a05", "#c2410c", "#fb923c", "#fff7d6"] }]
sfx:     [{ id: swing, preset: swing }, { id: step, preset: footstep }]
```

The Studio now opens on the game: every entry sits in the left rail, and each type gets its own workspace. Characters play their animations with sound, and you click a frame to add, edit or drag its VFX, SFX and gameplay tags. Changing events never needs a rebuild. Full format: [docs/GAME_MANIFEST.md](docs/GAME_MANIFEST.md).

![Studio game workspace: ember-knight walk cycle with frame events](docs/screenshots/studio-game-workspace.png)

| Ember Knight Walk (`96px`, 8f Wan 2.2) | Ember Knight Slash (`96px`, 8f Wan 2.2) | Built Game Assets (anchors &amp; props) |
| :---: | :---: | :---: |
| ![Ember Knight walk cycle](docs/screenshots/anim-ember-knight-walk.gif) | ![Ember Knight flaming slash](docs/screenshots/anim-ember-knight-slash.gif) | ![Ember Keep knight, golem, chest, brazier and potion](docs/screenshots/sample-ember-keep-assets.png) |

| Headless VFX from the same build: `slash`, `fireball`, `heal`, `coin` |
| :---: |
| ![Slash, fireball, heal and coin VFX rendered headlessly](docs/screenshots/anim-vfx-row.gif) |

---

## Real GPU Output Gallery

Generated locally on an **NVIDIA GeForce RTX 4060 Laptop GPU (8 GB VRAM)** via **ComfyUI + Z-Image-Turbo + Wan 2.2 I2V-A14B MoE (`Q4_K_S` GGUF + LightX2V 4-step + `Wan2-2-pixel-animate` LoRA)** and cleaned with **BEN3 AI Background Eraser (Browser WebGPU ONNX)**:

| Iso Ranger Walk (`128px`, 8f SE) | Isometric Tavern (`128×128`) | Cyber Ramen Shop (`128×128`) | 2:1 Extruded Iso Block (`128×92`) |
| :---: | :---: | :---: | :---: |
| ![Isometric Ranger Walk Animation](docs/screenshots/anim-iso-hero-walk.gif) | ![Isometric Tavern](docs/screenshots/sample-iso-tavern.png) | ![Isometric Cyber Ramen Shop](docs/screenshots/sample-iso-cyber-shop.png) | ![2:1 Extruded Iso Block](docs/screenshots/sample-iso-tileset.png) |

| Isometric 4-Dir 360° Turntable (`SE / SW / NW / NE`, `128×128`) |
| :---: |
| ![Isometric 4-Direction Turnaround](docs/screenshots/sample-iso-turnaround.png) |

| Isometric Building 360° Turntable (4 Corners via `+ Continue Spin`, `128×128`) |
| :---: |
| ![Isometric Building Turnaround](docs/screenshots/sample-iso-building-turnaround.png) |

| Spellblade Walk (`128px`, 8f) | Spellblade Slash (`128px`, 8f) | Alchemist Cast (`128px`, 8f) | Knight Loop-Lock (`128px`, 8f) |
| :---: | :---: | :---: | :---: |
| ![Spellblade Walk Animation](docs/screenshots/anim-hero-walk.gif) | ![Spellblade Slash Animation](docs/screenshots/anim-hero-attack.gif) | ![Alchemist Cast Animation](docs/screenshots/anim-alchemist-cast.gif) | ![Knight Loop-Lock Animation](docs/screenshots/anim-knight-looplock.gif) |

| Spellblade (`128×128`) | Witch Alchemist (`128×128`) | Dieselpunk Mech (`128×128`) | Seamless Tile (`64×64`, 3×3) |
| :---: | :---: | :---: | :---: |
| ![Spellblade Sprite](docs/screenshots/sample-spellblade.png) | ![Alchemist Sprite](docs/screenshots/sample-alchemist.png) | ![Dieselpunk Mech Sprite](docs/screenshots/sample-mecha-boss.png) | ![Mossy Rune Stone Tile](docs/screenshots/sample-tile-64.png) |

| 4-Direction RPG Turnaround (`128×128` per dir) |
| :---: |
| ![4-Direction Turnaround](docs/screenshots/sample-turnaround-4dir.png) |

| BEN3 AI Background Eraser (`1024px` Raw → WebGPU Alpha Matte → `128px` Cutout) |
| :---: |
| ![BEN3 Before and After](docs/screenshots/sample-ben3-before-after.png) |

---

## Studio Highlights

| VFX Workspace (`game.yaml` entry, frame strip) | SFX Workspace (shape, try variations, save to `game.yaml`) |
| :---: | :---: |
| ![VFX workspace with the slash effect](docs/screenshots/studio-vfx-workspace.png) | ![SFX workspace with the swing sound](docs/screenshots/studio-sfx-workspace.png) |

| ⚡ Pixel Lab (Zero-GPU Key, Matte Brush & Δ Diff) | ✨ Zero-GPU Procedural VFX Studio (`v1.8.0`) |
| :---: | :---: |
| ![Pixel Lab Inspector](docs/screenshots/pixel-lab.png) | ![Zero-GPU Procedural VFX Studio](docs/screenshots/studio-vfx.png) |

| 🎮 Live Playtest Stage (Hitbox / Pivot & Action Buttons) | Interactive Clip Frame Picker (`POST /api/assets/{id}/repack`) |
| :---: | :---: |
| ![Playtest Stage](docs/screenshots/playtest-stage.png) | ![Clip Frame Picker Modal](docs/screenshots/clip-picker.png) |

| Cartridge Setup Wizard | Tabbed Settings Modal |
| :---: | :---: |
| ![Cartridge Setup Wizard](docs/screenshots/wizard-setup.png) | ![Settings Modal](docs/screenshots/settings-modal.png) |

---

## Features

### AI Generation & Wan 2.2 Video Animation
- **Prompted Sprite Generation**: 12 sprite styles, 10 retro eras, shading/lighting/view controls (`side`, `front`, `three_quarter`, `top`, `back`, `iso`) + 8-direction compass **Facing** (`N`, `NE`, `E`, `SE`, `S`, `SW`, `W`, `NW`), arbitrary `W×H` resolutions up to `1024×1024`, **Original (AI)** passthrough mode, 1–4 batch variants, editable prompt templates/presets, and `raw prompt` bypass.
- **Wan 2.2 I2V-A14B MoE 4-Step Video Animation**: Default dual-stage High/Low `Q4_K_S` GGUF + `wan_2.1_vae` + LightX2V 4-step distilled LoRAs + `Wan2-2-pixel-animate` LoRA with **First+Last Frame Loop Lock** (`WanFirstLastFrameToVideo`), cyclic loop period locking (`21f`), stepped pixel-grid cadence, **1-click `✨ Enhance` motion prompt expansion**, 1–4 multi-take batch animation, and full custom video model / ComfyUI Video Workflow JSON support in **Settings → Models & Defaults**.
- **360° Wan 2.2 Turntable Orbit & Interactive Direction Frame Picker (`v1.7.1`)**: Rotate characters, creatures, buildings (`49f`), vehicles, props, or items 360° clockwise (`mode: "video_360"`) preserving asymmetric weapons and true rear views, then pick/nudge each direction (`S/SE/E/NE/N/NW/W/SW` or `SE/SW/NW/NE`) inside **`🧭 Pick Dirs`** or chain passes with **`+ Continue Spin`** (`POST /api/assets/{id}/continue-spin`).
- **Zero-GPU Procedural VFX Studio (`v1.8.0`, MIT `pixelfx`)**: Instant 60fps browser-rendered particle & shader VFX with 24 curated starter effects across 14 categories (fire, explosions, melee slashes, impacts, ice, lightning, water, arcane, holy, shadow, status, pickups, weather, nature), drag-to-offset sprite overlay, **Match Sprite** palette extraction, non-destructive **`VFX Back` / `VFX Front` layer compositing**, Vault saving, and an interactive **JS VFX Code Editor + Linter** (`data/vfx/`). The same effects render **headlessly** from the CLI and MCP (`polypix64 vfx render`, `render_vfx`) through an embedded QuickJS engine, producing a sprite sheet, Phaser atlas JSON, and animated WebP and GIF previews with no browser or GPU.
- **Zero-GPU Procedural SFX**: Seeded retro sound synth (square/saw/triangle/sine/noise, pitch slide, vibrato, arpeggio, duty sweep, punchy envelope, low/high-pass, bit-crush) with 20 presets (coin, jump, hit, crit, explosion, laser, fireball, freeze, zap, heal, UI blips, ...). Describe a sound in words (`"deep 8-bit explosion"`) or pick a preset, get 1–16 variants as 16-bit WAV plus a params `.json` to reproduce or tweak it (`polypix64 sfx gen`, `generate_sfx`, `POST /api/sfx/generate`).
- **Game Asset Manifest (`game.yaml`, `v1.11.0`)**: List a whole game's characters, sprites, tilesets, VFX and SFX in one file and build them with `polypix64 build` (or MCP `build_game`). Unchanged entries are cached, seeds are stable, and `game_index.json` binds VFX and SFX to animation frames (e.g. attack frame 3 plays slash + swing sound) for Phaser or Godot. See [docs/GAME_MANIFEST.md](docs/GAME_MANIFEST.md) and the [Ember Keep example](docs/showcase/game.yaml).
- **Asset-First Studio Workspace (`v1.11.0`)**: The Studio opens on your `game.yaml` with a searchable rail of characters, sprites, tiles, VFX and SFX and a **Build game** button. Each type has its own workspace: characters play animations with sound and VFX, sprites and tiles preview on checker/dark/light backdrops, VFX and SFX rebuild in place, and frame events are edited directly on the frame strip.
- **Krea 2 Turbo Image Profile (optional)**: A second image model next to Z-Image-Turbo: `krea2_turbo-Q4_K_S.gguf` (fits an 8 GB GPU with partial offload) + Qwen3-VL-4B text encoder + Qwen-Image VAE + the `e-n-v-y` Krea 2 pixel-art LoRA (`k2-pixel64` / `k2-pixel32`), all optional downloads in Settings → Models. Pick it per request (`image_model: "krea2"` in the Studio, REST, MCP `generate_sprite` / `make_tileset`, or `--image-model krea2`), set it as the main `workflow_profile`, or route asset kinds to it with **Settings → Krea 2 → Use Krea for** (`krea_kinds`, e.g. `tile,prop,item`) while characters stay on Z-Image. Its settings (`krea_*`) are separate, so switching never overwrites the Z-Image ones. Krea 2 weights and LoRAs are under the [Krea 2 Community License](https://krea.ai/krea-2-licensing) (free commercial use under US$1M annual revenue).
- **Key-Pose Attack Animation (Skeleton + Fun ControlNet)**: Attack, cast and hurt animations come from authored key poses (windup → contact → follow-through → recover) on a small 3D stick rig, projected for `side` or `front` views and rendered as an OpenPose skeleton strip. The skeletons drive the **Z-Image-Turbo Fun ControlNet Union** (`models/model_patches/`, optional download in Settings → Models), so the model draws those exact poses in one pass, and per-key **holds** become frame durations for snappy timing. Templates: `slash`, `thrust`, `overhead`, `cast`, `hurt` (`GET /api/pose-templates`). Character packs use it with `attack_mode: "keyposes"` (the default is now `"video"`: Wan 2.2 from the anchor with a short timed-steps slash prompt, which kept the character's look best in GPU tests; both fall back to the layout sheet on error); `animate_sprite` / `polypix64 animate` take `pose_template` and `keypose_mode` (`strip` or `per_pose`); the pose guide is saved as `pose_guide.png` next to each result. Each key's prompt says where the weapon is, since the skeleton has no weapon limb. Wan keeps a chibi body upright from a standing anchor, so the packer deepens a shallow crouch and leans and bounces an upright run; a posed still from the same rig is opt-in (`pose_start: "crouch" | "run"`, `--pose-start`).
- **One-Prompt Full Character Pack, Neutral Anchor & Pixel/Layout Guides (`v1.9.0`)**: Generate a clean **Neutral Anchor** (`neutral_pose` + B&W `grid_guide` to eliminate mixels), optional `4/8-dir` turnaround (`flip_east`), and hybrid **Idle / Walk / Attack** animations (`layout_guide` cell templates for sheets + clean-anchor Wan 2.2 / Seedance video for walks), bundled with `index.json` + `character_pack.zip` (`POST /api/character-pack`, `generate_character_pack`, `polypix64 character-pack`).
- **Turnaround-Seeded 4-Dir / 8-Dir Packs & 1-Pass Grid Mode**: Generate consistent 4- or 8-direction packs in a single `2×2` / `4×2` Wan 2.2 pass (`grid_mode: true`) or Per-Dir HD (`--per-dir`) onto a shared locked palette with auto-populated timeline tags.
- **Directional pack sources:** With **animate current turnaround timeline** checked, edited timeline pixels take precedence over the raw asset. `POST /api/animate-pack` requires matching `turnaround_labels` alongside `turnaround_frames_b64`: `south,east,north,west` (also `front,right,back,left`), `south,south_east,east,north_east,north,north_west,west,south_west`, or isometric `south_east,south_west,north_west,north_east`. Incompatible timelines are rejected, not regenerated.
- Grid clips, individual direction clips or sheets, and their selected samples are saved for CPU reprocessing. `frames` on a pack reprocess means **frames per direction**. Legacy packs without temporal sources can still be opened and exported; their reprocess API accepts only `size`, `fps` and `label` on the saved frames. Continue Spin adds raw poses to a new version without applying new picks. **Auto Even (first turn)** is explicit; earlier versions keep their own available poses.
- **Character Turnarounds & Masked Edit**: Reference-locked 4-direction and 8-direction RPG character turnarounds, plus in-place masked img2img editing (`blend new colours` option) from brush masks or selections.

### ⚡ Pixel Lab (Zero-GPU Post-Processing), Playtest & Clip Picker
- **⚡ Pixel Lab, BEN3 AI Background Eraser & Interactive Chroma Key Retry**: Dedicated zero-GPU right-panel inspector to tune size, palette, dither, outline, **Anti-Boil Pixel Lock** (with live **`Δ Shimmer Diff`** pixel overlay), **AI (BEN3) Background Eraser** (browser WebGPU/WASM `geek-at/BEN3-ONNX` + optional ComfyUI `RMBG`/`BEN3` fallback with cached `ai_mask.png`), **Custom Key Color + `🧪 Pick` raw eyedropper + `✂ Retry BG`**, and **Raw Matte Brush** (`🟢 Keep` / `🔴 Erase` strokes painted directly on the raw AI output).
- **🎮 Live Playtest Stage**: Test your sprite's `WASD`/Arrow movement (4/8-dir tag auto-switching or horizontal flip), custom Action Buttons (`Attack`, `Jump`, `Cast`, `Hurt`, `Death` hold+respawn), Tileset floors, and **Hitbox / Pivot** bounding-box + foot-crosshair visualizer.
- **Interactive Clip Frame Picker**: Raw Wan 2.2 clip frames (`raw_00..png`) are persisted per animated asset so you can open **Clip (`N/M`)** in the timeline and change frame count (`4`, `6`, `8`, `12`, or custom frame picks), FPS, and loop/impact timing in ~200–300 ms without re-running GPU generation.
- **Custom Wan 2.2 LoRA Prep Kit**: Export curated animation clips + captions with [`scripts/prepare_lora_dataset.py`](scripts/prepare_lora_dataset.py) and follow [`docs/LORA_TRAINING.md`](docs/LORA_TRAINING.md) to train your own pixel-art motion LoRA.

### Pro Pixel-Art Editor & Animation Timeline
- **Full Pixel Toolset**: Pencil, eraser, flood fill, colour replace, shade/darken-lighten, line/rectangle/ellipse (outline & filled), horizontal/vertical/quad symmetry guides, flip/rotate/nudge, and right-click erase/eyedropper/context menus.
- **Selection & Masking**: Marquee, magic wand, and freehand lasso selection with Cut/Copy/Paste (`Ctrl+X/C/V`), arrow nudge, and **Selection → Edit Mask**.
- **Multi-Layer Timeline**: Layer opacity/visibility/reordering/merge-down, named animation tags (`idle`, `walk`, `attack`), per-frame `duration_ms`, dual onion skinning, ping-pong playback, customizable hotkeys (`Settings → Hotkeys & Input`), and 5 retro console themes (**PolyPix 64**, **Fami Light**, **9999-in-1 Brick**, **Aseprite Slate**, **Pocket Boy**).

### Isometric 2:1 Tilesets, Auto-Tiling & Biome Sheets
- **True 2:1 Isometric Diamond Tiles & Extruded Blocks**: Project seamless terrain onto pixel-crisp `W × (W/2)` diamond tiles with optional extruded left/right cliff faces (`thickness` `0–32px`), `5×5` staggered preview, and 1-click **Tiled `.tsx`** (`orientation="isometric"`) + **Godot 4 `.tres`** (`tile_shape = 1`) exports (`POST /api/tiles/isometric`, `polypix64 tileset --iso --thickness 28`, `make_isometric_tile`).
- **Isometric 4-Direction Diagonal Turnarounds**: Generate reference-locked `SE / SW / NW / NE` diagonal turnarounds and directional animation packs (`iso_diagonals: true`).
- **16-Tile & 47-Tile Blob Auto-Tiles**: Generate connected terrain tilesets from a prompt or the active canvas with **Flat Ground Blend** (organic pixel-cluster transitions without dark bevels) or **Raised Ledge / Wall** styling, plus pre-quantization seamless blending (`offset_blend`).
- **Multi-Tile Biome Sheet Generator**: Generate cohesive ground variants, 2-texture path auto-tile transitions, and transparent scatter props on a locked palette (`POST /api/tiles/biome`, `polypix64 tileset --biome`, `make_biome_tileset`), and test live on the interactive **9×7 Multi-Brush Paint Grid** (`Path (Auto)`, `Ground`, `Prop`).

### Precision Pixel Pipeline & Chroma Keying
- **Chroma Greenscreen & Hue-Band Keying**: Create defaults to `chroma_auto` (`#00FF00` / `#FF00FF` contrasting backdrop) paired with `smart` / `flood` / `global` chroma-keying, hue-band green/magenta shadow removal, edge spill suppression, and enclosed-pocket cleanup.
- **Quantization, Dithering & Grids**: Perceptual Oklab & RGB k-means++ quantization, Bayer 2×2/4×4/8×8 + Floyd-Steinberg + Atkinson dithering, autocorrelation grid snapping, 5 outline modes (`dark`, `selective`, `custom`, `inline`, `none`), and 25+ built-in palettes + `.gpl`/`.hex` import/export.

### Game-Engine & Project Exports
- **Gallery history:** Studio, CLI and MCP use the same per-asset revision check. If a second editor changes the asset, reopen it before retrying; a conflict does not discard the saved revision. Before upgrading an existing gallery, stop older writers and back up its data. See [gallery revisions and recovery](docs/ASSET_REVISIONS.md).
- **Save and recovery**: Save reports the browser and server copies separately. If both fail, keep the editor open, choose **Download recovery JSON (offline)**, and reopen that file with **Open → Import**. No server is needed for that recovery path. Large Save and `.pp64` export requests use gzip where supported (32 MiB wire limit, 64 MiB decoded); above those limits use the recovery download.
- **Undo belongs to the open document.** New `.pp64` files can carry the most recent eight undo snapshots within an 8 MiB aggregate budget. Older files still load their pixels and history log; missing undo snapshots cannot be reconstructed. Imported documents do not inherit the last gallery asset's raw source.
- **Portable `.pp64` projects** store lossless per-layer PNGs, palette, animation tags, frame timing, and history. Export and Open share a **64 MiB archive-file limit** (including the preview and Undo); only the Open endpoint allows another **64 KiB** for multipart framing and other form fields. The 32 MiB request limit on other endpoints is unchanged.
  - The canvas can be up to 2048×2048, with at most 4096 layers across all frames and 48 MiB of active RGBA pixels in total. Inside the ZIP, `manifest.json` is limited to 2 MiB and the directory to 4099 members. Referenced layer PNGs are limited to 20 MiB each and 64 MiB combined before image decoding. Files outside these budgets are rejected, not truncated. If an export is too large, use the offline recovery JSON above.
- Shareable `.json` settings profiles omit cloud API keys.
- **Engine-Ready Exports & Live Project Sync**: Binary Aseprite (`.ase` with `0x2018` Tags chunk), **Godot 4** `SpriteFrames` & `TileSet` `.tres` (`terrains_peering_bit/*`), **RPG Maker MV/MZ (48px) & VX Ace (32px)** `$character.png` (`3×4` grids), **Tiled** `.tsx` (`<wangsets>`), Phaser JSON, Unity Slices, animated GIF, lossless animated WebP, APNG, `.zip` game bundles, and **1-click Live Game-Engine Folder Sync** (`sync_dir`, CLI `--sync-dir`).

### Flexible Engine Backends
- **Local ComfyUI**: Connect to any **External** ComfyUI URL (`http://127.0.0.1:8188`) or let PolyPix64 launch a **Managed** local ComfyUI folder with live WebSocket step progress, batch cancel, and a built-in resumable HuggingFace model downloader in the **Cartridge Setup Wizard**.
- **Cloud APIs (BYOK) & Offline Demo Chip**: Run against **Seedance**, **Kling**, **Wan Cloud**, **fal.ai**, **Replicate**, or custom OpenAI/HTTP endpoints, or run 100% offline with the built-in **9999-in-1 Demo Chip** (`--mock`).

---

## Quick Start

### Option A: Prebuilt Portable Binary (Windows x86_64)

1. Download `polypix64-v1.12.0-windows-x86_64.exe` (or the macOS/Linux `.tar.gz` archive) from [Releases](https://github.com/ilyassyaf/polypix64/releases/latest).
2. Run it (double-click or from PowerShell):

```powershell
# Start Studio on http://127.0.0.1:8000 (opens browser automatically)
.\polypix64-v1.12.0-windows-x86_64.exe serve

# Or try offline without ComfyUI (9999-in-1 Demo Chip):
.\polypix64-v1.12.0-windows-x86_64.exe serve --mock
```

### Option B: Build from Source

```powershell
git clone https://github.com/ilyassyaf/polypix64.git
cd polypix64

cargo test
# Optional: exercise a real >32 MiB archive and print the RGBA readback hash.
cargo test --locked grain_archive_over_32_mib_reopens_unchanged -- --ignored --nocapture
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
polypix64 tileset "lava rock floor" --size 32 --image-model krea2 -o lava_krea.png
polypix64 tileset "emerald meadow grass" --iso --size 128 --thickness 28 -o iso_grass.png
polypix64 tileset "mossy stone" --biome --size 32 -o biome.png
polypix64 pixelate ./raw/*.png --out-dir ./out --size 48 --palette pico8 --dither-method floyd
polypix64 repalette sprite.png --palette gameboy -o gb.png
polypix64 export frame_00.png frame_01.png --format ase --fps 10 -o hero.ase
polypix64 character-pack "arcane ranger" --attack-prompt "fires emerald arrow" --dirs 4 --flip-east -o ranger_pack.zip
polypix64 animate "ember knight with a flame sword" --pose-template slash --view side -o knight_slash.gif   # --keypose-mode per_pose
polypix64 vfx list | save <id> --file <path> | delete <id>
polypix64 vfx render impacts/hit-spark --frames 12 --palette "#102040,#3080ff,#e0f0ff" -o fx/hit.png
polypix64 build --init && polypix64 build game.yaml   # --check | --only hero,swing | --force | --mock
polypix64 sfx presets | list
polypix64 sfx gen "deep 8-bit explosion" --variants 3 --seed 7 -o sfx/boom.wav
polypix64 palettes | styles | models | settings | gallery | health
polypix64 mcp [--mock]
```

---

## MCP Server (33 Tools + `polypix64://guide` + `skills/polypix64`)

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

Exposed tools: `generate_sprite`, `make_tileset`, `make_isometric_tile`, `generate_autotile`, `make_biome_tileset`, `animate_sprite`, `generate_turnaround`, `animate_with_video`, `animate_directional_pack`, `generate_character_pack`, `enhance_motion`, `reprocess_asset`, `edit_sprite`, `pixelate_image`, `recolour`, `export_asset`, `save_palette`, `list_palettes`, `list_presets`, `list_models`, `get_settings`, `update_settings`, `recent_work`, `engine_status`, `list_styles`, `list_vfx_scripts`, `get_vfx_script`, `save_vfx_script`, `delete_vfx_script`, `render_vfx`, `build_game`, `list_sfx_presets`, `generate_sfx`, plus resource `polypix64://guide` and ready-to-install agent skill [`skills/polypix64/SKILL.md`](skills/polypix64/SKILL.md).

---

## Project Layout

```text
src/
  main.rs        clap CLI entrypoint & subcommands
  config.rs      polypix64.json persistence & External/Managed/Cloud/Mock modes
  comfy.rs       ComfyUI /system_stats, /object_info, process manager & WS runner
  cloud.rs       BYOK Cloud API client (Seedance, Kling, Wan, fal, Replicate, HTTP)
  downloader.rs  Resumable HuggingFace model downloader
  meta.rs        Studio metadata payload builder
  palettes.rs    25 built-in palettes + custom palettes.json + .gpl/.hex
  prompt.rs      Sprite, sheet, tile, turnaround, video & chroma prompt builders
  pipeline.rs    Hue-band chroma key, grid snap, Oklab quantization, dithering, outlines, GIF
  autotile.rs    16-tile & 47-tile Blob auto-tile synthesis (FlatBlend & RaisedLedge)
  exporters.rs   Sheet packer, Atlas JSON, Godot .tres, Tiled .tsx, WebP, APNG, .ase, ZIP
  pp64.rs        Single-file .pp64 project archive encoder/decoder
  mock.rs        Offline 9999-in-1 procedural demo chip provider
  studio.rs      Shared Studio service, video repack & asset storage
  sfx.rs         Zero-GPU procedural SFX synth, presets, prompt matching & WAV export
  vfx.rs         Built-in pixelfx catalog, JS meta extractor & custom script CRUD
  vfx_render.rs  Headless pixelfx rendering via embedded QuickJS, outputs sheet + atlas + GIF
  server.rs      Axum REST API + embedded web/ static assets
  manifest.rs    game.yaml manifest: cached whole-game builds + game_index.json with frame events
  mcp.rs         Line-delimited JSON-RPC 2.0 MCP stdio server (33 tools)
web/             Retro 90s Studio UI (vanilla ES modules + HTML5 Canvas + ben3.js WebGPU ONNX)
skills/          Official agent skill (skills/polypix64/SKILL.md + Phaser/Godot loaders)
docs/            GitHub Pages landing page (index.html), progress log & screenshots
Cargo.toml       Rust crate manifest
```

---

## Support PolyPix64

PolyPix64 is free, local-first, and open source. If it saves you time on your game sprites or pixel-art workflow, consider supporting development:

- **[Buy Me a Coffee via SociaBuzz](https://sociabuzz.com/ilyassyaf/tribe)** — supports local & international payments.

---

## License

PolyPix64 is licensed under the [MIT License](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party open-source attributions (`pixelfx`, QuickJS).
