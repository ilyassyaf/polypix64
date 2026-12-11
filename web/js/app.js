// UI wiring: panels, timeline, gallery, modals, export, shortcuts.
import { api, loadImage, fileToDataURL } from './api.js';
import {
  state, newProject, newLayer, resizeProject, addFrame, deleteFrame, moveFrame, selectFrame, frame, layer,
  switchDocument, setDocumentSource,
  pushUndo, markDirty, saveLocal, loadLocal, loadLocalAsync, exportProjectJSON, importProjectJSON,
  composite, undo as undoState, redo as redoState, setPixel, getPixel, rgbaToHex,
  moveLayer, mergeLayerDown, setLayerOpacity, flipLayerH, flipLayerV, rotateLayer90,
} from './state.js';
import {
  initEditor, render, fitZoom, setZoom, hooks, frameCanvas, frameDataURL, resetView,
  setMaskMode, maskActive, clearMask, hasMask, maskDataURL, maskPixelCount,
  setCompareImage, clearCompare,
  startKeyColorPick, cancelKeyColorPick,
  setMatteBrushMode, getMatteBrushMode, clearMatteBrush, hasMatteBrush, matteBrushDataURL,
  setAnimDiffMode, getAnimDiffPct,
  hasSelection, clearSelection, selectAll, deleteSelection,
  copySelection, cutSelection, pasteSelection, nudgeSelection, selectionToEditMask,
} from './editor.js';
import { initPlaytest, openPlaytest, closePlaytest, isPlaytestOpen } from './playtest.js';
import { runBen3OnImage } from './ben3.js';
import { initVfxStudio, remixVfxAsset } from './vfx/studio.js';
import { initGame } from './game.js';

const $ = (id) => document.getElementById(id);
const THEME_KEY = 'polypix64.theme.v1';
const PREFS_KEY = 'polypix64.prefs.v1';
const HOTKEYS_KEY = 'polypix64.hotkeys.v1';
const PRESETS_KEY = 'polypix64.prompt_presets.v1';
const STARTER_PRESETS = [
  { name: 'RPG Hero Sprite', prompt: 'a knight in silver armour holding a glowing sword and shield' },
  { name: 'Isometric Item Icon', prompt: 'a glowing ruby health potion in a faceted glass bottle' },
  { name: 'Seamless Dungeon Tile', prompt: 'mossy grey stone cobblestone dungeon floor' },
];
const DEFAULT_HOTKEYS = {
  pencil: 'b', eraser: 'e', fill: 'g', replace: 'c', shade: 's',
  line: 'l', rect: 'r', ellipse: 'o', eyedropper: 'i', pan: 'h',
  select: 'm', wand: 'w', lasso: 'q',
  symmetry: 'x', grid: 'k', onion: 'n', fitZoom: 'f', play: ' ',
  brushDown: '[', brushUp: ']', zoomIn: '=', zoomOut: '-',
  prevFrame: 'arrowleft', nextFrame: 'arrowright',
};
const HOTKEY_LABELS = {
  pencil: 'Pencil', eraser: 'Eraser', fill: 'Flood Fill', replace: 'Color Replace',
  shade: 'Shade', line: 'Line', rect: 'Rectangle', ellipse: 'Ellipse',
  eyedropper: 'Eyedropper', pan: 'Pan',
  select: 'Marquee Select', wand: 'Magic Wand', lasso: 'Lasso Select',
  symmetry: 'Cycle Symmetry', grid: 'Toggle Grid', onion: 'Toggle Onion Skin',
  fitZoom: 'Fit Zoom', play: 'Play / Pause', brushDown: 'Brush Size -', brushUp: 'Brush Size +',
  zoomIn: 'Zoom In', zoomOut: 'Zoom Out', prevFrame: 'Prev Frame', nextFrame: 'Next Frame',
};
let hotkeys = loadHotkeys();
let recordingAction = null;

function loadHotkeys() {
  try {
    const raw = localStorage.getItem(HOTKEYS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (parsed.symmetry === 'm' && !parsed.select) parsed.symmetry = 'x';
      return { ...DEFAULT_HOTKEYS, ...parsed };
    }
  } catch {}
  return { ...DEFAULT_HOTKEYS };
}
function saveHotkeys() {
  try { localStorage.setItem(HOTKEYS_KEY, JSON.stringify(hotkeys)); } catch {}
}
function loadPrefs() {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    if (raw) {
      const p = JSON.parse(raw);
      if (p.rightClickMode) state.rightClickMode = p.rightClickMode;
    }
  } catch {}
}
function savePrefs() {
  try { localStorage.setItem(PREFS_KEY, JSON.stringify({ rightClickMode: state.rightClickMode })); } catch {}
}
function formatKeyLabel(k) {
  if (k === ' ') return 'Space';
  if (k === 'arrowleft') return '←';
  if (k === 'arrowright') return '→';
  if (k === 'arrowup') return '↑';
  if (k === 'arrowdown') return '↓';
  return k.length === 1 ? k.toUpperCase() : k;
}
function closeContextMenu() {
  const m = $('ctxMenu');
  if (m) m.classList.remove('open');
}
function openContextMenu(x, y, items) {
  const m = $('ctxMenu');
  if (!m) return;
  m.innerHTML = '';
  items.forEach((it) => {
    if (it.sep) {
      const sep = document.createElement('div');
      sep.className = 'ctx-sep';
      m.appendChild(sep);
      return;
    }
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'ctx-item';
    b.innerHTML = `<span>${it.label}</span>${it.kbd ? `<span class="ctx-kbd">${it.kbd}</span>` : ''}`;
    b.onclick = () => { closeContextMenu(); it.action(); };
    m.appendChild(b);
  });
  m.style.maxHeight = `${Math.max(120, window.innerHeight - 16)}px`;
  m.style.overflowY = 'auto';
  m.classList.add('open');
  const rect = m.getBoundingClientRect();
  const px = Math.min(x, window.innerWidth - rect.width - 8);
  const py = Math.min(y, window.innerHeight - rect.height - 8);
  m.style.left = `${Math.max(4, px)}px`;
  m.style.top = `${Math.max(4, py)}px`;
}
let CONFIG = null;
let busy = false;
let playTimer = null;
let playDir = 1;
let saveTimer = null;
let galleryKind = '';
let galleryQuery = '';
let documentRequest = 0;
let lastBeforeUrl = '';
let comparing = false;
let peekingRaw = false;
let droppedImageDataUrl = null;
let droppedImageName = '';

// ---------------------------------------------------------------- helpers
function toast(msg, err = false) {
  const t = $('toast');
  t.textContent = msg;
  t.className = 'toast show' + (err ? ' err' : '');
  clearTimeout(t._h);
  t._h = setTimeout(() => { t.className = 'toast'; }, err ? 6000 : 2600);
}

function download(url, name) {
  const a = document.createElement('a');
  a.href = url; a.download = name;
  document.body.appendChild(a); a.click(); a.remove();
}

function downloadCanvas(canvas, name) {
  canvas.toBlob((b) => {
    const url = URL.createObjectURL(b);
    download(url, name);
    setTimeout(() => URL.revokeObjectURL(url), 4000);
  }, 'image/png');
}

function fillSelect(el, items, selected) {
  if (!el || !items) return;
  el.innerHTML = items.map((x) => `<option value="${x.id}">${x.name}</option>`).join('');
  if (selected && [...el.options].some((o) => o.value === selected)) el.value = selected;
}

function cacheBust(url) {
  if (!url) return '';
  if (/^(data|blob):/.test(url)) return url;
  return url + (url.includes('?') ? '&' : '?') + 't=' + Date.now();
}

function setSelectOrCustom(selId, customRowId, customInputId, val, originalFlag = false) {
  const sel = $(selId);
  if (!sel) return;
  if (originalFlag && [...sel.options].some((o) => o.value === 'original')) {
    sel.value = 'original';
    if (customRowId && $(customRowId)) $(customRowId).hidden = true;
    return;
  }
  if (val == null) return;
  const s = String(val);
  if ([...sel.options].some((o) => o.value === s)) {
    sel.value = s;
    if (customRowId && $(customRowId)) $(customRowId).hidden = true;
  } else if (customRowId && customInputId && [...sel.options].some((o) => o.value === 'custom')) {
    sel.value = 'custom';
    if ($(customRowId)) $(customRowId).hidden = false;
    if ($(customInputId)) $(customInputId).value = s;
  }
}

// ---------------------------------------------------------------- boot
async function boot() {
  let savedTheme = 'polypix64';
  try { savedTheme = localStorage.getItem(THEME_KEY) || savedTheme; } catch { /* storage may be disabled */ }
  document.documentElement.dataset.theme = savedTheme;
  if ($('themeSelect')) {
    $('themeSelect').value = savedTheme;
    $('themeSelect').onchange = (e) => {
      document.documentElement.dataset.theme = e.target.value;
      try { localStorage.setItem(THEME_KEY, e.target.value); } catch { /* session-only theme */ }
    };
  }
  initEditor();
  $('ctxMenu')?.addEventListener('contextmenu', (e) => e.preventDefault());
  initPlaytest({ api, state, loadImage, toast });
  initVfxStudio({ api, state, pushUndo, newLayer, render, renderPanels, saveLocal, loadHistory, useAnimation, toast, fitZoom });
  if ($('btnPlaytest')) $('btnPlaytest').onclick = openPlaytest;
  loadPrefs();
  const saved = await loadLocalAsync();
  openDocument(saved || newProject(64, 64, 10));

  hooks.onChange = () => { scheduleSave(); renderPanels(); };
  hooks.onColor = (hex) => {
    state.color = hex;
    $('colorPick').value = hex;
    renderSwatches();
    updateStatusBar();
  };
  hooks.onStatus = () => { updateMaskHint(); updateStatusBar(); };
  hooks.onHover = (cell, hex) => {
    const el = $('cursorPos');
    if (el) el.textContent = cell ? `${cell.x}, ${cell.y}` + (hex ? ` · ${hex}` : '') : '—';
  };
  hooks.onSpaceTap = () => { if (hotkeys.play === ' ') $('btnPlay')?.click(); };
  hooks.onContextMenu = (cx, cy, cell) => {
    openContextMenu(cx, cy, [
      {
        label: 'Eyedrop pixel',
        kbd: formatKeyLabel(hotkeys.eyedropper),
        action: () => {
          const p = state.project;
          if (cell.x < 0 || cell.y < 0 || cell.x >= p.w || cell.y >= p.h) return;
          const data = composite(frame(p), p.w, p.h);
          const idx = (cell.y * p.w + cell.x) * 4;
          if (data[idx + 3] > 0) hooks.onColor(rgbaToHex([data[idx], data[idx + 1], data[idx + 2]]));
        },
      },
      {
        label: 'Clear pixel',
        action: () => {
          const p = state.project;
          if (cell.x < 0 || cell.y < 0 || cell.x >= p.w || cell.y >= p.h) return;
          pushUndo(); setPixel(layer(), cell.x, cell.y, p.w, [0, 0, 0, 0]);
          markDirty(); render(); renderPanels(); scheduleSave();
        },
      },
      { label: `Cycle RMB (${RMB_LABELS[state.rightClickMode] || 'Erase'})`, action: cycleRmbMode },
      { sep: true },
      { label: 'Flip Horizontal', action: () => { flipLayerH(); render(); renderPanels(); scheduleSave(); } },
      { label: 'Flip Vertical', action: () => { flipLayerV(); render(); renderPanels(); scheduleSave(); } },
      { label: 'Rotate 90°', action: () => { if (!rotateLayer90()) toast('Rotate 90° requires square canvas', true); else { render(); renderPanels(); scheduleSave(); } } },
      { label: 'Clear Layer', kbd: 'Shift+Del', action: () => { pushUndo(); layer().data.fill(0); render(); renderPanels(); scheduleSave(); } },
      { sep: true },
      { label: 'Copy Selection', kbd: 'Ctrl+C', action: () => { if (!copySelection()) toast('Nothing selected', true); else toast('Copied'); } },
      { label: 'Cut Selection', kbd: 'Ctrl+X', action: () => { if (!cutSelection()) toast('Nothing selected', true); else { renderPanels(); toast('Cut'); } } },
      { label: 'Paste Selection', kbd: 'Ctrl+V', action: () => { if (!pasteSelection()) toast('Clipboard empty', true); else { renderPanels(); toast('Pasted'); } } },
      { label: 'Selection → Mask', action: () => { if (!selectionToEditMask()) toast('Nothing selected', true); else { $('btnMask')?.classList.add('active'); if ($('btnMask')) $('btnMask').textContent = 'Done masking'; toast('Selection applied to edit mask'); } } },
      { label: 'Clear Selection', kbd: 'Esc', action: () => clearSelection() },
      { sep: true },
      { label: 'Fit Zoom', kbd: formatKeyLabel(hotkeys.fitZoom), action: () => fitZoom() },
      { label: 'Undo', kbd: 'Ctrl+Z', action: () => undo() },
      { label: 'Redo', kbd: 'Ctrl+Shift+Z', action: () => redo() },
    ]);
  };
  document.addEventListener('pointerdown', (e) => {
    const m = $('ctxMenu');
    if (m && m.classList.contains('open') && !m.contains(e.target)) closeContextMenu();
  });

  wireTabs();
  wireTopbar();
  wireLeft();
  wireRight();
  wireTimeline();
  wireExport();
  wireModals();
  wireKeys();
  initTooltips();
  updateStatusBar();

  fitZoom();
  renderPanels();

  try {
    CONFIG = await api.config();
    fillConfigUI();
    if (CONFIG.configured === false && CONFIG.provider !== 'mock') {
      openWizard();
    }
  } catch (e) {
    toast('API unreachable: ' + e.message, true);
  }
  refreshHealth();
  loadHistory();
  setInterval(refreshHealth, 20000);
  initGame({
    toast,
    switchRightTab,
    openSprite: (rec) => useSprite(rec),
    openFrames: (rec) => useAnimation(rec),
  });
}

function fillConfigUI() {
  if (!CONFIG) return;
  const styles = $('styleChips');
  styles.innerHTML = '';
  CONFIG.styles.forEach((s, i) => {
    const b = document.createElement('button');
    b.className = 'chip' + (i === 0 ? ' active' : '');
    b.dataset.style = s.id;
    b.textContent = s.name;
    b.title = s.blurb;
    b.onclick = () => [...styles.children].forEach((c) => c.classList.toggle('active', c === b));
    styles.appendChild(b);
  });

  fillSelect($('genEra'), CONFIG.eras, '16bit');
  fillSelect($('genView'), CONFIG.views, 'side');
  fillSelect($('genShading'), CONFIG.shadings, 'auto');
  fillSelect($('genLighting'), CONFIG.lightings, 'auto');
  fillSelect($('genFacing'), CONFIG.facings, 'auto');
  fillSelect($('genNegPreset'), CONFIG.negative_presets, 'none');

  fillSelect($('animStyle'), CONFIG.styles, 'character');
  fillSelect($('animView'), CONFIG.views, 'side');
  fillSelect($('animEra'), CONFIG.eras, '16bit');
  if ($('animShading')) fillSelect($('animShading'), CONFIG.shadings, 'auto');
  if ($('animFacing')) fillSelect($('animFacing'), CONFIG.facings, 'auto');
  if ($('animNegPreset')) fillSelect($('animNegPreset'), CONFIG.negative_presets, 'none');
  fillSelect($('tileEra'), CONFIG.eras, '16bit');

  // Motion presets
  const mp = $('motionPresets');
  mp.innerHTML = '';
  (CONFIG.motion_presets || []).forEach((m) => {
    const b = document.createElement('button');
    b.className = 'chip';
    b.textContent = m.name;
    b.title = m.motion;
    b.onclick = () => {
      $('animMotion').value = m.motion;
      if ([...$('animFrames').options].some((o) => +o.value === m.frames)) $('animFrames').value = String(m.frames);
      if ([...$('animFps').options].some((o) => +o.value === m.fps)) $('animFps').value = String(m.fps);
      if ($('postAnchor')) $('postAnchor').value = 'auto';
    };
    mp.appendChild(b);
  });

  refreshPaletteSelects();

  const e = CONFIG.engine || {};
  $('genHint').textContent = `${e.model || 'engine'} · ${e.gpu || 'local'}${e.vram_total ? ` · ${e.vram_total} GB` : ''}`;
  applySettingsToUI(CONFIG.settings || {});
}

function refreshPaletteSelects() {
  if (!CONFIG) return;
  const palOpts = CONFIG.palettes.map((p) => `<option value="${p.id}">${p.name}${p.colors.length ? ` (${p.colors.length})` : ''}</option>`).join('');
  ['postPalette', 'pixelPalette', 'paletteSelect'].forEach((id) => {
    const el = $(id);
    if (!el) return;
    const prev = el.value;
    el.innerHTML = palOpts;
    if (prev && [...el.options].some((o) => o.value === prev)) el.value = prev;
  });
  if ($('postPalette') && !$('postPalette').value) $('postPalette').value = 'auto';
  if ($('pixelPalette') && !$('pixelPalette').value) $('pixelPalette').value = 'pico8';
  updateDelPalButton();
}

function updateDelPalButton() {
  const id = $('paletteSelect')?.value;
  const pal = CONFIG?.palettes.find((p) => p.id === id);
  if ($('btnDelPal')) $('btnDelPal').hidden = !(pal && pal.custom);
}

function applySettingsToUI(s) {
  if (!s) return;
  if ($('postColorSpace') && s.color_space) $('postColorSpace').value = s.color_space;
  if ($('postKeyTol') && s.key_tolerance != null) {
    $('postKeyTol').value = s.key_tolerance;
    if ($('postKeyTolVal')) $('postKeyTolVal').textContent = s.key_tolerance;
  }
  if ($('postErode') && s.erode_px != null) $('postErode').value = String(s.erode_px);
  if ($('postOutlineColor') && s.outline_color) $('postOutlineColor').value = s.outline_color;
  if ($('setPromptPrefix') && s.prompt_prefix != null) $('setPromptPrefix').value = s.prompt_prefix;
  if ($('setPromptSuffix') && s.prompt_suffix != null) $('setPromptSuffix').value = s.prompt_suffix;
}

async function refreshHealth() {
  try {
    const h = await api.health();
    const pill = $('enginePill');
    pill.className = 'engine';
    if (h.provider === 'mock') {
      pill.classList.add('ok');
      $('engineText').textContent = '9999-in-1 demo chip';
      pill.title = 'Offline procedural mock generator';
      return;
    }
    if (h.provider === 'cloud') {
      const ok = !!(h.engine && h.engine.running);
      pill.classList.add(ok ? 'ok' : 'bad');
      const prov = (h.cloud_provider || h.engine?.cloud_provider || 'cloud').toUpperCase();
      $('engineText').textContent = ok ? `Cloud · ${prov}` : `Cloud · ${prov} (no key)`;
      pill.title = `${h.engine?.url || ''} · ${h.engine?.model || ''}`;
      return;
    }
    if (!h.models_ready) {
      pill.classList.add('bad');
      $('engineText').textContent = 'model missing';
      pill.title = 'Model files not found — see README setup step 2';
      return;
    }
    if (h.engine && h.engine.running) {
      pill.classList.add('ok');
      $('engineText').textContent = h.engine.gpu ? h.engine.gpu.replace('NVIDIA GeForce ', '') : 'engine ready';
      pill.title = `${h.engine.model} · ${h.engine.vram_free || '?'} GB VRAM free`;
    } else {
      pill.classList.add('bad');
      $('engineText').textContent = 'engine asleep';
      pill.title = 'Click to boot ComfyUI';
      pill.onclick = async () => {
        toast('Booting engine…');
        await api.startEngine();
        refreshHealth();
      };
    }
  } catch (e) { /* server restarting */ }
}

function scheduleSave() {
  markDirty(); // Includes metadata-only edits (name, palette, fps and frame delays).
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => { saveLocal(); }, 500);
}

// ---------------------------------------------------------------- panels
function renderPanels() {
  renderSwatches();
  renderLayers();
  renderFrames();
  renderTags();
  $('projectName').value = state.project.name;
  $('fpsInput').value = state.project.fps;
  $('docSize').textContent = `${state.project.w} × ${state.project.h}`;
  const has = state.project.frames.some((f) => composite(f, state.project.w, state.project.h).some((v, i) => i % 4 === 3 && v > 0));
  $('emptyState').classList.toggle('hide', has);
}

function renderSwatches() {
  const box = $('swatches');
  box.innerHTML = '';
  state.project.palette.forEach((hex, idx) => {
    const d = document.createElement('div');
    d.className = 'sw' + (hex.toLowerCase() === state.color.toLowerCase() ? ' active' : '');
    d.style.background = hex;
    d.title = hex;
    d.onclick = () => { state.color = hex; $('colorPick').value = hex; renderSwatches(); updateStatusBar(); };
    d.oncontextmenu = (e) => {
      e.preventDefault();
      openContextMenu(e.clientX, e.clientY, [
        { label: `Use ${hex}`, action: () => { state.color = hex; $('colorPick').value = hex; renderSwatches(); updateStatusBar(); } },
        { label: 'Copy hex', action: () => { navigator.clipboard?.writeText(hex); toast(`Copied ${hex}`); } },
        {
          label: 'Remove swatch',
          action: () => {
            if (state.project.palette.length <= 2) { toast('Keep at least 2 swatches', true); return; }
            state.project.palette.splice(idx, 1);
            renderSwatches(); scheduleSave();
          },
        },
      ]);
    };
    box.appendChild(d);
  });
  updateAnimDiffPct();
}

function updateAnimDiffPct() {
  const el = $('postDiffPct');
  if (!el) return;
  if (!$('btnAnimDiff')?.classList.contains('active')) {
    el.textContent = '';
    return;
  }
  const pct = getAnimDiffPct();
  el.textContent = pct == null ? 'Need ≥2 frames' : `Δ ${pct}% changed vs prev`;
}

function renderLayers() {
  const box = $('layers');
  box.innerHTML = '';
  const f = frame();
  const cur = layer();
  if ($('layerOpacity') && cur) {
    $('layerOpacity').value = Math.round((cur.opacity ?? 1) * 100);
    $('layerOpVal').textContent = `${$('layerOpacity').value}%`;
  }
  f.layers.forEach((l, i) => {
    const row = document.createElement('div');
    row.className = 'layer' + (i === state.project.layer ? ' active' : '');
    row.innerHTML = `<span class="eye">${l.visible ? '◉' : '○'}</span><span class="nm">${l.name}</span><span class="op">${Math.round(l.opacity * 100)}%</span>`;
    row.onclick = (e) => {
      if (e.target.classList.contains('eye')) {
        l.visible = !l.visible;
        markDirty(); render(); renderLayers(); scheduleSave();
        return;
      }
      state.project.layer = i;
      renderLayers();
    };
    row.ondblclick = () => {
      const n = prompt('Layer name', l.name);
      if (n) { l.name = n; renderLayers(); scheduleSave(); }
    };
    row.oncontextmenu = (e) => {
      e.preventDefault();
      openContextMenu(e.clientX, e.clientY, [
        { label: l.visible ? 'Hide layer' : 'Show layer', action: () => { l.visible = !l.visible; markDirty(); render(); renderLayers(); scheduleSave(); } },
        {
          label: 'Duplicate layer',
          action: () => {
            pushUndo();
            f.layers.splice(i + 1, 0, { name: `${l.name} copy`, visible: l.visible, opacity: l.opacity, data: new Uint8ClampedArray(l.data) });
            state.project.layer = i + 1;
            render(); renderLayers(); scheduleSave();
          },
        },
        {
          label: 'Delete layer',
          action: () => {
            if (f.layers.length <= 1) { toast('Cannot delete last layer', true); return; }
            pushUndo(); f.layers.splice(i, 1);
            state.project.layer = Math.min(state.project.layer, f.layers.length - 1);
            render(); renderLayers(); scheduleSave();
          },
        },
      ]);
    };
    box.appendChild(row);
  });
}

function renderFrames() {
  const box = $('frames');
  box.innerHTML = '';
  state.project.frames.forEach((f, i) => {
    const d = document.createElement('div');
    d.className = 'frame' + (i === state.project.current ? ' active' : '');
    const c = frameCanvas(f, 1);
    c.style.maxWidth = '62px'; c.style.maxHeight = '62px';
    d.appendChild(c);
    const n = document.createElement('span');
    n.className = 'n'; n.textContent = i + 1;
    d.appendChild(n);
    if (f.duration_ms) {
      const dm = document.createElement('span');
      dm.className = 'dur';
      dm.textContent = `${f.duration_ms}ms`;
      d.appendChild(dm);
    }
    d.onclick = () => showFrame(i);
    d.oncontextmenu = (e) => {
      e.preventDefault();
      showFrame(i);
      openContextMenu(e.clientX, e.clientY, [
        { label: 'Duplicate frame', action: () => { addFrame(true); afterFrameEdit(); } },
        { label: 'Move left', action: () => { if (moveFrame(-1)) afterFrameEdit(); } },
        { label: 'Move right', action: () => { if (moveFrame(1)) afterFrameEdit(); } },
        { label: 'Delete frame', action: () => { if (deleteFrame()) afterFrameEdit(); } },
      ]);
    };
    box.appendChild(d);
  });
  if ($('frameDurInput')) {
    const curDur = frame()?.duration_ms;
    $('frameDurInput').value = curDur ? String(curDur) : '';
  }
  const add = document.createElement('div');
  add.className = 'frame add';
  add.textContent = '+';
  add.title = 'Add frame';
  add.onclick = () => { addFrame(false); afterFrameEdit(); };
  box.appendChild(add);
}

function renderTags() {
  const bar = $('tagBar');
  if (!bar) return;
  const tags = state.project.tags || [];
  bar.hidden = tags.length === 0;
  bar.innerHTML = '';
  tags.forEach((t, idx) => {
    const pill = document.createElement('span');
    pill.className = 'anim-tag';
    pill.innerHTML = `<b>${t.name}</b> <span>${t.from + 1}–${t.to + 1}</span>`;
    pill.onclick = (e) => {
      if (e.target.classList.contains('tag-x')) return;
      showFrame(t.from);
    };
    const x = document.createElement('button');
    x.type = 'button';
    x.className = 'tag-x';
    x.textContent = '×';
    x.onclick = () => {
      state.project.tags.splice(idx, 1);
      renderTags();
      scheduleSave();
    };
    pill.appendChild(x);
    pill.oncontextmenu = (e) => {
      e.preventDefault();
      const items = [
        {
          label: `Activate v${ver.v}`,
          action: async () => {
            if (ver.v === activeV || busy) return;
            try {
              busy = true;
              const updated = await api.activateAssetVersion(a.id, ver.v, a.rev ?? 1);
              await applyAssetResult(updated, { pushUndoFirst: true });
              loadHistory();
              toast(`Switched to v${ver.v}`);
            } catch (err) { toast(err.message || String(err), true); }
            finally { busy = false; }
          },
        },
      ];
      if (vers.length > 1) {
        items.push({
          label: `Delete v${ver.v}`,
          action: async () => {
            if (busy) return;
            try {
              busy = true;
              const updated = await api.deleteAssetVersion(a.id, ver.v, a.rev ?? 1);
              if (ver.v === activeV) await applyAssetResult(updated, { pushUndoFirst: true });
              else updateAssetMetadata(updated);
              loadHistory();
              toast(`Removed v${ver.v}`);
            } catch (err) { toast(err.message || String(err), true); }
            finally { busy = false; }
          },
        });
      }
      openContextMenu(e.clientX, e.clientY, items);
    };
    bar.appendChild(pill);
  });
}

function showFrame(index) {
  selectFrame(index);
  render(); renderLayers(); renderFrames();
}

function afterFrameEdit() {
  render(); renderPanels(); scheduleSave();
}

// ---------------------------------------------------------------- left panel
function wireTabs() {
  document.querySelectorAll('.tab').forEach((t) => {
    t.onclick = () => {
      document.querySelectorAll('.tab').forEach((x) => x.classList.toggle('active', x === t));
      document.querySelectorAll('.tabpane').forEach((p) => p.classList.toggle('active', p.dataset.pane === t.dataset.tab));
      switchRightTab('gen');
    };
  });
  if ($('animAdvanced')) {
    $('animAdvanced').onchange = () => $('animAdvancedBox')?.classList.toggle('on', $('animAdvanced').checked);
  }
  if ($('animRawPrompt')) {
    $('animRawPrompt').onchange = () => $('animPrompt')?.classList.toggle('raw-active', $('animRawPrompt').checked);
  }
  if ($('animNegPreset')) {
    $('animNegPreset').onchange = () => {
      const p = CONFIG?.negative_presets?.find((x) => x.id === $('animNegPreset').value);
      if (p && $('animNegative')) $('animNegative').value = p.prompt;
    };
  }
  if ($('btnAnimPreviewPrompt')) {
    $('btnAnimPreviewPrompt').onclick = async () => {
      const out = $('animPromptPreviewText');
      if (!out) return;
      const isVid = $('animVideo')?.checked && !$('animTurnaround')?.checked;
      const post = readPostParams();
      const res = await api.promptPreview({
        kind: isVid ? 'video' : 'sheet',
        prompt: $('animPrompt').value.trim() || $('genPrompt').value.trim() || 'knight',
        motion: $('animMotion').value,
        frames: parseInt($('animFrames').value, 10) || 6,
        style: $('animStyle').value,
        view: $('animView').value,
        size: post.size,
        colors: post.colors,
        era: $('animEra').value,
        shading: $('animShading')?.value || 'auto',
        facing: $('animFacing')?.value || 'auto',
        impact: post.impact,
        anchor: post.anchor,
        raw_prompt: $('animRawPrompt')?.checked || false,
      });
      out.textContent = res.prompt;
      out.hidden = false;
    };
  }
  $('genAdvanced').onchange = () => $('advancedBox').classList.toggle('on', $('genAdvanced').checked);
  $('genNegPreset').onchange = () => {
    const p = CONFIG?.negative_presets?.find((x) => x.id === $('genNegPreset').value);
    if (p) $('genNegative').value = p.prompt;
  };
  const syncAnimModes = (changed) => {
    if (changed === 'video' && $('animVideo')?.checked) {
      if ($('animTurnaround')) $('animTurnaround').checked = false;
      if ($('animPack')) $('animPack').checked = false;
      if ($('animCharPack')) $('animCharPack').checked = false;
    } else if (changed === 'turn' && $('animTurnaround')?.checked) {
      if ($('animVideo')) $('animVideo').checked = false;
      if ($('animPack')) $('animPack').checked = false;
      if ($('animCharPack')) $('animCharPack').checked = false;
    } else if (changed === 'pack' && $('animPack')?.checked) {
      if ($('animVideo')) $('animVideo').checked = false;
      if ($('animTurnaround')) $('animTurnaround').checked = false;
      if ($('animCharPack')) $('animCharPack').checked = false;
    } else if (changed === 'charpack' && $('animCharPack')?.checked) {
      if ($('animVideo')) $('animVideo').checked = false;
      if ($('animTurnaround')) $('animTurnaround').checked = false;
      if ($('animPack')) $('animPack').checked = false;
    }
    if ($('videoOpts')) $('videoOpts').hidden = !($('animVideo')?.checked);
    if ($('turnOpts')) $('turnOpts').hidden = !($('animTurnaround')?.checked);
    if ($('packOpts')) $('packOpts').hidden = !($('animPack')?.checked);
    if ($('charPackOpts')) $('charPackOpts').hidden = !($('animCharPack')?.checked);
  };
  if ($('animVideo')) $('animVideo').onchange = () => syncAnimModes('video');
  if ($('animTurnaround')) $('animTurnaround').onchange = () => syncAnimModes('turn');
  if ($('animPack')) $('animPack').onchange = () => syncAnimModes('pack');
  if ($('animCharPack')) $('animCharPack').onchange = () => syncAnimModes('charpack');
  if ($('btnPackPreviewTurn')) {
    $('btnPackPreviewTurn').onclick = async () => {
      const prompt = $('animPrompt').value.trim() || $('genPrompt').value.trim() || state.activeAsset?.title?.trim() || '';
      const fromCanvas = $('animPackFromCanvas')?.checked;
      if (!prompt && !fromCanvas) {
        $('animPrompt')?.focus();
        toast('Describe the subject or check start from canvas first', true);
        return;
      }
      const post = readPostParams();
      const packRaw = $('animPackDirs')?.value || '4';
      const isIsoPack = packRaw === '4_iso';
      const dirs = isIsoPack ? 4 : (parseInt(packRaw, 10) || 4);
      await withBusy($('btnPackPreviewTurn'), 'Turnaround', async () => {
        const rec = await api.turnaround({
          prompt: prompt || 'character sprite',
          directions: dirs,
          iso_diagonals: isIsoPack,
          mode: $('animTurnMode')?.value || 'video_360',
          video_size: parseInt($('animVideoSize')?.value, 10) || 512,
          strength: parseFloat($('animTurnStr')?.value) || 0.65,
          image_b64: fromCanvas ? frameDataURL() : null,
          source_asset_id: (fromCanvas && $('animUseRawSource')?.checked && state.activeAsset?.id) ? state.activeAsset.id : null,
          size: post.size,
          original_resolution: post.original_resolution,
          colors: post.colors,
          style: $('animStyle').value,
          era: $('animEra').value,
          shading: $('animShading')?.value || 'auto',
          color_space: post.color_space,
          dither_method: post.dither_method,
          outline: false,
          outline_mode: 'none',
          outline_color: post.outline_color,
          keep_palette: post.keep_palette || !!fromCanvas,
          anchor: post.anchor === 'auto' ? 'bottom_center' : post.anchor,
          stabilize: post.stabilize,
          key_tolerance: post.key_tolerance,
          erode_px: post.erode_px,
          non_humanoid: $('animNonHumanoid')?.checked || false,
          negative_prompt: $('animNegative')?.value.trim() || null,
          seed: $('animSeed').value ? parseInt($('animSeed').value, 10) : null,
        });
        await useAnimation(rec);
        if ($('animPackUseTurn')) $('animPackUseTurn').checked = true;
        toast(`Turnaround plates ready (${dirs} dirs) — inspect/edit frames, then click Generate animation.`);
        loadHistory();
      });
    };
  }
  $('pixelColors').oninput = () => { $('pixelColorsVal').textContent = $('pixelColors').value; };
  if ($('pixelWidth')) $('pixelWidth').onchange = () => {
    if ($('pixelCustomRow')) $('pixelCustomRow').hidden = $('pixelWidth').value !== 'custom';
  };
  if ($('genRawPrompt')) {
    $('genRawPrompt').onchange = () => $('genPrompt')?.classList.toggle('raw-active', $('genRawPrompt').checked);
  }
  renderPromptPresets();
  if ($('genPromptPreset')) {
    $('genPromptPreset').onchange = () => {
      const idx = parseInt($('genPromptPreset').value, 10);
      const list = loadPromptPresets();
      if (!isNaN(idx) && list[idx]) $('genPrompt').value = list[idx].prompt;
    };
  }
  if ($('btnSavePreset')) {
    $('btnSavePreset').onclick = () => {
      const p = $('genPrompt').value.trim();
      if (!p) { toast('Write a prompt first', true); return; }
      const name = window.prompt('Preset name:', p.slice(0, 24))?.trim();
      if (!name) return;
      const list = loadPromptPresets();
      const existing = list.findIndex((x) => x.name.toLowerCase() === name.toLowerCase());
      if (existing >= 0) list[existing].prompt = p;
      else list.push({ name, prompt: p });
      savePromptPresets(list);
      renderPromptPresets(existing >= 0 ? existing : list.length - 1);
      toast(`Saved preset "${name}"`);
    };
  }
  if ($('btnDelPreset')) {
    $('btnDelPreset').onclick = () => {
      const idx = parseInt($('genPromptPreset')?.value, 10);
      if (isNaN(idx)) return;
      const list = loadPromptPresets();
      if (!list[idx]) return;
      const removed = list.splice(idx, 1)[0];
      savePromptPresets(list);
      renderPromptPresets();
      toast(`Removed preset "${removed.name}"`);
    };
  }
}

function loadPromptPresets() {
  try {
    const raw = localStorage.getItem(PRESETS_KEY);
    if (raw) return JSON.parse(raw);
  } catch {}
  return [...STARTER_PRESETS];
}
function savePromptPresets(list) {
  try { localStorage.setItem(PRESETS_KEY, JSON.stringify(list)); } catch {}
}
function renderPromptPresets(selectedIdx = '') {
  const sel = $('genPromptPreset');
  if (!sel) return;
  const list = loadPromptPresets();
  sel.innerHTML = '<option value="">Prompt presets…</option>' + list.map((p, i) => `<option value="${i}">${p.name}</option>`).join('');
  if (selectedIdx !== '') sel.value = String(selectedIdx);
}

function readPostDims() {
  const sVal = $('postSize')?.value || '64';
  const hVal = $('postHeight')?.value || '0';
  const cw = Math.max(8, Math.min(1024, parseInt($('postCustomW')?.value, 10) || 256));
  const ch = Math.max(8, Math.min(1024, parseInt($('postCustomH')?.value, 10) || 256));
  const original_resolution = sVal === 'original';
  const size = original_resolution ? 1024 : (sVal === 'custom' ? cw : (parseInt(sVal, 10) || 64));
  const height = hVal === 'custom' ? ch : (parseInt(hVal, 10) > 0 ? parseInt(hVal, 10) : null);
  return { size, height, original_resolution };
}

function readPostParams() {
  const { size, height, original_resolution } = readPostDims();
  const omode = $('postOutlineMode')?.value || 'auto';
  return {
    size,
    height,
    original_resolution,
    colors: parseInt($('postColors')?.value || '24', 10) || 24,
    palette: $('postPalette')?.value || 'auto',
    color_space: $('postColorSpace')?.value || 'oklab',
    outline_mode: omode === 'auto' ? null : omode,
    outline_mode_raw: omode,
    outline: omode !== 'none',
    outline_color: $('postOutlineColor')?.value || '#14121f',
    outline_corners: $('postOutlineCorners')?.checked || false,
    dither_method: $('postDitherMethod')?.value || 'none',
    dither: ($('postDitherMethod')?.value || 'none') !== 'none',
    dither_strength: parseFloat($('postDitherStrength')?.value || '1.0') || 1.0,
    snap_mode: $('postSnapMode')?.value || 'auto',
    symmetry: $('postSymmetry')?.value || 'none',
    anchor: $('postAnchor')?.value || 'auto',
    majority_passes: $('postMajority')?.checked ? 1 : 0,
    despeckle_strength: $('postDespeckle')?.checked ? 1 : 0,
    key_mode: $('postKeyMode')?.value || 'smart',
    key_color: postKeyColorIsAuto ? 'auto' : ($('postKeyColor')?.value || 'auto'),
    key_tolerance: parseInt($('postKeyTol')?.value || '52', 10) || 52,
    erode_px: parseInt($('postErode')?.value || '1', 10) || 0,
    anti_boil: parseFloat($('postAntiBoil')?.value || '0') || 0,
    stabilize: $('postStabilize')?.checked ?? true,
    impact: $('postImpact')?.checked ?? true,
    keep_palette: $('postLockPalette')?.checked || false,
    tile_mode: $('postTileMode')?.value || 'mirror',
    tile_band: parseFloat($('postTileBand')?.value || '0.22') || 0.22,
    tile_layout: $('postAutoLayout')?.value || '16',
    tile_edge: $('postAutoEdge')?.value || 'flat_blend',
    tile_bg: $('postAutoBg')?.value || 'transparent',
    tile_pot: $('postTilePot')?.checked || false,
  };
}

function switchRightTab(tab) {
  document.querySelectorAll('.rtab').forEach((b) => b.classList.toggle('active', b.dataset.rtab === tab));
  document.querySelectorAll('.rtabpane').forEach((p) => p.classList.toggle('active', p.dataset.rp === tab));
  if (tab === 'post' || tab === 'asset') $('rightPanel')?.classList.add('open');
}

function readPixelWidth() {
  const v = $('pixelWidth')?.value || '64';
  if (v === 'custom') return Math.max(8, Math.min(1024, parseInt($('pixelCustomW')?.value, 10) || 256));
  return parseInt(v, 10) || 64;
}

function updateMaskHint() {
  const n = maskPixelCount();
  if (!maskActive()) {
    $('maskHint').textContent = n
      ? `Mask paused (${n} px painted). Right-click erases mask pixels.`
      : 'Mask off — the whole sprite may change. Right-click erases mask pixels.';
  } else {
    $('maskHint').textContent = `Mask active (${n} px). Left-drag paints, right-drag erases.`;
  }
}

function wireLeft() {
  $('btnGenerate').dataset.label = 'Generate sprite';
  $('btnGenerate').onclick = generate;
  $('btnCancelGen').onclick = async () => { await api.interrupt(); toast('Interrupt requested'); };
  $('btnPreviewPrompt').onclick = async () => {
    const p = $('genPrompt').value.trim();
    if (!p) { toast('Write a prompt first', true); return; }
    const post = readPostParams();
    const r = await api.promptPreview({
      kind: 'sprite', prompt: p, style: currentStyle(), view: $('genView').value,
      size: post.size, height: post.height, colors: post.colors,
      extra: $('genExtra').value, backdrop: $('genBackdrop').value,
      era: $('genEra').value, shading: $('genShading').value,
      lighting: $('genLighting').value, facing: $('genFacing').value,
      raw_prompt: $('genRawPrompt')?.checked || false,
      neutral_pose: $('genNeutralPose')?.checked || false,
      grid_guide: $('genGridGuide')?.checked || false,
    });
    const el = $('promptPreviewText');
    el.textContent = r.prompt;
    el.hidden = false;
  };

  $('btnAnimate').dataset.label = 'Generate animation';
  $('btnAnimate').onclick = animate;
  if ($('btnCancelAnim')) {
    $('btnCancelAnim').onclick = async () => {
      await api.cancelEngine();
      await api.interrupt();
      toast('Animation cancel requested');
    };
  }
  if ($('btnEnhanceMotion')) {
    $('btnEnhanceMotion').onclick = async () => {
      try {
        const res = await api.enhanceMotion({
          prompt: $('animPrompt').value.trim() || $('genPrompt').value.trim(),
          motion: $('animMotion').value.trim(),
          style: $('animStyle').value,
          view: $('animView').value,
          loop: $('animLoop')?.checked ?? true,
        });
        if (res && res.motion) {
          $('animMotion').value = res.motion;
          $('animMotion').focus();
          toast('Motion prompt enhanced');
        }
      } catch (e) {
        toast('Enhance failed: ' + (e.message || e), true);
      }
    };
  }
  if ($('animLoop') && $('animLoopLock')) {
    const syncLoopLock = () => {
      $('animLoopLock').disabled = !$('animLoop').checked;
    };
    $('animLoop').onchange = syncLoopLock;
    syncLoopLock();
  }
  if ($('btnReprocessPost')) $('btnReprocessPost').onclick = () => runReprocess($('btnReprocessPost'), buildUnifiedReprocessPayload);
  if ($('postKeyMode')) {
    $('postKeyMode').onchange = () => syncBen3Box();
  }
  if ($('btnDownloadBen3')) {
    $('btnDownloadBen3').onclick = async () => {
      try {
        $('btnDownloadBen3').disabled = true;
        await api.ben3Download();
        await refreshBen3Status();
      } catch (e) {
        toast('BEN3 download failed: ' + (e.message || e), true);
        $('btnDownloadBen3').disabled = false;
      }
    };
  }
  if ($('btnRerunBen3')) {
    $('btnRerunBen3').onclick = () => {
      forceRerunBen3 = true;
      runReprocess($('btnRetryBg') || $('btnReprocessPost'), buildUnifiedReprocessPayload);
    };
  }
  if ($('btnPostPeekRaw')) $('btnPostPeekRaw').onclick = () => $('btnPeekRaw')?.click();
  if ($('postKeyColor')) {
    $('postKeyColor').oninput = () => setPostKeyColor($('postKeyColor').value);
    $('postKeyColor').onchange = () => setPostKeyColor($('postKeyColor').value);
  }
  if ($('btnKeyColorAuto')) $('btnKeyColorAuto').onclick = () => setPostKeyColor('auto');
  if ($('btnPickKeyColor')) {
    $('btnPickKeyColor').onclick = () => {
      if ($('btnPickKeyColor').classList.contains('active')) {
        cancelKeyColorPick();
        return;
      }
      const a = state.activeAsset;
      const rawUrl = a?.source_url || (Array.isArray(a?.raw_frame_urls) && a.raw_frame_urls[0]) || '';
      if (!rawUrl) { toast('Load a raw-backed asset first', true); return; }
      const wasPeeking = peekingRaw;
      if (!wasPeeking) setCompareImage(rawUrl);
      $('btnPickKeyColor').classList.add('active');
      toast('Click background on raw image to pick chroma key (Esc to cancel)');
      startKeyColorPick(
        (hex) => {
          $('btnPickKeyColor')?.classList.remove('active');
          setPostKeyColor(hex);
          if (!wasPeeking) clearCompare();
          toast('Chroma key set to ' + hex.toUpperCase());
        },
        () => {
          $('btnPickKeyColor')?.classList.remove('active');
          if (!wasPeeking) clearCompare();
        },
      );
    };
  }
  if ($('btnRetryBg')) {
    $('btnRetryBg').onclick = () => runReprocess($('btnRetryBg'), () => ({
      ...buildUnifiedReprocessPayload(),
      label: 'bg-key ' + (postKeyColorIsAuto ? 'auto' : ($('postKeyColor')?.value || 'auto')),
    }));
  }
  const toggleMatteMode = (mode) => {
    const cur = getMatteBrushMode();
    if (cur === mode) {
      exitMatteBrush();
      return;
    }
    const a = state.activeAsset;
    const rawUrl = a?.source_url || (Array.isArray(a?.raw_frame_urls) && a.raw_frame_urls[0]) || '';
    if (!rawUrl) { toast('Load a raw-backed asset first', true); return; }
    if (!cur) matteWasPeeking = peekingRaw;
    if (!matteWasPeeking) setCompareImage(rawUrl);
    setMatteBrushMode(mode, () => syncReprocessButtons());
    $('btnMatteKeep')?.classList.toggle('active', mode === 'keep');
    $('btnMatteErase')?.classList.toggle('active', mode === 'erase');
    if ($('matteBrushHint')) $('matteBrushHint').textContent = mode === 'keep' ? 'Keep (Green)' : 'Erase (Red)';
    toast(mode === 'keep' ? 'Paint green on raw image to force-keep pixels (Esc to exit)' : 'Paint red on raw image to force-erase pixels (Esc to exit)');
  };
  if ($('btnMatteKeep')) $('btnMatteKeep').onclick = () => toggleMatteMode('keep');
  if ($('btnMatteErase')) $('btnMatteErase').onclick = () => toggleMatteMode('erase');
  if ($('btnAnimDiff')) {
    $('btnAnimDiff').onclick = () => {
      const on = !$('btnAnimDiff').classList.toggle('active');
      const isOn = $('btnAnimDiff').classList.contains('active');
      setAnimDiffMode(isOn);
      updateAnimDiffPct();
      if (isOn && (state.project?.frames?.length || 0) < 2) toast('Load a multi-frame animation to see frame diff');
    };
  }
  if ($('btnMatteClear')) {
    $('btnMatteClear').onclick = () => {
      clearMatteBrush();
      if (state.activeAsset?.has_matte_mask) {
        pendingClearMatte = true;
        runReprocess($('btnRetryBg') || $('btnReprocessPost'), () => ({
          ...buildUnifiedReprocessPayload(),
          label: 'clear-matte',
        }));
      } else {
        syncReprocessButtons();
      }
    };
  }
  document.querySelectorAll('[data-open-pixel-lab]').forEach((b) => {
    b.onclick = () => switchRightTab('post');
  });
  $('btnEdit').dataset.label = 'Apply edit';
  $('btnEdit').onclick = editSprite;
  $('btnMask').onclick = () => {
    const on = !maskActive();
    setMaskMode(on);
    $('btnMask').classList.toggle('active', on);
    $('btnMask').textContent = on ? 'Done masking' : 'Paint mask';
    updateMaskHint();
  };
  $('btnMaskRect').onclick = () => {
    state.maskShape = state.maskShape === 'brush' ? 'rect' : 'brush';
    $('btnMaskRect').textContent = state.maskShape === 'rect' ? 'Rect' : 'Brush';
    $('btnMaskRect').classList.toggle('active', state.maskShape === 'rect');
  };
  $('btnMaskClear').onclick = () => { clearMask(); updateMaskHint(); toast('Mask cleared'); };
  $('btnCompareBefore').onclick = () => {
    if (!lastBeforeUrl) return;
    comparing = !comparing;
    $('btnCompareBefore').classList.toggle('active', comparing);
    if (comparing) setCompareImage(lastBeforeUrl); else clearCompare();
  };

  $('btnPixelate').dataset.label = 'Pixelate image';
  $('btnPixelate').onclick = pixelate;
  if ($('btnPixelateCanvas')) {
    $('btnPixelateCanvas').dataset.label = 'Pixelate Current Canvas';
    $('btnPixelateCanvas').onclick = pixelateCanvas;
  }
  if ($('btnReprocessPixel')) $('btnReprocessPixel').onclick = () => runReprocess($('btnReprocessPixel'), buildPixelReprocessPayload);
  $('btnTile').dataset.label = 'Generate tile';
  $('btnTile').onclick = tileset;
  if ($('btnReprocessTile')) $('btnReprocessTile').onclick = () => runReprocess($('btnReprocessTile'), buildTileReprocessPayload);
  if ($('tileModeKind')) {
    const syncTileModeUi = () => {
      const mode = $('tileModeKind').value;
      const isAuto = mode === 'autotile';
      const isBiome = mode === 'biome';
      const isIso = mode === 'isometric';
      if ($('autoTileOpts')) $('autoTileOpts').hidden = !(isAuto || isBiome);
      if ($('biomeOpts')) $('biomeOpts').hidden = !isBiome;
      if ($('isoTileOpts')) $('isoTileOpts').hidden = !isIso;
      if ($('autoTileBgField')) $('autoTileBgField').hidden = isBiome;
      if ($('autoTileFromCanvasLabel')) $('autoTileFromCanvasLabel').hidden = isBiome;
      const lbl = isIso ? 'Generate isometric tile' : (isBiome ? 'Generate biome sheet' : (isAuto ? 'Generate auto-tile set' : 'Generate tile'));
      $('btnTile').dataset.label = lbl;
      const span = $('btnTile').querySelector('.lbl');
      if (span) span.textContent = lbl;
    };
    $('tileModeKind').onchange = syncTileModeUi;
    syncTileModeUi();
  }
  if ($('btnTileCancel')) {
    $('btnTileCancel').onclick = async () => {
      try { await api.cancelEngine(); toast('Cancelling batch…'); } catch {}
    };
  }
  initTilePaintGrid();
  $('animGain').oninput = () => { $('animGainVal').textContent = $('animGain').value; };
  $('btnRefresh').onclick = loadHistory;
  $('editStrength').oninput = () => { $('strengthVal').textContent = $('editStrength').value; };
}

function currentStyle() {
  const a = document.querySelector('#styleChips .chip.active');
  return a ? a.dataset.style : 'character';
}

async function withBusy(btn, label, fn, cancelBtn = null) {
  if (busy) {
    toast('Another job is already running…', true);
    return;
  }
  busy = true;
  const started = Date.now();
  const base = btn.dataset.label || btn.textContent;
  btn.classList.add('busy'); btn.disabled = true;
  if (cancelBtn) cancelBtn.hidden = false;
  const l = btn.querySelector('.lbl');
  let progState = null;
  const renderLabel = () => {
    const secs = Math.round((Date.now() - started) / 1000);
    if (l) {
      if (progState && progState.active && progState.stage) {
        const pct = progState.percent ? ` (${progState.percent}%)` : '';
        const batch = progState.batch_total > 1 ? `[${progState.batch_index}/${progState.batch_total} ${progState.batch_label}] ` : '';
        l.textContent = `${batch}${progState.stage}${pct} · ${secs}s`;
      } else {
        l.textContent = `${label} ${secs}s`;
      }
    }
  };
  const tick = setInterval(renderLabel, 1000);
  const poll = setInterval(async () => {
    try {
      const p = await api.progress();
      progState = p;
      if (p && p.active) {
        btn.style.setProperty('--prog', `${p.percent || 0}%`);
      } else {
        btn.style.removeProperty('--prog');
      }
      renderLabel();
    } catch {}
  }, 500);
  if (l) l.textContent = label;
  try {
    await fn();
  } catch (e) {
    toast(e.message || String(e), true);
  } finally {
    clearInterval(tick);
    clearInterval(poll);
    busy = false;
    btn.classList.remove('busy'); btn.disabled = false;
    btn.style.removeProperty('--prog');
    if (cancelBtn) cancelBtn.hidden = true;
    if (l) l.textContent = base;
  }
}

async function generate() {
  const prompt = $('genPrompt').value.trim();
  if (!prompt) { toast('Write a prompt first', true); return; }
  await withBusy($('btnGenerate'), 'Generating', async () => {
    const post = readPostParams();
    const body = {
      prompt,
      raw_prompt: $('genRawPrompt')?.checked || false,
      neutral_pose: $('genNeutralPose')?.checked || false,
      grid_guide: $('genGridGuide')?.checked || false,
      original_resolution: post.original_resolution,
      style: currentStyle(),
      view: $('genView').value,
      era: $('genEra').value,
      shading: $('genShading').value,
      lighting: $('genLighting').value,
      facing: $('genFacing').value,
      backdrop: $('genBackdrop').value,
      size: post.size,
      height: post.height,
      count: parseInt($('genCount').value, 10) || 1,
      colors: post.colors,
      palette: post.palette,
      color_space: post.color_space,
      outline_mode: post.outline_mode,
      outline_color: post.outline_color,
      outline_corners: post.outline_corners,
      dither_method: post.dither_method,
      dither_strength: post.dither_strength,
      symmetry: post.symmetry,
      snap_mode: post.snap_mode,
      anchor: post.anchor === 'auto' ? 'bottom_center' : post.anchor,
      key_mode: post.key_mode,
      key_tolerance: post.key_tolerance,
      erode_px: post.erode_px,
      majority_passes: post.majority_passes,
      despeckle_strength: post.despeckle_strength,
      extra: $('genExtra').value,
      negative_prompt: $('genNegative').value.trim() || null,
      steps: $('genSteps').value ? parseInt($('genSteps').value, 10) : null,
      cfg: $('genCfg').value ? parseFloat($('genCfg').value) : null,
      lora_strength: $('genLoraStr').value ? parseFloat($('genLoraStr').value) : null,
      image_model: $('genImageModel')?.value || null,
      seed: $('genSeed').value ? parseInt($('genSeed').value, 10) : null,
    };
    const rec = await api.generate(body);
    await useSprite(rec);
    renderVariants(rec.variants || []);
    toast(`Sprite ready · ${rec.width}×${rec.height} · ${rec.palette.length} colours`);
    loadHistory();
  }, $('btnCancelGen'));
}

function renderVariants(variants) {
  const strip = $('variantStrip');
  if (!variants || variants.length <= 1) { strip.hidden = true; strip.innerHTML = ''; return; }
  strip.hidden = false;
  strip.innerHTML = '';
  variants.forEach((v, i) => {
    const d = document.createElement('div');
    d.className = 'variant-thumb' + (i === 0 ? ' active' : '');
    d.innerHTML = `<img src="${v.preview_url || v.url}" alt="variant ${i + 1}" />`;
    d.onclick = async () => {
      [...strip.children].forEach((c) => c.classList.toggle('active', c === d));
      await useSprite(v);
    };
    strip.appendChild(d);
  });
}

async function editSprite() {
  const instruction = $('editPrompt').value.trim();
  if (!instruction) { toast('Describe the change first', true); return; }
  await withBusy($('btnEdit'), 'Editing', async () => {
    const owner = state.project, target = layer();
    const stillEditing = () => state.project === owner && layer() === target;
    clearCompare();
    comparing = false;
    $('btnCompareBefore').classList.remove('active');
    const masked = hasMask();
    const post = readPostParams();
    const payload = {
      image_b64: frameDataURL(),
      instruction,
      strength: parseFloat($('editStrength').value),
      colors: post.colors,
      palette: post.palette,
      dither_method: post.dither_method,
      color_space: post.color_space,
      keep_palette: $('editKeepPalette').checked,
      blend_palette: $('editBlendPalette')?.checked || false,
      outline: post.outline_mode_raw !== 'none' && post.outline_mode_raw !== 'auto',
      outline_mode: post.outline_mode,
      outline_color: post.outline_color,
      key_tolerance: post.key_tolerance,
      seed: $('editSeed').value ? parseInt($('editSeed').value, 10) : null,
    };
    if (masked) payload.mask_b64 = maskDataURL();
    const rec = await api.edit(payload);
    if (!stillEditing()) { loadHistory(); return; }

    if (rec.width === state.project.w && rec.height === state.project.h) {
      const img = await loadImage(cacheBust(rec.url));
      const c = document.createElement('canvas');
      c.width = rec.width; c.height = rec.height;
      const x = c.getContext('2d');
      x.imageSmoothingEnabled = false;
      x.drawImage(img, 0, 0);
      const data = x.getImageData(0, 0, c.width, c.height).data;
      if (!stillEditing()) { loadHistory(); return; }
      pushUndo();
      target.data.set(data);
      if (rec.palette && rec.palette.length) {
        state.project.palette = [...new Set([...rec.palette, ...state.project.palette])].slice(0, 48);
      }
      render(); renderPanels(); scheduleSave();
      setDocumentSource(rec);
      refreshSourceUI();
      toast('Edited · Ctrl+Z to revert');
    } else {
      await useSprite(rec);
      toast(`Edited · ${rec.width}×${rec.height}`);
    }
    if (masked) {
      clearMask();
      setMaskMode(false);
      $('btnMask').classList.remove('active');
      $('btnMask').textContent = 'Paint mask';
      updateMaskHint();
    }
    loadHistory();
  });
}

async function tileset() {
  const modeKind = $('tileModeKind')?.value || 'single';
  const autoMode = modeKind === 'autotile';
  const biomeMode = modeKind === 'biome';
  const isoMode = modeKind === 'isometric';
  const fromCanvas = (autoMode && $('autoTileFromCanvas')?.checked) || (isoMode && $('isoFromCanvas')?.checked);
  const subject = $('tilePrompt').value.trim();
  if (!subject && !fromCanvas) { toast('Describe the material first', true); return; }
  if ($('biomeExportLinks')) $('biomeExportLinks').hidden = true;
  if ($('isoExportLinks')) $('isoExportLinks').hidden = true;
  if ($('btnTileCancel')) $('btnTileCancel').hidden = !biomeMode;
  try {
    await withBusy($('btnTile'), isoMode ? 'Baking Iso' : (biomeMode ? 'Baking Biome' : (autoMode ? 'Auto-Tiling' : 'Tiling')), async () => {
      const post = readPostParams();
      let rec;
      if (isoMode) {
        let image_b64 = null;
        if (fromCanvas) {
          const cur = frame();
          if (!cur) { toast('No active canvas frame', true); return; }
          image_b64 = frameCanvas(cur, 1).toDataURL('image/png');
        }
        const om = post.outline_mode_raw === 'auto' ? 'dark' : post.outline_mode_raw;
        rec = await api.isoTile({
          prompt: subject,
          side_prompt: $('isoSidePrompt')?.value.trim() || '',
          size: post.size,
          thickness: parseInt($('isoThickness')?.value || '16', 10),
          colors: post.colors,
          palette: post.palette,
          era: $('tileEra').value,
          mode: post.tile_mode,
          band: post.tile_band,
          outline: om !== 'none',
          outline_mode: om,
          outline_color: post.outline_color,
          dither: post.dither,
          dither_method: post.dither_method,
          color_space: post.color_space,
          seed: $('tileSeed').value ? parseInt($('tileSeed').value, 10) : null,
          image_b64,
        });
        if ($('isoExportLinks')) {
          if ($('dlIsoTsx') && rec.tiled_tsx_url) $('dlIsoTsx').href = rec.tiled_tsx_url;
          if ($('dlIsoTres') && rec.godot_tres_url) $('dlIsoTres').href = rec.godot_tres_url;
          $('isoExportLinks').hidden = false;
        }
        toast(`Isometric ${rec.tile_width}×${rec.height} (${rec.thickness}px depth)`);
      } else if (biomeMode) {
        rec = await api.biomeTileset({
          prompt: subject,
          path_prompt: $('biomePathPrompt')?.value.trim() || '',
          props_prompt: $('biomePropsPrompt')?.value.trim() || '',
          size: post.size,
          colors: post.colors,
          palette: post.palette,
          era: $('tileEra').value,
          mode: post.tile_mode,
          band: post.tile_band,
          layout: post.tile_layout,
          edge_style: post.tile_edge,
          variants: parseInt($('biomeVariants')?.value || '2', 10),
          props: parseInt($('biomeProps')?.value || '3', 10),
          power_of_two: post.tile_pot,
          dither: post.dither,
          dither_method: post.dither_method,
          color_space: post.color_space,
          seed: $('tileSeed').value ? parseInt($('tileSeed').value, 10) : null,
        });
        if ($('biomeExportLinks')) {
          if ($('dlBiomeJson') && rec.biome_json_url) $('dlBiomeJson').href = rec.biome_json_url;
          if ($('dlBiomeTsx') && rec.tiled_tsx_url) $('dlBiomeTsx').href = rec.tiled_tsx_url;
          if ($('dlBiomeTres') && rec.godot_tileset_url) $('dlBiomeTres').href = rec.godot_tileset_url;
          $('biomeExportLinks').hidden = false;
        }
        toast(`Biome ${rec.tile_count} tiles (${rec.layout}) · ${rec.width}×${rec.height}`);
      } else if (autoMode) {
        let image_b64 = null;
        if (fromCanvas) {
          const cur = frame();
          if (!cur) { toast('No active canvas frame to autotile', true); return; }
          image_b64 = frameCanvas(cur, 1).toDataURL('image/png');
        }
        rec = await api.autotile({
          prompt: subject,
          size: post.size,
          colors: post.colors,
          palette: post.palette,
          era: $('tileEra').value,
          mode: post.tile_mode,
          band: post.tile_band,
          layout: post.tile_layout,
          edge_style: post.tile_edge,
          bg: post.tile_bg,
          dither: post.dither,
          dither_method: post.dither_method,
          color_space: post.color_space,
          seed: $('tileSeed').value ? parseInt($('tileSeed').value, 10) : null,
          image_b64,
        });
        toast(`Auto-Tile ${rec.layout} (${rec.edge_style}) · ${rec.tile_count} tiles · ${rec.width}×${rec.height}`);
      } else {
        rec = await api.tileset({
          prompt: subject,
          size: post.size,
          colors: post.colors,
          palette: post.palette,
          era: $('tileEra').value,
          mode: post.tile_mode,
          band: post.tile_band,
          preview_layout: $('tileLayout').value,
          dither: post.dither,
          dither_method: post.dither_method,
          color_space: post.color_space,
          seed: $('tileSeed').value ? parseInt($('tileSeed').value, 10) : null,
        });
        toast(`Tile ${rec.width}×${rec.height} · ${rec.mode} · seam ${rec.seam.score}`);
      }
      const img = $('tilePreviewImg');
      img.src = cacheBust(rec.preview_url);
      if ($('tilePreviewTabs')) $('tilePreviewTabs').hidden = false;
      setTilePreviewTab('preview');
      await setupTilePaintGrid(rec);
      await useSprite(rec);
      loadHistory();
    });
  } finally {
    if ($('btnTileCancel')) $('btnTileCancel').hidden = true;
  }
}

const DEFAULT_PAINT_GRID = [
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
  [0, 1, 1, 1, 0, 1, 1, 1, 0],
  [0, 1, 1, 1, 1, 1, 0, 1, 0],
  [0, 1, 1, 0, 0, 1, 1, 1, 0],
  [0, 1, 0, 0, 1, 1, 1, 0, 0],
  [0, 0, 0, 1, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 0, 0, 0, 0, 0],
];

const tilePaint = {
  grid: DEFAULT_PAINT_GRID.map((r) => [...r]),
  propsLayer: Array.from({ length: 7 }, () => Array(9).fill(null)),
  img: null,
  meta: null,
  biome: null,
  tileSize: 32,
  brush: 'path',
  painting: false,
  paintVal: 1,
};

function setTilePreviewTab(tab) {
  const showPaint = tab === 'paint';
  if ($('tilePreviewImg')) $('tilePreviewImg').hidden = showPaint;
  if ($('tilePaintCanvasBox')) $('tilePaintCanvasBox').hidden = !showPaint;
  if ($('btnTileTabPreview')) $('btnTileTabPreview').classList.toggle('active', !showPaint);
  if ($('btnTileTabPaint')) $('btnTileTabPaint').classList.toggle('active', showPaint);
  if (showPaint) renderTilePaintGrid();
}

function normalizeBlobMaskJS(m) {
  const n = (m & 1) !== 0, e = (m & 4) !== 0, s = (m & 16) !== 0, w = (m & 64) !== 0;
  let out = m & (1 | 4 | 16 | 64);
  if (n && e && (m & 2)) out |= 2;
  if (e && s && (m & 8)) out |= 8;
  if (s && w && (m & 32)) out |= 32;
  if (w && n && (m & 128)) out |= 128;
  return out;
}

function computeCellMask(at, gx, gy, is47) {
  let mask = 0;
  if (is47) {
    if (at(gx, gy - 1)) mask |= 1;
    if (at(gx + 1, gy - 1)) mask |= 2;
    if (at(gx + 1, gy)) mask |= 4;
    if (at(gx + 1, gy + 1)) mask |= 8;
    if (at(gx, gy + 1)) mask |= 16;
    if (at(gx - 1, gy + 1)) mask |= 32;
    if (at(gx - 1, gy)) mask |= 64;
    if (at(gx - 1, gy - 1)) mask |= 128;
    return normalizeBlobMaskJS(mask);
  }
  if (at(gx, gy - 1)) mask |= 1;
  if (at(gx + 1, gy)) mask |= 2;
  if (at(gx, gy + 1)) mask |= 4;
  if (at(gx - 1, gy)) mask |= 8;
  return mask;
}

function renderTilePaintGrid() {
  const cv = $('tilePaintCanvas');
  if (!cv) return;
  const cols = 9, rows = 7;
  const ts = tilePaint.tileSize || 32;
  if (cv.width !== cols * ts || cv.height !== rows * ts) {
    cv.width = cols * ts;
    cv.height = rows * ts;
  }
  const ctx = cv.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  ctx.clearRect(0, 0, cv.width, cv.height);
  for (let gy = 0; gy < rows; gy++) {
    for (let gx = 0; gx < cols; gx++) {
      ctx.fillStyle = ((gx + gy) & 1) === 0 ? '#1b1a28' : '#232234';
      ctx.fillRect(gx * ts, gy * ts, ts, ts);
    }
  }
  if (!tilePaint.img) return;
  const at = (gx, gy) => (gx >= 0 && gy >= 0 && gx < cols && gy < rows && tilePaint.grid[gy][gx] === 1);

  if (tilePaint.biome && Array.isArray(tilePaint.biome.tiles)) {
    const tiles = tilePaint.biome.tiles;
    const grounds = tiles.filter((t) => t.role === 'ground_base' || t.role === 'ground_variant');
    const autos = tiles.filter((t) => t.role === 'autotile_transition');
    const props = tiles.filter((t) => t.role === 'scatter_prop');
    const is47 = tilePaint.biome.autotile_layout === '47';
    for (let gy = 0; gy < rows; gy++) {
      for (let gx = 0; gx < cols; gx++) {
        if (at(gx, gy)) {
          const mask = computeCellMask(at, gx, gy, is47);
          const slot = autos.find((t) => t.mask === mask);
          if (slot) ctx.drawImage(tilePaint.img, slot.x, slot.y, ts, ts, gx * ts, gy * ts, ts, ts);
        } else if (grounds.length) {
          const gidx = (gy * cols + gx) % 4 === 1 ? ((gy * cols + gx) % grounds.length) : 0;
          const gt = grounds[gidx];
          ctx.drawImage(tilePaint.img, gt.x, gt.y, ts, ts, gx * ts, gy * ts, ts, ts);
        }
        const pIdx = tilePaint.propsLayer[gy][gx];
        if (pIdx !== null && props.length) {
          const pt = props[pIdx % props.length];
          ctx.drawImage(tilePaint.img, pt.x, pt.y, ts, ts, gx * ts, gy * ts, ts, ts);
        }
      }
    }
    return;
  }

  for (let gy = 0; gy < rows; gy++) {
    for (let gx = 0; gx < cols; gx++) {
      if (!at(gx, gy)) continue;
      if (tilePaint.meta && Array.isArray(tilePaint.meta.mask_map)) {
        const mask = computeCellMask(at, gx, gy, tilePaint.meta.layout === '47');
        const slot = tilePaint.meta.mask_map.find((s) => s.mask === mask);
        if (slot) {
          ctx.drawImage(tilePaint.img, slot.col * ts, slot.row * ts, ts, ts, gx * ts, gy * ts, ts, ts);
        }
      } else {
        ctx.drawImage(tilePaint.img, 0, 0, tilePaint.img.width, tilePaint.img.height, gx * ts, gy * ts, ts, ts);
      }
    }
  }
}

async function setupTilePaintGrid(rec) {
  tilePaint.meta = null;
  tilePaint.biome = null;
  tilePaint.tileSize = rec.tile_size || rec.size || 32;
  if (rec.biome_json_url) {
    try {
      const resp = await fetch(cacheBust(rec.biome_json_url));
      if (resp.ok) tilePaint.biome = await resp.json();
    } catch { /* ignore */ }
  } else if (rec.autotile_json_url) {
    try {
      const resp = await fetch(cacheBust(rec.autotile_json_url));
      if (resp.ok) tilePaint.meta = await resp.json();
    } catch { /* ignore */ }
  }
  if ($('tilePaintBrushes')) $('tilePaintBrushes').hidden = !tilePaint.biome;
  const src = rec.tileset_url || rec.url;
  if (src) {
    const img = new Image();
    img.onload = () => {
      tilePaint.img = img;
      renderTilePaintGrid();
    };
    img.src = cacheBust(src);
  }
}

function initTilePaintGrid() {
  if ($('btnTileTabPreview')) $('btnTileTabPreview').onclick = () => setTilePreviewTab('preview');
  if ($('btnTileTabPaint')) $('btnTileTabPaint').onclick = () => setTilePreviewTab('paint');
  if ($('tilePaintBrushes')) {
    $('tilePaintBrushes').querySelectorAll('[data-brush]').forEach((b) => {
      b.onclick = () => {
        tilePaint.brush = b.dataset.brush;
        $('tilePaintBrushes').querySelectorAll('[data-brush]').forEach((x) => x.classList.toggle('active', x === b));
      };
    });
  }
  if ($('btnTilePaintClear')) {
    $('btnTilePaintClear').onclick = () => {
      tilePaint.grid = tilePaint.grid.map((r) => r.map(() => 0));
      tilePaint.propsLayer = Array.from({ length: 7 }, () => Array(9).fill(null));
      renderTilePaintGrid();
    };
  }
  if ($('btnTilePaintReset')) {
    $('btnTilePaintReset').onclick = () => {
      tilePaint.grid = DEFAULT_PAINT_GRID.map((r) => [...r]);
      tilePaint.propsLayer = Array.from({ length: 7 }, () => Array(9).fill(null));
      renderTilePaintGrid();
    };
  }
  const cv = $('tilePaintCanvas');
  if (!cv) return;
  const paintAt = (e) => {
    const rect = cv.getBoundingClientRect();
    const gx = Math.floor(((e.clientX - rect.left) / rect.width) * 9);
    const gy = Math.floor(((e.clientY - rect.top) / rect.height) * 7);
    if (gx < 0 || gy < 0 || gx >= 9 || gy >= 7) return;
    if (tilePaint.paintVal === 0) {
      if (tilePaint.grid[gy][gx] !== 0 || tilePaint.propsLayer[gy][gx] !== null) {
        tilePaint.grid[gy][gx] = 0;
        tilePaint.propsLayer[gy][gx] = null;
        renderTilePaintGrid();
      }
      return;
    }
    if (tilePaint.biome && tilePaint.brush === 'prop') {
      const idx = (gy * 9 + gx) % 6;
      if (tilePaint.propsLayer[gy][gx] !== idx) {
        tilePaint.propsLayer[gy][gx] = idx;
        renderTilePaintGrid();
      }
    } else if (tilePaint.biome && tilePaint.brush === 'ground') {
      if (tilePaint.grid[gy][gx] !== 0 || tilePaint.propsLayer[gy][gx] !== null) {
        tilePaint.grid[gy][gx] = 0;
        tilePaint.propsLayer[gy][gx] = null;
        renderTilePaintGrid();
      }
    } else if (tilePaint.grid[gy][gx] !== 1) {
      tilePaint.grid[gy][gx] = 1;
      renderTilePaintGrid();
    }
  };
  cv.oncontextmenu = (e) => e.preventDefault();
  cv.onpointerdown = (e) => {
    tilePaint.painting = true;
    tilePaint.paintVal = (e.button === 2 || (e.buttons & 2)) ? 0 : 1;
    cv.setPointerCapture(e.pointerId);
    paintAt(e);
  };
  cv.onpointermove = (e) => {
    if (!tilePaint.painting) return;
    paintAt(e);
  };
  cv.onpointerup = () => { tilePaint.painting = false; };
  cv.onpointercancel = () => { tilePaint.painting = false; };
}

function renderAnimVariants(variants) {
  const strip = $('animVariantStrip');
  if (!strip) return;
  if (!variants || variants.length <= 1) {
    strip.hidden = true;
    strip.innerHTML = '';
    return;
  }
  strip.hidden = false;
  strip.innerHTML = '';
  variants.forEach((v, i) => {
    const d = document.createElement('div');
    d.className = 'variant-thumb' + (i === 0 ? ' active' : '');
    d.title = `Take ${i + 1}${v.seed != null ? ` · seed ${v.seed}` : ''}`;
    const imgSrc = v.gif_url || v.sheet_url || v.url;
    d.innerHTML = `<span class="take-badge">#${i + 1}</span><img src="${imgSrc}" alt="take ${i + 1}" />`;
    d.onclick = async () => {
      [...strip.children].forEach((c) => c.classList.toggle('active', c === d));
      await useAnimation(v);
    };
    strip.appendChild(d);
  });
}

async function animate() {
  let useTurn, usePack, useCharPack, useVideo, prompt, post, animOutline, lockPal, nonHumanoid, negVal;
  try {
    useTurn = $('animTurnaround')?.checked;
    usePack = !useTurn && $('animPack')?.checked;
    useCharPack = !useTurn && !usePack && $('animCharPack')?.checked;
    useVideo = !useTurn && !usePack && !useCharPack && $('animVideo')?.checked;
    prompt = $('animPrompt').value.trim() || $('genPrompt').value.trim() || state.activeAsset?.title?.trim() || '';
    const hasCanvasSource =
      (useTurn && $('animTurnFromCanvas')?.checked) ||
      (usePack && ($('animPackFromCanvas')?.checked || $('animPackUseTurn')?.checked)) ||
      (useCharPack && $('cpFromCanvas')?.checked) ||
      (useVideo && $('animFromCanvas')?.checked);
    if (!prompt && !hasCanvasSource) {
      $('animPrompt')?.focus();
      toast('Describe the subject or check a canvas mode first', true);
      return;
    }
    post = readPostParams();
    animOutline = post.outline_mode_raw === 'auto' ? 'none' : post.outline_mode_raw;
    lockPal = post.keep_palette;
    nonHumanoid = $('animNonHumanoid')?.checked || false;
    negVal = $('animNegative')?.value.trim() || null;
  } catch (e) {
    toast(e.message || String(e), true);
    return;
  }

  await withBusy($('btnAnimate'), useTurn ? 'Turnaround' : (usePack ? 'Baking Dir Pack' : (useCharPack ? 'Character Pack' : (useVideo ? 'Rendering video' : 'Animating'))), async () => {
    if (useCharPack) {
      renderAnimVariants([]);
      const cpRaw = $('cpDirs')?.value || '4';
      const isIsoCp = cpRaw === '4_iso';
      const dirs = isIsoCp ? 4 : (parseInt(cpRaw, 10) || 4);
      const actions = [];
      if ($('cpActIdle')?.checked) actions.push('idle');
      if ($('cpActWalk')?.checked) actions.push('walk');
      if ($('cpActAttack')?.checked) actions.push('attack');
      if (!actions.length) actions.push('idle', 'walk', 'attack');
      const rec = await api.characterPack({
        prompt: prompt || 'character sprite',
        attack_prompt: $('cpAttackPrompt')?.value.trim() || '',
        actions,
        directions: dirs,
        iso_diagonals: isIsoCp,
        flip_east: $('cpFlipEast')?.checked || false,
        fps: parseInt($('animFps').value, 10) || 10,
        size: post.size,
        colors: post.colors,
        palette: post.palette,
        style: $('animStyle').value,
        view: $('animView').value,
        era: $('animEra').value,
        seed: $('animSeed').value ? parseInt($('animSeed').value, 10) : null,
        use_video_for_walk: $('cpVideoWalk')?.checked ?? true,
        layout_guide: $('cpLayoutGuide')?.checked ?? true,
        attack_mode: ($('cpKeyposes')?.checked ?? true) ? 'keyposes' : 'sheet',
        image_model: $('genImageModel')?.value || null,
        grid_guide: $('genGridGuide')?.checked || false,
        image_b64: $('cpFromCanvas')?.checked ? frameDataURL() : null,
        source_asset_id: ($('cpFromCanvas')?.checked && state.activeAsset?.id) ? state.activeAsset.id : null,
        non_humanoid: nonHumanoid,
        anti_boil: post.anti_boil,
      });
      if ($('charPackExportLinks')) {
        $('charPackExportLinks').hidden = false;
        if ($('dlCharPackJson') && rec.index_json_url) $('dlCharPackJson').href = rec.index_json_url;
        if ($('dlCharPackZip') && rec.zip_url) $('dlCharPackZip').href = rec.zip_url;
      }
      if (rec.primary_animation?.frame_urls?.length) {
        await useAnimation(rec.primary_animation);
      } else {
        await useSprite(rec);
      }
      toast(`Character Pack ready · ${actions.length} actions + index.json`);
      loadHistory();
      return;
    }
    if (useTurn) {
      renderAnimVariants([]);
      const turnRaw = $('animTurnDirs')?.value || '4';
      const isIsoTurn = turnRaw === '4_iso';
      const rec = await api.turnaround({
        prompt: prompt || 'character sprite',
        directions: isIsoTurn ? 4 : (parseInt(turnRaw, 10) || 4),
        iso_diagonals: isIsoTurn,
        mode: $('animTurnMode')?.value || 'video_360',
        video_size: parseInt($('animVideoSize')?.value, 10) || 512,
        strength: parseFloat($('animTurnStr')?.value) || 0.65,
        image_b64: $('animTurnFromCanvas')?.checked ? frameDataURL() : null,
        size: post.size,
        original_resolution: post.original_resolution,
        colors: post.colors,
        style: $('animStyle').value,
        era: $('animEra').value,
        shading: $('animShading')?.value || 'auto',
        palette: post.palette,
        outline: animOutline !== 'none',
        outline_mode: animOutline,
        outline_color: post.outline_color,
        color_space: post.color_space,
        dither_method: post.dither_method,
        anchor: post.anchor === 'auto' ? 'bottom_center' : post.anchor,
        stabilize: post.stabilize,
        key_tolerance: post.key_tolerance,
        erode_px: post.erode_px,
        keep_palette: lockPal || ($('animTurnFromCanvas')?.checked ?? true),
        non_humanoid: nonHumanoid,
        raw_prompt: $('animRawPrompt')?.checked || false,
        negative_prompt: negVal,
        seed: $('animSeed').value ? parseInt($('animSeed').value, 10) : null,
        source_asset_id: ($('animTurnFromCanvas')?.checked && $('animUseRawSource')?.checked && state.activeAsset?.id) ? state.activeAsset.id : null,
      });
      await useAnimation(rec);
      toast(`${rec.directions}-dir turnaround ready (${rec.frames} frames)`);
      loadHistory();
      if (Array.isArray(rec.raw_frame_urls) && rec.raw_frame_urls.length) {
        openClipPicker();
      }
      return;
    }
    const loopOn = $('animLoop')?.checked ?? true;
    const body = {
      prompt: prompt || 'character sprite',
      motion: $('animMotion').value,
      frames: parseInt($('animFrames').value, 10),
      fps: parseInt($('animFps').value, 10),
      count: parseInt($('animCount')?.value, 10) || 1,
      size: post.size,
      original_resolution: post.original_resolution,
      colors: post.colors,
      style: $('animStyle').value,
      view: $('animView').value,
      era: $('animEra').value,
      shading: $('animShading')?.value || 'auto',
      facing: $('animFacing')?.value || 'auto',
      palette: post.palette,
      outline: animOutline !== 'none',
      outline_mode: animOutline,
      outline_color: post.outline_color,
      color_space: post.color_space,
      dither_method: post.dither_method,
      anchor: post.anchor,
      impact: post.impact,
      stabilize: post.stabilize,
      anti_boil: post.anti_boil,
      non_humanoid: nonHumanoid,
      key_tolerance: post.key_tolerance,
      erode_px: post.erode_px,
      keep_palette: lockPal,
      image_b64: lockPal ? frameDataURL() : null,
      raw_prompt: $('animRawPrompt')?.checked || false,
      negative_prompt: negVal,
      seed: $('animSeed').value ? parseInt($('animSeed').value, 10) : null,
    };
    if (usePack) {
      renderAnimVariants([]);
      const packUseVid = ($('animPackUseVideo')?.value || '1') === '1';
      const packRaw = $('animPackDirs')?.value || '4';
      const isIsoPack = packRaw === '4_iso';
      const dirs = isIsoPack ? 4 : (parseInt(packRaw, 10) || 4);
      const timeline = $('animPackUseTurn')?.checked;
      const turnaround_labels = timeline ? state.project.frames.map(f => f.direction_label) : [];
      if (timeline) {
        const expected = dirs === 8 ? ['south','south_east','east','north_east','north','north_west','west','south_west']
          : isIsoPack ? ['south_east','south_west','north_west','north_east'] : ['south','east','north','west'];
        const aliases = { front: 'south', right: 'east', back: 'north', left: 'west' };
        if (state.activeAsset?.kind !== 'turnaround' || turnaround_labels.length !== dirs ||
            !turnaround_labels.every((v, i) => (aliases[v] || v) === expected[i])) {
          throw new Error(`Timeline must be a turnaround ordered ${expected.join(', ')}. Load a matching turnaround or uncheck timeline.`);
        }
      }
      const fromCanvas = !timeline && $('animPackFromCanvas')?.checked;
      const rec = await api.animatePack({
        ...body,
        directions: dirs,
        iso_diagonals: isIsoPack,
        grid_mode: ($('animPackMode')?.value || 'grid') !== 'per_dir',
        frames_per_dir: parseInt($('animFrames').value, 10) || 6,
        use_video: packUseVid,
        image_b64: fromCanvas ? frameDataURL() : null,
        turnaround_frames_b64: timeline ? state.project.frames.map((_, i) => frameDataURL(i, 1)) : [],
        turnaround_labels,
        loop: loopOn,
        loop_lock: loopOn && ($('animLoopLock')?.checked ?? true),
        motion_gain: parseFloat($('animGain').value),
        video_size: parseInt($('animVideoSize').value, 10),
        steps: $('animVideoSteps').value ? parseInt($('animVideoSteps').value, 10) : null,
        source_asset_id: (fromCanvas && $('animUseRawSource')?.checked && state.activeAsset?.id) ? state.activeAsset.id : null,
      });
      await useAnimation(rec);
      toast(`${rec.directions}-dir pack ready (${rec.frames} frames · ${(rec.tags || []).length} tags)`);
      loadHistory();
      return;
    }
    const rec = useVideo
      ? await api.animateVideo({
          ...body,
          image_b64: ($('animFromCanvas').checked || lockPal) ? frameDataURL() : null,
          loop: loopOn,
          loop_lock: loopOn && ($('animLoopLock')?.checked ?? true),
          motion_gain: parseFloat($('animGain').value),
          video_size: parseInt($('animVideoSize').value, 10),
          steps: $('animVideoSteps').value ? parseInt($('animVideoSteps').value, 10) : null,
          source_asset_id: (($('animFromCanvas').checked || lockPal) && $('animUseRawSource')?.checked && state.activeAsset?.id) ? state.activeAsset.id : null,
        })
      : await api.animate({
          ...body,
          layout_guide: $('animLayoutGuide')?.checked || false,
          pose_template: $('animPoseTemplate')?.value || '',
          keypose_mode: $('animKeyposeMode')?.value || 'strip',
          // Key poses use the canvas sprite as the character anchor when "From Canvas" is on.
          image_b64: body.image_b64 || (($('animPoseTemplate')?.value && $('animFromCanvas')?.checked) ? frameDataURL() : null),
        });
    await useAnimation(rec);
    renderAnimVariants(rec.variants || []);
    const takeNote = rec.variants && rec.variants.length > 1 ? ` · ${rec.variants.length} takes` : '';
    toast(useVideo
      ? `${rec.frames} frames from a ${rec.video_frames}-frame Wan clip${takeNote} · ${rec.elapsed}s`
        + (rec.warnings && rec.warnings.length ? ` · ⚠ ${rec.warnings[0]}` : '')
      : `${rec.frames} frames · ${rec.fps} fps${rec.original_resolution ? ' · original' : ''}${takeNote}`);
    loadHistory();
  }, $('btnCancelAnim'));
}

async function pixelate() {
  const file = $('pixelFile')?.files[0];
  if (!file && !droppedImageDataUrl) { toast('Choose or drop an image first', true); return; }
  const dataUrl = file ? await fileToDataURL(file) : droppedImageDataUrl;
  const useBen3 = $('pixelUseBen3')?.checked || false;
  await withBusy($('btnPixelate'), useBen3 ? 'BEN3 Matting' : 'Pixelating', async () => {
    let ai_mask_b64 = null;
    let removeBg = $('pixelBg').checked;
    let keyMode = 'smart';
    if (useBen3) {
      const st = await refreshBen3Status();
      if (!st?.onnx_ready) {
        toast('Download BEN3 ONNX (~217 MB) in Finish → Key: AI (BEN3) first', true);
        return;
      }
      const res = await runBen3OnImage(dataUrl, (msg) => {
        const lbl = $('btnPixelate')?.querySelector('.lbl');
        if (lbl) lbl.textContent = msg;
      });
      ai_mask_b64 = res.maskDataUrl;
      removeBg = true;
      keyMode = 'ai_ben3';
    }
    const rec = await api.pixelate({
      image_b64: dataUrl,
      width: readPixelWidth(),
      colors: parseInt($('pixelColors').value, 10),
      palette: $('pixelPalette').value,
      snap_mode: $('pixelSnap').value,
      dither_method: $('pixelDitherMethod').value,
      outline_mode: $('pixelOutlineMode').value,
      remove_bg: removeBg,
      key_mode: keyMode,
      ai_mask_b64,
      symmetry: $('pixelSymmetry').value,
    });
    await useSprite(rec);
    $('importModal')?.classList.remove('open');
    toast(`Pixelated to ${rec.width}×${rec.height}`);
    loadHistory();
  });
}

async function pixelateCanvas() {
  await withBusy($('btnPixelateCanvas'), 'Pixelating', async () => {
    const rec = await api.pixelate({
      image_b64: frameDataURL(),
      width: readPixelWidth(),
      colors: parseInt($('pixelColors').value, 10),
      palette: $('pixelPalette').value,
      snap_mode: $('pixelSnap').value,
      dither_method: $('pixelDitherMethod').value,
      outline_mode: $('pixelOutlineMode').value,
      remove_bg: $('pixelBg').checked,
      symmetry: $('pixelSymmetry').value,
    });
    await useSprite(rec);
    $('importModal')?.classList.remove('open');
    toast(`Pixelated canvas to ${rec.width}×${rec.height}`);
    loadHistory();
  });
}

// ---------------------------------------------------------------- load assets
async function syncTileUiFromAsset(rec) {
  const isTile = ['tile', 'autotile', 'biome', 'iso_tile'].includes(rec?.kind);
  if ($('tilePreviewImg')) {
    if (isTile && rec.preview_url) {
      $('tilePreviewImg').src = cacheBust(rec.preview_url);
      $('tilePreviewImg').hidden = false;
      if ($('tilePreviewTabs')) $('tilePreviewTabs').hidden = false;
    } else {
      $('tilePreviewImg').hidden = true;
      if ($('tilePreviewTabs')) $('tilePreviewTabs').hidden = true;
    }
  }
  if ($('biomeExportLinks')) {
    if (rec?.kind === 'biome') {
      if ($('dlBiomeJson') && rec.biome_json_url) $('dlBiomeJson').href = rec.biome_json_url;
      if ($('dlBiomeTsx') && rec.tiled_tsx_url) $('dlBiomeTsx').href = rec.tiled_tsx_url;
      if ($('dlBiomeTres') && rec.godot_tileset_url) $('dlBiomeTres').href = rec.godot_tileset_url;
      $('biomeExportLinks').hidden = false;
    } else {
      $('biomeExportLinks').hidden = true;
    }
  }
  if ($('isoExportLinks')) {
    const tresUrl = rec?.godot_tres_url || rec?.godot_tileset_url;
    if (rec?.kind === 'iso_tile' && (rec.tiled_tsx_url || tresUrl)) {
      if ($('dlIsoTsx') && rec.tiled_tsx_url) $('dlIsoTsx').href = rec.tiled_tsx_url;
      if ($('dlIsoTres') && tresUrl) $('dlIsoTres').href = tresUrl;
      $('isoExportLinks').hidden = false;
    } else {
      $('isoExportLinks').hidden = true;
    }
  }
  if (isTile) {
    await setupTilePaintGrid(rec);
  }
}

async function useSprite(rec, revise = false) {
  const request = ++documentRequest;
  const img = await loadImage(cacheBust(rec.url));
  const w = rec.width, h = rec.height;
  const p = newProject(w, h, 10);
  p.name = (rec.title || 'sprite').slice(0, 40) || 'sprite';
  const c = document.createElement('canvas');
  c.width = w; c.height = h;
  const x = c.getContext('2d');
  x.imageSmoothingEnabled = false;
  x.drawImage(img, 0, 0, w, h);
  const id = x.getImageData(0, 0, w, h);
  p.frames[0].layers[0].data.set(id.data);
  if (rec.palette && rec.palette.length) p.palette = [...new Set([...rec.palette, ...p.palette])].slice(0, 64);
  if (!openDocument(p, { source: rec, revise, request })) return;
  resetView();
  fitZoom();
  renderPanels();
  render();
  saveLocal();
  await syncTileUiFromAsset(rec);
}

async function useAnimation(rec, revise = false) {
  const request = ++documentRequest;
  const urls = rec.frame_urls || [];
  if (!urls.length) throw new Error('no frames returned');
  const first = await loadImage(cacheBust(urls[0]));
  const w = first.naturalWidth || rec.size || rec.width;
  const h = first.naturalHeight || rec.size || rec.height;
  const p = newProject(w, h, rec.fps || 10);
  p.name = (rec.title || 'animation').slice(0, 40);
  p.frames = [];
  const durs = Array.isArray(rec.frame_durations) && rec.frame_durations.length === urls.length
    ? rec.frame_durations
    : null;
  const hasBeat = durs && new Set(durs).size > 1;
  for (let idx = 0; idx < urls.length; idx++) {
    const u = urls[idx];
    const img = idx === 0 ? first : await loadImage(cacheBust(u));
    const c = document.createElement('canvas');
    c.width = w; c.height = h;
    const x = c.getContext('2d');
    x.imageSmoothingEnabled = false;
    x.drawImage(img, 0, 0, w, h);
    p.frames.push({
      direction_label: rec.kind === 'turnaround' ? rec.direction_labels?.[idx] : undefined,
      duration_ms: hasBeat ? durs[idx] : null,
      layers: [{ name: 'Layer 1', visible: true, opacity: 1, data: x.getImageData(0, 0, w, h).data }],
    });
  }
  if (rec.palette) p.palette = [...new Set([...rec.palette, ...p.palette])].slice(0, 64);
  if (Array.isArray(rec.tags) && rec.tags.length) {
    p.tags = rec.tags.map((t) => ({
      name: t.name || 'tag',
      from: t.from ?? 0,
      to: t.to ?? 0,
      direction: t.direction || 'forward',
    }));
  }
  if (!openDocument(p, { source: rec, revise, request })) return;
  resetView();
  fitZoom();
  renderPanels();
  render();
  saveLocal();
}

function openDocument(p, { source = null, revise = false, request = ++documentRequest } = {}) {
  if (request !== documentRequest || !switchDocument(p, source, revise)) return false;
  if (state.playing) togglePlay();
  refreshSourceUI();
  return true;
}

async function openProjectFile(file) {
  const request = ++documentRequest;
  const data = file.name.toLowerCase().endsWith('.pp64')
    ? (await api.importPp64(file)).data : JSON.parse(await file.text());
  return request === documentRequest && openDocument(importProjectJSON(data), { request });
}

function updateAssetMetadata(rec) {
  if (!rec?.id || rec.id !== state.activeAsset?.id) return;
  setDocumentSource(rec);
  refreshSourceUI(false);
}

function refreshSourceUI(resetTools = true) {
  const rec = state.activeAsset;
  if (resetTools) {
    pendingClearMatte = false;
    forceRerunBen3 = false;
    cancelKeyColorPick();
    exitMatteBrush();
    if (hasMatteBrush()) clearMatteBrush();
  }
  clearCompare();
  comparing = false;
  lastBeforeUrl = rec?.kind === 'edit' ? `/files/${rec.id}/before.png` : '';
  if ($('btnCompareBefore')) {
    $('btnCompareBefore').hidden = !lastBeforeUrl;
    $('btnCompareBefore').classList.remove('active');
  }
  peekingRaw = false;
  if ($('btnPeekRaw')) {
    const rawUrl = rec?.source_url || (Array.isArray(rec?.raw_frame_urls) && rec.raw_frame_urls[0]) || '';
    $('btnPeekRaw').hidden = !rawUrl;
    $('btnPeekRaw').classList.remove('active');
  }
  syncClipPickerBtn();
  syncControlsFromAsset(rec);
  syncReprocessButtons();
  renderVersionBar();
}

function syncReprocessButtons() {
  const a = state.activeAsset;
  const can = !!(a && a.can_reprocess);
  const kind = a?.kind || '';
  if ($('btnReprocessPixel')) $('btnReprocessPixel').hidden = !(can && kind === 'pixelate');
  if ($('btnReprocessPost')) {
    $('btnReprocessPost').disabled = !can;
    $('btnReprocessPost').title = can
      ? `Re-process saved raw ${kind} (instant, no GPU)`
      : a?.directional_pack ? 'Legacy pack: raw motion was not saved. Existing frames and versions can still be opened and exported.'
      : 'Generate or load a raw-backed asset first';
  }
  const rawUrl = a?.source_url || (Array.isArray(a?.raw_frame_urls) && a.raw_frame_urls[0]) || '';
  if ($('btnRetryBg')) $('btnRetryBg').disabled = !can;
  if ($('btnPickKeyColor')) $('btnPickKeyColor').disabled = !rawUrl;
  if ($('btnMatteKeep')) $('btnMatteKeep').disabled = !rawUrl;
  if ($('btnMatteErase')) $('btnMatteErase').disabled = !rawUrl;
  if ($('btnMatteClear')) $('btnMatteClear').disabled = !(hasMatteBrush() || !!a?.has_matte_mask);
  syncBen3Box();
  if ($('postReadyDot')) $('postReadyDot').hidden = !can;
  if ($('postTargetHint')) {
    $('postTargetHint').textContent = can
      ? `Target: ${kind} · ${(a.title || a.id || '').slice(0, 22)}`
      : 'Defaults for next AI run';
  }
  if ($('btnPostPeekRaw')) {
    const rawUrl = a?.source_url || (Array.isArray(a?.raw_frame_urls) && a.raw_frame_urls[0]) || '';
    $('btnPostPeekRaw').hidden = !rawUrl;
  }
  const isAnim = kind === 'animation' || kind === 'turnaround';
  const isTile = ['tile', 'autotile', 'biome'].includes(kind);
  if ($('postAnimSec')) $('postAnimSec').hidden = can && !isAnim;
  if ($('postTileSec')) $('postTileSec').hidden = can && !isTile;
}

let ben3StatusCache = null;
let ben3PollTimer = 0;
let forceRerunBen3 = false;

function syncBen3Box() {
  const box = $('ben3Box');
  if (!box) return;
  const isBen3 = $('postKeyMode')?.value === 'ai_ben3';
  box.hidden = !isBen3;
  if (isBen3) refreshBen3Status();
}

async function refreshBen3Status() {
  try {
    const st = await api.ben3Status();
    ben3StatusCache = st;
    const txt = $('ben3StatusTxt');
    const dlBtn = $('btnDownloadBen3');
    const rerunBtn = $('btnRerunBen3');
    const prog = $('ben3Prog');
    const bar = $('ben3ProgBar');
    const dl = st.download;
    if (dl && dl.status === 'downloading') {
      if (txt) txt.textContent = `Downloading BEN3… ${dl.percent || 0}%`;
      if (dlBtn) { dlBtn.hidden = true; dlBtn.disabled = true; }
      if (rerunBtn) rerunBtn.hidden = true;
      if (prog) prog.hidden = false;
      if (bar) bar.style.width = `${dl.percent || 0}%`;
      if (!ben3PollTimer) {
        ben3PollTimer = setTimeout(() => { ben3PollTimer = 0; refreshBen3Status(); }, 1500);
      }
      return st;
    }
    if (prog) prog.hidden = true;
    if (st.onnx_ready) {
      const mb = Math.round((st.onnx_bytes || 0) / (1024 * 1024));
      if (txt) txt.textContent = `BEN3 Ready (${mb} MB · WebGPU/WASM)`;
      if (dlBtn) dlBtn.hidden = true;
      if (rerunBtn) rerunBtn.hidden = !(state.activeAsset?.can_reprocess);
    } else if (st.comfy_node) {
      if (txt) txt.textContent = `BEN3 Ready (ComfyUI: ${st.comfy_node.model_name})`;
      if (dlBtn) { dlBtn.hidden = false; dlBtn.disabled = false; }
      if (rerunBtn) rerunBtn.hidden = !(state.activeAsset?.can_reprocess);
    } else {
      if (txt) txt.textContent = dl?.error ? `Download error: ${dl.error}` : 'BEN3 ONNX not downloaded';
      if (dlBtn) { dlBtn.hidden = false; dlBtn.disabled = false; }
      if (rerunBtn) rerunBtn.hidden = true;
    }
    return st;
  } catch {
    return null;
  }
}

function syncControlsFromAsset(rec) {
  if (!rec) return;
  const k = rec.kind;
  if (rec.size != null || rec.original_resolution) {
    setSelectOrCustom('postSize', 'postCustomDimRow', 'postCustomW', rec.size || rec.width, !!rec.original_resolution);
  }
  if (k === 'sprite' && rec.height && rec.height !== rec.size && !rec.original_resolution) {
    setSelectOrCustom('postHeight', 'postCustomDimRow', 'postCustomH', rec.height, false);
  } else if ($('postHeight')) {
    $('postHeight').value = '0';
  }
  if (rec.colors != null && $('postColors')) {
    $('postColors').value = rec.colors;
    if ($('postColorsVal')) $('postColorsVal').textContent = rec.colors;
  }
  if (rec.palette_name && $('postPalette')) $('postPalette').value = rec.palette_name;
  if (rec.color_space && $('postColorSpace')) $('postColorSpace').value = rec.color_space;
  if (rec.outline_mode && $('postOutlineMode')) $('postOutlineMode').value = rec.outline_mode;
  else if (rec.outline != null && $('postOutlineMode')) $('postOutlineMode').value = rec.outline ? 'dark' : 'none';
  if (rec.outline_color && $('postOutlineColor')) $('postOutlineColor').value = rec.outline_color;
  if (rec.outline_corners != null && $('postOutlineCorners')) $('postOutlineCorners').checked = !!rec.outline_corners;
  if (rec.dither_method && $('postDitherMethod')) $('postDitherMethod').value = rec.dither_method;
  if (rec.dither_strength != null && $('postDitherStrength')) {
    $('postDitherStrength').value = rec.dither_strength;
    if ($('postDitherVal')) $('postDitherVal').textContent = rec.dither_strength;
  }
  if (rec.snap_mode && $('postSnapMode')) $('postSnapMode').value = rec.snap_mode;
  if (rec.symmetry && $('postSymmetry')) $('postSymmetry').value = rec.symmetry;
  if (rec.anchor && $('postAnchor') && [...$('postAnchor').options].some((o) => o.value === rec.anchor)) $('postAnchor').value = rec.anchor;
  if (rec.key_mode && $('postKeyMode')) $('postKeyMode').value = rec.key_mode;
  setPostKeyColor(rec.key_color || 'auto');
  if (rec.key_tolerance != null && $('postKeyTol')) {
    $('postKeyTol').value = rec.key_tolerance;
    if ($('postKeyTolVal')) $('postKeyTolVal').textContent = rec.key_tolerance;
  }
  if (rec.erode_px != null && $('postErode')) $('postErode').value = String(rec.erode_px);
  if (rec.majority_passes != null && $('postMajority')) $('postMajority').checked = rec.majority_passes > 0;
  if (rec.despeckle_strength != null && $('postDespeckle')) $('postDespeckle').checked = rec.despeckle_strength > 0;

  if (k === 'animation' || k === 'turnaround') {
    if (rec.fps != null && $('animFps') && [...$('animFps').options].some((o) => +o.value === rec.fps)) $('animFps').value = String(rec.fps);
    const n = rec.directional_pack ? rec.frames_per_dir : rec.frames;
    if (n != null && $('animFrames') && [...$('animFrames').options].some((o) => +o.value === n)) $('animFrames').value = String(n);
    if (rec.stabilize != null && $('postStabilize')) $('postStabilize').checked = !!rec.stabilize;
    if (rec.impact != null && $('postImpact')) $('postImpact').checked = !!rec.impact;
    if (rec.anti_boil != null && $('postAntiBoil')) {
      const ab = Number(rec.anti_boil).toFixed(2);
      $('postAntiBoil').value = ab;
      if ($('postAntiBoilVal')) $('postAntiBoilVal').textContent = ab;
    }
    if (rec.loop != null && $('animLoop')) $('animLoop').checked = !!rec.loop;
  } else if (k === 'edit') {
    if (rec.keep_palette != null && $('editKeepPalette')) $('editKeepPalette').checked = !!rec.keep_palette;
    if (rec.blend_palette != null && $('editBlendPalette')) $('editBlendPalette').checked = !!rec.blend_palette;
  } else if (k === 'tile' || k === 'autotile' || k === 'biome' || k === 'iso_tile') {
    if ($('tileModeKind')) {
      $('tileModeKind').value = k === 'tile' ? 'single' : (k === 'iso_tile' ? 'isometric' : k);
      $('tileModeKind').dispatchEvent(new Event('change'));
    }
    if (k === 'iso_tile' && rec.thickness != null && $('isoThickness')) {
      const val = String(rec.thickness);
      if (!Array.from($('isoThickness').options).some(o => o.value === val)) {
        const opt = document.createElement('option');
        opt.value = val;
        opt.textContent = `${val}px`;
        $('isoThickness').appendChild(opt);
      }
      $('isoThickness').value = val;
    }
    if (rec.mode && $('postTileMode')) $('postTileMode').value = rec.mode;
    if (rec.band != null && $('postTileBand')) {
      $('postTileBand').value = rec.band;
      if ($('postTileBandVal')) $('postTileBandVal').textContent = rec.band;
    }
    if (rec.layout && $('postAutoLayout')) $('postAutoLayout').value = String(rec.layout);
    if (rec.edge_style && $('postAutoEdge')) $('postAutoEdge').value = rec.edge_style;
    if (rec.bg && $('postAutoBg')) $('postAutoBg').value = rec.bg;
    if (rec.props != null && $('biomeProps')) $('biomeProps').value = String(rec.props);
    if (rec.power_of_two != null && $('postTilePot')) $('postTilePot').checked = !!rec.power_of_two;
  } else if (k === 'pixelate') {
    setSelectOrCustom('pixelWidth', 'pixelCustomRow', 'pixelCustomW', rec.size || rec.width, false);
    if (rec.colors != null && $('pixelColors')) { $('pixelColors').value = rec.colors; $('pixelColorsVal').textContent = rec.colors; }
    if (rec.palette_name && $('pixelPalette')) $('pixelPalette').value = rec.palette_name;
    if (rec.snap_mode && $('pixelSnap')) $('pixelSnap').value = rec.snap_mode;
    if (rec.dither_method && $('pixelDitherMethod')) $('pixelDitherMethod').value = rec.dither_method;
    if (rec.outline_mode && $('pixelOutlineMode')) $('pixelOutlineMode').value = rec.outline_mode;
    if (rec.remove_bg != null && $('pixelBg')) $('pixelBg').checked = !!rec.remove_bg;
    if (rec.symmetry && $('pixelSymmetry')) $('pixelSymmetry').value = rec.symmetry;
  }
}

async function applyAssetResult(rec, { pushUndoFirst = false } = {}) {
  if (rec.kind === 'animation' || rec.kind === 'turnaround') {
    await useAnimation(rec, pushUndoFirst);
  } else {
    await useSprite(rec, pushUndoFirst);
  }
}

function renderVersionBar() {
  const bar = $('versionBar');
  if (!bar) return;
  const a = state.activeAsset;
  const vers = a && Array.isArray(a.versions) ? a.versions : [];
  if (!a || (!vers.length && a.kind !== 'pixelate')) {
    bar.hidden = true;
    bar.innerHTML = '';
    return;
  }
  bar.hidden = false;
  bar.innerHTML = vers.length ? '<span class="ver-label">Versions</span>' : '<span class="ver-label">Pixelated</span>';
  if (a.kind === 'pixelate' && a.can_reprocess) {
    const optBtn = document.createElement('button');
    optBtn.type = 'button';
    optBtn.className = 'ver-pill';
    optBtn.textContent = '⚡ Pixelate Opts';
    optBtn.onclick = () => $('importModal')?.classList.add('open');
    bar.appendChild(optBtn);
  }
  const activeV = a.active_version || vers[vers.length - 1]?.v;
  vers.forEach((ver) => {
    const pill = document.createElement('div');
    pill.className = 'ver-pill' + (ver.v === activeV ? ' active' : '');
    pill.title = `v${ver.v} · ${ver.label}`;
    const txt = document.createElement('span');
    txt.textContent = `v${ver.v} · ${ver.label}`;
    pill.appendChild(txt);
    pill.onclick = async (e) => {
      if (e.target.classList.contains('ver-x') || ver.v === activeV || busy) return;
      try {
        busy = true;
        const updated = await api.activateAssetVersion(a.id, ver.v, a.rev ?? 1);
        await applyAssetResult(updated, { pushUndoFirst: true });
        loadHistory();
        toast(`Switched to v${ver.v}`);
      } catch (err) {
        toast(err.message || String(err), true);
      } finally {
        busy = false;
      }
    };
    if (vers.length > 1) {
      const del = document.createElement('button');
      del.type = 'button';
      del.className = 'ver-x';
      del.title = `Delete v${ver.v}`;
      del.textContent = '×';
      del.onclick = async (e) => {
        e.stopPropagation();
        if (busy) return;
        try {
          busy = true;
          const updated = await api.deleteAssetVersion(a.id, ver.v, a.rev ?? 1);
          if (ver.v === activeV) {
            await applyAssetResult(updated, { pushUndoFirst: true });
          } else {
            updateAssetMetadata(updated);
          }
          loadHistory();
          toast(`Removed v${ver.v}`);
        } catch (err) {
          toast(err.message || String(err), true);
        } finally {
          busy = false;
        }
      };
      pill.appendChild(del);
    }
    pill.oncontextmenu = (e) => {
      e.preventDefault();
      const items = [
        {
          label: `Activate v${ver.v}`,
          action: async () => {
            if (ver.v === activeV || busy) return;
            try {
              busy = true;
              const updated = await api.activateAssetVersion(a.id, ver.v, a.rev ?? 1);
              await applyAssetResult(updated, { pushUndoFirst: true });
              loadHistory();
              toast(`Switched to v${ver.v}`);
            } catch (err) { toast(err.message || String(err), true); }
            finally { busy = false; }
          },
        },
      ];
      if (vers.length > 1) {
        items.push({
          label: `Delete v${ver.v}`,
          action: async () => {
            if (busy) return;
            try {
              busy = true;
              const updated = await api.deleteAssetVersion(a.id, ver.v, a.rev ?? 1);
              if (ver.v === activeV) await applyAssetResult(updated, { pushUndoFirst: true });
              else updateAssetMetadata(updated);
              loadHistory();
              toast(`Removed v${ver.v}`);
            } catch (err) { toast(err.message || String(err), true); }
            finally { busy = false; }
          },
        });
      }
      openContextMenu(e.clientX, e.clientY, items);
    };
    bar.appendChild(pill);
  });
}

let postKeyColorIsAuto = true;
let matteWasPeeking = false;
let pendingClearMatte = false;
function exitMatteBrush() {
  if (!getMatteBrushMode()) return;
  setMatteBrushMode(null);
  $('btnMatteKeep')?.classList.remove('active');
  $('btnMatteErase')?.classList.remove('active');
  if ($('matteBrushHint')) $('matteBrushHint').textContent = 'Off';
  if (!matteWasPeeking) clearCompare();
}
function setPostKeyColor(val) {
  const s = (val || '').trim();
  if (!s || s.toLowerCase() === 'auto') {
    postKeyColorIsAuto = true;
    if ($('postKeyColorHex')) $('postKeyColorHex').textContent = 'Auto';
    $('btnKeyColorAuto')?.classList.add('active');
  } else {
    postKeyColorIsAuto = false;
    if ($('postKeyColor')) $('postKeyColor').value = s;
    if ($('postKeyColorHex')) $('postKeyColorHex').textContent = s.toUpperCase();
    $('btnKeyColorAuto')?.classList.remove('active');
  }
}

function buildUnifiedReprocessPayload() {
  const post = readPostParams();
  const kind = state.activeAsset?.kind || 'sprite';
  const payload = {
    size: post.size,
    height: post.height || post.size,
    original_resolution: post.original_resolution,
    colors: post.colors,
    palette: post.palette,
    color_space: post.color_space,
    outline: post.outline,
    outline_mode: post.outline_mode,
    outline_color: post.outline_color,
    outline_corners: post.outline_corners,
    dither: post.dither,
    dither_method: post.dither_method,
    dither_strength: post.dither_strength,
    symmetry: post.symmetry,
    snap_mode: post.snap_mode,
    anchor: post.anchor,
    key_mode: post.key_mode,
    key_color: post.key_color,
    key_tolerance: post.key_tolerance,
    erode_px: post.erode_px,
    majority_passes: post.majority_passes,
    despeckle_strength: post.despeckle_strength,
  };
  const matteB64 = matteBrushDataURL();
  if (matteB64) payload.matte_mask_b64 = matteB64;
  if (pendingClearMatte) payload.clear_matte_mask = true;
  if (kind === 'animation' || kind === 'turnaround') {
    payload.frames = parseInt($('animFrames')?.value || '6', 10);
    payload.fps = parseInt($('animFps')?.value || '10', 10);
    payload.outline_mode = post.outline_mode_raw === 'auto' ? 'none' : post.outline_mode_raw;
    payload.outline = payload.outline_mode !== 'none';
    payload.impact = post.impact;
    payload.stabilize = post.stabilize;
    payload.anti_boil = post.anti_boil;
    payload.loop = $('animLoop')?.checked ?? true;
    payload.keep_palette = post.keep_palette;
    if (state.activeAnimAsset?.selected_indices) {
      payload.selected_indices = state.activeAnimAsset.selected_indices;
    }
  } else if (kind === 'edit') {
    payload.keep_palette = $('editKeepPalette')?.checked ?? true;
    payload.blend_palette = $('editBlendPalette')?.checked || false;
  } else if (kind === 'tile' || kind === 'autotile' || kind === 'biome' || kind === 'iso_tile') {
    payload.mode = post.tile_mode;
    payload.band = post.tile_band;
    payload.preview_layout = $('tileLayout')?.value || 'grid';
    payload.layout = post.tile_layout;
    payload.edge_style = post.tile_edge;
    payload.bg = post.tile_bg;
    payload.props = parseInt($('biomeProps')?.value || '3', 10);
    payload.power_of_two = post.tile_pot;
    if (kind === 'iso_tile' && $('isoThickness')) {
      payload.thickness = parseInt($('isoThickness').value || '16', 10);
    }
  }
  return payload;
}

function buildPixelReprocessPayload() {
  return {
    size: readPixelWidth(),
    colors: parseInt($('pixelColors').value, 10),
    palette: $('pixelPalette').value,
    snap_mode: $('pixelSnap').value,
    dither: $('pixelDitherMethod').value !== 'none',
    dither_method: $('pixelDitherMethod').value,
    outline: $('pixelOutlineMode').value !== 'none',
    outline_mode: $('pixelOutlineMode').value,
    remove_bg: $('pixelBg').checked,
    symmetry: $('pixelSymmetry').value,
  };
}

async function runReprocess(btn, buildPayload) {
  const a = state.activeAsset;
  if (!a || !a.can_reprocess || busy) return;
  const owner = state.project;
  const stillCurrent = () => state.project === owner && state.activeAsset === a;
  busy = true;
  btn.disabled = true;
  const origTxt = btn.textContent;
  btn.textContent = '⚡ Re-processing…';
  try {
    const payload = buildPayload();
    if (payload.key_mode === 'ai_ben3' && (!a.has_ai_mask || forceRerunBen3)) {
      const st = ben3StatusCache || await refreshBen3Status();
      if (st?.onnx_ready) {
        const rawList = (Array.isArray(a.raw_frame_urls) && a.raw_frame_urls.length) ? a.raw_frame_urls : null;
        if (rawList && Array.isArray(payload.selected_indices) && payload.selected_indices.length) {
          const masks = [];
          for (let i = 0; i < payload.selected_indices.length; i++) {
            const ridx = payload.selected_indices[i];
            const url = rawList[ridx] || rawList[0];
            btn.textContent = `🧠 BEN3 ${i + 1}/${payload.selected_indices.length}…`;
            const res = await runBen3OnImage(url);
            masks.push(res.maskDataUrl);
          }
          payload.ai_masks_b64 = masks;
        } else if (a.source_url) {
          const res = await runBen3OnImage(a.source_url, (m) => { btn.textContent = `🧠 ${m}`; });
          payload.ai_mask_b64 = res.maskDataUrl;
        }
      } else if (st?.comfy_node) {
        btn.textContent = '🧠 BEN3 (ComfyUI)…';
      } else {
        toast('Download BEN3 ONNX (~217 MB) first', true);
        return;
      }
    }
    if (!stillCurrent()) return;
    forceRerunBen3 = false;
    const updated = await api.reprocessAsset(a.id, { ...payload, base_rev: a.rev ?? 1 });
    if (!stillCurrent()) { loadHistory(); return; }
    pendingClearMatte = false;
    exitMatteBrush();
    clearMatteBrush();
    await applyAssetResult(updated, { pushUndoFirst: true });
    $('importModal')?.classList.remove('open');
    loadHistory();
    toast(`Re-processed → v${updated.active_version || 2} (instant)`);
  } catch (e) {
    toast(e.message || String(e), true);
  } finally {
    busy = false;
    btn.disabled = !state.activeAsset?.can_reprocess;
    btn.textContent = origTxt;
  }
}

let clipDraftIndices = [];
let clipActiveDirSlot = 0;

function formatDirLabel(lbl) {
  const m = {
    south: 'S', south_east: 'SE', east: 'E', north_east: 'NE',
    north: 'N', north_west: 'NW', west: 'W', south_west: 'SW',
    front: 'F', right: 'R', back: 'B', left: 'L',
  };
  return m[lbl] || String(lbl || '').toUpperCase();
}

function isDirPickerMode(rec) {
  return !!(rec && rec.kind === 'turnaround' && Array.isArray(rec.direction_labels) && rec.direction_labels.length > 0);
}

function syncClipPickerBtn() {
  const btn = $('btnClipPicker');
  if (!btn) return;
  const rec = state.activeAnimAsset;
  if (rec && Array.isArray(rec.raw_frame_urls) && rec.raw_frame_urls.length) {
    btn.hidden = false;
    btn.textContent = isDirPickerMode(rec)
      ? `🧭 Pick Dirs (${rec.frames}/${rec.raw_frame_urls.length})`
      : `🎞 Clip (${rec.frames}/${rec.raw_frame_urls.length})`;
  } else {
    btn.hidden = true;
  }
}

function renderDirBar() {
  const rec = state.activeAnimAsset;
  const bar = $('clipDirBar');
  if (!bar) return;
  if (!isDirPickerMode(rec)) {
    bar.hidden = true;
    bar.innerHTML = '';
    return;
  }
  bar.hidden = false;
  bar.innerHTML = '';
  const rawUrls = rec.raw_frame_urls || [];
  const labels = rec.direction_labels || [];
  labels.forEach((lbl, slotIdx) => {
    const fIdx = Math.max(0, Math.min(rawUrls.length - 1, clipDraftIndices[slotIdx] ?? 0));
    const slot = document.createElement('div');
    slot.className = 'clip-dir-slot' + (slotIdx === clipActiveDirSlot ? ' active' : '');
    slot.onclick = () => {
      clipActiveDirSlot = slotIdx;
      renderDirBar();
    };
    const tag = document.createElement('div');
    tag.className = 'clip-dir-slot-lbl';
    tag.textContent = formatDirLabel(lbl);
    const img = document.createElement('img');
    img.src = rawUrls[fIdx] || '';
    img.alt = lbl;
    const nudges = document.createElement('div');
    nudges.className = 'clip-dir-nudges';
    const prev = document.createElement('button');
    prev.type = 'button'; prev.className = 'btn ghost'; prev.textContent = '◀';
    prev.onclick = (e) => {
      e.stopPropagation();
      clipActiveDirSlot = slotIdx;
      clipDraftIndices[slotIdx] = (fIdx - 1 + rawUrls.length) % rawUrls.length;
      renderClipGrid();
    };
    const fLbl = document.createElement('span');
    fLbl.textContent = `F${String(fIdx).padStart(2, '0')}`;
    const next = document.createElement('button');
    next.type = 'button'; next.className = 'btn ghost'; next.textContent = '▶';
    next.onclick = (e) => {
      e.stopPropagation();
      clipActiveDirSlot = slotIdx;
      clipDraftIndices[slotIdx] = (fIdx + 1) % rawUrls.length;
      renderClipGrid();
    };
    nudges.append(prev, fLbl, next);
    slot.append(tag, img, nudges);
    bar.appendChild(slot);
  });
}

function renderClipGrid() {
  const rec = state.activeAnimAsset;
  const grid = $('clipGrid');
  const cnt = $('clipSelCount');
  if (!rec || !grid) return;
  const dirMode = isDirPickerMode(rec);
  renderDirBar();
  if (cnt) {
    cnt.textContent = dirMode
      ? `Slot: ${formatDirLabel(rec.direction_labels[clipActiveDirSlot] || '')}`
      : `${clipDraftIndices.length} selected`;
  }
  grid.innerHTML = '';
  (rec.raw_frame_urls || []).forEach((url, idx) => {
    const dirTags = [];
    if (dirMode) {
      clipDraftIndices.forEach((v, sIdx) => {
        if (v === idx && rec.direction_labels[sIdx]) dirTags.push(formatDirLabel(rec.direction_labels[sIdx]));
      });
    }
    const order = clipDraftIndices.indexOf(idx);
    const isSel = dirMode ? dirTags.length > 0 : order >= 0;
    const tile = document.createElement('button');
    tile.type = 'button';
    tile.className = 'clip-tile' + (isSel ? ' selected' : '');
    const img = document.createElement('img');
    img.src = url;
    img.alt = `F${idx}`;
    img.loading = 'lazy';
    const idxTag = document.createElement('span');
    idxTag.className = 'clip-idx';
    idxTag.textContent = `F${String(idx).padStart(2, '0')}`;
    tile.appendChild(img);
    tile.appendChild(idxTag);
    if (isSel) {
      const ordTag = document.createElement('span');
      ordTag.className = 'clip-order';
      ordTag.textContent = dirMode ? dirTags.join(',') : `#${order + 1}`;
      tile.appendChild(ordTag);
    }
    tile.onclick = () => {
      if (dirMode) {
        clipDraftIndices[clipActiveDirSlot] = idx;
        clipActiveDirSlot = (clipActiveDirSlot + 1) % rec.direction_labels.length;
      } else {
        const pos = clipDraftIndices.indexOf(idx);
        if (pos >= 0) clipDraftIndices.splice(pos, 1);
        else clipDraftIndices.push(idx);
      }
      renderClipGrid();
    };
    grid.appendChild(tile);
  });
}

function openClipPicker() {
  const rec = state.activeAnimAsset;
  if (!rec || !Array.isArray(rec.raw_frame_urls) || !rec.raw_frame_urls.length) return;
  const dirMode = isDirPickerMode(rec);
  clipDraftIndices = [...(rec.selected_indices || [])];
  if (dirMode) {
    const dirs = rec.direction_labels.length;
    if (clipDraftIndices.length !== dirs) {
      // Missing legacy choices are not evidence of a full revolution.
      clipDraftIndices = [];
    }
    clipActiveDirSlot = 0;
  }
  if ($('clipModalTitle')) {
    $('clipModalTitle').textContent = dirMode
      ? `Pick Frame for Each Direction (${rec.direction_labels.length}-Dir)`
      : 'Pick Clip Frames & Timing';
  }
  document.querySelectorAll('[data-auto-frames]').forEach((b) => { b.hidden = dirMode; });
  if ($('clipDirAutoEven')) $('clipDirAutoEven').hidden = !dirMode || !rec.orbit_revolution_frames;
  if ($('clipContinueSpin')) $('clipContinueSpin').hidden = !dirMode;
  if ($('clipClear')) $('clipClear').hidden = dirMode;
  if ($('clipLoop')?.closest('label')) $('clipLoop').closest('label').hidden = dirMode;
  if ($('clipImpact')?.closest('label')) $('clipImpact').closest('label').hidden = dirMode;
  if ($('clipApply')) $('clipApply').textContent = dirMode ? 'Apply Directions' : 'Apply Selection';
  if ($('clipFps')) $('clipFps').value = rec.fps || (dirMode ? 4 : 10);
  if ($('clipLoop')) $('clipLoop').checked = dirMode ? false : (rec.loop ?? true);
  if ($('clipImpact')) $('clipImpact').checked = dirMode ? false : (rec.impact ?? true);
  renderClipGrid();
  $('clipPickerModal')?.classList.add('open');
}

// ---------------------------------------------------------------- history + gallery
async function loadHistory() {
  try {
    const { items } = await api.assets(24);
    const box = $('history');
    box.innerHTML = '';
    items.forEach((it) => {
      const d = document.createElement('div');
      d.className = 'thumb';
      d.title = it.title || it.kind;
      const img = document.createElement('img');
      img.src = it.preview_url || it.url;
      img.onerror = () => { img.onerror = null; img.src = it.url; };
      d.appendChild(img);
      if (it.kind === 'animation' || it.kind === 'turnaround' || it.kind === 'vfx') {
        const b = document.createElement('span');
        b.className = 'badge'; b.textContent = it.frames + 'f';
        d.appendChild(b);
      } else if (it.kind === 'character_pack') {
        const b = document.createElement('span');
        b.className = 'badge'; b.textContent = 'pack';
        d.appendChild(b);
      } else if (Array.isArray(it.versions) && it.versions.length > 1) {
        const b = document.createElement('span');
        b.className = 'badge'; b.textContent = it.versions.length + 'v';
        d.appendChild(b);
      }
      const openItem = async () => {
        if (it.kind === 'character_pack') {
          if ($('charPackExportLinks')) {
            $('charPackExportLinks').hidden = false;
            if ($('dlCharPackJson') && it.index_json_url) $('dlCharPackJson').href = it.index_json_url;
            if ($('dlCharPackZip') && it.zip_url) $('dlCharPackZip').href = it.zip_url;
          }
          const firstAnim = it.animations?.walk || it.animations?.idle || Object.values(it.animations || {})[0];
          if (firstAnim?.asset_id) {
            try { return useAnimation(await api.asset(firstAnim.asset_id)); } catch {}
          }
          return useSprite(it);
        }
        return (it.kind === 'animation' || it.kind === 'turnaround' || it.kind === 'vfx') ? useAnimation(it) : useSprite(it);
      };
      d.onclick = openItem;
      d.oncontextmenu = (e) => {
        e.preventDefault();
        const items = [
          { label: 'Open on Canvas', action: openItem },
          { label: 'Remix Settings', action: () => remixAsset(it) },
        ];
        if (it.seed != null) {
          items.push({ label: `Copy Seed (${it.seed})`, action: () => { navigator.clipboard?.writeText(String(it.seed)); toast(`Copied seed ${it.seed}`); } });
        }
        items.push({ sep: true });
        items.push({
          label: 'Delete Asset',
          action: async () => {
            if (!await deleteGalleryItem(it)) return;
            loadHistory();
            toast('Asset deleted');
          },
        });
        openContextMenu(e.clientX, e.clientY, items);
      };
      box.appendChild(d);
    });
  } catch (e) { /* ignore */ }
}

async function deleteGalleryItem(it) {
  try {
    await api.deleteAsset(it.id, it.rev ?? 1);
    return true;
  } catch (error) { toast(error.message, true); return false; }
}

function remixAsset(it) {
  const switchTab = (name) => {
    document.querySelectorAll('.tab').forEach((x) => x.classList.toggle('active', x.dataset.tab === name));
    document.querySelectorAll('.tabpane').forEach((p) => p.classList.toggle('active', p.dataset.pane === name));
    switchRightTab('gen');
  };
  if (it.kind === 'vfx') {
    switchTab('vfx');
    remixVfxAsset(it);
  } else if (it.kind === 'tile') {
    switchTab('tiles');
    if (it.title) $('tilePrompt').value = it.title;
    if (it.seed != null) $('tileSeed').value = String(it.seed);
  } else if (it.kind === 'animation') {
    switchTab('animate');
    if (it.title) $('animPrompt').value = it.title;
    if (it.motion_prompt || typeof it.motion === 'string') $('animMotion').value = it.motion_prompt || it.motion;
    if (it.seed != null) $('animSeed').value = String(it.seed);
  } else {
    switchTab('generate');
    if (it.title) $('genPrompt').value = it.title;
    if (it.style) document.querySelectorAll('#styleChips .chip').forEach((c) => c.classList.toggle('active', c.dataset.style === it.style));
    if (it.view) $('genView').value = it.view;
    if (it.facing && $('genFacing')) $('genFacing').value = it.facing;
    if (it.era) $('genEra').value = it.era;
    if (it.seed != null) $('genSeed').value = String(it.seed);
  }
  syncControlsFromAsset(it);
  $('galleryDrawer').classList.remove('open');
  toast('Loaded settings into panel');
}

async function openGallery() {
  $('galleryDrawer').classList.add('open');
  const grid = $('galleryGrid');
  grid.innerHTML = '<p class="dim">loading…</p>';
  const { items } = await api.assets(80, galleryKind);
  const q = galleryQuery.toLowerCase();
  const filtered = q ? items.filter((it) => (it.title || '').toLowerCase().includes(q) || (it.kind || '').includes(q)) : items;
  grid.innerHTML = filtered.length ? '' : '<p class="dim">No matching assets.</p>';
  filtered.forEach((it) => {
    const c = document.createElement('div');
    c.className = 'gcard';
    const seedTxt = it.seed != null ? ` · #${it.seed}` : '';
    c.innerHTML = `
      <img src="${it.preview_url || it.url}" />
      <div class="meta" title="${it.title || ''}">${it.title || it.kind} · ${it.width}×${it.height}${seedTxt}</div>
      <div class="gactions">
        <button class="btn ghost tiny g-remix">Remix</button>
        <button class="btn ghost tiny g-del">Del</button>
      </div>`;
    const openGalItem = async () => {
      if (it.kind === 'character_pack') {
        const firstAnim = it.animations?.walk || it.animations?.idle || Object.values(it.animations || {})[0];
        if (firstAnim?.asset_id) {
          try { await useAnimation(await api.asset(firstAnim.asset_id)); $('galleryDrawer').classList.remove('open'); return; } catch {}
        }
        await useSprite(it);
      } else {
        await ((it.kind === 'animation' || it.kind === 'turnaround' || it.kind === 'vfx') ? useAnimation(it) : useSprite(it));
      }
      $('galleryDrawer').classList.remove('open');
    };
    c.querySelector('img').onclick = openGalItem;
    c.querySelector('.g-remix').onclick = (e) => { e.stopPropagation(); remixAsset(it); };
    c.querySelector('.g-del').onclick = async (e) => {
      e.stopPropagation();
      if (!await deleteGalleryItem(it)) return;
      openGallery();
      loadHistory();
    };
    c.oncontextmenu = (e) => {
      e.preventDefault();
      const items = [
        { label: 'Open on Canvas', action: openGalItem },
        { label: 'Remix Settings', action: () => remixAsset(it) },
      ];
      if (it.seed != null) {
        items.push({ label: `Copy Seed (${it.seed})`, action: () => { navigator.clipboard?.writeText(String(it.seed)); toast(`Copied seed ${it.seed}`); } });
      }
      items.push({ sep: true });
      items.push({
        label: 'Delete Asset',
        action: async () => {
          if (!await deleteGalleryItem(it)) return;
          openGallery();
          loadHistory();
        },
      });
      openContextMenu(e.clientX, e.clientY, items);
    };
    grid.appendChild(c);
  });
}

// ---------------------------------------------------------------- right panel
function wireRight() {
  document.querySelectorAll('.rtab').forEach((b) => {
    b.onclick = () => switchRightTab(b.dataset.rtab);
  });
  const syncPostDimRow = () => {
    const show = $('postSize')?.value === 'custom' || $('postHeight')?.value === 'custom';
    if ($('postCustomDimRow')) $('postCustomDimRow').hidden = !show;
  };
  if ($('postSize')) $('postSize').onchange = syncPostDimRow;
  if ($('postHeight')) $('postHeight').onchange = syncPostDimRow;
  if ($('postColors')) $('postColors').oninput = () => { if ($('postColorsVal')) $('postColorsVal').textContent = $('postColors').value; };
  if ($('postDitherStrength')) $('postDitherStrength').oninput = () => { if ($('postDitherVal')) $('postDitherVal').textContent = $('postDitherStrength').value; };
  if ($('postKeyTol')) $('postKeyTol').oninput = () => { if ($('postKeyTolVal')) $('postKeyTolVal').textContent = $('postKeyTol').value; };
  if ($('postAntiBoil')) $('postAntiBoil').oninput = () => { if ($('postAntiBoilVal')) $('postAntiBoilVal').textContent = $('postAntiBoil').value; };
  if ($('postTileBand')) $('postTileBand').oninput = () => { if ($('postTileBandVal')) $('postTileBandVal').textContent = $('postTileBand').value; };
  $('colorPick').oninput = (e) => { state.color = e.target.value; renderSwatches(); updateStatusBar(); };
  $('btnAddColor').onclick = () => {
    const hex = state.color.toLowerCase();
    if (!state.project.palette.includes(hex)) {
      state.project.palette.push(hex);
      renderSwatches(); scheduleSave();
    }
  };
  $('btnExtractPal').onclick = () => {
    const data = composite(frame(), state.project.w, state.project.h);
    const cols = [];
    const seen = new Set();
    for (let i = 0; i < data.length; i += 4) {
      if (data[i + 3] < 128) continue;
      const hx = '#' + [data[i], data[i + 1], data[i + 2]].map((v) => v.toString(16).padStart(2, '0')).join('');
      if (!seen.has(hx)) { seen.add(hx); cols.push(hx); if (cols.length >= 48) break; }
    }
    if (!cols.length) { toast('Canvas is empty', true); return; }
    state.project.palette = cols;
    renderSwatches(); scheduleSave();
    toast(`Extracted ${cols.length} colours`);
  };
  $('btnImportPal').onclick = () => {
    $('palImportName').value = state.project.name || 'Custom Palette';
    $('palImportText').value = '';
    $('palModal').classList.add('open');
  };
  $('btnDelPal').onclick = async () => {
    const id = $('paletteSelect').value;
    try {
      await api.deletePalette(id);
      CONFIG = await api.config();
      refreshPaletteSelects();
      toast('Custom palette deleted');
    } catch (e) { toast(e.message, true); }
  };

  $('btnApplyPalette').onclick = async () => {
    try {
      const palId = $('paletteSelect').value;
      const all = $('applyAllFrames').checked;
      const targets = all ? state.project.frames.map((_, i) => i) : [state.project.current];
      pushUndo();
      for (const fi of targets) {
        const png = frameDataURL(fi, 1);
        const r = await api.repalette({ image_b64: png, palette: palId, colors: 24 });
        if (r.palette && fi === state.project.current) state.project.palette = r.palette;
        const img = await loadImage('data:image/png;base64,' + r.image_b64);
        const c = document.createElement('canvas');
        c.width = state.project.w; c.height = state.project.h;
        const x = c.getContext('2d');
        x.imageSmoothingEnabled = false;
        x.drawImage(img, 0, 0);
        const data = x.getImageData(0, 0, c.width, c.height).data;
        const targetLayer = all ? state.project.frames[fi].layers[0] : layer();
        targetLayer.data.set(data);
      }
      render(); renderPanels(); scheduleSave();
      toast(all ? 'Palette applied to all frames' : 'Palette applied to layer');
    } catch (e) { toast(e.message, true); }
  };
  $('paletteSelect').onchange = async (e) => {
    const id = e.target.value;
    updateDelPalButton();
    const pal = CONFIG?.palettes.find((p) => p.id === id);
    if (pal && pal.colors.length) {
      state.project.palette = [...pal.colors];
      renderSwatches(); scheduleSave();
      toast(`${pal.name} palette loaded`);
    }
  };

  $('btnAddLayer').onclick = () => {
    pushUndo();
    frame().layers.push({ name: `Layer ${frame().layers.length + 1}`, visible: true, opacity: 1, data: new Uint8ClampedArray(state.project.w * state.project.h * 4) });
    state.project.layer = frame().layers.length - 1;
    render(); renderPanels();
  };
  $('btnDupLayer').onclick = () => {
    pushUndo();
    const l = layer();
    frame().layers.splice(state.project.layer + 1, 0, { ...l, name: l.name + ' copy', data: new Uint8ClampedArray(l.data) });
    state.project.layer += 1;
    render(); renderPanels();
  };
  $('btnLayerUp').onclick = () => { if (moveLayer(1)) { render(); renderPanels(); scheduleSave(); } };
  $('btnLayerDown').onclick = () => { if (moveLayer(-1)) { render(); renderPanels(); scheduleSave(); } };
  $('btnMergeLayer').onclick = () => { if (mergeLayerDown()) { render(); renderPanels(); scheduleSave(); toast('Merged down'); } };
  $('btnDelLayer').onclick = () => {
    if (frame().layers.length <= 1) return;
    pushUndo();
    frame().layers.splice(state.project.layer, 1);
    state.project.layer = Math.max(0, state.project.layer - 1);
    render(); renderPanels();
  };
  $('layerOpacity').oninput = (e) => {
    setLayerOpacity(parseInt(e.target.value, 10) / 100);
    $('layerOpVal').textContent = `${e.target.value}%`;
    render(); renderLayers(); scheduleSave();
  };
}

// ---------------------------------------------------------------- topbar
function wireTopbar() {
  $('projectName').onchange = (e) => { state.project.name = e.target.value; scheduleSave(); };
  $('btnGallery').onclick = openGallery;
  $('btnCloseGallery').onclick = () => $('galleryDrawer').classList.remove('open');
  $('galleryFilters').querySelectorAll('.chip').forEach((ch) => {
    ch.onclick = () => {
      galleryKind = ch.dataset.kind;
      $('galleryFilters').querySelectorAll('.chip').forEach((x) => x.classList.toggle('active', x === ch));
      openGallery();
    };
  });
  $('gallerySearch').oninput = (e) => { galleryQuery = e.target.value; openGallery(); };

  $('btnSave').onclick = async () => {
    const project = state.project, generation = state.editGeneration;
    // Both writers capture this click's document before either yields. A failed
    // write (including a synchronous serialization error) cannot skip its peer.
    const localWrite = saveLocal().catch(e => ({ ok: false, error: e.message }));
    const serverWrite = (async () => {
      try {
        const r = await api.saveProject({ name: project.name, data: exportProjectJSON() });
        if (r?.ok !== true || typeof r.id !== 'string' || !r.id) throw new Error('No project receipt');
        return { ok: true, id: r.id };
      } catch (e) { return { ok: false, error: e.message }; }
    })();
    const [local, server] = await Promise.all([localWrite, serverWrite]);
    const current = state.project === project && state.editGeneration === generation;
    if (current && (local.ok || server.ok)) state.dirty = 0;
    const localText = local.ok ? `Local: saved (${local.store})` : `Local: failed (${local.error})`;
    const serverText = server.ok ? `Server: saved (${server.id})` : `Server: failed (${server.error})`;
    const offerRecovery = !local.ok && !server.ok && state.project === project;
    if (offerRecovery) {
      $('exportModal').classList.add('open');
      $('expJson').focus();
    }
    toast(`${current ? '' : 'Earlier snapshot · '}${localText} · ${serverText}` +
      (offerRecovery ? ' · Download a recovery JSON, then reopen it with Open → Import.' : ''), !local.ok || !server.ok);
    return { local, server, current };
  };
  $('btnExport').onclick = () => { $('exportModal').classList.add('open'); };
  $('btnImport').onclick = () => {
    droppedImageDataUrl = null;
    droppedImageName = '';
    if ($('importFileHint')) $('importFileHint').hidden = true;
    $('importModal')?.classList.add('open');
  };
  if ($('importClose')) $('importClose').onclick = () => $('importModal')?.classList.remove('open');
  if ($('importModal')) {
    $('importModal').onclick = (e) => { if (e.target === $('importModal')) $('importModal').classList.remove('open'); };
  }
  if ($('pixelFile')) {
    $('pixelFile').onchange = () => {
      droppedImageDataUrl = null;
      droppedImageName = '';
      if ($('importFileHint')) $('importFileHint').hidden = true;
    };
  }
  const vp = $('viewport');
  const dropOv = $('dropOverlay');
  if (vp) {
    let dragDepth = 0;
    const isFileDrag = (e) => Array.from(e.dataTransfer?.types || []).includes('Files');
    vp.addEventListener('dragenter', (e) => {
      if (!isFileDrag(e)) return;
      e.preventDefault();
      dragDepth += 1;
      if (dropOv) dropOv.hidden = false;
    });
    vp.addEventListener('dragover', (e) => {
      if (!isFileDrag(e)) return;
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
    });
    vp.addEventListener('dragleave', () => {
      dragDepth = Math.max(0, dragDepth - 1);
      if (dragDepth === 0 && dropOv) dropOv.hidden = true;
    });
    vp.addEventListener('drop', async (e) => {
      dragDepth = 0;
      if (dropOv) dropOv.hidden = true;
      const f = e.dataTransfer?.files?.[0];
      if (!f) return;
      e.preventDefault();
      const low = f.name.toLowerCase();
      try {
        if (low.endsWith('.pp64') || low.endsWith('.json')) {
          if (!await openProjectFile(f)) return;
          resetView(); fitZoom(); render(); renderPanels(); saveLocal();
          toast(`Imported ${f.name}`);
        } else if (f.type.startsWith('image/') || /\.(png|jpe?g|webp|gif|bmp)$/i.test(low)) {
          droppedImageDataUrl = await fileToDataURL(f);
          droppedImageName = f.name;
          if ($('pixelFile')) $('pixelFile').value = '';
          if ($('importFileHint')) {
            $('importFileHint').textContent = `Dropped: ${droppedImageName}`;
            $('importFileHint').hidden = false;
          }
          $('importModal')?.classList.add('open');
        } else {
          toast('Unsupported file type', true);
        }
      } catch (err) {
        toast('Drop failed: ' + (err.message || err), true);
      }
    });
  }
  $('fileInput').onchange = async (e) => {
    const f = e.target.files[0];
    if (!f) return;
    const dataUrl = await fileToDataURL(f);
    await withBusy($('btnGenerate'), 'Importing', async () => {
      const rec = await api.pixelate({
        image_b64: dataUrl,
        width: parseInt($('pixelWidth').value, 10) || 64,
        colors: parseInt($('pixelColors').value, 10) || 24,
        palette: $('pixelPalette').value || 'auto',
        remove_bg: true,
      });
      await useSprite(rec);
      toast('Imported as pixel art');
    });
    e.target.value = '';
  };
}

// ---------------------------------------------------------------- modals
function wireModals() {
  // Canvas size modal
  $('btnCanvas').onclick = () => {
    $('cvWidth').value = state.project.w;
    $('cvHeight').value = state.project.h;
    $('canvasModal').classList.add('open');
  };
  $('cvClose').onclick = () => $('canvasModal').classList.remove('open');
  $('cvPresets').querySelectorAll('.chip').forEach((ch) => {
    ch.onclick = () => { $('cvWidth').value = ch.dataset.w; $('cvHeight').value = ch.dataset.h; };
  });
  $('cvResizeCrop').onclick = () => {
    const w = Math.max(8, Math.min(1024, parseInt($('cvWidth').value, 10) || 64));
    const h = Math.max(8, Math.min(1024, parseInt($('cvHeight').value, 10) || 64));
    pushUndo(); resizeProject(state.project, w, h, 'crop');
    fitZoom(); render(); renderPanels(); scheduleSave();
    $('canvasModal').classList.remove('open');
  };
  $('cvResizeScale').onclick = () => {
    const w = Math.max(8, Math.min(1024, parseInt($('cvWidth').value, 10) || 64));
    const h = Math.max(8, Math.min(1024, parseInt($('cvHeight').value, 10) || 64));
    pushUndo(); resizeProject(state.project, w, h, 'scale');
    fitZoom(); render(); renderPanels(); scheduleSave();
    $('canvasModal').classList.remove('open');
  };
  $('cvNewBlank').onclick = () => {
    const w = Math.max(8, Math.min(1024, parseInt($('cvWidth').value, 10) || 64));
    const h = Math.max(8, Math.min(1024, parseInt($('cvHeight').value, 10) || 64));
    openDocument(newProject(w, h, 10));
    resetView(); fitZoom(); render(); renderPanels(); saveLocal();
    $('canvasModal').classList.remove('open');
  };

  $('btnToggleRight').onclick = () => $('assetRail').classList.toggle('open');
  $('btnCloseRight').onclick = () => $('rightPanel').classList.remove('open');
  if ($('btnCloseRail')) $('btnCloseRail').onclick = () => $('assetRail').classList.remove('open');
  let resizeTimer = null;
  window.addEventListener('resize', () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => fitZoom(), 120);
  });

  // Open projects modal
  $('btnOpen').onclick = async () => {
    $('projectsModal').classList.add('open');
    const list = $('projectsList');
    list.innerHTML = '<p class="dim">loading…</p>';
    try {
      const { items } = await api.projects();
      list.innerHTML = items.length ? '' : '<p class="dim">No saved projects yet.</p>';
      items.forEach((it) => {
        const d = document.createElement('div');
        d.className = 'proj-item';
        d.innerHTML = `<span><b>${it.name || it.id}</b></span><span class="dim">${it.frames}f</span>`;
        d.onclick = async () => {
          const request = ++documentRequest;
          const full = await api.project(it.id);
          if (request !== documentRequest) return;
          openDocument(importProjectJSON(full.data), { request });
          resetView(); fitZoom(); render(); renderPanels(); saveLocal();
          $('projectsModal').classList.remove('open');
          toast(`Opened ${it.name || it.id}`);
        };
        list.appendChild(d);
      });
    } catch (e) { list.innerHTML = `<p class="dim">${e.message}</p>`; }
  };
  $('projClose').onclick = () => $('projectsModal').classList.remove('open');
  if ($('btnExportPp64')) $('btnExportPp64').onclick = downloadPp64;
  $('btnImportJson').onclick = () => $('jsonFileInput').click();
  $('jsonFileInput').onchange = async (e) => {
    const f = e.target.files[0];
    if (!f) return;
    try {
      if (await openProjectFile(f)) {
        resetView(); fitZoom(); render(); renderPanels(); saveLocal();
        $('projectsModal').classList.remove('open');
        toast(`Imported ${f.name}`);
      }
    } catch (err) { toast('Invalid project file: ' + err.message, true); }
    e.target.value = '';
  };

  // Palette import modal
  $('palImportClose').onclick = () => $('palModal').classList.remove('open');
  $('palImportSave').onclick = async () => {
    const name = $('palImportName').value.trim() || 'Custom Palette';
    const text = $('palImportText').value.trim();
    try {
      const res = text
        ? await api.importPalette({ name, text })
        : await api.savePalette({ name, colors: state.project.palette });
      CONFIG = await api.config();
      refreshPaletteSelects();
      $('paletteSelect').value = res.id;
      updateDelPalButton();
      $('palModal').classList.remove('open');
      toast(`Saved palette "${res.name}" (${res.colors.length} colours)`);
    } catch (e) { toast(e.message, true); }
  };

  // Settings modal (tabbed: Engine Connection + Models & Defaults)
  const fillModelOpts = (id, arr, cur) => {
    const el = $(id);
    if (!el) return;
    const list = [...new Set([...(arr || []), cur].filter(Boolean))];
    el.innerHTML = list.map((x) => `<option value="${x}">${x}</option>`).join('');
    if (cur != null) el.value = cur;
  };

  const populateSettingsModels = (m, s) => {
    const allUnets = [...(m.diffusion_models || []), ...(m.gguf_models || []), ...(m.checkpoints || [])];
    fillModelOpts('setUnet', allUnets, s.unet);
    fillModelOpts('setClip', m.text_encoders, s.clip);
    fillModelOpts('setVae', m.vae, s.vae);
    fillModelOpts('setLora', ['', ...(m.loras || [])], s.lora);
    fillModelOpts('setWanUnet', ['', ...allUnets], s.wan_unet);
    fillModelOpts('setWanUnetLow', ['', ...allUnets], s.wan_unet_low);
    fillModelOpts('setWanClip', ['', ...(m.text_encoders || [])], s.wan_clip);
    fillModelOpts('setWanVae', ['', ...(m.vae || [])], s.wan_vae);
    fillModelOpts('setVidAccelHigh', ['', ...(m.loras || [])], s.video_accel_lora_high);
    fillModelOpts('setVidAccelLow', ['', ...(m.loras || [])], s.video_accel_lora_low);
    fillModelOpts('setVideoLora', ['', ...(m.loras || [])], s.video_lora);
    fillModelOpts('setSampler', m.samplers, s.sampler);
    fillModelOpts('setScheduler', m.schedulers, s.scheduler);
    fillModelOpts('setVidSampler', m.samplers, s.video_sampler);
    fillModelOpts('setVidScheduler', m.schedulers, s.video_scheduler);
  };

  const renderHotkeyList = () => {
    const list = $('hotkeyList');
    if (!list) return;
    list.innerHTML = '';
    Object.keys(HOTKEY_LABELS).forEach((action) => {
      const row = document.createElement('div');
      row.className = 'hotkey-row';
      const lbl = document.createElement('span');
      lbl.textContent = HOTKEY_LABELS[action];
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'hotkey-key' + (recordingAction === action ? ' recording' : '');
      btn.textContent = recordingAction === action ? 'Press key…' : formatKeyLabel(hotkeys[action] || '');
      btn.onclick = () => {
        recordingAction = recordingAction === action ? null : action;
        renderHotkeyList();
      };
      row.appendChild(lbl);
      row.appendChild(btn);
      list.appendChild(row);
    });
  };

  const switchSettingsTab = (tabName) => {
    document.querySelectorAll('#settingsModal .modal-tab').forEach((b) => {
      b.classList.toggle('active', b.dataset.stab === tabName);
    });
    if ($('stabConnection')) $('stabConnection').classList.toggle('active', tabName === 'connection');
    if ($('stabModels')) $('stabModels').classList.toggle('active', tabName === 'models');
    if ($('stabHotkeys')) $('stabHotkeys').classList.toggle('active', tabName === 'hotkeys');
    if (tabName === 'hotkeys') renderHotkeyList();
  };

  if ($('setRightClick')) {
    $('setRightClick').onchange = () => {
      state.rightClickMode = $('setRightClick').value;
      savePrefs();
      updateStatusBar();
    };
  }
  if ($('btnRmbMode')) $('btnRmbMode').onclick = cycleRmbMode;
  if ($('btnPeekRaw')) {
    $('btnPeekRaw').onclick = () => {
      const a = state.activeAsset;
      const rawUrl = a?.source_url || (Array.isArray(a?.raw_frame_urls) && a.raw_frame_urls[0]) || '';
      if (!rawUrl) return;
      peekingRaw = !peekingRaw;
      $('btnPeekRaw').classList.toggle('active', peekingRaw);
      if (peekingRaw) setCompareImage(rawUrl);
      else clearCompare();
    };
  }
  if ($('btnShortcuts')) $('btnShortcuts').onclick = openShortcutsModal;
  if ($('shortcutsClose')) $('shortcutsClose').onclick = () => $('shortcutsModal')?.classList.remove('open');
  if ($('shortcutsModal')) {
    $('shortcutsModal').onclick = (e) => { if (e.target === $('shortcutsModal')) $('shortcutsModal').classList.remove('open'); };
  }
  if ($('btnOpenHotkeySettings')) {
    $('btnOpenHotkeySettings').onclick = () => {
      $('shortcutsModal')?.classList.remove('open');
      $('btnSettings')?.click();
      setTimeout(() => document.querySelector('#settingsModal .modal-tab[data-stab="hotkeys"]')?.click(), 40);
    };
  }
  if ($('btnResetHotkeys')) {
    $('btnResetHotkeys').onclick = () => {
      hotkeys = { ...DEFAULT_HOTKEYS };
      recordingAction = null;
      saveHotkeys();
      renderHotkeyList();
      toast('Hotkeys reset to defaults');
    };
  }
  if ($('btnExportProfile')) {
    $('btnExportProfile').onclick = async () => {
      try {
        const srv = await api.exportSettings();
        const bundle = {
          ...srv,
          ui: {
            theme: document.documentElement.dataset.theme || 'polypix64',
            rightClickMode: state.rightClickMode,
            hotkeys,
            promptPresets: loadPromptPresets(),
          },
        };
        const blob = new Blob([JSON.stringify(bundle, null, 2)], { type: 'application/json' });
        const url = URL.createObjectURL(blob);
        download(url, 'polypix64-setup.json');
        setTimeout(() => URL.revokeObjectURL(url), 4000);
        toast('Exported polypix64-setup.json');
      } catch (e) {
        toast('Export failed: ' + e.message, true);
      }
    };
  }
  if ($('btnImportProfile') && $('profileFileInput')) {
    $('btnImportProfile').onclick = () => $('profileFileInput').click();
    $('profileFileInput').onchange = async (e) => {
      const f = e.target.files[0];
      if (!f) return;
      try {
        const data = JSON.parse(await f.text());
        const saved = await api.importSettings(data);
        applySettingsToUI(saved);
        if (data.ui) {
          if (data.ui.theme) {
            document.documentElement.dataset.theme = data.ui.theme;
            localStorage.setItem(THEME_KEY, data.ui.theme);
            if ($('themeSelect')) $('themeSelect').value = data.ui.theme;
          }
          if (data.ui.rightClickMode) {
            state.rightClickMode = data.ui.rightClickMode;
            savePrefs();
            if ($('setRightClick')) $('setRightClick').value = state.rightClickMode;
          }
          if (data.ui.hotkeys) {
            hotkeys = { ...DEFAULT_HOTKEYS, ...data.ui.hotkeys };
            saveHotkeys();
            renderHotkeyList();
          }
          if (Array.isArray(data.ui.promptPresets)) {
            savePromptPresets(data.ui.promptPresets);
            renderPromptPresets();
          }
        }
        CONFIG = await api.config();
        refreshPaletteSelects();
        refreshHealth();
        toast('Imported setup profile!');
      } catch (err) {
        toast('Import failed: ' + err.message, true);
      }
      e.target.value = '';
    };
  }

  document.querySelectorAll('#settingsModal .modal-tab').forEach((b) => {
    b.onclick = () => switchSettingsTab(b.dataset.stab);
  });

  let clearCloudKey = false;

  const populateCloudAndWorkflowLists = () => {
    const cpSel = $('setCloudProvider');
    if (cpSel && Array.isArray(CONFIG?.cloud_providers)) {
      const cur = cpSel.value;
      cpSel.innerHTML = CONFIG.cloud_providers.map((p) => `<option value="${p.id}">${p.name}</option>`).join('');
      if (cur) cpSel.value = cur;
    }
    const wfSel = $('setWorkflowProfile');
    if (wfSel && Array.isArray(CONFIG?.workflow_profiles)) {
      const cur = wfSel.value;
      wfSel.innerHTML = CONFIG.workflow_profiles.map((w) => `<option value="${w.id}">${w.name}</option>`).join('');
      if (cur) wfSel.value = cur;
    }
  };

  const syncConnectionVisibility = () => {
    const mode = $('setMode')?.value || 'external';
    if ($('setManagedFields')) $('setManagedFields').hidden = mode !== 'managed';
    if ($('setCloudFields')) $('setCloudFields').hidden = mode !== 'cloud';
    if ($('setComfyUrlField')) $('setComfyUrlField').hidden = mode === 'cloud' || mode === 'mock';
  };

  const syncWorkflowVisibility = () => {
    const wf = $('setWorkflowProfile')?.value || 'z_image_turbo';
    if ($('setClip2Row')) $('setClip2Row').hidden = wf !== 'flux';
    if ($('setCustomWfBox')) $('setCustomWfBox').hidden = wf !== 'custom';
  };

  const syncVideoWorkflowVisibility = () => {
    const vp = $('setVideoProfile')?.value || 'wan22_i2v_14b_moe';
    const isMoe = vp === 'wan22_i2v_14b_moe';
    if ($('setCustomVidWfBox')) $('setCustomVidWfBox').hidden = vp !== 'custom';
    if ($('setWanUnetLowField')) $('setWanUnetLowField').hidden = !isMoe;
    if ($('setVidAccelRow')) $('setVidAccelRow').hidden = !isMoe;
  };

  if ($('setMode')) $('setMode').onchange = syncConnectionVisibility;
  if ($('setWorkflowProfile')) $('setWorkflowProfile').onchange = syncWorkflowVisibility;
  if ($('setCloudProvider')) {
    $('setCloudProvider').onchange = () => {
      const spec = (CONFIG?.cloud_providers || []).find((p) => p.id === $('setCloudProvider').value);
      if (spec) {
        if ($('setCloudBaseUrl')) $('setCloudBaseUrl').value = spec.base_url || '';
        if ($('setCloudImageModel')) $('setCloudImageModel').value = spec.image_model || '';
        if ($('setCloudVideoModel')) $('setCloudVideoModel').value = spec.video_model || '';
      }
    };
  }
  if ($('btnClearCloudKey')) {
    $('btnClearCloudKey').onclick = () => {
      clearCloudKey = true;
      if ($('setCloudApiKey')) {
        $('setCloudApiKey').value = '';
        $('setCloudApiKey').placeholder = 'key will be cleared on Save';
      }
    };
  }
  if ($('btnImportWorkflow') && $('wfFileInput')) {
    $('btnImportWorkflow').onclick = () => $('wfFileInput').click();
    $('wfFileInput').onchange = async (e) => {
      const f = e.target.files[0];
      if (!f) return;
      try {
        const txt = await f.text();
        JSON.parse(txt);
        if ($('setCustomWorkflow')) $('setCustomWorkflow').value = txt;
        toast('Loaded workflow JSON');
      } catch (err) {
        toast('Invalid JSON: ' + err.message, true);
      }
      e.target.value = '';
    };
  }
  if ($('btnImportVideoWorkflow') && $('vidWfFileInput')) {
    $('btnImportVideoWorkflow').onclick = () => $('vidWfFileInput').click();
    $('vidWfFileInput').onchange = async (e) => {
      const f = e.target.files[0];
      if (!f) return;
      try {
        const txt = await f.text();
        JSON.parse(txt);
        if ($('setCustomVideoWorkflow')) $('setCustomVideoWorkflow').value = txt;
        toast('Loaded custom video workflow JSON');
      } catch (err) {
        toast('Invalid JSON: ' + err.message, true);
      }
      e.target.value = '';
    };
  }

  if ($('setTestConn')) {
    $('setTestConn').onclick = async () => {
      const st = $('setConnStatus');
      const mode = $('setMode')?.value || 'external';
      if (mode === 'mock') {
        st.className = 'conn-status ok';
        st.textContent = '9999-in-1 Demo Chip (offline mock) ready';
        return;
      }
      if (mode === 'cloud') {
        const prov = $('setCloudProvider')?.value || 'fal';
        const url = $('setCloudBaseUrl')?.value.trim() || '';
        const hasInputKey = !!($('setCloudApiKey')?.value.trim());
        const h = await api.comfyHealth('').catch(() => ({}));
        const ok = !!url && (prov === 'custom_http' || hasInputKey || !!h.has_api_key);
        st.className = 'conn-status ' + (ok ? 'ok' : 'bad');
        st.textContent = ok
          ? `Cloud ${prov} configured (${url})`
          : `Enter an API key and base URL for ${prov}`;
        return;
      }
      st.className = 'conn-status';
      st.textContent = 'Probing ComfyUI…';
      try {
        const url = $('setComfyUrl')?.value.trim() || '';
        const h = await api.comfyHealth(url);
        if (h.running) {
          st.className = 'conn-status ok';
          st.textContent = `Connected · ${h.gpu || 'CPU'}${h.vram_total ? ` (${h.vram_free}/${h.vram_total} GB)` : ''}${h.comfy_version ? ` · v${h.comfy_version}` : ''}`;
        } else {
          st.className = 'conn-status bad';
          st.textContent = h.error || 'ComfyUI unreachable';
        }
      } catch (e) {
        st.className = 'conn-status bad';
        st.textContent = e.message || 'Connection test failed';
      }
    };
  }

  if ($('setRefreshModels')) {
    $('setRefreshModels').onclick = async () => {
      try {
        const url = $('setComfyUrl')?.value.trim() || '';
        const [s, m] = await Promise.all([api.settings(), api.comfyModels(url)]);
        populateSettingsModels(m, s);
        toast(m.ok ? 'Models refreshed from ComfyUI' : 'ComfyUI offline — showing cached/disk models');
      } catch (e) {
        toast('Failed to refresh models: ' + e.message, true);
      }
    };
  }

  $('btnSettings').onclick = async () => {
    const [s, m] = await Promise.all([
      api.settings(),
      api.comfyModels().catch(() => api.models()),
    ]);
    const c = s.comfy || {};
    const cl = s.cloud || {};
    clearCloudKey = false;
    populateCloudAndWorkflowLists();
    if ($('setMode')) $('setMode').value = c.mode || s.provider || 'external';
    if ($('setComfyUrl')) $('setComfyUrl').value = c.url || 'http://127.0.0.1:8188';
    if ($('setComfyDir')) $('setComfyDir').value = c.comfy_dir || '';
    if ($('setPythonPath')) $('setPythonPath').value = c.python_path || '';
    if ($('setExtraArgs')) $('setExtraArgs').value = Array.isArray(c.extra_args) ? c.extra_args.join(' ') : (c.extra_args || '--disable-auto-launch');
    if ($('setAutoStart')) $('setAutoStart').checked = c.auto_start !== false;
    if ($('setCloudProvider')) $('setCloudProvider').value = cl.provider || 'fal';
    if ($('setCloudBaseUrl')) $('setCloudBaseUrl').value = cl.base_url || '';
    if ($('setCloudImageModel')) $('setCloudImageModel').value = cl.image_model || '';
    if ($('setCloudVideoModel')) $('setCloudVideoModel').value = cl.video_model || '';
    if ($('setCloudApiKey')) {
      $('setCloudApiKey').value = '';
      $('setCloudApiKey').placeholder = cl.has_api_key ? '•••••••• (saved — enter new to replace)' : 'sk-… or key (stored locally)';
    }
    syncConnectionVisibility();
    if ($('setConnStatus')) {
      $('setConnStatus').className = 'conn-status';
      $('setConnStatus').textContent = 'Click Test Connection to probe';
    }

    populateSettingsModels(m, s);
    if ($('setWorkflowProfile')) $('setWorkflowProfile').value = s.workflow_profile || 'z_image_turbo';
    if ($('setClip2')) $('setClip2').value = s.clip_2 || '';
    if ($('setCustomWorkflow')) $('setCustomWorkflow').value = s.custom_workflow_json || '';
    if ($('setCustomSaveNode')) $('setCustomSaveNode').value = s.custom_save_node || '';
    syncWorkflowVisibility();
    $('setLoraStr').value = s.lora_strength;
    if ($('setKreaUnet')) $('setKreaUnet').value = s.krea_unet || '';
    if ($('setKreaLora')) $('setKreaLora').value = s.krea_lora || '';
    if ($('setKreaLoraStr')) $('setKreaLoraStr').value = s.krea_lora_strength ?? 1.0;
    if ($('setKreaKinds')) $('setKreaKinds').value = s.krea_kinds || '';
    if ($('setControlnetPatch')) $('setControlnetPatch').value = s.controlnet_patch || '';
    if ($('setControlnetStr')) $('setControlnetStr').value = s.controlnet_strength ?? 0.75;
    if ($('setKreaRefine')) $('setKreaRefine').value = s.krea_refine_denoise ?? 0.65;
    $('setSteps').value = s.steps;
    $('setCfg').value = s.cfg;
    $('setShift').value = s.shift;
    $('setNeg').value = s.negative_prompt || '';
    if ($('setPromptPrefix')) $('setPromptPrefix').value = s.prompt_prefix || '';
    if ($('setPromptSuffix')) $('setPromptSuffix').value = s.prompt_suffix || '';
    if ($('setVideoProfile')) $('setVideoProfile').value = s.video_workflow_profile || 'wan22_i2v_14b_moe';
    if ($('setCustomVideoWorkflow')) $('setCustomVideoWorkflow').value = s.custom_video_workflow_json || '';
    if ($('setCustomVideoSaveNode')) $('setCustomVideoSaveNode').value = s.custom_video_save_node || '';
    syncVideoWorkflowVisibility();
    if ($('setWanUnet')) $('setWanUnet').value = s.wan_unet || '';
    if ($('setWanUnetLow')) $('setWanUnetLow').value = s.wan_unet_low || '';
    if ($('setWanClip')) $('setWanClip').value = s.wan_clip || '';
    if ($('setWanVae')) $('setWanVae').value = s.wan_vae || '';
    if ($('setVidAccelHigh')) $('setVidAccelHigh').value = s.video_accel_lora_high || '';
    if ($('setVidAccelLow')) $('setVidAccelLow').value = s.video_accel_lora_low || '';
    $('setVidSteps').value = s.video_steps;
    $('setVidCfg').value = s.video_cfg;
    $('setWanShift').value = s.wan_shift;
    if ($('setVideoLoraStr')) $('setVideoLoraStr').value = s.video_lora_strength ?? 1.0;
    $('setColorSpace').value = s.color_space;
    $('setKeyTol').value = s.key_tolerance;
    $('setErode').value = s.erode_px;
    if ($('setRightClick')) $('setRightClick').value = state.rightClickMode || 'erase';
    recordingAction = null;
    renderHotkeyList();
    switchSettingsTab('connection');
    $('settingsModal').classList.add('open');
  };
  if ($('setVideoProfile')) {
    $('setVideoProfile').onchange = () => {
      syncVideoWorkflowVisibility();
      if ($('setVideoProfile').value === 'wan22_i2v_14b_moe') {
        if ($('setVidSteps')?.value === '20') $('setVidSteps').value = '4';
        if ($('setVidCfg')?.value === '5') $('setVidCfg').value = '1';
        if ($('setWanShift')?.value === '8') $('setWanShift').value = '5';
      }
    };
  }
  $('setClose').onclick = () => $('settingsModal').classList.remove('open');
  $('setSave').onclick = async () => {
    const extraRaw = $('setExtraArgs')?.value.trim() || '';
    const patch = {
      comfy: {
        mode: $('setMode')?.value || 'external',
        url: $('setComfyUrl')?.value.trim() || 'http://127.0.0.1:8188',
        comfy_dir: $('setComfyDir')?.value.trim() || '',
        python_path: $('setPythonPath')?.value.trim() || '',
        extra_args: extraRaw ? extraRaw.split(/\s+/) : [],
        auto_start: $('setAutoStart') ? $('setAutoStart').checked : true,
        configured: true,
      },
      cloud: {
        provider: $('setCloudProvider')?.value || 'fal',
        base_url: $('setCloudBaseUrl')?.value.trim() || '',
        image_model: $('setCloudImageModel')?.value.trim() || '',
        video_model: $('setCloudVideoModel')?.value.trim() || '',
        ...(clearCloudKey ? { clear_api_key: true } : ($('setCloudApiKey')?.value.trim() ? { api_key: $('setCloudApiKey').value.trim() } : {})),
      },
      workflow_profile: $('setWorkflowProfile')?.value || 'z_image_turbo',
      clip_2: $('setClip2')?.value.trim() || '',
      custom_workflow_json: $('setCustomWorkflow')?.value || '',
      custom_save_node: $('setCustomSaveNode')?.value.trim() || '',
      unet: $('setUnet').value,
      clip: $('setClip')?.value || undefined,
      vae: $('setVae')?.value || undefined,
      lora: $('setLora').value,
      lora_strength: parseFloat($('setLoraStr').value),
      krea_unet: $('setKreaUnet')?.value.trim() || undefined,
      krea_lora: $('setKreaLora')?.value.trim() ?? undefined,
      krea_lora_strength: $('setKreaLoraStr')?.value ? parseFloat($('setKreaLoraStr').value) : undefined,
      krea_kinds: $('setKreaKinds')?.value.trim() ?? undefined,
      controlnet_patch: $('setControlnetPatch')?.value.trim() || undefined,
      controlnet_strength: $('setControlnetStr')?.value ? parseFloat($('setControlnetStr').value) : undefined,
      krea_refine_denoise: $('setKreaRefine')?.value ? parseFloat($('setKreaRefine').value) : undefined,
      steps: parseInt($('setSteps').value, 10),
      cfg: parseFloat($('setCfg').value),
      sampler: $('setSampler').value,
      scheduler: $('setScheduler').value,
      shift: parseFloat($('setShift').value),
      negative_prompt: $('setNeg').value,
      prompt_prefix: $('setPromptPrefix')?.value || '',
      prompt_suffix: $('setPromptSuffix')?.value || '',
      video_workflow_profile: $('setVideoProfile')?.value || 'wan22_i2v_14b_moe',
      custom_video_workflow_json: $('setCustomVideoWorkflow')?.value || '',
      custom_video_save_node: $('setCustomVideoSaveNode')?.value.trim() || '',
      wan_unet: $('setWanUnet')?.value || undefined,
      wan_unet_low: $('setWanUnetLow')?.value ?? '',
      wan_clip: $('setWanClip')?.value || undefined,
      wan_vae: $('setWanVae')?.value || undefined,
      video_accel_lora_high: $('setVidAccelHigh')?.value ?? '',
      video_accel_lora_low: $('setVidAccelLow')?.value ?? '',
      video_steps: parseInt($('setVidSteps').value, 10),
      video_cfg: parseFloat($('setVidCfg').value),
      wan_shift: parseFloat($('setWanShift').value),
      video_sampler: $('setVidSampler')?.value || undefined,
      video_scheduler: $('setVidScheduler')?.value || undefined,
      video_lora: $('setVideoLora')?.value || '',
      video_lora_strength: parseFloat($('setVideoLoraStr')?.value ?? '1.0'),
      color_space: $('setColorSpace').value,
      key_tolerance: parseInt($('setKeyTol').value, 10),
      erode_px: parseInt($('setErode').value, 10),
    };
    const saveFn = api.saveSettings || api.updateSettings;
    const saved = await saveFn(patch);
    applySettingsToUI(saved);
    $('settingsModal').classList.remove('open');
    refreshHealth();
    toast('Settings saved');
  };
  $('setReset').onclick = async () => {
    const saved = await api.resetSettings();
    applySettingsToUI(saved);
    $('settingsModal').classList.remove('open');
    toast('Settings reset to defaults');
  };

  // Cartridge Setup Wizard
  if ($('btnHelp')) $('btnHelp').onclick = () => openWizard();
  if ($('wizClose')) $('wizClose').onclick = () => $('wizardModal').classList.remove('open');

  const selectWizMode = (mode) => {
    const m = mode || 'external';
    document.querySelectorAll('input[name="wizMode"]').forEach((r) => {
      r.checked = r.value === m;
    });
    document.querySelectorAll('.wiz-choice').forEach((c) => {
      c.classList.toggle('active', c.dataset.wmode === m);
    });
  };

  document.querySelectorAll('input[name="wizMode"]').forEach((r) => {
    r.onchange = () => selectWizMode(r.value);
  });

  document.querySelectorAll('.wiz-choice').forEach((card) => {
    const pick = () => {
      if (card.dataset.wmode) selectWizMode(card.dataset.wmode);
    };
    card.addEventListener('click', pick);
    card.addEventListener('focusin', pick);
  });

  if ($('wizProbeBtn')) {
    $('wizProbeBtn').onclick = () => probeWizardUrl($('wizUrl')?.value.trim() || 'http://127.0.0.1:8188');
  }
  if ($('wizUseMock')) {
    $('wizUseMock').onclick = async () => {
      await api.saveSettings({ comfy: { mode: 'mock', configured: true } });
      $('wizardModal').classList.remove('open');
      refreshHealth();
      toast('9999-in-1 Demo Chip enabled');
    };
  }
  if ($('wizNext')) {
    $('wizNext').onclick = async () => {
      $('wizStep1').hidden = true;
      $('wizStep2').hidden = false;
      $('wizStepLabel').textContent = 'STEP 2/2 · VERIFY CHIPS';
      await scanWizardModels();
    };
  }
  if ($('wizBack')) {
    $('wizBack').onclick = () => {
      $('wizStep2').hidden = true;
      $('wizStep1').hidden = false;
      $('wizStepLabel').textContent = 'STEP 1/2 · CONNECT ENGINE';
    };
  }
  if ($('wizRescan')) {
    $('wizRescan').onclick = () => scanWizardModels();
  }
  if ($('wizFinish')) {
    $('wizFinish').onclick = async () => {
      const modeVal = document.querySelector('input[name="wizMode"]:checked')?.value || 'external';
      const managedDir = $('wizComfyDir')?.value.trim() || '';
      const managedPy = $('wizPythonPath')?.value.trim() || '';
      const useManaged = modeVal === 'managed' || (modeVal === 'guided' && !!managedDir);
      let comfyPatch;
      if (useManaged) {
        if (!managedDir || !managedPy) {
          toast('Enter both ComfyUI Folder and Python Executable path first', true);
          $('wizStep2').hidden = true;
          $('wizStep1').hidden = false;
          $('wizStepLabel').textContent = 'STEP 1/2 · CONNECT ENGINE';
          return;
        }
        const flags = ($('wizExtraArgs')?.value.trim() || '').split(/\s+/).filter(Boolean);
        comfyPatch = {
          mode: 'managed',
          url: $('wizManagedUrl')?.value.trim() || 'http://127.0.0.1:8188',
          comfy_dir: managedDir,
          python_path: managedPy,
          extra_args: flags,
          auto_start: true,
          configured: true,
        };
      } else {
        comfyPatch = {
          mode: 'external',
          url: $('wizUrl')?.value.trim() || 'http://127.0.0.1:8188',
          configured: true,
        };
      }
      try {
        const saved = await api.saveSettings({ comfy: comfyPatch });
        applySettingsToUI(saved);
        $('wizardModal').classList.remove('open');
        refreshHealth();
        if (comfyPatch.mode === 'managed') {
          toast('Managed ComfyUI saved — starting engine…');
          api.startEngine()
            .then((res) => {
              refreshHealth();
              if (res && res.ok) {
                toast('ComfyUI engine ready!');
              } else {
                toast((res && res.error) || 'Failed to start ComfyUI', true);
              }
            })
            .catch((err) => {
              refreshHealth();
              toast('Failed to start ComfyUI: ' + err.message, true);
            });
        } else {
          toast('Cartridge configured!');
        }
      } catch (e) {
        toast('Failed to save settings: ' + e.message, true);
      }
    };
  }
}

async function probeWizardUrl(url) {
  const banner = $('wizProbeBanner');
  const text = $('wizProbeText');
  if (!banner || !text) return;
  banner.className = 'wiz-banner';
  text.textContent = `Probing ${url}…`;
  try {
    const h = await api.comfyHealth(url);
    if (h.running) {
      banner.className = 'wiz-banner ok';
      text.textContent = `Detected ComfyUI at ${h.url} · ${h.gpu || 'GPU ready'}${h.vram_total ? ` (${h.vram_free}/${h.vram_total} GB VRAM)` : ''}`;
    } else {
      banner.className = 'wiz-banner bad';
      text.textContent = `No ComfyUI found at ${url} — start ComfyUI, point to an existing folder, or use Demo Chip.`;
    }
  } catch (e) {
    banner.className = 'wiz-banner bad';
    text.textContent = `Probe failed: ${e.message}`;
  }
}

async function scanWizardModels() {
  const list = $('wizChecklist');
  const hint = $('wizStep2Hint');
  if (!list) return;
  const modeVal = document.querySelector('input[name="wizMode"]:checked')?.value || 'external';
  const url = modeVal === 'managed'
    ? ($('wizManagedUrl')?.value.trim() || 'http://127.0.0.1:8188')
    : ($('wizUrl')?.value.trim() || 'http://127.0.0.1:8188');
  const comfyDir = modeVal === 'managed'
    ? ($('wizComfyDir')?.value.trim() || '')
    : ($('wizDownloadDir')?.value.trim() || '');
  hint.textContent = `Checking ComfyUI API & models at ${url}…`;
  list.innerHTML = '';
  try {
    const m = await api.comfyModels(url, comfyDir);
    const checks = m.checks || [];
    hint.textContent = m.ok
      ? `Connected via ${m.source}. Ready to insert cartridge.`
      : 'ComfyUI is offline — start it or verify paths, then click Re-scan.';
    list.innerHTML = checks.map((c) => {
      const badgeCls = c.ok ? 'ok' : (c.required ? 'bad' : 'opt');
      const badgeTxt = c.ok ? 'OK' : (c.required ? 'MISSING' : 'OPTIONAL');
      return `<div class="wiz-check-row">
        <div class="wiz-check-info">
          <b>${c.label}</b>
          <span>${c.detail}${c.folder && !c.ok ? ` · Folder: <code>${c.folder}</code>` : ''}</span>
        </div>
        <span class="wiz-badge ${badgeCls}">${badgeTxt}</span>
      </div>`;
    }).join('');
  } catch (e) {
    hint.textContent = `Failed to query models: ${e.message}`;
  }
}

let dlPollTimer = null;
async function renderDownloadsList() {
  const list = $('wizDownloadsList');
  if (!list) return;
  const dir = $('wizDownloadDir')?.value.trim() || $('wizComfyDir')?.value.trim() || '';
  try {
    const res = await api.downloads(dir);
    if ($('wizDownloadDir') && !$('wizDownloadDir').value && res.comfy_dir) {
      $('wizDownloadDir').value = res.comfy_dir;
    }
    const items = res.items || [];
    let anyActive = false;
    list.innerHTML = '';
    items.forEach((it) => {
      const st = it.state;
      const downloading = st && st.status === 'downloading';
      if (downloading) anyActive = true;
      const row = document.createElement('div');
      row.className = 'dl-row';
      const info = document.createElement('div');
      info.className = 'dl-info';
      const pct = downloading ? (st.percent || 0) : (it.installed ? 100 : 0);
      const statusTxt = it.installed
        ? 'Installed'
        : downloading
          ? `Downloading ${pct}%`
          : (st && st.status === 'error')
            ? `Error: ${st.error || 'failed'}`
            : (it.partial_bytes > 0 ? `Paused (${Math.round(it.partial_bytes / 1048576)} MB)` : it.size_hint);
      info.innerHTML = `<b>${it.name}</b><span><code>models/${it.folder}/${it.filename}</code> · ${statusTxt}</span>` +
        (downloading ? `<div class="dl-bar"><div class="dl-fill" style="width:${pct}%"></div></div>` : '');
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = it.installed ? 'btn ghost tiny' : 'btn primary tiny';
      btn.textContent = it.installed ? 'Ready' : (downloading ? 'Cancel' : (it.partial_bytes > 0 ? 'Resume' : 'Download'));
      btn.disabled = it.installed;
      btn.onclick = async () => {
        try {
          if (downloading) {
            await api.cancelDownload({ id: it.id });
          } else {
            const targetDir = $('wizDownloadDir')?.value.trim() || $('wizComfyDir')?.value.trim() || '';
            if (!targetDir) { toast('Enter your ComfyUI folder path first', true); return; }
            await api.startDownload({ id: it.id, comfy_dir: targetDir });
          }
          renderDownloadsList();
        } catch (e) { toast(e.message, true); }
      };
      row.appendChild(info);
      row.appendChild(btn);
      list.appendChild(row);
    });
    clearTimeout(dlPollTimer);
    if (anyActive) dlPollTimer = setTimeout(renderDownloadsList, 1000);
  } catch (e) {
    list.innerHTML = `<p class="dim">${e.message}</p>`;
  }
}

if ($('btnRefreshDownloads')) $('btnRefreshDownloads').onclick = renderDownloadsList;

async function openWizard() {
  if (!$('wizardModal')) return;
  $('wizStep1').hidden = false;
  $('wizStep2').hidden = true;
  $('wizStepLabel').textContent = 'STEP 1/2 · CONNECT ENGINE';
  try {
    const s = await api.settings();
    const c = s.comfy || {};
    if ($('wizUrl') && c.url) $('wizUrl').value = c.url;
    if ($('wizManagedUrl') && c.url) $('wizManagedUrl').value = c.url;
    if ($('wizComfyDir') && c.comfy_dir != null) $('wizComfyDir').value = c.comfy_dir;
    if ($('wizPythonPath') && c.python_path != null) $('wizPythonPath').value = c.python_path;
    if ($('wizExtraArgs')) {
      $('wizExtraArgs').value = Array.isArray(c.extra_args) ? c.extra_args.join(' ') : (c.extra_args || '--disable-auto-launch');
    }
    if ($('wizDownloadDir') && c.comfy_dir) $('wizDownloadDir').value = c.comfy_dir;
    const wmode = c.mode === 'managed' ? 'managed' : 'external';
    document.querySelectorAll('input[name="wizMode"]').forEach((r) => {
      r.checked = r.value === wmode;
    });
    document.querySelectorAll('.wiz-choice').forEach((card) => {
      card.classList.toggle('active', card.dataset.wmode === wmode);
    });
  } catch { /* fallback to current DOM values */ }
  $('wizardModal').classList.add('open');
  probeWizardUrl($('wizUrl')?.value.trim() || 'http://127.0.0.1:8188');
  renderDownloadsList();
}

// ---------------------------------------------------------------- timeline
function wireTimeline() {
  $('btnAddFrame').onclick = () => { addFrame(false); afterFrameEdit(); };
  $('btnDupFrame').onclick = () => { addFrame(true); afterFrameEdit(); };
  $('btnMoveFrameL').onclick = () => { if (moveFrame(-1)) afterFrameEdit(); };
  $('btnMoveFrameR').onclick = () => { if (moveFrame(1)) afterFrameEdit(); };
  $('btnDelFrame').onclick = () => { if (deleteFrame()) afterFrameEdit(); };
  if ($('btnClipPicker')) $('btnClipPicker').onclick = openClipPicker;
  if ($('clipClose')) $('clipClose').onclick = () => $('clipPickerModal')?.classList.remove('open');
  if ($('clipPickerModal')) {
    $('clipPickerModal').onclick = (e) => { if (e.target === $('clipPickerModal')) $('clipPickerModal').classList.remove('open'); };
  }
  if ($('clipClear')) {
    $('clipClear').onclick = () => { clipDraftIndices = []; renderClipGrid(); };
  }
  if ($('clipDirAutoEven')) {
    $('clipDirAutoEven').onclick = () => {
      const rec = state.activeAnimAsset;
      if (!isDirPickerMode(rec)) return;
      const dirs = rec.direction_labels.length;
      const nRaw = rec.orbit_revolution_frames;
      if (!nRaw || nRaw > rec.raw_frame_urls.length) return toast('Original revolution length unknown; pick directions manually', true);
      clipDraftIndices = Array.from({ length: dirs }, (_, i) => nRaw === dirs ? i : Math.round((i * (nRaw - 1)) / dirs));
      renderClipGrid();
    };
  }
  if ($('clipContinueSpin')) {
    $('clipContinueSpin').onclick = async () => {
      const rec = state.activeAnimAsset;
      if (!rec || !isDirPickerMode(rec)) return;
      await withBusy($('clipContinueSpin'), 'Spinning…', async () => {
        const updated = await api.continueSpin(rec.id, { base_rev: rec.rev ?? 1 });
        if (state.activeAnimAsset !== rec) { loadHistory(); return; }
        // Appending never applies or discards the artist's pending slot edits.
        await useAnimation(updated);
        renderClipGrid();
        loadHistory();
        toast(`Extended orbit to ${(updated.raw_frame_urls || []).length} raw frames`);
      });
    };
  }
  document.querySelectorAll('[data-auto-frames]').forEach((btn) => {
    btn.onclick = async () => {
      const rec = state.activeAnimAsset;
      if (!rec) return;
      const n = parseInt(btn.dataset.autoFrames, 10) || 6;
      const fps = parseInt($('clipFps')?.value, 10) || 10;
      const loop = $('clipLoop')?.checked ?? true;
      const impact = $('clipImpact')?.checked ?? true;
      const updated = await repackDisplayedClip(rec, { frames: n, fps, loop, impact });
      if (!updated) return;
      clipDraftIndices = [...(updated.selected_indices || [])];
      await useAnimation(updated);
      renderClipGrid();
      loadHistory();
      toast(`Auto-picked ${updated.frames} frames @ ${updated.fps} FPS`);
    };
  });
  if ($('clipApply')) {
    $('clipApply').onclick = async () => {
      const rec = state.activeAnimAsset;
      if (!rec) return;
      if (!clipDraftIndices.length) return toast('Select at least 2 frames (or click an Auto count)');
      if (isDirPickerMode(rec) && !rec.direction_labels.every((_, i) => Number.isInteger(clipDraftIndices[i]))) return toast('Pick a frame for every direction', true);
      const fps = parseInt($('clipFps')?.value, 10) || 10;
      const loop = $('clipLoop')?.checked ?? true;
      const impact = $('clipImpact')?.checked ?? true;
      const updated = await repackDisplayedClip(rec, { selected_indices: clipDraftIndices, fps, loop, impact });
      if (!updated) return;
      await useAnimation(updated);
      loadHistory();
      $('clipPickerModal')?.classList.remove('open');
      toast(`Repacked ${updated.frames} frames @ ${updated.fps} FPS`);
    };
  }
  $('fpsInput').onchange = (e) => { state.project.fps = Math.max(1, Math.min(30, parseInt(e.target.value, 10) || 10)); scheduleSave(); };
  if ($('frameDurInput')) {
    $('frameDurInput').onchange = (e) => {
      const v = parseInt(e.target.value, 10);
      frame().duration_ms = !isNaN(v) && v >= 20 ? Math.min(5000, v) : null;
      renderFrames();
      scheduleSave();
    };
  }
  if ($('btnAddTag')) {
    $('btnAddTag').onclick = () => {
      const n = state.project.frames.length;
      const cur = state.project.current + 1;
      const name = window.prompt('Animation tag name (e.g. idle, walk, attack):', 'idle')?.trim();
      if (!name) return;
      const rangeRaw = window.prompt(`Frame range (1–${n}, e.g. 1-${n}):`, `${cur}-${n}`)?.trim() || `${cur}-${n}`;
      const parts = rangeRaw.split(/[-,\s]+/).map((s) => parseInt(s, 10)).filter((x) => !isNaN(x));
      const from = Math.max(0, Math.min(n - 1, (parts[0] || cur) - 1));
      const to = Math.max(from, Math.min(n - 1, (parts[1] || parts[0] || cur) - 1));
      if (!Array.isArray(state.project.tags)) state.project.tags = [];
      state.project.tags.push({ name, from, to, direction: 'forward' });
      renderTags();
      scheduleSave();
      toast(`Added tag "${name}" (${from + 1}–${to + 1})`);
    };
  }
  $('onionCheck').onchange = (e) => { state.onion = e.target.checked; $('onionToggle').classList.toggle('active', state.onion); render(); };
  $('onionNextCheck').onchange = (e) => { state.onionNext = e.target.checked; render(); };
  $('pingPongCheck').onchange = (e) => { state.pingPong = e.target.checked; };
  $('onionToggle').onclick = () => { state.onion = !state.onion; $('onionCheck').checked = state.onion; $('onionToggle').classList.toggle('active', state.onion); render(); };
  $('gridToggle').onclick = () => { state.showGrid = !state.showGrid; $('gridToggle').classList.toggle('active', state.showGrid); render(); };
  $('btnPlay').onclick = togglePlay;
  $('btnExportGif').onclick = () => exportFormat('gif');
}

async function repackDisplayedClip(rec, options) {
  try {
    const updated = await api.repackAsset(rec.id, { ...options, base_rev: rec.rev ?? 1 });
    if (state.activeAnimAsset === rec) return updated;
    loadHistory();
  } catch (error) { toast(error.message, true); }
  return null;
}

function togglePlay() {
  if (state.playing) {
    state.playing = false;
    clearTimeout(playTimer);
    $('btnPlay').textContent = '▶ play';
    return;
  }
  if (state.project.frames.length < 2) { toast('Add frames to play an animation', true); return; }
  state.playing = true;
  playDir = 1;
  $('btnPlay').textContent = '⏸ stop';
  const stepPlay = () => {
    if (!state.playing) return;
    const n = state.project.frames.length;
    if (state.pingPong) {
      let nxt = state.project.current + playDir;
      if (nxt >= n) { playDir = -1; nxt = Math.max(0, n - 2); }
      else if (nxt < 0) { playDir = 1; nxt = Math.min(n - 1, 1); }
      showFrame(nxt);
    } else {
      showFrame((state.project.current + 1) % n);
    }
    const ms = frame()?.duration_ms || Math.round(1000 / Math.max(1, state.project.fps));
    playTimer = setTimeout(stepPlay, Math.max(20, ms));
  };
  const firstMs = frame()?.duration_ms || Math.round(1000 / Math.max(1, state.project.fps));
  playTimer = setTimeout(stepPlay, Math.max(20, firstMs));
}

// ---------------------------------------------------------------- export
function wireExport() {
  $('expClose').onclick = () => $('exportModal').classList.remove('open');
  $('expPng').onclick = () => {
    const s = parseInt($('expScale').value, 10);
    downloadCanvas(frameCanvas(frame(), s), `${state.project.name.replace(/\s+/g, '-')}-${s}x.png`);
  };
  $('expSheet').onclick = () => exportFormat('sheet');
  $('expGif').onclick = () => exportFormat('gif');
  $('expWebp').onclick = () => exportFormat('webp');
  $('expApng').onclick = () => exportFormat('apng');
  $('expAse').onclick = () => exportFormat('ase');
  if ($('expGodot')) $('expGodot').onclick = () => exportFormat('godot');
  if ($('expRpgmMv')) $('expRpgmMv').onclick = () => exportFormat('rpgmaker_mv');
  if ($('expRpgmVx')) $('expRpgmVx').onclick = () => exportFormat('rpgmaker_vxace');
  if ($('expSyncDir')) {
    try { $('expSyncDir').value = localStorage.getItem('polypix64.sync_dir.v1') || ''; } catch {}
    $('expSyncDir').onchange = () => {
      try { localStorage.setItem('polypix64.sync_dir.v1', $('expSyncDir').value.trim()); } catch {}
    };
  }
  if ($('btnExpSync')) {
    $('btnExpSync').onclick = () => {
      const dir = $('expSyncDir')?.value?.trim();
      if (!dir) { toast('Enter a target project folder path first', true); return; }
      try { localStorage.setItem('polypix64.sync_dir.v1', dir); } catch {}
      exportFormat($('expSyncFmt')?.value || 'godot', dir);
    };
  }
  if ($('expPp64')) $('expPp64').onclick = downloadPp64;
  $('expZip').onclick = () => exportFormat('zip');
  $('expJson').textContent = 'Download recovery JSON (offline)';
  $('expJson').onclick = () => {
    try {
      const blob = new Blob([JSON.stringify(exportProjectJSON())], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      try { download(url, `${(state.project.name || 'project').replace(/\s+/g, '-')}.json`); }
      finally { setTimeout(() => URL.revokeObjectURL(url), 5000); }
      toast('Download requested. Reopen the JSON with Open → Import, even offline.');
    } catch (e) { toast('Recovery download failed: ' + e.message, true); }
  };
}

async function downloadPp64() {
  try {
    const project = exportProjectJSON();
    const slug = (project.name || 'project').replace(/\s+/g, '-');
    const blob = await api.exportPp64(project);
    const url = URL.createObjectURL(blob);
    download(url, `${slug}.pp64`);
    setTimeout(() => URL.revokeObjectURL(url), 5000);
    toast(`Exported ${slug}.pp64`);
  } catch (err) {
    toast('Export .pp64 failed: ' + err.message, true);
  }
}

async function exportFormat(fmt, syncDir = null) {
  const s = parseInt($('expScale')?.value || '8', 10);
  const fps = parseInt($('expFps')?.value || state.project.fps, 10);
  const cols = parseInt($('expCols')?.value || '0', 10);
  const pad = parseInt($('expPad')?.value || '0', 10);
  const spacing = parseInt($('expSpace')?.value || '0', 10);
  const pot = $('expPot')?.checked || false;
  const pp = $('expPingPong')?.checked || false;
  const atlasFmt = $('expAtlasFmt')?.value || 'generic';
  const frames = state.project.frames.map((f) => frameCanvas(f, 1).toDataURL('image/png'));
  // A zero entry delegates to the selected FPS; don't turn it into an authored hold.
  const frame_durations = state.project.frames.map((f) => f.duration_ms ?? 0);
  const tags = state.project.tags || [];
  const slug = (state.project.name || 'sprite').replace(/\s+/g, '-');
  const p0 = $('expRpgmP0')?.value?.trim();
  const p1 = $('expRpgmP1')?.value?.trim();
  const p2 = $('expRpgmP2')?.value?.trim();
  const rpgmaker_poses = (p0 !== '' && p1 !== '' && p2 !== '' && p0 != null && p1 != null && p2 != null)
    ? [parseInt(p0, 10) || 0, parseInt(p1, 10) || 0, parseInt(p2, 10) || 0]
    : null;
  try {
    const rec = await api.exportAnim({
      frames_b64: frames, fps, scale: s, format: fmt,
      columns: cols, padding: pad, spacing, power_of_two: pot,
      ping_pong: pp, atlas_format: atlasFmt, name: slug,
      palette: state.project.palette,
      frame_durations, tags, rpgmaker_poses,
      sync_dir: syncDir || null,
    });
    if (syncDir && Array.isArray(rec.synced_files) && rec.synced_files.length) {
      toast(`Synced ${rec.synced_files.length} file(s) → ${syncDir}`);
      return;
    }
    const urlMap = {
      gif: [rec.gif_url, `${slug}.gif`],
      webp: [rec.webp_url, `${slug}.webp`],
      apng: [rec.apng_url, `${slug}.apng`],
      ase: [rec.ase_url, `${slug}.ase`],
      godot: [rec.godot_url, `${slug}.tres`],
      zip: [rec.zip_url, `${slug}.zip`],
      sheet: [rec.sheet_url, `${slug}-sheet.png`],
      rpgmaker_mv: [rec.rpgmaker_url, `$${slug}.png`],
      rpgmaker_vxace: [rec.rpgmaker_url, `$${slug}.png`],
    };
    const target = urlMap[fmt];
    if (target && target[0]) download(target[0], target[1]);
    toast(`${fmt.toUpperCase()} exported`);
  } catch (e) { toast(e.message, true); }
}

const RMB_LABELS = { erase: 'Erase', eyedropper: 'Eyedrop', menu: 'Menu' };
const TOOL_HINTS = {
  pencil: 'LMB Paint · Alt+Click Pick · Scroll Zoom · MMB Pan · Shift+RMB Menu',
  eraser: 'LMB Erase · Alt+Click Pick · Scroll Zoom · MMB Pan · Shift+RMB Menu',
  fill: 'LMB Flood Fill · Alt+Click Pick · Scroll Zoom · MMB Pan',
  replace: 'LMB Replace Colour · Alt+Click Pick · Scroll Zoom · MMB Pan',
  shade: 'LMB Lighten · Alt+LMB Darken · Scroll Zoom · MMB Pan',
  line: 'Drag Line · Shift Snap 45° · Alt+Click Pick · Scroll Zoom',
  rect: 'Drag Rectangle · Shift Lock Square · Alt+Click Pick',
  ellipse: 'Drag Ellipse · Shift Lock Circle · Alt+Click Pick',
  eyedropper: 'Click Canvas to Pick Colour · Scroll Zoom · MMB Pan',
  pan: 'Drag to Pan Canvas · Scroll Zoom · RMB Menu',
  select: 'Drag Marquee · Shift Add · Alt Subtract · Arrows Nudge · Esc Clear',
  wand: 'Click Region · Shift Add · Arrows Nudge · Esc Clear',
  lasso: 'Draw Lasso · Shift Add · Alt Subtract · Arrows Nudge · Esc Clear',
};

function setTool(name) {
  state.tool = name;
  document.querySelectorAll('.tool[data-tool]').forEach((t) => t.classList.toggle('active', t.dataset.tool === name));
  updateStatusBar();
}

function cycleRmbMode() {
  const order = ['erase', 'eyedropper', 'menu'];
  const nxt = order[(order.indexOf(state.rightClickMode) + 1) % order.length];
  state.rightClickMode = nxt;
  savePrefs();
  if ($('setRightClick')) $('setRightClick').value = nxt;
  updateStatusBar();
  toast(`Right-click: ${RMB_LABELS[nxt]}`);
}

function updateStatusBar() {
  const isMask = maskActive();
  const stTool = $('stTool');
  const stHint = $('stHint');
  const btnRmb = $('btnRmbMode');
  const dot = $('stColorDot');
  const hex = $('stColorHex');
  if (stTool) stTool.textContent = isMask ? 'Edit Mask' : (HOTKEY_LABELS[state.tool] || state.tool);
  if (stHint) {
    stHint.textContent = isMask
      ? 'LMB Paint Mask · RMB Erase Mask · Esc Exit Mask'
      : (TOOL_HINTS[state.tool] || 'LMB Draw · Scroll Zoom · MMB Pan');
  }
  if (btnRmb) btnRmb.textContent = `RMB: ${RMB_LABELS[state.rightClickMode] || 'Erase'}`;
  if (dot) dot.style.background = state.color;
  if (hex) hex.textContent = state.color;
}

function initTooltips() {
  const tip = $('uiTooltip');
  if (!tip) return;
  let timer = null;
  let activeEl = null;

  const hide = () => {
    clearTimeout(timer);
    timer = null;
    activeEl = null;
    tip.hidden = true;
  };

  const showFor = (el) => {
    const rawTip = el.dataset.tip || '';
    let title = '';
    let desc = '';
    let kbd = '';
    if (rawTip) {
      const parts = rawTip.split('|');
      title = parts[0] || '';
      desc = parts[1] || '';
      kbd = parts[2] || '';
    } else if (el.dataset.nativeTip) {
      title = el.dataset.nativeTip;
    }
    const hkAct = el.dataset.hotkeyAction;
    if (hkAct && hotkeys[hkAct]) {
      kbd = formatKeyLabel(hotkeys[hkAct]);
    }
    if (!title && !desc) return;
    tip.innerHTML = '';
    const head = document.createElement('div');
    head.className = 'ui-tooltip-head';
    const tSpan = document.createElement('span');
    tSpan.className = 'ui-tooltip-title';
    tSpan.textContent = title;
    head.appendChild(tSpan);
    if (kbd) {
      const k = document.createElement('kbd');
      k.className = 'tip-kbd';
      k.textContent = kbd;
      head.appendChild(k);
    }
    tip.appendChild(head);
    if (desc) {
      const d = document.createElement('div');
      d.className = 'ui-tooltip-desc';
      d.textContent = desc;
      tip.appendChild(d);
    }
    tip.hidden = false;
    const r = el.getBoundingClientRect();
    const tw = tip.offsetWidth;
    const th = tip.offsetHeight;
    let left = r.left + r.width / 2 - tw / 2;
    let top = r.bottom + 8;
    if (top + th > window.innerHeight - 8) top = r.top - th - 8;
    if (top < 6) top = 6;
    if (left + tw > window.innerWidth - 8) left = window.innerWidth - tw - 8;
    if (left < 6) left = 6;
    tip.style.left = `${Math.round(left)}px`;
    tip.style.top = `${Math.round(top)}px`;
  };

  document.addEventListener('pointerover', (e) => {
    const target = e.target?.closest?.('[data-tip], [title]');
    if (!target || tip.contains(target)) return;
    if (target.hasAttribute('title')) {
      const t = target.getAttribute('title');
      if (t) target.dataset.nativeTip = t;
      target.removeAttribute('title');
    }
    if (target === activeEl) return;
    hide();
    activeEl = target;
    timer = setTimeout(() => { if (activeEl === target) showFor(target); }, 160);
  });
  document.addEventListener('pointerout', (e) => {
    if (!activeEl) return;
    if (!e.relatedTarget || !activeEl.contains(e.relatedTarget)) hide();
  });
  document.addEventListener('pointerdown', hide, true);
  document.addEventListener('scroll', hide, true);
}

function openShortcutsModal() {
  const grid = $('shortcutsGrid');
  if (!grid) return;
  const k = (act) => formatKeyLabel(hotkeys[act] || '');
  const groups = [
    {
      title: 'Drawing Tools',
      rows: [
        ['Pencil', k('pencil')],
        ['Eraser', k('eraser')],
        ['Flood Fill', k('fill')],
        ['Color Replace', k('replace')],
        ['Shade (Alt = Darken)', k('shade')],
        ['Line (Shift = 45°)', k('line')],
        ['Rectangle (Shift = Square)', k('rect')],
        ['Ellipse (Shift = Circle)', k('ellipse')],
        ['Eyedropper', k('eyedropper')],
        ['Quick Eyedropper', 'Alt + Click'],
      ],
    },
    {
      title: 'Selection & Mask',
      rows: [
        ['Marquee Select', k('select')],
        ['Magic Wand', k('wand')],
        ['Lasso Select', k('lasso')],
        ['Copy / Cut / Paste', 'Ctrl+C / X / V'],
        ['Select All / Clear', 'Ctrl+A / Esc'],
        ['Nudge Selection (×4)', 'Arrows / Shift'],
        ['Delete Sel / Clear Layer', 'Del / Shift+Del'],
      ],
    },
    {
      title: 'Canvas & Mouse',
      rows: [
        ['Pan Canvas', `${k('pan')} / Space+Drag / MMB`],
        ['Zoom In / Out', `Scroll / ${k('zoomIn')} / ${k('zoomOut')}`],
        ['Fit Canvas', `${k('fitZoom')} or 0`],
        ['Brush Size − / +', `${k('brushDown')} / ${k('brushUp')}`],
        ['Symmetry / Grid / Onion', `${k('symmetry')} / ${k('grid')} / ${k('onion')}`],
        ['Right-Click Menu (always)', 'Shift + RMB'],
      ],
    },
    {
      title: 'Timeline & Studio',
      rows: [
        ['Play / Pause Animation', k('play')],
        ['Prev / Next Frame', `${k('prevFrame')} / ${k('nextFrame')}`],
        ['Undo / Redo', 'Ctrl+Z / Ctrl+Shift+Z'],
        ['Run Active Tab', 'Ctrl + Enter'],
        ['Switch Left Tabs 1–4', 'Alt + 1..4'],
        ['Save / Export', 'Ctrl+S / Ctrl+Shift+E'],
        ['This Cheat Sheet', '?'],
      ],
    },
  ];
  grid.innerHTML = groups
    .map(
      (g) => `<div class="sc-group"><h3>${g.title}</h3>${g.rows
        .map(([lbl, key]) => `<div class="sc-row"><span>${lbl}</span><kbd>${key}</kbd></div>`)
        .join('')}</div>`,
    )
    .join('');
  $('shortcutsModal')?.classList.add('open');
}

// ---------------------------------------------------------------- keys & toolbar
function wireKeys() {
  document.addEventListener('keydown', (e) => {
    if (isPlaytestOpen()) return;
    if (e.key === 'Escape') {
      closeContextMenu();
      const openModal = document.querySelector('.modal.open, .drawer.open');
      if (openModal) {
        openModal.classList.remove('open');
        return;
      }
      if (maskActive()) {
        setMaskMode(false);
        $('btnMask')?.classList.remove('active');
        if ($('btnMask')) $('btnMask').textContent = 'Paint mask';
        updateMaskHint();
        updateStatusBar();
        return;
      }
      if ($('btnPickKeyColor')?.classList.contains('active')) {
        cancelKeyColorPick();
        return;
      }
      if (getMatteBrushMode()) {
        exitMatteBrush();
        return;
      }
      if (peekingRaw) {
        peekingRaw = false;
        $('btnPeekRaw')?.classList.remove('active');
        clearCompare();
        return;
      }
      clearSelection();
      return;
    }
    if (recordingAction) {
      e.preventDefault();
      if (e.key !== 'Escape') {
        hotkeys[recordingAction] = e.key.toLowerCase();
        saveHotkeys();
      }
      recordingAction = null;
      const list = $('hotkeyList');
      if (list) {
        list.querySelectorAll('.hotkey-key').forEach((b, idx) => {
          const act = Object.keys(HOTKEY_LABELS)[idx];
          b.classList.remove('recording');
          b.textContent = formatKeyLabel(hotkeys[act] || '');
        });
      }
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      $('btnSave')?.click();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'e') {
      e.preventDefault();
      $('btnExport')?.click();
      return;
    }
    if (e.ctrlKey && e.key === 'Enter') {
      e.preventDefault();
      const activeTab = document.querySelector('.tab.active')?.dataset.tab || 'generate';
      const btnMap = { generate: 'btnGenerate', animate: 'btnAnimate', edit: 'btnEdit', tiles: 'btnTile' };
      $(btnMap[activeTab])?.click();
      return;
    }
    if (e.altKey && ['1', '2', '3', '4', '5'].includes(e.key)) {
      e.preventDefault();
      const tabs = ['generate', 'animate', 'edit', 'tiles', 'vfx'];
      const targetTab = tabs[parseInt(e.key, 10) - 1];
      document.querySelector(`.tab[data-tab="${targetTab}"]`)?.click();
      return;
    }
    const tag = (e.target.tagName || '').toLowerCase();
    if (tag === 'input' || tag === 'textarea' || tag === 'select' || e.target?.isContentEditable) return;
    if (e.key === '?' || (e.shiftKey && e.key === '/')) {
      e.preventDefault();
      openShortcutsModal();
      return;
    }
    const k = e.key.toLowerCase();
    const tools = ['pencil', 'eraser', 'fill', 'replace', 'shade', 'line', 'rect', 'ellipse', 'eyedropper', 'pan', 'select', 'wand', 'lasso'];
    const matchedTool = !e.ctrlKey && !e.metaKey && !e.altKey && tools.find((t) => hotkeys[t] === k);
    if (matchedTool) {
      setTool(matchedTool);
      return;
    }
    if (e.ctrlKey && k === 'z') { e.preventDefault(); e.shiftKey ? redo() : undo(); return; }
    if (e.ctrlKey && k === 'y') { e.preventDefault(); redo(); return; }
    if (e.ctrlKey && k === 'a') { e.preventDefault(); selectAll(); return; }
    if (e.ctrlKey && k === 'd') { e.preventDefault(); clearSelection(); return; }
    if (e.ctrlKey && k === 'c') { if (copySelection()) { e.preventDefault(); toast('Copied selection'); } return; }
    if (e.ctrlKey && k === 'x') { if (cutSelection()) { e.preventDefault(); renderPanels(); toast('Cut selection'); } return; }
    if (e.ctrlKey && k === 'v') { if (pasteSelection()) { e.preventDefault(); renderPanels(); toast('Pasted selection'); } return; }
    if (hasSelection() && ['arrowleft', 'arrowright', 'arrowup', 'arrowdown'].includes(k)) {
      e.preventDefault();
      const step = e.shiftKey ? 4 : 1;
      const dx = k === 'arrowleft' ? -step : (k === 'arrowright' ? step : 0);
      const dy = k === 'arrowup' ? -step : (k === 'arrowdown' ? step : 0);
      nudgeSelection(dx, dy);
      renderPanels();
      return;
    }
    if (k === hotkeys.symmetry) { $('btnSymmetry')?.click(); return; }
    if (k === hotkeys.grid) { $('gridToggle')?.click(); return; }
    if (k === hotkeys.onion) { $('onionToggle')?.click(); return; }
    if (k === hotkeys.fitZoom || k === '0') { fitZoom(); return; }
    if (k === hotkeys.play && k !== ' ') { e.preventDefault(); $('btnPlay')?.click(); return; }
    if (k === hotkeys.brushDown) { state.brush = Math.max(1, state.brush - 1); $('brushSize').textContent = state.brush; render(); }
    if (k === hotkeys.brushUp) { state.brush = Math.min(8, state.brush + 1); $('brushSize').textContent = state.brush; render(); }
    if (k === hotkeys.zoomIn || (hotkeys.zoomIn === '=' && k === '+')) setZoom(state.zoom < 1 ? state.zoom + 0.25 : state.zoom + 1);
    if (k === hotkeys.zoomOut) setZoom(state.zoom <= 1 ? state.zoom - 0.25 : state.zoom - 1);
    if (k === hotkeys.nextFrame) showFrame(state.project.current + 1);
    if (k === hotkeys.prevFrame) showFrame(state.project.current - 1);
    if (k === 'delete' || k === 'backspace') {
      if (deleteSelection()) {
        renderPanels();
        return;
      }
      if (e.shiftKey) {
        pushUndo();
        layer().data.fill(0);
        render(); renderPanels(); scheduleSave();
        toast('Layer cleared · Ctrl+Z to undo');
      } else {
        toast('Select pixels to delete, or Shift+Del to clear layer');
      }
    }
  });

  if ($('btnSelToMask')) {
    $('btnSelToMask').onclick = () => {
      if (!selectionToEditMask()) toast('Make a selection first', true);
      else {
        $('btnMask')?.classList.add('active');
        if ($('btnMask')) $('btnMask').textContent = 'Done masking';
        toast('Selection applied to edit mask');
      }
    };
  }
  if ($('btnSelClear')) $('btnSelClear').onclick = () => clearSelection();

  document.querySelectorAll('.tool[data-tool]').forEach((t) => {
    t.onclick = () => setTool(t.dataset.tool);
  });
  $('btnShapeFill').onclick = () => {
    state.shapeFill = !state.shapeFill;
    $('btnShapeFill').classList.toggle('active', state.shapeFill);
  };
  const symCycle = ['none', 'h', 'v', 'hv'];
  $('btnSymmetry').onclick = () => {
    const nxt = symCycle[(symCycle.indexOf(state.symmetry) + 1) % symCycle.length];
    state.symmetry = nxt;
    $('btnSymmetry').classList.toggle('active', nxt !== 'none');
    $('btnSymmetry').title = `Symmetry: ${nxt}`;
    render();
  };
  $('btnFlipH').onclick = () => { flipLayerH(); render(); renderPanels(); scheduleSave(); };
  $('btnFlipV').onclick = () => { flipLayerV(); render(); renderPanels(); scheduleSave(); };
  $('btnRotate90').onclick = () => {
    if (!rotateLayer90()) toast('Rotate 90° requires square canvas', true);
    else { render(); renderPanels(); scheduleSave(); }
  };

  $('zoomIn').onclick = () => setZoom(state.zoom < 1 ? state.zoom + 0.25 : state.zoom + 1);
  $('zoomOut').onclick = () => setZoom(state.zoom <= 1 ? state.zoom - 0.25 : state.zoom - 1);
  $('zoomFit').onclick = fitZoom;
  $('sizeUp').onclick = () => { state.brush = Math.min(8, state.brush + 1); $('brushSize').textContent = state.brush; };
  $('sizeDown').onclick = () => { state.brush = Math.max(1, state.brush - 1); $('brushSize').textContent = state.brush; };
  $('btnUndo').onclick = () => undo();
  $('btnRedo').onclick = () => redo();
}

function undo() {
  const pw = state.project?.w, ph = state.project?.h;
  const source = state.activeAsset;
  if (undoState()) {
    if (source !== state.activeAsset) refreshSourceUI();
    if (state.project.w !== pw || state.project.h !== ph) fitZoom();
    render(); renderPanels();
  }
}
function redo() {
  const pw = state.project?.w, ph = state.project?.h;
  const source = state.activeAsset;
  if (redoState()) {
    if (source !== state.activeAsset) refreshSourceUI();
    if (state.project.w !== pw || state.project.h !== ph) fitZoom();
    render(); renderPanels();
  }
}

boot();
