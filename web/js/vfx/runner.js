// Browser runtime, sprite-palette/actor extractor, compositor, and linter for pixelfx modules.
import { createFrame, clearFrame, createFx, composite, resolveOptions } from './core/fx.js';

function coreIndexUrl() {
  const origin = typeof location !== 'undefined' && location.origin && location.origin !== 'null'
    ? location.origin
    : '';
  return `${origin}/web/js/vfx/core/index.js`;
}

export function rewriteVfxImports(code) {
  const target = coreIndexUrl();
  return String(code)
    .replace(/from\s+(['"])pixelfx(?:\/core(?:\/index\.js)?)?\1/g, `from "${target}"`)
    .replace(/from\s+(['"])(?:\.\.\/)+core\/index\.js\1/g, `from "${target}"`)
    .replace(/from\s+(['"])\.\.?\/core\/index\.js\1/g, `from "${target}"`);
}

export async function loadVfxModule({ id, builtin = true, code = null }) {
  if (code != null) {
    const rewritten = rewriteVfxImports(code);
    const blob = new Blob([rewritten], { type: 'text/javascript' });
    const url = URL.createObjectURL(blob);
    try {
      return await import(url);
    } finally {
      URL.revokeObjectURL(url);
    }
  }
  if (builtin) {
    return import(`/web/js/vfx/fx/${id}.js`);
  }
  throw new Error('Custom VFX module requires code or loader');
}

export function extractSpritePalette(rgba, w, h, maxColors = 7) {
  if (!rgba || !w || !h) return null;
  const counts = new Map();
  for (let i = 0; i < w * h; i++) {
    const a = rgba[i * 4 + 3];
    if (a < 24) continue;
    const r = rgba[i * 4];
    const g = rgba[i * 4 + 1];
    const b = rgba[i * 4 + 2];
    const key = ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3);
    const prev = counts.get(key);
    if (prev) {
      prev.n += 1;
    } else {
      const luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
      counts.set(key, { r, g, b, luma, n: 1 });
    }
  }
  if (!counts.size) return null;
  const top = [...counts.values()]
    .sort((a, b) => b.n - a.n)
    .slice(0, Math.max(2, maxColors))
    .sort((a, b) => a.luma - b.luma);
  return top.map(({ r, g, b }) =>
    '#' + [r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('')
  );
}

export function extractActorFromRgba(rgba, w, h) {
  if (!rgba || !w || !h) return null;
  let minX = w, minY = h, maxX = -1, maxY = -1;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (rgba[(y * w + x) * 4 + 3] > 20) {
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
      }
    }
  }
  if (maxX < minX || maxY < minY) return null;
  const bw = maxX - minX + 1;
  const bh = maxY - minY + 1;
  const mask = new Uint8Array(bw * bh);
  const pixels = new Uint32Array(bw * bh);
  for (let y = 0; y < bh; y++) {
    for (let x = 0; x < bw; x++) {
      const si = ((minY + y) * w + (minX + x)) * 4;
      const a = rgba[si + 3];
      const di = y * bw + x;
      if (a > 20) {
        mask[di] = 1;
        pixels[di] = (rgba[si] | (rgba[si + 1] << 8) | (rgba[si + 2] << 16) | (a << 24)) >>> 0;
      }
    }
  }
  const footX = Math.round(bw / 2);
  const footY = bh;
  return {
    mask,
    pixels,
    x: -footX,
    y: -footY,
    w: bw,
    h: bh,
    head: { x: 0, y: -Math.round(bh * 0.78) },
    chest: { x: 0, y: -Math.round(bh * 0.5) },
    _centerOffsetX: Math.round((minX + maxX) / 2 - w / 2),
    _footOffsetY: Math.round((maxY + 1) - h * 0.85),
  };
}

function blitNearestScaled(srcRgba, sw, sh, dstW, dstH, scale, dx = 0, dy = 0, ox = sw / 2, oy = sh / 2, anchorX = dstW / 2, anchorY = dstH / 2) {
  const out = new Uint8ClampedArray(dstW * dstH * 4);
  if (scale <= 0) return out;
  const inv = 1 / scale;
  for (let y = 0; y < dstH; y++) {
    const sy = Math.floor((y - (anchorY + dy)) * inv + oy);
    if (sy < 0 || sy >= sh) continue;
    for (let x = 0; x < dstW; x++) {
      const sx = Math.floor((x - (anchorX + dx)) * inv + ox);
      if (sx < 0 || sx >= sw) continue;
      const si = (sy * sw + sx) * 4;
      const di = (y * dstW + x) * 4;
      out[di] = srcRgba[si];
      out[di + 1] = srcRgba[si + 1];
      out[di + 2] = srcRgba[si + 2];
      out[di + 3] = srcRgba[si + 3];
    }
  }
  return out;
}

export function alphaOver(bottom, top, w, h) {
  const out = new Uint8ClampedArray(bottom);
  const n = w * h;
  for (let i = 0; i < n; i++) {
    const j = i * 4;
    const ta = top[j + 3] / 255;
    if (ta <= 0) continue;
    const ba = out[j + 3] / 255;
    const oa = ta + ba * (1 - ta);
    if (oa <= 0) continue;
    out[j] = Math.round((top[j] * ta + out[j] * ba * (1 - ta)) / oa);
    out[j + 1] = Math.round((top[j + 1] * ta + out[j + 1] * ba * (1 - ta)) / oa);
    out[j + 2] = Math.round((top[j + 2] * ta + out[j + 2] * ba * (1 - ta)) / oa);
    out[j + 3] = Math.round(oa * 255);
  }
  return out;
}

export function compositeOverSprite(backRgba, spriteRgba, frontRgba, w, h) {
  let cur = backRgba ? new Uint8ClampedArray(backRgba) : new Uint8ClampedArray(w * h * 4);
  if (spriteRgba) cur = alphaOver(cur, spriteRgba, w, h);
  if (frontRgba) cur = alphaOver(cur, frontRgba, w, h);
  return cur;
}

export function renderVfxFrames(mod, opts = {}) {
  const meta = mod.meta ?? {};
  const nativeW = Math.min(1024, Math.max(8, (meta.size && meta.size[0]) || 96));
  const nativeH = Math.min(1024, Math.max(8, (meta.size && meta.size[1]) || 96));
  const originX = (meta.origin && meta.origin[0]) ?? Math.floor(nativeW / 2);
  const originY = (meta.origin && meta.origin[1]) ?? Math.floor(nativeH * 0.75);

  const outW = Math.min(1024, Math.max(8, opts.width || nativeW));
  const outH = Math.min(1024, Math.max(8, opts.height || nativeH));
  const fps = Math.max(1, Math.min(60, Math.round(opts.fps || meta.fps || 15)));
  const duration = Math.max(0.1, Number(meta.duration) || 1.0);
  const frameCount = Math.max(
    1,
    Math.min(120, Math.round(opts.frameCount || Math.max(4, Math.round(duration * fps))))
  );
  const scale = Number(opts.scale) > 0 ? Number(opts.scale) : 1;
  const offsetX = Number(opts.offsetX) || 0;
  const offsetY = Number(opts.offsetY) || 0;
  const layerMode = opts.layerMode || 'both';
  const lightK = opts.light != null ? Number(opts.light) : 1;

  const fxOpts = {
    x: 0,
    y: 0,
    flip: !!opts.flip,
    angle: ((Number(opts.angle) || 0) * Math.PI) / 180,
    seed: opts.seed != null ? Number(opts.seed) : (meta.options?.seed ?? 1),
    light: lightK,
  };
  if (Array.isArray(opts.palette) && opts.palette.length >= 2) {
    fxOpts.palette = opts.palette;
  }
  if (opts.actor) {
    fxOpts.actor = opts.actor;
  }

  const fx = createFx(mod, fxOpts);
  const backFrame = createFrame(nativeW, nativeH, -originX, -originY);
  const frontFrame = createFrame(nativeW, nativeH, -originX, -originY);
  const backBuf = new Uint8ClampedArray(nativeW * nativeH * 4);
  const frontBuf = new Uint8ClampedArray(nativeW * nativeH * 4);

  const anchorX = Math.round(outW / 2);
  const anchorY = opts.anchorY != null ? opts.anchorY : Math.round(outH * (originY / nativeH));

  const dt = duration / frameCount;
  const frames = [];

  for (let i = 0; i < frameCount; i++) {
    if (i > 0) fx.update(dt);

    let backRgba = null;
    let frontRgba = null;

    if (layerMode === 'both' || layerMode === 'back') {
      clearFrame(backFrame);
      fx.draw(backFrame, 'back');
      composite(backFrame, backBuf, null, lightK);
      backRgba =
        scale === 1 && outW === nativeW && outH === nativeH && offsetX === 0 && offsetY === 0
          ? new Uint8ClampedArray(backBuf)
          : blitNearestScaled(backBuf, nativeW, nativeH, outW, outH, scale, offsetX, offsetY, originX, originY, anchorX, anchorY);
    } else {
      backRgba = new Uint8ClampedArray(outW * outH * 4);
    }

    if (layerMode === 'both' || layerMode === 'front') {
      clearFrame(frontFrame);
      fx.draw(frontFrame, 'front');
      composite(frontFrame, frontBuf, null, lightK);
      frontRgba =
        scale === 1 && outW === nativeW && outH === nativeH && offsetX === 0 && offsetY === 0
          ? new Uint8ClampedArray(frontBuf)
          : blitNearestScaled(frontBuf, nativeW, nativeH, outW, outH, scale, offsetX, offsetY, originX, originY, anchorX, anchorY);
    } else {
      frontRgba = new Uint8ClampedArray(outW * outH * 4);
    }

    const mergedRgba = alphaOver(backRgba, frontRgba, outW, outH);
    frames.push({ backRgba, frontRgba, mergedRgba });
  }

  return { width: outW, height: outH, fps, duration, loop: !!meta.loop, frames };
}

export function lintVfxModule(mod, code = '', opts = {}) {
  const errors = [];
  const warnings = [];
  const meta = mod?.meta;

  if (!meta || typeof meta !== 'object') {
    errors.push('Missing `export const meta = { ... }`');
  } else {
    if (!meta.name) errors.push('meta.name is required');
    if (!Array.isArray(meta.size) || meta.size.length !== 2) errors.push('meta.size must be [w, h]');
    if (!Array.isArray(meta.origin) || meta.origin.length !== 2) errors.push('meta.origin must be [ox, oy]');
    if (typeof meta.duration !== 'number' || meta.duration <= 0) errors.push('meta.duration must be > 0');
  }
  if (typeof mod?.draw !== 'function' && typeof mod?.create !== 'function') {
    errors.push('Module must export either draw(p, t, o) or create(o)');
  }
  if (/\bMath\.random\s*\(/.test(code)) {
    errors.push('Non-deterministic Math.random() detected; use seeded `new Rng(o.seed)` instead');
  }
  if (/\bDate\.(now|parse)\b|\bnew\s+Date\b/.test(code)) {
    errors.push('Non-deterministic Date usage detected; use timestamp `t` or seeded `Rng`');
  }

  let avgMs = 0;
  let maxMs = 0;
  let spillCount = 0;
  let endPixels = 0;
  let seamDiff = 0;

  if (!errors.length) {
    const w = Math.max(8, meta.size[0]);
    const h = Math.max(8, meta.size[1]);
    const ox = meta.origin[0];
    const oy = meta.origin[1];
    const M = 16;
    const frame = createFrame(w + M * 2, h + M * 2, -(ox + M), -(oy + M));
    const fxOpts = resolveOptions(meta, {
      x: 0,
      y: 0,
      seed: opts.seed ?? meta.options?.seed ?? 1,
    });
    const fx = createFx(mod, fxOpts);
    const fps = Math.max(8, Math.min(30, meta.fps || 15));
    const steps = Math.max(4, Math.min(60, Math.round(meta.duration * fps)));
    const dt = meta.duration / steps;

    let firstColor = null;
    for (let i = 0; i <= steps; i++) {
      const t0 = performance.now();
      if (i > 0) fx.update(dt);
      clearFrame(frame);
      fx.draw(frame);
      const elapsed = performance.now() - t0;
      avgMs += elapsed;
      if (elapsed > maxMs) maxMs = elapsed;

      if (i === 0) firstColor = new Uint32Array(frame.color);

      // Check margin spill on middle/peak frames
      for (let py = 0; py < frame.h; py++) {
        for (let px = 0; px < frame.w; px++) {
          if (px >= M && px < M + w && py >= M && py < M + h) continue;
          const idx = py * frame.w + px;
          if ((frame.color[idx] >>> 24) > 20) spillCount++;
        }
      }

      if (i === steps) {
        if (meta.loop && firstColor) {
          for (let k = 0; k < frame.color.length; k++) {
            if (frame.color[k] !== firstColor[k]) seamDiff++;
          }
        } else {
          for (let k = 0; k < frame.color.length; k++) {
            if ((frame.color[k] >>> 24) > 20) endPixels++;
          }
        }
      }
    }
    avgMs /= steps + 1;

    if (spillCount > 0) {
      warnings.push(`${spillCount} pixel samples spilled outside ${w}×${h} canvas bounds (increase meta.size or tighten radius)`);
    }
    if (!meta.loop && endPixels > 12) {
      warnings.push(`One-shot still has ${endPixels} visible pixels at t = duration (fade out or increase meta.duration)`);
    }
    if (meta.loop && seamDiff > Math.max(40, w * h * 0.04)) {
      warnings.push(`Loop seam differs by ${seamDiff} pixels between t=0 and t=duration`);
    }
    if (maxMs > 6) {
      warnings.push(`Slow frame detected (${maxMs.toFixed(2)} ms > 6 ms budget)`);
    }
  }

  return {
    ok: errors.length === 0,
    errors,
    warnings,
    stats: {
      avgMs: Number(avgMs.toFixed(2)),
      maxMs: Number(maxMs.toFixed(2)),
      spillCount,
      endPixels,
      seamDiff,
    },
  };
}
