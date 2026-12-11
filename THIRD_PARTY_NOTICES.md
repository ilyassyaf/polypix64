# Third-Party Notices

PolyPix64 incorporates the following third-party open-source software:

## pixelfx (`web/js/vfx/core/` and `web/js/vfx/fx/`)

- Source: https://github.com/patch-gg/pixelfx
- License: MIT License (see `web/js/vfx/LICENSE`)
- Copyright (c) 2026 Patch
- Copyright (c) 2026 Hugo Duprez

Several procedural effect recipes in `web/js/vfx/fx/` are adapted from Sprite Fusion's open-source pixel art VFX by Hugo Duprez (https://www.spritefusion.com/pixel-art-vfx, MIT License, Copyright (c) 2026 Hugo Duprez).

## Optional model downloads

PolyPix64 does not ship model weights; the Settings → Models catalog downloads them from their publishers on request. Krea 2 Turbo (`krea2_turbo-*.gguf`, re-quantized by vantagewithai) and the `e-n-v-y/Krea-2-Pixel-Art` LoRAs are licensed under the Krea 2 Community License Agreement (https://krea.ai/krea-2-licensing): commercial use is free for organizations under US$1M annual revenue, and outputs must be disclosed as AI-generated where law or platform policy requires. Z-Image-Turbo and the Z-Image-Turbo Fun ControlNet Union are Apache-2.0.

## QuickJS (embedded via the `rquickjs` crate, used by `src/vfx_render.rs`)

- Source: https://bellard.org/quickjs/ and https://github.com/DelSkayn/rquickjs
- License: MIT License
