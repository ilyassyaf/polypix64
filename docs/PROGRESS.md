# PolyPix64 (formerly Pixart Engine) — Overhaul & Rebrand Progress

Tracking the phased improvements across engine configuration, art-direction variety, pixel pipeline, Studio UI/editor, advanced exporters, and CLI/MCP parity.

Legend: `[ ]` Pending · `[/]` In Progress · `[x]` Done

---

## Phase 1: Bug Fixes, Runtime Settings, Expanded Prompts/Palettes & Pixel Pipeline
- [x] **1.1 Housekeeping & Bug Fixes**
  - [x] Remove stray `.tmp_edit_check.py`
  - [x] Fix duplicate colour in NES palette (`app/palettes.py`)
  - [x] Fix `motion` / `motion_prompt` overwrite in `animate_video` (`app/studio.py`)
  - [x] Vectorize `majority_filter` with NumPy (`app/pipeline.py`)
- [x] **1.2 Runtime Settings & Model Discovery**
  - [x] Persistent `DATA / "settings.json"` (`get_settings`, `update_settings`, `reset_settings`) in `app/config.py`
  - [x] `discover_models()`, `SAMPLERS`, `SCHEDULERS`, negative prompt, batch generation, `interrupt()`, `queue_status()` in `app/providers/local.py`
  - [x] Mock provider parity (`generate_batch`, `discover_models`, `interrupt`, `queue_status`) in `app/providers/mock.py`
- [x] **1.3 Expanded Palettes & Custom Palette Manager**
  - [x] Add categories + 14 built-in palettes (`db16`, `db32`, `slso8`, `nyx8`, `oil6`, `famicube`, `c64`, `ega16`, `apollo`, `zughy32`, `resurrect64`, `pastel16`, `cyberpunk16`, `dungeon16`) in `app/palettes.py`
  - [x] Custom palette CRUD + `.gpl` / `.hex` import/export (`DATA / "palettes.json"`)
- [x] **1.4 Expanded Prompt & Art Direction System**
  - [x] New styles (`weapon`, `effect`, `building`, `vehicle`), `ERAS`, `SHADINGS`, `LIGHTINGS`, `FACINGS`, `MOTION_PRESETS`, `NEGATIVE_PRESETS`, prompt override in `app/prompt.py`
- [x] **1.5 Upgraded Pixel Pipeline**
  - [x] Perceptual Oklab quantization (`color_space="oklab"`)
  - [x] Dither methods (`bayer2`, `bayer4`, `bayer8`, `floyd`, `atkinson`) + `dither_strength`
  - [x] Outline modes (`none`, `dark`, `custom`, `selective`, `inline`) + 8-way corners
  - [x] Keying (`flood`/`global`, `erode_px`), `enforce_symmetry`, `snap_to_grid` (`average`/`dominant`/`center`), `fit_canvas` anchors, `offset_blend` / `none` tiles, `brick` preview
- [x] **1.6 Studio Service & REST API Expansion**
  - [x] `Studio` methods updated for all options + non-square aspect + `count` batch variants
  - [x] New API endpoints (`/api/settings`, `/api/models`, `/api/engine/interrupt`, `/api/engine/queue`, `/api/prompt/preview`, `/api/palettes/*`)

## Phase 2: Studio UI Overhaul, Settings Modal, Editor Tools & Gallery Upgrades
- [x] **2.1 Editor & State Core Upgrades**
  - [x] Fix Line tool (`web/js/editor.js`)
  - [x] Filled shapes, symmetry drawing + guides, Color Replace, Shade tool, Mask erase/rect, Before/After compare, dual onion skin
  - [x] Chunked base64 project export, multi-layer resize, flip/rotate/nudge, layer reorder/merge/opacity (`web/js/state.js`)
- [x] **2.2 Studio UI, Settings Modal & Gallery**
  - [x] API client extensions (`web/js/api.js`)
  - [x] Topbar New/Resize Canvas, Open Project, Settings modals (`web/index.html`, `web/js/app.js`, `web/css/app.css`)
  - [x] Expanded Generate, Animate, Edit, Tiles, Pixelate tabs + Variant strip + Cancel button + Prompt preview
  - [x] Center toolbar, Right panel Palette/Layer controls, Timeline Move/Ping-Pong
  - [x] Gallery filter, search, delete, and Remix
  - [x] Pixel-themed Studio UI (`web/css/app.css`, `web/index.html`, `web/js/app.js`: zero border-radius, hardware bevels, stepped shadows, `Pixelify Sans`/`Press Start 2P`, 3 pixel themes: Pixel Dark, Aseprite Slate, Game Boy)

## Phase 3: Advanced Exports, CLI & MCP Parity, Full Tests & Docs
- [x] **3.1 Advanced Exporters**
  - [x] `app/exporters.py`: `pack_sheet`, `atlas_json`, `make_webp`, `make_apng`, `make_aseprite`, `make_zip_bundle`
  - [x] Wire into `Studio.export_animation`, `POST /api/export`, and Studio Export modal
- [x] **3.2 CLI Parity** (`cli.py`)
- [x] **3.3 MCP Server Parity** (`mcp_server/server.py`)
- [x] **3.4 Comprehensive Tests & Final Documentation**
  - [x] Expanded `tests/test_pipeline.py`, `tests/test_api.py`, new `tests/test_exporters_and_cli.py`
  - [x] Updated `README.md`

---

## Verification Log
- **Phase 1**: `.venv\Scripts\python.exe -m pytest tests -q` -> **34 passed in 81.29s** (all existing API + pipeline tests green with new settings, Oklab, vectorized `majority_filter`, and expanded API).
- **Phase 2**: `node --check web/js/*.js` -> **JS syntax OK**; FastAPI `TestClient` smoke (`GET /`, `/api/config`, `/api/settings`, `/api/models`) -> **UI+API smoke OK**.
- **Phase 3 (Final)**:
  - `.venv\Scripts\python.exe -m pytest tests -q` -> **46 passed in 89.43s**
  - `PIXART_PROVIDER=mock .venv\Scripts\python.exe tests\test_mcp_client.py` -> **MCP OK** (17 tools listed & tested)
  - `node --check web/js/*.js` -> **JS syntax OK**
- **Phase 2 Pixel Theme**: `node --check web/js/*.js` -> **JS syntax OK**; `pytest tests\test_api.py -k "test_index_served or test_config" -q` -> **2 passed**; `GET /web/css/app.css` & `GET /` -> **Pixel UI CSS+HTML verified**.
- **End-to-End Testing Skill ([SKILL.md](file:///e:/Pixart%20Engine/.agents/skills/pixart-e2e-testing/SKILL.md), [run_e2e.py](file:///e:/Pixart%20Engine/.agents/skills/pixart-e2e-testing/scripts/run_e2e.py))**:
  - **Stage 1 (Automated)**: JS syntax **PASS** (0.2s), Pytest suite **PASS** (46 passed in 76.72s), Live HTTP server E2E **PASS** (16.7s), CLI subcommands E2E **PASS** (10.3s), MCP stdio client E2E **PASS** (8.3s).
  - **Stage 2 (Live Browser Studio UI at `http://127.0.0.1:8099`)**: Initial load & `mock engine` **PASS**, Theme switching (`aseprite`, `gameboy`, `pixel-dark`) **PASS**, 2-variant generation + variant switching **PASS**, Line tool + Symmetry drawing **PASS**, Settings / Canvas Size / Export / Gallery modals & Remix **PASS**; **0 console errors**, **0 failed network requests**.
- **Responsive Layout Fix (`862×698` & `1400×900`)**:
  - `node --check web/js/*.js` -> **JS syntax OK**
  - Live Browser audit (`http://127.0.0.1:8099`): **0 topbar overlaps**, **0 region overlaps**, `#tools.bottom <= .timeline.top`, single-line `<select>` heights (`28–32px`), `#btnCanvas` clickable without occlusion, `#btnToggleRight` / `#btnCloseRight` slide-over drawer verified, **0 console errors**, **0 failed requests**.
- **5-Tab Functional Browser E2E (`http://127.0.0.1:8099`, `1400×900`, `PIXART_PROVIDER=mock`)**:
  - **Generate** (`64×64`, `count=2`, `selective`, `bayer4`), **Edit** (masked `33 px` img2img + Before/After toggle), **Animate** (`Walk` preset, `4` frames @ `32×32`, playback toggle; added `48` option to `#animSize`), **Tiles** (`32×32`, `offset_blend`, `brick` preview, `seam 0`), and **Pixelate** (`sample_art.png` -> `48×65`, `pico8`, `floyd`, `dark` outline, `remove_bg`) all verified with **0 console errors** and **0 failed requests**.
- **Live Real-Model GPU E2E (`PIXART_PROVIDER=local`, `NVIDIA GeForce RTX 4060 Laptop GPU`, Z-Image-Turbo fp8 + Pixel Art LoRA)**:
  - **Generate** (`67.9s` cold, `64×64`, `grid 6×6` `reliable=True`), **Edit** (`34.5s`, `64×64`), **Animate** (`39.5s`, `6` frames `384×64`), **Tiles** (`29.5s`, `32×32`, `seam 3.12 -> 0.0`), **Pixelate** (`1.2s`, `48×52` PICO-8) — all **PASS**.
  - Live Browser UI check (`http://127.0.0.1:8099`): `#engineText` showed `cuda:0 RTX 4060 Laptop GPU : cudaMallocAsync`, all 5 real thumbnails loaded in `#history`, `#animSize` `48` option verified, **0 console errors**, **0 failed requests**.
- **Core Real-Model Quality Fixes & Live GPU E2E v2**:
  - `app/pipeline.py`, `app/prompt.py`, `app/studio.py`, `app/api.py`, `web/index.html`, `web/js/app.js`: added `chroma_key(..., mode="smart")` (`remove_enclosed_bg` + full-perimeter seeding), rewritten `frames_from_sheet` (outer-margin ignoring, 2-row detection, valley splitting), `pixelate` outline-after-despeckle + margin, stronger sheet/tile/edit prompts, and `#genKeyMode` UI control.
  - `pytest tests\test_pipeline.py -q`: **24 passed** (including 3 new regression tests); `node --check web/js/*.js`: **JS syntax OK**.
  - Live GPU E2E v2 (`RTX 4060 Laptop GPU`): Generate (`66.3s`, white pocket removed, orb glow preserved), Edit (`43.2s`), Animate (`35.3s`, 6 frames inside bounds), Tiles (`30.1s`, `seam 3.8 -> 0.0`), Pixelate (`1.8s`, `48×52` PICO-8) — all **PASS**.
- **PolyPix64 Rebrand (1990s 9999-in-1 Bootleg Cartridge Theme)**:
  - Rebranded backend (`app/config.py` with `POLYPIX_*` + legacy `PIXART_*` fallback, `app/main.py`, `app/exporters.py`, `app/providers/local.py`), CLI (`prog="polypix64"`), MCP (`polypix64`, `polypix64://guide`), `.env.example`, `run.py`, `setup_local.py`, `web/favicon.svg`, `web/index.html`, `web/css/app.css` (`polypix64` + `brick9999` themes + 4-colour topbar stripe), `web/js/app.js`, `web/js/state.js`, `tests/test_api.py`, `run_e2e.py`, and `README.md`.
  - `node --check web/js/*.js`: **JS syntax OK**; `pytest tests -q`: **49 passed in 73.61s**; `POLYPIX_PROVIDER=mock .venv\Scripts\python.exe tests\test_mcp_client.py`: **MCP OK** (`server: polypix64`).
  - Live Browser Studio UI (`http://127.0.0.1:8099`, `1400×900` & `862×698`): `PolyPix64` header + `9999-IN-1` badge, `9999-in-1 demo chip` status, `polypix64` / `brick9999` theme switching, mock generation, zero overlaps, **0 console errors**, **0 failed requests**.

---

## Rust Standalone Binary & Decoupled ComfyUI Rewrite
- [x] **Rust Phase 1 — Decoupled Config, ComfyUI Client, Axum Core & Wizard/Settings UI**
  - Installed `rustc 1.100.1` / `cargo 1.100.1` on `E:\` (`RUSTUP_HOME=E:\.rustup`, `CARGO_HOME=E:\.cargo`).
  - Added [Cargo.toml](file:///e:/Pixart%20Engine/Cargo.toml), [src/config.rs](file:///e:/Pixart%20Engine/src/config.rs) (`polypix64.json`, `external` / `managed` / `mock` modes, `POLYPIX_*` / `PIXART_*` fallback), [src/comfy.rs](file:///e:/Pixart%20Engine/src/comfy.rs) (`/system_stats`, `/object_info` model & node probing, managed process lifecycle, WebSocket runner), [src/meta.rs](file:///e:/Pixart%20Engine/src/meta.rs), [src/server.rs](file:///e:/Pixart%20Engine/src/server.rs) (Axum + embedded `web/`), and [src/main.rs](file:///e:/Pixart%20Engine/src/main.rs) (`clap` CLI: `serve`, `animate`, `mcp`).
  - Added **Cartridge Setup Wizard** (`#wizardModal`), topbar `Help` button, and tabbed **Settings Modal** (`Engine Connection` + `Models & Defaults`) in [web/index.html](file:///e:/Pixart%20Engine/web/index.html), [web/css/app.css](file:///e:/Pixart%20Engine/web/css/app.css), [web/js/api.js](file:///e:/Pixart%20Engine/web/js/api.js), and [web/js/app.js](file:///e:/Pixart%20Engine/web/js/app.js).
  - Verified: `node --check web/js/*.js` (**JS syntax OK**), `cargo test` (**7 passed**), `cargo build` (`target\debug\polypix64.exe` built), and live browser check on `http://127.0.0.1:8099` (`1400×900` & `862×698`) with **0 overlaps**, **0 console errors**, and **0 failed HTTP requests**.
- [x] **Rust Phase 2 — Pixel Pipeline, Exporters, Mock Provider & All 29 `/api/*` Routes**
  - Ported [src/palettes.rs](file:///e:/Pixart%20Engine/src/palettes.rs) (all 25 built-in palettes + custom `palettes.json` + `.gpl`/`.hex` import/export), [src/prompt.rs](file:///e:/Pixart%20Engine/src/prompt.rs) (all 12 styles, 10 eras, shadings, lightings, motion & negative presets, and all 5 prompt builders), and [src/meta.rs](file:///e:/Pixart%20Engine/src/meta.rs).
  - Ported [src/pipeline.rs](file:///e:/Pixart%20Engine/src/pipeline.rs) (Oklab + RGB k-means++, Bayer 2/4/8 + Floyd-Steinberg + Atkinson dithering, `smart`/`flood`/`global` chroma-key with enclosed-pocket removal, grid snap, 5 outline modes, symmetry, seamless tiles + `seam_score`, `frames_from_sheet` valley splitting, `fit_canvas_common`, and animated GIF).
  - Ported [src/exporters.rs](file:///e:/Pixart%20Engine/src/exporters.rs) (`pack_sheet`, Phaser/Godot/generic Atlas JSON, animated WebP, APNG, binary `.ase`, `.zip` bundle) and [src/mock.rs](file:///e:/Pixart%20Engine/src/mock.rs).
  - Ported [src/studio.rs](file:///e:/Pixart%20Engine/src/studio.rs), wired all 29 `/api/*` routes in [src/server.rs](file:///e:/Pixart%20Engine/src/server.rs) with 32 MB body limit, and wired `polypix64 animate` in [src/main.rs](file:///e:/Pixart%20Engine/src/main.rs).
  - Verified: `cargo test` (**13 passed, 0 failed**), `cargo build` (`target\debug\polypix64.exe`), and live browser check against `polypix64.exe serve --port 8099 --mock` (Generate 2 variants, masked Edit + Before/After, 4-frame Animate, Tiles `offset_blend`, ZIP Export, and Gallery with **0 console errors** and **0 failed HTTP requests**).
- [x] **Rust Phase 3 — Full CLI Subcommands, 17-Tool MCP Stdio Server & Python Retirement**
  - Implemented [src/mcp.rs](file:///e:/Pixart%20Engine/src/mcp.rs) (line-delimited JSON-RPC 2.0 over stdio: `initialize`, `tools/list` with all 17 tools, `tools/call` returning image+text blocks, `resources/list` & `resources/read` for `polypix64://guide`).
  - Expanded [src/main.rs](file:///e:/Pixart%20Engine/src/main.rs) CLI with full parity subcommands (`serve`, `generate`, `animate`, `edit`, `tileset`, `pixelate`, `repalette`, `export`, `palettes`, `styles`, `models`, `settings`, `gallery`, `health`, `mcp`) and routed tracing logs to `stderr`.
  - Cleaned all compiler warnings across [src/studio.rs](file:///e:/Pixart%20Engine/src/studio.rs) and built standalone release binary `target\release\polypix64.exe` (**11.15 MB**, **0 warnings**).
  - Verified: `cargo test` (**14 passed, 0 failed**), all release CLI subcommands (`palettes`, `styles`, `generate`, `animate`, `tileset`, `edit`, `pixelate`, `export`), and live MCP stdio interoperability via Python `mcp` SDK (`server: polypix64 0.64.0`, 17 tools, `generate_sprite` image+text, `polypix64://guide`).
  - Retired legacy Python backend (`app/`, `mcp_server/`, `cli.py`, `run.py`, `setup_local.py`, `tests/`, `requirements.txt`) and updated [README.md](file:///e:/Pixart%20Engine/README.md).
- **Rust Live GPU E2E (`polypix64.exe` + Managed ComfyUI `v0.47.0` on `RTX 4060 Laptop GPU`, Z-Image-Turbo fp8 + Pixel Art LoRA)**:
  - **Generate** (`63.6s` cold, `64×64`, 24 colours, `smart` chroma-key): crisp wizard sprite, clean transparent background, zero enclosed white pockets.
  - **Edit** (`46.6s`, `64×64`, img2img), **Animate** (`31.8s`, 6 frames `384×64`), **Tiles** (`28.6s`, `32×32`, `seam 9.38 -> 5.88`), **Pixelate** (`0.0s`, `48×50` PICO-8), and **Export** (all 7 artifact URLs HTTP 200: `.gif`, `sheet.png`, `atlas.json`, `.webp`, `.apng`, `.ase`, `.zip`) — all **PASS**.
  - **Live Browser UI (`http://127.0.0.1:8099`, `1400×900`)**: `#engineText` showed `cuda:0 RTX 4060 Laptop GPU : cudaMallocAsync`, Settings `Test Connection` & live model selectors verified, Cartridge Setup Wizard Step 2 showed all 6 green `OK` badges, **0 console errors**, **0 failed HTTP requests**.
- [x] **v0.65.0 Batch 1 — Custom Pixel Scrollbars, Right-Click Menus, Customizable Hotkeys & Settings Export/Import**
  - Added global and tab-bar custom pixel-styled scrollbars across panels, tabs, and modals in [app.css](file:///e:/Pixart%20Engine/web/css/app.css).
  - Added right-click canvas erase/eyedropper/menu modes (`Shift+Right-Click` for `#ctxMenu` on `#mainCanvas`) in [editor.js](file:///e:/Pixart%20Engine/web/js/editor.js), plus right-click context menus on `.frame` tiles, `.layer` rows, and `.sw` palette swatches in [app.js](file:///e:/Pixart%20Engine/web/js/app.js).
  - Added `Hotkeys & Input` tab (`#stabHotkeys`) in `#settingsModal` ([index.html](file:///e:/Pixart%20Engine/web/index.html)) with `localStorage` hotkey rebinding, `Ctrl+Enter` active-tab run trigger, and `Export Setup (.json)` / `Import Setup (.json)` backed by `GET /api/settings/export` & `POST /api/settings/import` in [config.rs](file:///e:/Pixart%20Engine/src/config.rs) and [server.rs](file:///e:/Pixart%20Engine/src/server.rs).
  - Verified: `node --check web/js/*.js` (`JS syntax OK`), `cargo test -q` (**16 passed; 0 failed**), `cargo build` (**0 warnings**), and live browser check (`http://127.0.0.1:8099`, `1400×900`) confirming custom scrollbars (`PolyPix 64` & `Fami Light`), canvas right-click erase + `Shift+Right-Click` `#ctxMenu`, frame/swatch context menus, key rebind, and `GET /api/settings/export` (`200 OK`) with **0 console errors** and **0 failed HTTP requests**.
- [x] **v0.65.0 Batch 2 — Prompt Customization, Custom & Original Resolutions, Live ComfyUI Progress & Studio Polish**
  - Added editable global prompt prefix/suffix (`prompt_prefix` / `prompt_suffix` in [config.rs](file:///e:/Pixart%20Engine/src/config.rs) & [prompt.rs](file:///e:/Pixart%20Engine/src/prompt.rs)), saved prompt presets (`localStorage`, exported/imported in setup bundles), and a `raw prompt` bypass toggle across preview & generation.
  - Raised resolution limits up to `1024×1024` (`Custom…` W×H inputs in Generate, Pixelate, and Canvas Size modal, `512` tiles, `256` sprite sheets), added **Original (AI)** passthrough mode in [studio.rs](file:///e:/Pixart%20Engine/src/studio.rs), and added fractional zoom (`25%`–`75%`) + `localStorage` guard for large canvases in [editor.js](file:///e:/Pixart%20Engine/web/js/editor.js) & [state.js](file:///e:/Pixart%20Engine/web/js/state.js).
  - Added live ComfyUI WebSocket step progress tracking (`GET /api/engine/progress` in [comfy.rs](file:///e:/Pixart%20Engine/src/comfy.rs) & [server.rs](file:///e:/Pixart%20Engine/src/server.rs)) with progress bar polling in [app.js](file:///e:/Pixart%20Engine/web/js/app.js), `blend new colours` on Edit, `Pixelate Current Canvas`, and full `animate_video` (`steps`, `video_cfg`, `negative_prompt`, `loop`, `motion_gain`) wiring.
  - Verified: `node --check web/js/*.js` (`JS syntax OK`), `cargo test -q` (**19 passed; 0 failed**), `cargo build` (**0 warnings**), and live browser check (`http://127.0.0.1:8099`, `1400×900`) confirming prompt prefix/suffix + raw prompt, presets, `320×192` custom resolution, `1024×1024` original resolution at `25%` zoom, `Pixelate Current Canvas`, `blend new colours` edit, `1024` canvas presets, and `GET /api/engine/progress` (`200 OK`) with **0 console errors** and **0 failed HTTP requests**.
- [x] **v0.70.0 Batch 1 — Pluggable Cloud APIs (BYOK) & Multi-Model ComfyUI Workflows**
  - Added `ConnectionMode::Cloud` and `CloudConfig` in [config.rs](file:///e:/Pixart%20Engine/src/config.rs) (API key stored locally/via `POLYPIX_CLOUD_API_KEY`, masked as `has_api_key` in `/api/settings`, and stripped on `export_profile_json`).
  - Implemented [cloud.rs](file:///e:/Pixart%20Engine/src/cloud.rs) (`CloudClient`) supporting **fal.ai**, **Replicate**, **Seedance (BytePlus / Ark)**, **Kling AI**, **Wan Cloud (DashScope)**, **OpenAI-Compatible**, and **Custom HTTP** endpoints for image & video generation.
  - Added multi-model ComfyUI workflow profiles (`z_image_turbo`, `gguf`, `sdxl`, `flux` with `DualCLIPLoader`, and `custom` JSON templates with `{{prompt}}` / `{{seed}}` / `{{width}}` / `{{height}}` placeholders + `detect_save_node`) in [comfy.rs](file:///e:/Pixart%20Engine/src/comfy.rs).
  - Wired `CloudClient` and workflow profiles into [studio.rs](file:///e:/Pixart%20Engine/src/studio.rs), [server.rs](file:///e:/Pixart%20Engine/src/server.rs), and Settings UI ([index.html](file:///e:/Pixart%20Engine/web/index.html), [app.js](file:///e:/Pixart%20Engine/web/js/app.js), [app.css](file:///e:/Pixart%20Engine/web/css/app.css)).
  - Verified: `node --check web/js/*.js` (`JS syntax OK`), `cargo test -q` (**22 passed; 0 failed**), `cargo build` (**0 warnings**), and live browser check (`http://127.0.0.1:8099`, `1400×900`) confirming Cloud BYOK mode, provider auto-fill (`seedance`, `kling`, `wan_cloud`, `fal`), secret stripping on `/api/settings/export`, `Flux` / `Custom` workflow profile UI, and **0 console errors** / **0 failed HTTP requests**.
- [x] **v0.70.0 Batch 2 — Character Turnarounds, 4-Step Video LoRA & Guided Model Downloader**
  - Added 4-direction & 8-direction RPG character turnaround generation (`build_turnaround_prompt` in [prompt.rs](file:///e:/Pixart%20Engine/src/prompt.rs), `StudioService::turnaround` in [studio.rs](file:///e:/Pixart%20Engine/src/studio.rs), `POST /api/turnaround` in [server.rs](file:///e:/Pixart%20Engine/src/server.rs), and `generate_turnaround` 18th MCP tool in [mcp.rs](file:///e:/Pixart%20Engine/src/mcp.rs)) with optional reference-sprite locking.
  - Added 4-step distilled video LoRA support (`video_lora` / `video_lora_strength` in [config.rs](file:///e:/Pixart%20Engine/src/config.rs), `LoraLoaderModelOnly` in `build_wan_workflow` in [comfy.rs](file:///e:/Pixart%20Engine/src/comfy.rs), and `#setVideoLora` / `#setVideoLoraStr` in Settings).
  - Implemented resumable HTTP Range HuggingFace model downloader ([downloader.rs](file:///e:/Pixart%20Engine/src/downloader.rs), `GET /api/downloads`, `POST /api/downloads/start`, `POST /api/downloads/cancel`) wired into the Cartridge Setup Wizard (`#wizDownloadsList` in [index.html](file:///e:/Pixart%20Engine/web/index.html), [app.js](file:///e:/Pixart%20Engine/web/js/app.js), [api.js](file:///e:/Pixart%20Engine/web/js/api.js), [app.css](file:///e:/Pixart%20Engine/web/css/app.css)).
  - Verified: `node --check web/js/*.js` (`JS syntax OK`), `cargo test -q` (**25 passed; 0 failed**), `cargo build` (**0 warnings**), and live browser check (`http://127.0.0.1:8099`, `1400×900`) confirming 4-dir & 8-dir turnarounds, `#setVideoLora` / `#setVideoLoraStr` settings, all 6 curated models in `#wizDownloadsList`, and **0 console errors** / **0 failed HTTP requests**.
- **v0.70.0 Live GPU E2E (`polypix64.exe` + Managed ComfyUI `v0.47.0` on `NVIDIA GeForce RTX 4060 Laptop GPU`, NO `--mock`)**:
  - **Generate 64×64** (`28.7s`, 67 live `GET /api/engine/progress` WS events, `Step 1/9`..`max_step=9`), **Original AI 1024×1024 + Raw Prompt** (`28.8s`, red dragon boss sprite), **Edit + `blend_palette`** (`44.2s`), **4-Dir Reference-Locked Turnaround** (`24.8s`, 4 frames), **Tileset** (`29.9s`, `seam=9.26`), **Pixelate 1024→64 PICO-8**, **Export All 7 formats** (`.gif`, `sheet.png`, `atlas.json`, `.webp`, `.apng`, `.ase`, `.zip`), and **`GET /api/settings/export`** (secret-free) — all **PASS**.
  - **Live GPU Browser UI (`http://127.0.0.1:8099`, `1400×900`)**: `#engineText` showed `cuda:0 RTX 4060 Laptop GPU : cudaMallocAsync`, Wizard detected ComfyUI `127.0.0.1:8188` + 5 `Ready` downloaded models + 6 green `OK` checks, Settings `Test Connection` & live models verified, 18 live assets in Recent, `1024×1024` dragon loaded on `#mainCanvas` with `Shift+Right-Click` `#ctxMenu`, **0 console errors**, **0 failed HTTP requests**.
- [x] **v0.80.0 Batch 1 — Pro Pixel Selection Tools, Animation Tags, Per-Frame Durations & Godot/Unity Export**
  - Added Marquee (`select`), Magic Wand (`wand`), and Lasso (`lasso`) selection tools with Cut/Copy/Paste (`Ctrl+X/C/V`), Nudge (`Arrow` / `Shift+Arrow`), Delete, `Select All` (`Ctrl+A`), and **Selection → Edit Mask** in [editor.js](file:///e:/Pixart%20Engine/web/js/editor.js), [index.html](file:///e:/Pixart%20Engine/web/index.html), and [app.js](file:///e:/Pixart%20Engine/web/js/app.js).
  - Added per-frame `duration_ms` and named `tags` (`idle`, `walk`, `attack`) in [state.js](file:///e:/Pixart%20Engine/web/js/state.js), timeline `ms` input + `#tagBar` + variable-duration playback in [app.js](file:///e:/Pixart%20Engine/web/js/app.js) & [app.css](file:///e:/Pixart%20Engine/web/css/app.css).
  - Added Aseprite `0x2018` Tags chunk + per-frame delays, Godot 4 `SpriteFrames` `.tres` (`make_godot_tres` & `Godot (.tres)` export button), Phaser `frameTags`, and Unity Y-flipped sprite slices (`Unity Slices` atlas format) in [exporters.rs](file:///e:/Pixart%20Engine/src/exporters.rs), [studio.rs](file:///e:/Pixart%20Engine/src/studio.rs), and [server.rs](file:///e:/Pixart%20Engine/src/server.rs).
  - Verified: `node --check web/js/*.js` (`JS syntax OK`), `cargo test -q` (**26 passed; 0 failed**), `cargo build` (**0 warnings**), and live browser check (`http://127.0.0.1:8099`, `1400×900`) confirming Marquee/Wand/Copy/Paste/Nudge/Selection→Mask, `250ms` frame duration, `#tagBar` pill, `Unity Slices`, and `Godot (.tres)` export (`[gd_resource type="SpriteFrames"`) with **0 console errors** and **0 failed HTTP requests**.
- [x] **v0.80.0 Batch 2 — Auto-Tile Sets (16-tile 4-bit Cardinal & 47-tile 8-bit Blob RPG Terrain)**
  - Implemented [autotile.rs](file:///e:/Pixart%20Engine/src/autotile.rs) with canonical 16-tile (4-bit cardinal, `4×4`) and 47-tile (8-bit Blob, `8×6`) bitmask synthesis, palette-aware outer/inner corner carving, highlight/shadow bevels & outlines, `transparent`/`ground`/hex backgrounds, and a `9×7` assembled sample mini-map preview.
  - Added `StudioService::autotile` (`source.png`, `sprite.png`, `tileset.png`, `preview.png`, `autotile.json`) in [studio.rs](file:///e:/Pixart%20Engine/src/studio.rs), `POST /api/autotile` in [server.rs](file:///e:/Pixart%20Engine/src/server.rs), and `generate_autotile` (19th MCP tool) in [mcp.rs](file:///e:/Pixart%20Engine/src/mcp.rs).
  - Wired `#tileAutoMode`, `#autoTileOpts` (`#autoTileLayout`, `#autoTileBg`, `#autoTileFromCanvas`), and `#tilePreviewImg` into the Tiles tab in [index.html](file:///e:/Pixart%20Engine/web/index.html), [api.js](file:///e:/Pixart%20Engine/web/js/api.js), and [app.js](file:///e:/Pixart%20Engine/web/js/app.js).
  - Verified: `node --check web/js/*.js` (`JS syntax OK`), `cargo test -q` (**29 passed; 0 failed**), `cargo build` (**0 warnings**), and live browser check (`http://127.0.0.1:8099`, `1400×900`) confirming `16`-tile (`128 × 128`) and `47`-tile (`256 × 192`) autotile generation, `#tilePreviewImg` `9×7` mini-map preview, **0 console errors**, and **0 failed HTTP requests**.
- **v0.80.0 Live GPU E2E + GitHub Release (`polypix64.exe` + Managed ComfyUI `v0.47.0` on `NVIDIA GeForce RTX 4060 Laptop GPU`, NO `--mock`)**:
  - **Live GPU API E2E**: 47-tile Blob autotile (`59.8s`, `256×192`, `mask_map=47`), 16-tile from canvas (`0.9s`, `128×128`), `64×64` medieval knight sprite + selection-masked AI edit (`41.3s`), and game-engine exports with animation tags & per-frame durations (`ase` with `0x2018` Tags chunk, Godot `.tres` `SpriteFrames`, Unity Slices, and Phaser JSON) — all **PASS**.
  - **Live GPU Browser UI (`http://127.0.0.1:8099`, `1400×900`)**: Verified `cuda:0 RTX 4060 Laptop GPU` engine status, 47-tile load, Marquee selection + Copy/Paste/Nudge + Selection → Edit Mask (`702 px`), frame duplicate + `250ms` + `"walk"` tag pill, Godot `.tres` & Unity Slices export (`200 OK`), and caught/fixed `frame()` active-frame lookup for `#autoTileFromCanvas` in [app.js](file:///e:/Pixart%20Engine/web/js/app.js) (`128×128`, `#tilePreviewImg` visible, **0 console errors**, **0 failed HTTP requests**).
  - **Release `v0.80.0`**: Bumped version in [Cargo.toml](file:///e:/Pixart%20Engine/Cargo.toml), [main.rs](file:///e:/Pixart%20Engine/src/main.rs), and [mcp.rs](file:///e:/Pixart%20Engine/src/mcp.rs), ran `cargo test -q` (**29 passed; 0 failed**) & `cargo build --release` (**12.9 MB** `polypix64-v0.80.0-windows-x86_64.exe`), tagged `v0.80.0`, and published GitHub Release.
- [x] **v1.0.0 — Cross-Platform CI, Single-File `.pp64` Project Format & Batch CLI**
  - Implemented [pp64.rs](file:///e:/Pixart%20Engine/src/pp64.rs) (`encode_pp64` / `decode_pp64`) storing `manifest.json`, `preview.png`, and lossless per-layer PNGs (`frames/fXXX_lYYY.png`) with palette, animation tags, per-frame `duration_ms`, and undo `history`; wired `POST /api/projects/export-pp64` and `POST /api/projects/import-pp64` in [server.rs](file:///e:/Pixart%20Engine/src/server.rs) and Studio UI (`#btnExportPp64`, `#expPp64`, `#jsonFileInput`) in [index.html](file:///e:/Pixart%20Engine/web/index.html), [state.js](file:///e:/Pixart%20Engine/web/js/state.js), [api.js](file:///e:/Pixart%20Engine/web/js/api.js), and [app.js](file:///e:/Pixart%20Engine/web/js/app.js).
  - Upgraded `polypix64 pixelate` in [main.rs](file:///e:/Pixart%20Engine/src/main.rs) with cross-platform glob/directory expansion (`wildcard_match`, `expand_input_paths`), `--size` alias, `--recursive`, `--out-dir`, `--suffix`, `--dither-method`, `--color-space`, `--outline-mode`, and `--outline-color`.
  - Added cross-platform GitHub Actions workflows in [ci.yml](file:///e:/Pixart%20Engine/.github/workflows/ci.yml) (Linux/macOS/Windows `cargo test --locked` & `cargo build --release --locked` + Node 22 JS syntax check) and [release.yml](file:///e:/Pixart%20Engine/.github/workflows/release.yml) (4-target `windows-x86_64`, `macos-arm64`, `macos-x86_64`, `linux-x86_64` + `SHA256SUMS.txt` + `gh release`).
  - Verified: `node --check web/js/*.js` (`JS syntax OK`), `cargo test -q` (**34 passed; 0 failed**), `cargo build` (**0 warnings**), **Batch CLI E2E** (`polypix64 pixelate raw\*.png --out-dir out --size 32 --colors 16 --palette pico8 --suffix _px` -> 3 `32×32` PNGs), and **Live Browser `.pp64` Round-Trip** (`http://127.0.0.1:8099`, `1400×900`, **0 console errors**, **0 failed HTTP requests**).
  - **Cross-Platform CI & Release `v1.0.0`**: GitHub Actions `CI` run `47515584729` passed all 4 jobs (`ubuntu-latest`, `macos-latest`, `windows-latest`, `Web JS Syntax`); bumped version to `1.0.0` in [Cargo.toml](file:///e:/Pixart%20Engine/Cargo.toml), [main.rs](file:///e:/Pixart%20Engine/src/main.rs), and [mcp.rs](file:///e:/Pixart%20Engine/src/mcp.rs), verified `cargo test -q` (**34 passed; 0 failed**) & `cargo build --release` (**13.1 MB**), and tagged `v1.0.0` to trigger the 4-target `.github/workflows/release.yml` pipeline.
- [x] **v1.1.0 Batch 1 — Flat Ground vs. Raised Ledge Auto-Tiling, Pre-Quantization Seamless Blending & Interactive Paint Grid**
  - Added `TerrainEdgeMode` (`FlatBlend` pixel-cluster/Bayer organic transitions + 2-texture `underlay` support vs `RaisedLedge` bevels/outlines) in [autotile.rs](file:///e:/Pixart%20Engine/src/autotile.rs).
  - Fixed symmetric `blend` and center-cross `offset_blend` in `make_seamless` and added `pixelate_seamless_tile` (seamless blend before Oklab/RGB quantization & dithering) in [pipeline.rs](file:///e:/Pixart%20Engine/src/pipeline.rs).
  - Added `TileRole` (`FlatGround`, `PathTransition`, `ScatterProp`, `RaisedTerrain`) and `build_tile_role_prompt` in [prompt.rs](file:///e:/Pixart%20Engine/src/prompt.rs).
  - Wired `edge_style` across [studio.rs](file:///e:/Pixart%20Engine/src/studio.rs), [server.rs](file:///e:/Pixart%20Engine/src/server.rs), and `generate_autotile` in [mcp.rs](file:///e:/Pixart%20Engine/src/mcp.rs), and added `#tileModeKind`, `#autoTileEdgeStyle`, and the Interactive Test Paint Grid (`#tilePaintCanvas`) in [index.html](file:///e:/Pixart%20Engine/web/index.html), [app.css](file:///e:/Pixart%20Engine/web/css/app.css), and [app.js](file:///e:/Pixart%20Engine/web/js/app.js).
  - Verified: `node --check web/js/*.js` (`JS syntax OK`), `cargo test -q` (**37 passed; 0 failed**), `cargo build` (**0 warnings**), and live browser check (`http://127.0.0.1:8099`, `1400×900`, **0 console errors**, **0 failed HTTP requests**).
- [x] **v1.1.0 Batch 2 — Biome Tileset Sheet Generator, Tiled `.tsx` & Godot `TileSet` `.tres`, Batch Progress/Cancel & Multi-Brush Paint Grid**
  - Added `batch_index` / `batch_total` / `batch_label` to `JobProgress`, `cancel_current` in [comfy.rs](file:///e:/Pixart%20Engine/src/comfy.rs), and `POST /api/engine/cancel` in [server.rs](file:///e:/Pixart%20Engine/src/server.rs).
  - Added `pack_biome_sheet`, `make_biome_atlas_json`, `make_tiled_tsx` (`<wangsets>`), and `make_godot_tileset_tres` (`TileSetAtlasSource` + `terrains_peering_bit/*`) in [exporters.rs](file:///e:/Pixart%20Engine/src/exporters.rs).
  - Implemented `StudioService::biome_tileset` (`BiomeReq`, shared ground+accent palette, 2-texture path auto-tiles, single-sheet multi-prop slicing, `9×7` Biome Mini-Map `preview.png`, `biome.json`, `biome.tsx`, `biome_tileset.tres`) in [studio.rs](file:///e:/Pixart%20Engine/src/studio.rs), wired `POST /api/tiles/biome` in [server.rs](file:///e:/Pixart%20Engine/src/server.rs), `polypix64 tileset --biome` in [main.rs](file:///e:/Pixart%20Engine/src/main.rs), and `make_biome_tileset` (20th MCP tool) in [mcp.rs](file:///e:/Pixart%20Engine/src/mcp.rs).
  - Added Biome Sheet mode, `#biomeExportLinks`, `#btnTileCancel`, and `#tilePaintBrushes` (`Path (Auto)`, `Ground`, `Prop`) in [index.html](file:///e:/Pixart%20Engine/web/index.html), [api.js](file:///e:/Pixart%20Engine/web/js/api.js), and [app.js](file:///e:/Pixart%20Engine/web/js/app.js).
  - Verified: `node --check web/js/*.js` (`JS syntax OK`), `cargo test -q` (**39 passed; 0 failed**), `cargo build` (**0 warnings**), **CLI `--biome` E2E** (`22` tiles, `biome_cli.png`, `biome.tsx`, `biome_tileset.tres`), and **Live Browser Biome UI** (`http://127.0.0.1:8099`, `1400×900`, `160×160` Biome Sheet + Multi-Brush Paint Grid, **0 console errors**, **0 failed HTTP requests**).
