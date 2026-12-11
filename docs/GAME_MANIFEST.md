# Game asset manifest (`game.yaml`)

One file lists every asset a game needs. `polypix64 build` generates them all into one folder, reuses anything whose entry hasn't changed, and writes `game_index.json`, which ties sound and visual effects to animation frames.

```powershell
polypix64 build --init            # write a commented starter game.yaml
polypix64 build --check           # validate only
polypix64 build                   # build ./game.yaml into ./build/
polypix64 build game.yaml --only hero,swing --force
polypix64 build --mock            # offline demo chip, no GPU
```

The MCP tool `build_game` does the same (`manifest_path` or inline `manifest_yaml`, plus `out_dir`, `force`, `only`, `check`).

## Format

```yaml
game:
  name: "My Pixel Game"
  size: 48            # default pixel size for characters, sprites and tiles
  palette: auto       # or a palette id from `polypix64 palettes`, e.g. pico8
  colors: 24
  era: 16bit
  seed: 7             # every entry gets a stable seed derived from this and its id
  out_dir: build      # relative to the manifest

characters:           # one-prompt character packs
  - id: hero
    prompt: "young knight with a blue cape and a short sword"
    attack_prompt: "quick forward sword slash"
    actions: [idle, walk, attack]   # default
    directions: 4                   # 1, 4 or 8
    flip_east: false
    iso: false
    video_walk: true                # Wan video walk cycle (needs a video model)
    events:                         # 0-based frame -> vfx / sfx / tag
      attack:
        - { frame: 3, vfx: slash, sfx: swing, tag: hitbox_on }
      walk:
        - { frame: 1, sfx: step }
        - { frame: 5, sfx: step }

sprites:              # single images
  - { id: chest, prompt: "wooden treasure chest", style: prop }

tilesets:             # seamless tiles
  - { id: dungeon-floor, prompt: "mossy dungeon stone floor", mode: offset_blend }

vfx:                  # pixelfx effects rendered headlessly
  - { id: slash, effect: melee/sword-slash, frames: 8 }
  - { id: frost, effect: ice/frost-nova, palette: ["#102040", "#3080ff", "#e0f0ff"] }

sfx:                  # procedural retro sounds
  - { id: swing, preset: swing }
  - { id: step, prompt: "soft short footstep" }
```

Every entry can override `size`, `palette`, `colors` and `seed` where they apply. Ids are lowercase letters, digits, `-` and `_`. Unknown keys are errors, so typos don't silently do nothing.

## Caching

Each entry is hashed from its settings, its effective seed and the PolyPix64 version. On the next build, unchanged entries are reused from `build/.polypix64-build.json`. Editing only a character's `events` doesn't regenerate its art. `--force` rebuilds everything; `--only` rebuilds the named ids and keeps the rest.

## Output

```
build/
  game_index.json
  characters/hero/  anchor.png, turnaround.png, animations/<action>_sheet.png, <action>.gif, index.json
  sprites/chest.png
  tilesets/dungeon-floor.png
  vfx/slash.png  slash.json (Phaser atlas)  slash.webp  slash.gif
  sfx/swing.wav  swing.json (synth params)
```

`game_index.json` (`polypix64.game.v1`), paths relative to the build folder:

```json
{
  "format": "polypix64.game.v1",
  "name": "My Pixel Game",
  "characters": {
    "hero": {
      "dir": "characters/hero",
      "animations": {
        "attack": {
          "sheet": "characters/hero/animations/attack_sheet.png",
          "frames": 6, "fps": 10, "loop": false, "frame_size": [48, 48],
          "events": [{ "frame": 3, "vfx": "slash", "sfx": "swing", "tag": "hitbox_on" }]
        }
      }
    }
  },
  "vfx": { "slash": { "sheet": "vfx/slash.png", "atlas": "vfx/slash.json", "frames": 8, "fps": 30, "frame_size": [96, 96] } },
  "sfx": { "swing": { "wav": "sfx/swing.wav", "duration_s": 0.21 } }
}
```

## Using events in Phaser

```ts
import game from "./build/game_index.json";

for (const [id, s] of Object.entries(game.sfx)) scene.load.audio(id, `build/${s.wav}`);
for (const [id, v] of Object.entries(game.vfx))
  scene.load.spritesheet(id, `build/${v.sheet}`, { frameWidth: v.frame_size[0], frameHeight: v.frame_size[1] });

// after creating the hero's animations:
const anims = game.characters.hero.animations;
hero.on("animationupdate", (anim, frame) => {
  const action = anim.key.replace("hero_", "");
  for (const ev of anims[action]?.events ?? []) {
    if (ev.frame !== frame.index - 1) continue;
    if (ev.sfx) scene.sound.play(ev.sfx);
    if (ev.vfx) scene.add.sprite(hero.x, hero.y, ev.vfx).play(ev.vfx).once("animationcomplete", (_, s) => s.destroy());
  }
});
```

## Using events in Godot 4

```gdscript
var game := JSON.parse_string(FileAccess.get_file_as_string("res://build/game_index.json"))

func _on_frame_changed() -> void:
    var anim: String = $Hero.animation
    for ev in game.characters.hero.animations.get(anim, {}).get("events", []):
        if int(ev.frame) != $Hero.frame:
            continue
        if ev.sfx:
            $Sfx.stream = load("res://build/" + game.sfx[ev.sfx].wav)
            $Sfx.play()
        if ev.vfx:
            spawn_vfx(ev.vfx)  # AnimatedSprite2D built from game.vfx[ev.vfx].sheet
```
