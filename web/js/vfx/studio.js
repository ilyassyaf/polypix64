// Interactive Zero-GPU Procedural VFX Studio + Custom JS VFX Authoring Modal.
import { BUILTIN_VFX, VFX_CATEGORIES, VFX_PALETTE_PRESETS, VFX_TEMPLATES } from './catalog.js';
import {
  loadVfxModule,
  renderVfxFrames,
  compositeOverSprite,
  extractActorFromRgba,
  extractSpritePalette,
  lintVfxModule,
} from './runner.js';

const $ = (id) => document.getElementById(id);

let ctx = null;
let vfxState = {
  builtin: [...BUILTIN_VFX],
  custom: [],
  category: 'all',
  query: '',
  selected: { id: 'fire/campfire', builtin: true },
  mod: null,
  rendered: null,
  playing: true,
  frameIdx: 0,
  lastTick: 0,
  rafId: 0,
  overlaySprite: false,
  paletteId: 'default',
  customPalette: null,
  seed: 7,
  framesOverride: 'auto',
  fps: 15,
  sizeMode: 'native',
  scale: 1,
  offsetX: 0,
  offsetY: 0,
  angle: 0,
  light: 1,
  flip: false,
  layerMode: 'both',
};

let modalState = {
  mod: null,
  rendered: null,
  frameIdx: 0,
  lastTick: 0,
  rafId: 0,
  editingId: null,
};

function getAllItems() {
  return [...vfxState.custom, ...vfxState.builtin];
}

function getSelectedItem() {
  return (
    getAllItems().find(
      (x) => x.id === vfxState.selected.id && !!x.builtin === !!vfxState.selected.builtin
    ) || vfxState.builtin[0]
  );
}

function flattenProjectFrame(frameIdx, w, h) {
  const proj = ctx?.state?.project;
  if (!proj || !proj.frames?.length) return null;
  const f = proj.frames[Math.min(frameIdx, proj.frames.length - 1)];
  if (!f || !f.layers?.length) return null;

  const out = new Uint8ClampedArray(w * h * 4);
  const srcW = proj.w;
  const srcH = proj.h;
  const dx = Math.floor((w - srcW) / 2);
  const dy = Math.floor((h - srcH) / 2);

  for (const layer of f.layers) {
    if (!layer.visible || !layer.data) continue;
    const op = layer.opacity ?? 1;
    for (let sy = 0; sy < srcH; sy++) {
      const ty = sy + dy;
      if (ty < 0 || ty >= h) continue;
      for (let sx = 0; sx < srcW; sx++) {
        const tx = sx + dx;
        if (tx < 0 || tx >= w) continue;
        const si = (sy * srcW + sx) * 4;
        const ta = (layer.data[si + 3] / 255) * op;
        if (ta <= 0) continue;
        const di = (ty * w + tx) * 4;
        const ba = out[di + 3] / 255;
        const oa = ta + ba * (1 - ta);
        if (oa <= 0) continue;
        out[di] = Math.round((layer.data[si] * ta + out[di] * ba * (1 - ta)) / oa);
        out[di + 1] = Math.round((layer.data[si + 1] * ta + out[di + 1] * ba * (1 - ta)) / oa);
        out[di + 2] = Math.round((layer.data[si + 2] * ta + out[di + 2] * ba * (1 - ta)) / oa);
        out[di + 3] = Math.round(oa * 255);
      }
    }
  }
  return out;
}

function resolveRenderSize(mod) {
  const metaSize = mod?.meta?.size || [96, 96];
  const proj = ctx?.state?.project;
  if (vfxState.sizeMode === 'canvas' && proj) {
    return [proj.w, proj.h];
  }
  const n = parseInt(vfxState.sizeMode, 10);
  if (Number.isFinite(n) && n >= 16) {
    return [n, n];
  }
  return [metaSize[0], metaSize[1]];
}

function resolvePalette() {
  if (vfxState.paletteId === 'sprite' && vfxState.customPalette?.length) {
    return vfxState.customPalette;
  }
  const preset = VFX_PALETTE_PRESETS.find((p) => p.id === vfxState.paletteId);
  if (preset?.colors) return preset.colors;
  return vfxState.mod?.meta?.options?.palette || null;
}

function renderSwatches() {
  const box = $('vfxSwatches');
  if (!box) return;
  const pal = resolvePalette();
  if (!pal || !pal.length) {
    box.innerHTML = '<span class="dim" style="font-size:11px">Auto</span>';
    return;
  }
  box.innerHTML = pal
    .slice(0, 10)
    .map((c) => `<span class="vfx-swatch" style="background:${c}" title="${c}"></span>`)
    .join('');
}

function renderCategories() {
  const box = $('vfxCatChips');
  if (!box) return;
  box.innerHTML = '';
  for (const cat of VFX_CATEGORIES) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'chip' + (vfxState.category === cat.id ? ' active' : '');
    btn.textContent = cat.id === 'custom' ? `Custom (${vfxState.custom.length})` : cat.label;
    btn.onclick = () => {
      vfxState.category = cat.id;
      renderCategories();
      renderPresetList();
    };
    box.appendChild(btn);
  }
}

function renderPresetList() {
  const list = $('vfxPresetList');
  if (!list) return;
  const q = vfxState.query.trim().toLowerCase();
  const items = getAllItems().filter((it) => {
    if (vfxState.category !== 'all' && it.category !== vfxState.category) return false;
    if (!q) return true;
    return (
      (it.name || '').toLowerCase().includes(q) ||
      (it.id || '').toLowerCase().includes(q) ||
      (it.desc || '').toLowerCase().includes(q) ||
      (it.category || '').toLowerCase().includes(q)
    );
  });

  list.innerHTML = '';
  if (!items.length) {
    list.innerHTML = '<div class="dim" style="padding:10px;font-size:11.5px">No matching VFX effects.</div>';
    return;
  }

  for (const it of items) {
    const row = document.createElement('div');
    const isSel = it.id === vfxState.selected.id && !!it.builtin === !!vfxState.selected.builtin;
    row.className = 'vfx-item' + (isSel ? ' active' : '');
    row.title = it.desc || it.id;

    const info = document.createElement('div');
    info.className = 'vfx-item-info';
    info.innerHTML = `
      <div class="vfx-item-name">${it.name || it.id}</div>
      <div class="vfx-item-meta">${it.category} · ${it.loop ? 'loop' : 'one-shot'}</div>
    `;
    row.appendChild(info);

    if (!it.builtin) {
      const actions = document.createElement('div');
      actions.className = 'vfx-item-actions';

      const editBtn = document.createElement('button');
      editBtn.type = 'button';
      editBtn.className = 'btn ghost tiny';
      editBtn.textContent = 'Edit';
      editBtn.onclick = (e) => {
        e.stopPropagation();
        openCodeModalForItem(it);
      };

      const delBtn = document.createElement('button');
      delBtn.type = 'button';
      delBtn.className = 'btn ghost tiny';
      delBtn.textContent = '✕';
      delBtn.title = 'Delete custom script';
      delBtn.onclick = async (e) => {
        e.stopPropagation();
        try {
          await ctx.api.vfxDeleteScript(it.id);
          await refreshCatalog();
          if (vfxState.selected.id === it.id && !vfxState.selected.builtin) {
            await selectPreset({ id: 'fire/campfire', builtin: true });
          }
          ctx.toast(`Deleted custom VFX "${it.id}"`);
        } catch (err) {
          ctx.toast(err.message, true);
        }
      };

      actions.appendChild(editBtn);
      actions.appendChild(delBtn);
      row.appendChild(actions);
    }

    row.onclick = () => selectPreset({ id: it.id, builtin: !!it.builtin });
    list.appendChild(row);
  }
}

async function refreshCatalog() {
  try {
    const data = await ctx.api.vfxCatalog();
    if (Array.isArray(data.builtin) && data.builtin.length) {
      vfxState.builtin = data.builtin;
    }
    vfxState.custom = Array.isArray(data.custom) ? data.custom : [];
  } catch {
    // Fallback to static BUILTIN_VFX if server unreachable
  }
  renderCategories();
  renderPresetList();
}

async function selectPreset(sel) {
  vfxState.selected = { id: sel.id, builtin: !!sel.builtin };
  renderPresetList();
  try {
    let mod = null;
    if (sel.builtin) {
      mod = await loadVfxModule({ id: sel.id, builtin: true });
    } else {
      const res = await ctx.api.vfxGetScript(sel.id);
      mod = await loadVfxModule({ id: sel.id, builtin: false, code: res.code });
    }
    vfxState.mod = mod;
    if (mod?.meta?.fps && vfxState.framesOverride === 'auto') {
      vfxState.fps = Math.max(8, Math.min(30, Math.round(mod.meta.fps)));
      if ($('vfxFps')) $('vfxFps').value = String(vfxState.fps);
    }
    if (mod?.meta?.options?.seed != null && $('vfxSeed') && !$('vfxSeed').dataset.userEdited) {
      vfxState.seed = Number(mod.meta.options.seed) || 1;
      $('vfxSeed').value = String(vfxState.seed);
    }
    vfxState.frameIdx = 0;
    rebuildVfxFrames();
  } catch (err) {
    ctx.toast(`VFX load error: ${err.message}`, true);
  }
}

function rebuildVfxFrames() {
  if (!vfxState.mod) return;
  const [w, h] = resolveRenderSize(vfxState.mod);
  const proj = ctx?.state?.project;
  let actor = null;
  if (vfxState.overlaySprite && proj) {
    const spriteRgba = flattenProjectFrame(0, w, h);
    actor = extractActorFromRgba(spriteRgba, w, h);
  }
  const fc = vfxState.framesOverride === 'auto' ? null : parseInt(vfxState.framesOverride, 10);
  const pal = resolvePalette();

  vfxState.rendered = renderVfxFrames(vfxState.mod, {
    width: w,
    height: h,
    fps: vfxState.fps,
    frameCount: Number.isFinite(fc) && fc > 0 ? fc : undefined,
    scale: vfxState.scale,
    offsetX: vfxState.offsetX,
    offsetY: vfxState.offsetY,
    angle: vfxState.angle,
    light: vfxState.light,
    flip: vfxState.flip,
    layerMode: vfxState.layerMode,
    seed: vfxState.seed,
    palette: pal,
    actor,
  });
  vfxState.frameIdx = 0;
  renderSwatches();
  drawPreviewFrame();
}

function drawPreviewFrame() {
  const canvas = $('vfxPreviewCanvas');
  const r = vfxState.rendered;
  if (!canvas || !r || !r.frames.length) return;
  const idx = vfxState.frameIdx % r.frames.length;
  const f = r.frames[idx];
  const w = r.width;
  const h = r.height;

  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const c2d = canvas.getContext('2d');
  let rgba = f.mergedRgba;
  if (vfxState.overlaySprite && ctx?.state?.project) {
    const proj = ctx.state.project;
    const sIdx = proj.frames.length > 1 ? idx % proj.frames.length : 0;
    const spriteRgba = flattenProjectFrame(sIdx, w, h);
    rgba = compositeOverSprite(f.backRgba, spriteRgba, f.frontRgba, w, h);
  }
  c2d.putImageData(new ImageData(new Uint8ClampedArray(rgba), w, h), 0, 0);

  const lbl = $('vfxFrameLabel');
  if (lbl) {
    lbl.textContent = `${idx + 1}/${r.frames.length} · ${w}×${h} · ${r.fps}fps`;
  }
}

function startPreviewLoop() {
  if (vfxState.rafId) return;
  const tick = (now) => {
    vfxState.rafId = requestAnimationFrame(tick);
    const pane = document.querySelector('.tabpane[data-pane="vfx"]');
    if (!pane || !pane.classList.contains('active')) return;
    if (!vfxState.playing || !vfxState.rendered?.frames?.length) return;
    const interval = 1000 / Math.max(1, vfxState.rendered.fps || 15);
    if (now - vfxState.lastTick >= interval) {
      vfxState.lastTick = now;
      vfxState.frameIdx = (vfxState.frameIdx + 1) % vfxState.rendered.frames.length;
      drawPreviewFrame();
    }
  };
  vfxState.rafId = requestAnimationFrame(tick);
}

function rgbaToDataUrl(rgba, w, h) {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  c.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(rgba), w, h), 0, 0);
  return c.toDataURL('image/png');
}

async function saveVfxToVault() {
  if (!vfxState.rendered?.frames?.length) {
    ctx.toast('Nothing rendered to save', true);
    return;
  }
  const r = vfxState.rendered;
  const w = r.width;
  const h = r.height;
  const proj = ctx?.state?.project;
  const bakeSprite = vfxState.overlaySprite && !!proj;

  const frames_b64 = r.frames.map((f, idx) => {
    let rgba = f.mergedRgba;
    if (bakeSprite) {
      const sIdx = proj.frames.length > 1 ? idx % proj.frames.length : 0;
      const spriteRgba = flattenProjectFrame(sIdx, w, h);
      rgba = compositeOverSprite(f.backRgba, spriteRgba, f.frontRgba, w, h);
    }
    return rgbaToDataUrl(rgba, w, h);
  });

  const sel = getSelectedItem();
  const title = bakeSprite && proj?.name
    ? `${proj.name} + ${sel?.name || sel?.id}`
    : (sel?.name || sel?.id || 'Procedural VFX');

  const btn = $('btnVfxSaveVault');
  if (btn) btn.disabled = true;
  try {
    const rec = await ctx.api.vfxSave({
      title,
      preset_id: sel?.id || 'custom',
      frames_b64,
      fps: r.fps,
      loop: r.loop,
      seed: vfxState.seed,
      palette: resolvePalette() || [],
      params: {
        scale: vfxState.scale,
        offsetX: vfxState.offsetX,
        offsetY: vfxState.offsetY,
        angle: vfxState.angle,
        light: vfxState.light,
        flip: vfxState.flip,
        layerMode: vfxState.layerMode,
        overlaySprite: bakeSprite,
      },
      bake_on_asset_id: bakeSprite ? ctx.state.activeAsset?.id || null : null,
    });
    await ctx.loadHistory();
    await ctx.useAnimation(rec);
    ctx.toast(`Saved "${title}" (${rec.frames}f) to the library`);
  } catch (err) {
    ctx.toast(`Save VFX failed: ${err.message}`, true);
  } finally {
    if (btn) btn.disabled = false;
  }
}

function addVfxLayersToCanvas() {
  const proj = ctx?.state?.project;
  const r = vfxState.rendered;
  if (!proj || !r || !r.frames.length) {
    ctx?.toast('Open a sprite or animation on canvas first', true);
    return;
  }

  ctx.pushUndo();

  // Re-render at exact project canvas size so layer Uint8ClampedArray aligns 1:1
  const w = proj.w;
  const h = proj.h;
  const spriteRgba = flattenProjectFrame(0, w, h);
  const actor = extractActorFromRgba(spriteRgba, w, h);
  const fc = vfxState.framesOverride === 'auto' ? null : parseInt(vfxState.framesOverride, 10);
  const exact = renderVfxFrames(vfxState.mod, {
    width: w,
    height: h,
    fps: vfxState.fps,
    frameCount: Number.isFinite(fc) && fc > 0 ? fc : undefined,
    scale: vfxState.scale,
    offsetX: vfxState.offsetX,
    offsetY: vfxState.offsetY,
    angle: vfxState.angle,
    light: vfxState.light,
    flip: vfxState.flip,
    layerMode: vfxState.layerMode,
    seed: vfxState.seed,
    palette: resolvePalette(),
    actor,
  });

  const targetLen = exact.frames.length;
  const origFrames = proj.frames;
  if (origFrames.length === 1 && targetLen > 1) {
    const base = origFrames[0];
    proj.frames = [];
    for (let i = 0; i < targetLen; i++) {
      proj.frames.push({
        duration_ms: base.duration_ms ?? null,
        layers: base.layers.map((l) => ({
          name: l.name,
          visible: l.visible,
          opacity: l.opacity,
          data: new Uint8ClampedArray(l.data),
        })),
      });
    }
  }

  let hasBack = false;
  let hasFront = false;
  for (const f of exact.frames) {
    for (let i = 3; i < f.backRgba.length; i += 4) {
      if (f.backRgba[i] > 0) { hasBack = true; break; }
    }
    for (let i = 3; i < f.frontRgba.length; i += 4) {
      if (f.frontRgba[i] > 0) { hasFront = true; break; }
    }
    if (hasBack && hasFront) break;
  }

  for (let i = 0; i < proj.frames.length; i++) {
    const vf = exact.frames[i % exact.frames.length];
    const pf = proj.frames[i];
    if (hasBack) {
      const backLayer = ctx.newLayer(w, h, 'VFX Back');
      backLayer.data.set(vf.backRgba);
      pf.layers.unshift(backLayer);
    }
    if (hasFront) {
      const frontLayer = ctx.newLayer(w, h, 'VFX Front');
      frontLayer.data.set(vf.frontRgba);
      pf.layers.push(frontLayer);
    }
  }

  proj.fps = exact.fps;
  proj.current = 0;
  proj.layer = Math.max(0, proj.frames[0].layers.length - 1);
  ctx.render();
  ctx.renderPanels();
  ctx.saveLocal();
  ctx.toast(`Added VFX layers (${proj.frames.length}f @ ${proj.fps}fps) · Ctrl+Z to undo`);
}

function downloadContactSheet() {
  const r = vfxState.rendered;
  if (!r?.frames?.length) return;
  const n = r.frames.length;
  const cols = Math.min(8, Math.ceil(Math.sqrt(n)));
  const rows = Math.ceil(n / cols);
  const c = document.createElement('canvas');
  c.width = cols * r.width;
  c.height = rows * r.height;
  const g = c.getContext('2d');
  r.frames.forEach((f, i) => {
    const col = i % cols;
    const row = Math.floor(i / cols);
    g.putImageData(new ImageData(new Uint8ClampedArray(f.mergedRgba), r.width, r.height), col * r.width, row * r.height);
  });
  const a = document.createElement('a');
  const sel = getSelectedItem();
  a.download = `${(sel?.id || 'vfx').replace(/\//g, '_')}_sheet.png`;
  a.href = c.toDataURL('image/png');
  a.click();
}

// ---------------------------------------------------------------- Custom JS VFX Code Modal
async function openCodeModalForItem(item) {
  const modal = $('vfxCodeModal');
  if (!modal) return;
  modalState.editingId = item && !item.builtin ? item.id : null;

  if (item) {
    if (item.builtin) {
      const res = await fetch(`/web/js/vfx/fx/${item.id}.js`);
      const code = await res.text();
      const baseSlug = item.id.split('/').pop() || 'custom-fx';
      $('vfxCodeId').value = `${baseSlug}-custom`;
      $('vfxCodeEditor').value = code.replace(
        /from\s+(['"])\.\.\/\.\.\/core\/index\.js\1/g,
        'from "pixelfx"'
      );
    } else {
      const res = await ctx.api.vfxGetScript(item.id);
      $('vfxCodeId').value = item.id;
      $('vfxCodeEditor').value = res.code;
    }
  } else {
    $('vfxCodeId').value = 'my-spark';
    $('vfxCodeEditor').value = VFX_TEMPLATES.pure_loop;
  }

  $('vfxLintReport').innerHTML = '';
  modal.classList.add('open');
  await runModalPreview(false);
  startModalLoop();
}

async function runModalPreview(showLint = false) {
  const code = $('vfxCodeEditor')?.value || '';
  const report = $('vfxLintReport');
  try {
    const mod = await loadVfxModule({ builtin: false, code });
    modalState.mod = mod;
    modalState.rendered = renderVfxFrames(mod, { seed: vfxState.seed });
    modalState.frameIdx = 0;
    drawModalFrame();
    if (showLint) {
      const lint = lintVfxModule(mod, code, { seed: vfxState.seed });
      if (report) {
        const badges = [];
        if (lint.ok && !lint.warnings.length) {
          badges.push(`<span class="vfx-lint-ok">PASS · avg ${lint.stats.avgMs}ms/frame</span>`);
        } else if (lint.ok) {
          badges.push(`<span class="vfx-lint-warn">PASS with warnings · avg ${lint.stats.avgMs}ms</span>`);
        } else {
          badges.push(`<span class="vfx-lint-err">FAIL</span>`);
        }
        for (const e of lint.errors) badges.push(`<div class="vfx-lint-err">• ${e}</div>`);
        for (const w of lint.warnings) badges.push(`<div class="vfx-lint-warn">• ${w}</div>`);
        report.innerHTML = badges.join('');
      }
    } else if (report) {
      const w = modalState.rendered.width;
      const h = modalState.rendered.height;
      report.innerHTML = `<span class="vfx-lint-ok">Ready · ${modalState.rendered.frames.length}f @ ${w}×${h}</span>`;
    }
  } catch (err) {
    if (report) {
      report.innerHTML = `<div class="vfx-lint-err">Syntax / runtime error: ${err.message}</div>`;
    }
  }
}

function drawModalFrame() {
  const canvas = $('vfxModalCanvas');
  const r = modalState.rendered;
  if (!canvas || !r || !r.frames.length) return;
  const idx = modalState.frameIdx % r.frames.length;
  if (canvas.width !== r.width || canvas.height !== r.height) {
    canvas.width = r.width;
    canvas.height = r.height;
  }
  canvas.getContext('2d').putImageData(
    new ImageData(new Uint8ClampedArray(r.frames[idx].mergedRgba), r.width, r.height),
    0,
    0
  );
}

function startModalLoop() {
  if (modalState.rafId) return;
  const tick = (now) => {
    if (!$('vfxCodeModal')?.classList.contains('open')) {
      modalState.rafId = 0;
      return;
    }
    modalState.rafId = requestAnimationFrame(tick);
    if (!modalState.rendered?.frames?.length) return;
    const interval = 1000 / Math.max(1, modalState.rendered.fps || 15);
    if (now - modalState.lastTick >= interval) {
      modalState.lastTick = now;
      modalState.frameIdx = (modalState.frameIdx + 1) % modalState.rendered.frames.length;
      drawModalFrame();
    }
  };
  modalState.rafId = requestAnimationFrame(tick);
}

function wireControls() {
  // Palette select
  const palSel = $('vfxPalette');
  if (palSel) {
    palSel.innerHTML = VFX_PALETTE_PRESETS.map(
      (p) => `<option value="${p.id}">${p.name}</option>`
    ).join('') + '<option value="sprite">Active Sprite Palette</option>';
    palSel.onchange = () => {
      vfxState.paletteId = palSel.value;
      if (palSel.value === 'sprite') matchActiveSpritePalette(false);
      rebuildVfxFrames();
    };
  }

  $('btnVfxMatchPalette')?.addEventListener('click', () => matchActiveSpritePalette(true));

  $('vfxSearch')?.addEventListener('input', (e) => {
    vfxState.query = e.target.value;
    renderPresetList();
  });

  $('vfxOverlaySprite')?.addEventListener('change', (e) => {
    vfxState.overlaySprite = !!e.target.checked;
    rebuildVfxFrames();
  });

  $('btnVfxPlayPause')?.addEventListener('click', () => {
    vfxState.playing = !vfxState.playing;
    $('btnVfxPlayPause').textContent = vfxState.playing ? '❚❚' : '▶';
  });

  $('vfxSeed')?.addEventListener('input', (e) => {
    e.target.dataset.userEdited = '1';
    vfxState.seed = parseInt(e.target.value, 10) || 1;
    rebuildVfxFrames();
  });

  $('btnVfxRandSeed')?.addEventListener('click', () => {
    vfxState.seed = Math.floor(Math.random() * 99999) + 1;
    if ($('vfxSeed')) {
      $('vfxSeed').value = String(vfxState.seed);
      $('vfxSeed').dataset.userEdited = '1';
    }
    rebuildVfxFrames();
  });

  $('vfxFrames')?.addEventListener('change', (e) => {
    vfxState.framesOverride = e.target.value;
    rebuildVfxFrames();
  });

  $('vfxFps')?.addEventListener('change', (e) => {
    vfxState.fps = parseInt(e.target.value, 10) || 15;
    rebuildVfxFrames();
  });

  $('vfxSize')?.addEventListener('change', (e) => {
    vfxState.sizeMode = e.target.value;
    rebuildVfxFrames();
  });

  $('vfxScale')?.addEventListener('input', (e) => {
    vfxState.scale = parseFloat(e.target.value) || 1;
    if ($('vfxScaleVal')) $('vfxScaleVal').textContent = `${vfxState.scale.toFixed(2)}×`;
    rebuildVfxFrames();
  });

  $('vfxOffsetX')?.addEventListener('input', (e) => {
    vfxState.offsetX = parseInt(e.target.value, 10) || 0;
    rebuildVfxFrames();
  });

  $('vfxOffsetY')?.addEventListener('input', (e) => {
    vfxState.offsetY = parseInt(e.target.value, 10) || 0;
    rebuildVfxFrames();
  });

  $('vfxAngle')?.addEventListener('input', (e) => {
    vfxState.angle = parseInt(e.target.value, 10) || 0;
    if ($('vfxAngleVal')) $('vfxAngleVal').textContent = `${vfxState.angle}°`;
    rebuildVfxFrames();
  });

  $('vfxLight')?.addEventListener('input', (e) => {
    vfxState.light = parseFloat(e.target.value);
    if ($('vfxLightVal')) $('vfxLightVal').textContent = `${vfxState.light.toFixed(1)}×`;
    rebuildVfxFrames();
  });

  $('vfxFlip')?.addEventListener('change', (e) => {
    vfxState.flip = !!e.target.checked;
    rebuildVfxFrames();
  });

  $('vfxLayerMode')?.addEventListener('change', (e) => {
    vfxState.layerMode = e.target.value;
    rebuildVfxFrames();
  });

  // Drag on preview canvas to position VFX offset
  const pCanvas = $('vfxPreviewCanvas');
  if (pCanvas) {
    let dragging = false;
    let startX = 0, startY = 0, origOx = 0, origOy = 0;
    pCanvas.addEventListener('pointerdown', (e) => {
      dragging = true;
      startX = e.clientX;
      startY = e.clientY;
      origOx = vfxState.offsetX;
      origOy = vfxState.offsetY;
      pCanvas.setPointerCapture(e.pointerId);
    });
    pCanvas.addEventListener('pointermove', (e) => {
      if (!dragging) return;
      const rect = pCanvas.getBoundingClientRect();
      const scaleX = pCanvas.width / Math.max(1, rect.width);
      const scaleY = pCanvas.height / Math.max(1, rect.height);
      vfxState.offsetX = Math.round(origOx + (e.clientX - startX) * scaleX);
      vfxState.offsetY = Math.round(origOy + (e.clientY - startY) * scaleY);
      if ($('vfxOffsetX')) $('vfxOffsetX').value = String(vfxState.offsetX);
      if ($('vfxOffsetY')) $('vfxOffsetY').value = String(vfxState.offsetY);
      rebuildVfxFrames();
    });
    pCanvas.addEventListener('pointerup', () => { dragging = false; });
    pCanvas.addEventListener('dblclick', () => {
      vfxState.offsetX = 0;
      vfxState.offsetY = 0;
      if ($('vfxOffsetX')) $('vfxOffsetX').value = '0';
      if ($('vfxOffsetY')) $('vfxOffsetY').value = '0';
      rebuildVfxFrames();
    });
  }

  $('btnVfxSaveVault')?.addEventListener('click', saveVfxToVault);
  $('btnVfxAddLayers')?.addEventListener('click', addVfxLayersToCanvas);
  $('btnVfxSheet')?.addEventListener('click', downloadContactSheet);

  $('btnVfxNew')?.addEventListener('click', () => openCodeModalForItem(null));
  $('btnVfxEditCode')?.addEventListener('click', () => openCodeModalForItem(getSelectedItem()));

  // Modal wiring
  $('btnVfxModalClose')?.addEventListener('click', () => $('vfxCodeModal')?.classList.remove('open'));
  $('vfxTemplateSel')?.addEventListener('change', (e) => {
    const tpl = VFX_TEMPLATES[e.target.value];
    if (tpl && $('vfxCodeEditor')) {
      $('vfxCodeEditor').value = tpl;
      runModalPreview(false);
    }
  });
  $('btnVfxModalRun')?.addEventListener('click', () => runModalPreview(false));
  $('btnVfxModalLint')?.addEventListener('click', () => runModalPreview(true));
  $('btnVfxModalSave')?.addEventListener('click', async () => {
    const id = ($('vfxCodeId')?.value || '').trim();
    const code = $('vfxCodeEditor')?.value || '';
    try {
      const saved = await ctx.api.vfxSaveScript({ id, code });
      await refreshCatalog();
      vfxState.category = 'custom';
      renderCategories();
      await selectPreset({ id: saved.id, builtin: false });
      $('vfxCodeModal')?.classList.remove('open');
      ctx.toast(`Saved custom VFX "${saved.id}"`);
    } catch (err) {
      ctx.toast(`Save script error: ${err.message}`, true);
    }
  });
}

function matchActiveSpritePalette(showToast) {
  const proj = ctx?.state?.project;
  if (!proj) {
    if (showToast) ctx?.toast('No active sprite on canvas', true);
    return;
  }
  const rgba = flattenProjectFrame(proj.current || 0, proj.w, proj.h);
  const pal = extractSpritePalette(rgba, proj.w, proj.h, 7);
  if (!pal || !pal.length) {
    if (showToast) ctx?.toast('Active canvas has no visible pixels', true);
    return;
  }
  vfxState.customPalette = pal;
  vfxState.paletteId = 'sprite';
  if ($('vfxPalette')) $('vfxPalette').value = 'sprite';
  rebuildVfxFrames();
  if (showToast) ctx?.toast(`Matched ${pal.length} colors from active sprite`);
}

export async function remixVfxAsset(rec) {
  const pid = rec?.preset_id;
  if (!pid) return;
  const p = rec.params || {};
  if (p.scale != null) {
    vfxState.scale = Number(p.scale) || 1;
    if ($('vfxScale')) $('vfxScale').value = String(vfxState.scale);
    if ($('vfxScaleVal')) $('vfxScaleVal').textContent = `${vfxState.scale.toFixed(2)}×`;
  }
  if (p.offsetX != null) {
    vfxState.offsetX = Number(p.offsetX) || 0;
    if ($('vfxOffsetX')) $('vfxOffsetX').value = String(vfxState.offsetX);
  }
  if (p.offsetY != null) {
    vfxState.offsetY = Number(p.offsetY) || 0;
    if ($('vfxOffsetY')) $('vfxOffsetY').value = String(vfxState.offsetY);
  }
  if (rec.seed != null) {
    vfxState.seed = Number(rec.seed);
    if ($('vfxSeed')) $('vfxSeed').value = String(vfxState.seed);
  }
  const isBuiltin = vfxState.builtin.some((b) => b.id === pid);
  await selectPreset({ id: pid, builtin: isBuiltin });
}

export async function initVfxStudio(studioCtx) {
  ctx = studioCtx;
  wireControls();
  await refreshCatalog();
  await selectPreset({ id: 'fire/campfire', builtin: true });
  startPreviewLoop();
}
