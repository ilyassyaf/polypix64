# Wiring `polypix64.character_pack.v1` (`index.json`) into Phaser & Godot 4

`generate_character_pack` outputs an `index.json` manifest alongside `anchor.png`, `turnaround.png`, and `animations/<action>_sheet.png`:

```json
{
  "schema": "polypix64.character_pack.v1",
  "frame_size": { "w": 64, "h": 64 },
  "animations": {
    "idle":   { "frames": 6, "fps": 10, "loop": true,  "frame_size": { "w": 64, "h": 64 }, "sheet_url": "/files/.../sheet.png" },
    "walk":   { "frames": 8, "fps": 10, "loop": true,  "frame_size": { "w": 64, "h": 64 }, "sheet_url": "/files/.../sheet.png" },
    "attack": { "frames": 6, "fps": 10, "loop": false, "frame_size": { "w": 64, "h": 64 }, "sheet_url": "/files/.../sheet.png" }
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

Export directly from PolyPix64 with `export_asset(..., format="godot", sync_dir="res://assets/sprites/")` to get a ready-to-use `SpriteFrames` `.tres` resource:

```gdscript
@onready var sprite: AnimatedSprite2D = $AnimatedSprite2D

func _ready() -> void:
	sprite.sprite_frames = preload("res://assets/sprites/ranger.tres")
	sprite.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	sprite.play("idle")
```

Or slice `animations/<action>_sheet.png` dynamically into an `AnimatedSprite2D` using `frame_size.w × frame_size.h` `AtlasTexture` regions:

```gdscript
func load_sheet_action(frames: SpriteFrames, action: String, tex: Texture2D, w: int, h: int, count: int, fps: float, is_loop: bool) -> void:
	frames.add_animation(action)
	frames.set_animation_speed(action, fps)
	frames.set_animation_loop(action, is_loop)
	var cols := maxi(1, int(tex.get_width() / w))
	for i in range(count):
		var atlas := AtlasTexture.new()
		atlas.atlas = tex
		atlas.region = Rect2((i % cols) * w, int(i / cols) * h, w, h)
		frames.add_frame(action, atlas)
```
