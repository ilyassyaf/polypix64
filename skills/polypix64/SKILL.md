---
name: polypix64
description: Generate game-ready pixel-art characters, 4/8-direction turnarounds, hybrid sprite animations, 2:1 isometric tiles, autotiles, zero-GPU procedural VFX/SFX, and Godot/Phaser/Unity/RPG Maker exports using PolyPix64 MCP tools or CLI.
---

# PolyPix64 Game-Asset Agent Skill

Use PolyPix64's local MCP server (`polypix64 mcp`, 33 tools + `polypix64://guide`) or CLI to generate grid-aligned pixel art with transparent backgrounds, locked palettes, and engine-ready exports — then wire them directly into Phaser, Godot 4, Unity, or RPG Maker.

## When to Use
- Generating playable 2D character packs (`idle`, `walk`, `attack`, `cast`) with 4- or 8-directional turnarounds.
- Building 2:1 isometric diamond tiles, extruded terrain blocks, biome packs, or 16/47-tile blob autotiles.
- Authoring deterministic, zero-GPU procedural pixel VFX (`pixelfx`) and retro chiptune/PCM SFX (`.wav` + `.json`).
- Cleaning up sprite sheets without GPU re-runs (chroma-key tolerance, anti-boil, palette quantization, outline mode) and exporting to Godot `.tres`, Aseprite `.ase`, RPG Maker MV/MZ, or ZIP bundles.

---

## Prerequisites & Install (Standalone)

If `polypix64` is not yet installed in your environment:
- **Prebuilt Binary**: Download the latest release from [GitHub Releases](https://github.com/ilyassyaf/polypix64/releases/latest) (`polypix64-v1.12.0-windows-x86_64.exe` or platform build) and place `polypix64` on your `PATH`.
- **Build from Source (Rust)**:
  ```bash
  git clone https://github.com/ilyassyaf/polypix64.git
  cd polypix64
  cargo build --release
  ```
- **Docs & Landing Page**: [PolyPix64 Home](https://ilyassyaf.github.io/polypix64/) · [Documentation & Guide](https://ilyassyaf.github.io/polypix64/guide.html)

**Backend Modes**:
- **Local ComfyUI** or **Cloud BYOK** for AI sprite, turnaround, and video-walk generation.
- **Zero-GPU Mode**: Procedural VFX (`render_vfx`) and SFX (`generate_sfx`) run locally with zero GPU or API keys.
- **Offline / CI Mock Mode**: Pass `--mock` (e.g., `polypix64 --mock mcp` or `polypix64 --mock serve`) to test pipelines end-to-end without a GPU.

---

## MCP Quickstart & Health Check

1. Configure MCP in Claude Code, Cursor, Codex CLI, Copilot, or Antigravity:
   ```json
   {
     "mcpServers": {
       "polypix64": {
         "command": "polypix64",
         "args": ["mcp"]
       }
     }
   }
   ```
2. Call `engine_status` first to confirm ComfyUI, Cloud BYOK, or Mock mode is ready.

### CLI Fallback
```bash
polypix64 --help                  # Inspect all subcommands and flags
polypix64 serve                   # Launch local Studio web UI + REST API
polypix64 export <id> --format godot --sync-dir ./assets/sprites
```

---

## Recipe 0: Whole Game from One Manifest (Recommended for projects)
1. Write a `game.yaml` (run `polypix64 build --init` for a commented template; format in `docs/GAME_MANIFEST.md`): game defaults (size, palette, seed), then `characters`, `sprites`, `tilesets`, `vfx`, `sfx`, and per-animation `events` like `attack: [{ frame: 3, vfx: slash, sfx: swing }]`.
2. Call `build_game` with `manifest_path` (or `check: true` first to validate). Unchanged entries come from cache; pass `only: [ids]` to iterate on a few assets.
3. Load `build/game_index.json` in the engine: it lists every asset path and the frame events to fire SFX/VFX.

## Recipe A: One-Prompt Full Character Pack (Fastest)
When the user asks for a playable 2D character with multiple animations:
1. Call `generate_character_pack`:
   - `prompt`: character description (keep base description clean — put weapons/spells in `attack_prompt`).
   - `attack_prompt`: weapon swing or spell effect (e.g. `"swings glowing rune sword"`).
   - `actions`: `["idle", "walk", "attack"]`
   - `directions`: `4` (or `8`, or `4` + `iso_diagonals: true`)
   - `flip_east`: `true` if West/East symmetry is acceptable for speed.
   - `use_video_for_walk`: `true` (uses Wan 2.2 / Seedance video for fluid walk strides).
   - `layout_guide`: `true` (uses a 3×2 / 4×2 cell layout template for crisp Idle sheets).
   - `attack_mode`: `"video"` (default) animates attack / cast / hurt with Wan 2.2 image-to-video from the anchor (8+ frames, plays once, falls back to the layout sheet on error); `"keyposes"` draws them from authored key-pose skeletons through the Fun ControlNet; `"sheet"` uses the layout sheet. In video mode a shallow crouch is squashed deeper and an upright run gets a forward lean and bounce after Wan. `animate_sprite` can also build crouch or run around a posed still (`pose_start`: `crouch` or `run`, drawn with the key-pose ControlNet), though that can change the character's look.
   - `grid_guide`: `true` (applies pixel-grid discipline to the neutral anchor).
2. Read the returned `index_json_url` / `zip_url` and wire the sheets into your game engine.

**`polypix64.character_pack.v1` (`index.json`) Quick Summary** (see [references/phaser-and-godot.md](references/phaser-and-godot.md) for full engine snippets):
- `schema`: `"polypix64.character_pack.v1"`
- `frame_size`: `{ "w": 64, "h": 64 }`
- `directions` / `iso_diagonals` / `palette` / `anchor` / `turnaround`
- `animations.<action>`: `{ "asset_id", "method", "frames", "fps", "loop", "frame_size": { "w", "h" }, "sheet_url", "gif_url", "frame_urls" }`

---

## Recipe B: Fine-Control Character Pipeline
When you need manual inspection between stages:
1. **Neutral Base Anchor**:
   Call `generate_sprite` with `neutral_pose: true`, `grid_guide: true`, `facing: "south"` (or `"right"` for side-scrollers). Keep hands free of active spell explosions so walk/idle animations don't inherit attack props.
2. **Directional Turnaround**:
   Call `generate_turnaround` with `image_path` pointing to the neutral anchor, `mode: "video_360"` (for asymmetric weapons & true rear views) or `"image_grid"`.
3. **Hybrid Animation**:
   - **Idle / Attack / Cast**: Call `animate_sprite` with `layout_guide: true` and `image_path` set to the anchor.
   - **Walk / Run**: Call `animate_with_video` with **only** the clean anchor `image_path` (never pass pixel-grid or layout-grid images into video models).
4. **Zero-GPU Cleanup & Export**:
   - Use `reprocess_asset` (with `base_rev` when updating an existing revision) to tweak `key_tolerance`, `anti_boil`, `palette`, or `outline_mode` in ~200 ms without GPU re-runs.
   - Use `export_asset` (`format: "godot" | "ase" | "rpgmaker_mv" | "zip"`) or `sync_dir` to write directly into the game project.

---

## Recipe C: Zero-GPU Procedural VFX (`pixelfx`)
For slashes, fireballs, hit sparks, portals, rain, and status auras without GPU cost:
1. Call `list_vfx_scripts` to browse 24 built-in effects + saved custom scripts.
2. Call `get_vfx_script` (e.g. `"melee/sword-slash"` or `"fire/campfire"`) to inspect patterns.
3. Call `save_vfx_script` to author a new ES module importing from `"pixelfx"` (`export const meta = { name, size, origin, duration, loop, fps, options }`, `draw(p, t, o)` or `create(o)`). Always use seeded `new Rng(o.seed)`, never `Math.random()`.
4. Call `render_vfx` with the effect `id` (plus optional `frames`, `fps`, `width`/`height`, `seed`, and a `palette` ramp from the sprite) to bake it headlessly into `data/vfx_renders/NAME/NAME.png` with a `.json` atlas and `.gif` preview, ready for the engine.

---

## Recipe C2: Zero-GPU Procedural SFX
1. Call `list_sfx_presets` to see the 20 presets (coin, jump, hit, crit, explosion, laser, fireball, freeze, zap, heal, blip, confirm, cancel, ...).
2. Call `generate_sfx` with a short description (`prompt: "deep 8-bit explosion"`) or a `preset`, plus `variants: 3` and a fixed `seed` so results are reproducible.
3. Each variant is saved as `data/sfx/<id>-N.wav` with a matching `.json` holding the exact params. To tweak a sound, call `generate_sfx` again with the same `preset` and `seed` and override fields in `params` (e.g. `{"decay": 0.5, "bitcrush": 6}`).
4. Name SFX after the animation tag or VFX they go with (`hero-attack-hit`, `fireball-cast`) so engines can pair them.

---

## Recipe D: Isometric Worlds & Terrain
- `make_isometric_tile`: True 2:1 diamond tiles & extruded terrain blocks (`thickness: 0..32`) with Tiled `.tsx` and Godot `.tres`.
- `make_biome_tileset`: Ground variants + path transitions + scatter props on a locked palette.
- `generate_autotile`: 16-tile or 47-tile blob terrain sheets.

---

## Guardrails & Best Practices
- **Always call `engine_status` first** before running generative pipelines so you know whether ComfyUI, Cloud BYOK, or Mock mode is active.
- **Keep neutral anchors clean**: Put weapons, swings, and spell bursts in `attack_prompt` or `animate_sprite`, not in the neutral base anchor.
- **Never feed guide overlays into video models**: `animate_with_video` must receive only the clean anchor `image_path` — never pass pixel-grid or layout-grid guide images.
- **Prefer `reprocess_asset` for cleanup**: Adjust `key_tolerance`, `anti_boil`, `palette`, or `outline_mode` in ~200 ms without paying GPU cost again (pass `base_rev` to avoid stale revision conflicts).
- **Deterministic VFX**: In `pixelfx` scripts, always derive randomness from `new Rng(o.seed)` and never call `Math.random()`.
