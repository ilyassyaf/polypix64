# Wiring `polypix64.character_pack.v1` (`index.json`) into Phaser & Godot 4

`generate_character_pack` outputs an `index.json` manifest alongside `anchor.png`, `turnaround.png`, and `animations/<action>_sheet.png`:

```json
{
  "schema": "polypix64.character_pack.v1",
  "frame_size": { "w": 64, "h": 64 },
  "animations": {
    "idle":   { "frames": 6, "fps": 10, "loop": true,  "sheet_url": "/files/.../sheet.png" },
    "walk":   { "frames": 8, "fps": 10, "loop": true,  "sheet_url": "/files/.../sheet.png" },
    "attack": { "frames": 6, "fps": 10, "loop": false, "sheet_url": "/files/.../sheet.png" }
  }
}
```

## Phaser 3 / 4 (TypeScript)

```ts
import pack from "./assets/ranger/index.json";

export function preloadCharacter(scene: Phaser.Scene, key: string, basePath: string) {
  for (const [action, info] of Object.entries(pack.animations)) {
    scene.load.spritesheet(`${key}_${action}`, `${basePath}/animations/${action}_sheet.png`, {
      frameWidth: info.frame_size.w,
      frameHeight: info.frame_size.h,
    });
  }
}

export function registerCharacterAnims(scene: Phaser.Scene, key: string) {
  for (const [action, info] of Object.entries(pack.animations)) {
    scene.anims.create({
      key: `${key}_${action}`,
      frames: scene.anims.generateFrameNumbers(`${key}_${action}`, {
        start: 0,
        end: info.frames - 1,
      }),
      frameRate: info.fps,
      repeat: info.loop ? -1 : 0,
    });
  }
}
```

## Godot 4 (GDScript / `SpriteFrames`)

Or export directly from PolyPix64 with `export_asset(..., format="godot", sync_dir="res://assets/sprites/")` to get a ready-to-use `SpriteFrames` `.tres` resource, or load `animations/<action>_sheet.png` as an `AnimatedSprite2D` `AtlasTexture` grid of `frame_size.w × frame_size.h` frames.
