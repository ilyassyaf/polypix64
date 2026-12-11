---
name: polypix64
description: Generate game-ready pixel-art characters, 4/8-direction turnarounds, hybrid animations, 2:1 isometric tiles, and zero-GPU procedural VFX using PolyPix64 MCP tools or CLI.
---

# PolyPix64 Game-Asset Agent Skill

Use PolyPix64's local MCP server (`polypix64 mcp`, 32 tools + `polypix64://guide`) to generate real grid-aligned pixel art with transparent backgrounds, shared palettes, and engine-ready exports — then wire them directly into Phaser, Godot 4, Unity, or RPG Maker.

## Quickstart & Health Check
1. Configure MCP in Claude Code / Codex / Cursor / Antigravity:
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
2. Call `engine_status` first to confirm ComfyUI / Cloud BYOK / Mock mode is ready.

---

## Recipe A: One-Prompt Full Character Pack (Fastest)
When the user asks for a playable 2D character with multiple animations:
1. Call `generate_character_pack`:
   - `prompt`: character description (keep base description clean — put weapons/spells in `attack_prompt`).
   - `attack_prompt`: weapon swing or spell effect (e.g. `"swings glowing rune sword"`).
   - `actions`: `["idle", "walk", "attack"]`
   - `directions`: `4` (or `8`, or `4` + `iso_diagonals: true`)
   - `flip_east`: `true` if West/East symmetry is acceptable for speed.
   - `use_video_for_walk`: `true` (uses Wan 2.2 / Seedance video for fluid walk strides).
   - `layout_guide`: `true` (uses a 3×2 / 4×2 cell layout template for crisp Idle & Attack sheets).
   - `grid_guide`: `true` (applies pixel-grid discipline to the neutral anchor).
2. Read the returned `index_json_url` / `zip_url` and wire the sheets into your game engine using [references/phaser-and-godot.md](references/phaser-and-godot.md).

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
   - Use `reprocess_asset` to tweak `key_tolerance`, `anti_boil`, `palette`, or `outline_mode` in ~200 ms without GPU re-runs.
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

## Recipe D: Isometric Worlds & Terrain
- `make_isometric_tile`: True 2:1 diamond tiles & extruded terrain blocks (`thickness: 0..32`) with Tiled `.tsx` and Godot `.tres`.
- `make_biome_tileset`: Ground variants + path transitions + scatter props on a locked palette.
- `generate_autotile`: 16-tile or 47-tile blob terrain sheets.
