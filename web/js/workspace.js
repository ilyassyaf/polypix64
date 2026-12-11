// Per-type asset workspaces shown in the middle of the Studio when an asset
// from game.yaml is selected: an animation player for characters and VFX
// (with frame events), an image view for sprites and tiles, and a waveform
// editor for sounds. "Edit in canvas" hands the frames to the pixel editor.
import { api, gameFileUrl, loadImage } from './api.js';

const $ = (id) => document.getElementById(id);
const esc = (v) => String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const on = (id, fn, ev = 'onclick') => { const el = $(id); if (el) el[ev] = fn; };
const each = (root, sel, fn) => (root?.querySelectorAll?.(sel) || []).forEach(fn);

const KIND_LABEL = { character: 'Character', sprite: 'Sprite', tileset: 'Tile', vfx: 'VFX', sfx: 'Sound' };

let ctx = null;          // { toast, openSprite, openFrames, saveEntry, buildOne, close, sfxUrl }
let cur = null;          // { section, kind, id, entry, status }
let curKey = '';
let editing = false;     // pane hidden while the asset is open in the pixel editor
let player = null;       // active frame player
let anim = '';           // selected character animation (or 'turnaround')
let backdrop = 'checker';
let sfx = null;          // SFX workspace state
let events = {};         // frame-event editing: { drafts: {anim: [..]}, frame, sound, showVfx }
const eventDrafts = {};  // unsaved event drafts per asset, kept while you look at other assets

export function initWorkspace(context) {
  ctx = context;
}

/** Show (or refresh) the workspace for one asset. */
export function showAsset(a) {
  const key = JSON.stringify([a.kind, a.id, a.entry, a.status?.state, a.status?.meta]);
  if (cur && cur.kind === a.kind && cur.id === a.id && key === curKey) return;
  const same = cur && cur.kind === a.kind && cur.id === a.id;
  cur = a;
  curKey = key;
  if (!same) { editing = false; anim = ''; sfx = null; events = { drafts: (eventDrafts[`${a.kind}:${a.id}`] ||= {}) }; }
  render();
}

export function hideWorkspace() {
  stopPlayer();
  stopSound();
  cur = null; curKey = ''; editing = false; sfx = null; events = {};
  const bar = $('workspaceBar'); if (bar) { bar.hidden = true; bar.innerHTML = ''; }
  const pane = $('workspacePane'); if (pane) { pane.hidden = true; pane.innerHTML = ''; }
}

function render() {
  stopPlayer();
  renderBar();
  const pane = $('workspacePane');
  if (!pane) return;
  pane.hidden = editing;
  if (editing) return;
  const st = cur.status;
  if (cur.kind === 'sfx') return renderSfx(pane);
  if (!st || !st.outputs?.length) return renderUnbuilt(pane);
  if (cur.kind === 'character') return renderCharacter(pane);
  if (cur.kind === 'vfx') return renderVfx(pane);
  return renderImage(pane);
}

// ---------------------------------------------------------------- bar
function renderBar() {
  const bar = $('workspaceBar');
  if (!bar) return;
  bar.hidden = false;
  const st = cur.status?.state || 'new';
  const stLabel = { built: 'built', changed: 'changed since last build', new: 'not built' }[st] || st;
  let mid = '';
  if (cur.kind === 'character' && cur.status?.meta?.animations) {
    const names = Object.keys(cur.status.meta.animations);
    if (!anim || (anim !== 'turnaround' && !names.includes(anim))) anim = names.includes('idle') ? 'idle' : names[0];
    mid = `<nav class="ws-tabs" aria-label="Animations">${names.map((n) => `<button type="button" class="ws-tab${n === anim ? ' active' : ''}" data-anim="${esc(n)}">${esc(cap(n))}</button>`).join('')}${cur.status.meta.turnaround ? `<button type="button" class="ws-tab${anim === 'turnaround' ? ' active' : ''}" data-anim="turnaround">Turnaround</button>` : ''}</nav>`;
  }
  const canEdit = cur.kind !== 'sfx' && cur.status?.outputs?.length;
  bar.innerHTML = `
    <span class="ws-name">${esc(cur.id)}</span>
    <span class="ws-kind">${KIND_LABEL[cur.kind] || cur.kind}</span>
    <span class="ws-state st-${esc(st)}">${esc(stLabel)}</span>
    <span class="ws-dirty" id="wsBarDirty"${evDirty() ? '' : ' hidden'}>unsaved events</span>
    ${mid}
    <span class="spacer"></span>
    ${canEdit ? (editing
      ? '<button type="button" class="btn ghost tiny" id="wsBack">Back to preview</button>'
      : '<button type="button" class="btn ghost tiny" id="wsEdit">Edit in canvas</button>') : ''}
    <button type="button" class="btn ghost tiny" id="wsClose" aria-label="Close asset and return to the free canvas">✕</button>`;
  each(bar, '[data-anim]', (b) => { b.onclick = () => { if (anim !== b.dataset.anim) events.frame = null; anim = b.dataset.anim; editing = false; render(); }; });
  on('wsEdit', () => editInCanvas());
  on('wsBack', () => { editing = false; render(); });
  on('wsClose', () => ctx.close());
}

function cap(s) { return String(s).charAt(0).toUpperCase() + String(s).slice(1); }

async function editInCanvas() {
  const m = cur.status?.meta || {};
  try {
    if (cur.kind === 'sprite' || cur.kind === 'tileset') {
      const [w, h] = m.size || [];
      await ctx.openSprite({ url: gameFileUrl(m.image), width: w, height: h, title: cur.id });
    } else if (cur.kind === 'vfx') {
      const [fw, fh] = m.frame_size || [];
      await openSheet(gameFileUrl(m.sheet), m.frames, fw, fh, m.fps, cur.id);
    } else if (cur.kind === 'character') {
      if (anim === 'turnaround') {
        const fs = cur.status.meta.animations ? Object.values(cur.status.meta.animations)[0]?.frame_size : null;
        await openSheet(gameFileUrl(m.turnaround), m.directions || 4, fs?.[0], fs?.[1], 4, `${cur.id}_turnaround`);
      } else {
        const a = m.animations[anim];
        const [fw, fh] = a.frame_size || [];
        await openSheet(gameFileUrl(a.sheet), a.frames, fw, fh, a.fps, `${cur.id}_${anim}`);
      }
    }
    editing = true;
    stopPlayer();
    render();
  } catch (e) { ctx.toast(e.message, true); }
}

/** Cut a sprite sheet into frames and open them as an animation. */
export async function openSheet(url, frames, fw, fh, fps, title) {
  const { img, urls, w, h } = await sliceSheet(url, frames, fw, fh, true);
  void img;
  await ctx.openFrames({ frame_urls: urls, fps: fps || 10, title, width: w, height: h });
}

async function sliceSheet(url, frames, fw, fh, asUrls = false) {
  const img = await loadImage(url + (url.includes('?') ? '&' : '?') + 't=' + Date.now());
  const w = fw || img.naturalHeight;
  const h = fh || img.naturalHeight;
  const cols = Math.max(1, Math.floor(img.naturalWidth / w));
  const n = frames || cols * Math.max(1, Math.floor(img.naturalHeight / h));
  const canvases = [];
  for (let i = 0; i < n; i++) {
    const c = document.createElement('canvas');
    c.width = w; c.height = h;
    const x = c.getContext('2d');
    x.imageSmoothingEnabled = false;
    x.drawImage(img, (i % cols) * w, Math.floor(i / cols) * h, w, h, 0, 0, w, h);
    canvases.push(c);
  }
  return { img, w, h, canvases, urls: asUrls ? canvases.map((c) => c.toDataURL('image/png')) : [] };
}

// ---------------------------------------------------------------- unbuilt
function renderUnbuilt(pane) {
  pane.innerHTML = `
    <div class="ws-center">
      <div class="ws-empty">
        <p><b>${esc(cur.id)} hasn't been built yet.</b></p>
        <p class="hint">Set it up in the Asset panel on the right, then build it to see it here.</p>
        <button type="button" class="btn primary" id="wsBuild">Build ${esc(cur.id)}</button>
      </div>
    </div>`;
  on('wsBuild', () => ctx.buildOne(cur.id));
}

function staleNote() {
  return cur.status?.state === 'changed'
    ? `<div class="ws-stale">This is the last build. Its settings have changed since. <button type="button" class="link" id="wsRebuild">Rebuild now</button></div>`
    : '';
}

function backdropSwitch() {
  return `<div class="ws-bg" role="group" aria-label="Background">
    ${['checker', 'dark', 'light'].map((b) => `<button type="button" class="ws-bgbtn bg-${b}${b === backdrop ? ' active' : ''}" data-bg="${b}" aria-label="${cap(b)} background"></button>`).join('')}
  </div>`;
}

function wireCommon(pane) {
  on('wsRebuild', () => ctx.buildOne(cur.id, true));
  each(pane, '[data-bg]', (b) => { b.onclick = () => { backdrop = b.dataset.bg; pane.querySelector('.ws-stage')?.setAttribute('data-bg', backdrop); each(pane, '[data-bg]', (x) => x.classList.toggle('active', x === b)); }; });
}

// ---------------------------------------------------------------- images
function renderImage(pane) {
  const m = cur.status.meta || {};
  const [w, h] = m.size || [64, 64];
  const scale = fitScale(w, h, 420);
  const url = gameFileUrl(m.image) + '?t=' + Date.now();
  const tiled = cur.kind === 'tileset';
  pane.innerHTML = `
    <div class="ws-center">
      ${staleNote()}
      <div class="ws-stage" data-bg="${backdrop}">
        ${tiled
          ? `<div class="ws-tiled" style="width:${w * scale * 3}px;height:${h * scale * 3}px;background-image:url('${url}');background-size:${w * scale}px ${h * scale}px"></div>`
          : `<img class="ws-img" src="${url}" alt="${esc(cur.id)}" style="width:${w * scale}px;height:${h * scale}px" />`}
      </div>
      <div class="ws-row">
        <span class="hint">${w}×${h}px${tiled ? ' · shown tiled 3×3 to check the seams' : ''}</span>
        <span class="spacer"></span>
        ${backdropSwitch()}
      </div>
    </div>`;
  if (tiled) {
    const t = pane.querySelector('.ws-tiled');
    if (t) {
      const s = Math.max(1, Math.floor(scale));
      t.style.width = `${w * s * 3}px`; t.style.height = `${h * s * 3}px`; t.style.backgroundSize = `${w * s}px ${h * s}px`;
    }
  }
  wireCommon(pane);
}

function fitScale(w, h, box) {
  const s = Math.floor(box / Math.max(w, h));
  return Math.max(1, Math.min(12, s || 1));
}

// ---------------------------------------------------------------- frame player
// Character animations show their frame events under each frame. Events can be
// added, changed, removed and dragged to another frame; edits stay a draft until
// "Save events" writes them to game.yaml (events never trigger a rebuild).
function renderCharacter(pane) {
  const m = cur.status.meta || {};
  if (anim === 'turnaround') {
    const fs = Object.values(m.animations || {})[0]?.frame_size || [48, 48];
    return renderPlayer(pane, { sheet: m.turnaround, frames: m.directions || 4, fw: fs[0], fh: fs[1], fps: 2, label: 'Turnaround' });
  }
  const a = (m.animations || {})[anim];
  if (!a) { pane.innerHTML = '<div class="ws-center"><p class="hint">No animations in this build.</p></div>'; return; }
  renderPlayer(pane, { sheet: a.sheet, frames: a.frames, fw: a.frame_size?.[0], fh: a.frame_size?.[1], fps: a.fps, loop: a.loop, label: cap(anim), editable: true });
}

function renderVfx(pane) {
  const m = cur.status.meta || {};
  renderPlayer(pane, { sheet: m.sheet, frames: m.frames, fw: m.frame_size?.[0], fh: m.frame_size?.[1], fps: m.fps, loop: m.loop, label: m.effect });
}

/** Events shown for the current animation: the unsaved draft, else game.yaml. */
function curEvents() {
  if (!events.drafts) events.drafts = (eventDrafts[`${cur.kind}:${cur.id}`] ||= {});
  return events.drafts[anim] || ((cur.entry.events || {})[anim] || []);
}
function draftEvents() {
  if (!events.drafts[anim]) events.drafts[anim] = clone((cur.entry.events || {})[anim] || []);
  return events.drafts[anim];
}
const clone = (v) => JSON.parse(JSON.stringify(v));
const evDirty = () => Object.keys(events.drafts || {}).length > 0;
const syncDirtyBadge = (force) => { const b = $('wsBarDirty'); if (b) b.hidden = !(force || evDirty()); };

function renderPlayer(pane, o) {
  if (!o.editable) o.events = () => [];
  else o.events = curEvents;
  const hasSound = o.editable && ctx.ids('sfx').length > 0;
  pane.innerHTML = `
    <div class="ws-center">
      ${staleNote()}
      <div class="ws-stage" data-bg="${backdrop}"><canvas id="wsCanvas" class="ws-canvas"></canvas></div>
      <div class="ws-row">
        <button type="button" class="btn tiny" id="wsPlay">❚❚ Pause</button>
        <span class="hint" id="wsFrameLbl"></span>
        ${hasSound ? `<label class="check"><input type="checkbox" id="wsSound" ${events.sound === false ? '' : 'checked'} /> sound</label>` : ''}
        ${o.editable && ctx.ids('vfx').length ? `<label class="check"><input type="checkbox" id="wsShowVfx" ${events.showVfx === false ? '' : 'checked'} /> show VFX</label>` : ''}
        <span class="spacer"></span>
        ${backdropSwitch()}
      </div>
      <div class="ws-strip" id="wsStrip"></div>
      ${o.editable ? '<div class="ws-evedit" id="wsEvEdit"></div>' : ''}
    </div>`;
  wireCommon(pane);
  on('wsSound', (e) => { events.sound = e.target.checked; }, 'onchange');
  on('wsShowVfx', (e) => { events.showVfx = e.target.checked; }, 'onchange');
  const token = {};
  player = token;
  sliceSheet(gameFileUrl(o.sheet), o.frames, o.fw, o.fh).then(({ w, h, canvases }) => {
    if (player !== token) return;
    startPlayer(token, canvases, w, h, o);
  }).catch((e) => ctx.toast(e.message, true));
}

function startPlayer(token, frames, w, h, o) {
  const cv = $('wsCanvas');
  const strip = $('wsStrip');
  if (!cv) return;
  // Room around the character so spawned VFX bigger than the frame stay visible.
  const pad = o.editable ? Math.round(Math.max(w, h) * 0.25) : 0;
  const scale = fitScale(w + pad * 2, h + pad * 2, 380);
  cv.width = (w + pad * 2) * scale; cv.height = (h + pad * 2) * scale;
  const g = cv.getContext('2d');
  g.imageSmoothingEnabled = false;
  const evAt = (i) => o.events().filter((e) => e.frame === i);
  const paused = events.frame != null && o.editable;
  const state = { i: paused ? Math.min(events.frame, frames.length - 1) : 0, playing: !paused, last: 0, overlays: [] };
  token.state = state;

  const drawStrip = () => {
    if (!strip) return;
    const thumbs = [...strip.querySelectorAll('[data-thumb] canvas')];
    strip.innerHTML = frames.map((_, i) => {
      const chips = o.events().map((e, k) => ({ e, k })).filter((x) => x.e.frame === i).map(({ e, k }) => {
        const parts = [e.vfx && `<span class="ws-ev ev-vfx">VFX ${esc(e.vfx)}</span>`, e.sfx && `<span class="ws-ev ev-sfx">SFX ${esc(e.sfx)}</span>`, e.tag && `<span class="ws-ev ev-tag">${esc(e.tag)}</span>`].filter(Boolean).join('') || '<span class="ws-ev ev-tag">empty</span>';
        return `<span class="ws-evgrp"${o.editable ? ` draggable="true" data-ev="${k}" title="Drag to another frame"` : ''}>${parts}</span>`;
      }).join('');
      return `<div class="ws-frame" role="button" tabindex="0" data-i="${i}" aria-label="Frame ${i}">
        <span class="ws-fthumb" data-thumb="${i}"></span>
        <span class="ws-fnum">${i}</span>
        ${chips}
      </div>`;
    }).join('');
    each(strip, '[data-thumb]', (slot) => {
      const i = Number(slot.dataset.thumb);
      let t = thumbs[i];
      if (!t) {
        t = document.createElement('canvas');
        const ts = fitScale(w, h, 56);
        t.width = w * ts; t.height = h * ts;
        const tg = t.getContext('2d'); tg.imageSmoothingEnabled = false; tg.drawImage(frames[i], 0, 0, t.width, t.height);
      }
      slot.appendChild(t);
    });
    each(strip, '.ws-frame', (b) => {
      const pick = () => {
        pause();
        state.i = Number(b.dataset.i);
        events.frame = state.i;
        fire(state.i, true);
        draw(); drawEditor();
      };
      b.onclick = pick;
      b.onkeydown = (ev) => {
        if (ev.key === 'Enter' || ev.key === ' ') { ev.preventDefault(); pick(); }
        if (ev.key === 'ArrowRight' || ev.key === 'ArrowLeft') {
          ev.preventDefault();
          const n = (Number(b.dataset.i) + (ev.key === 'ArrowRight' ? 1 : frames.length - 1)) % frames.length;
          strip.querySelector(`[data-i="${n}"]`)?.focus();
          strip.querySelector(`[data-i="${n}"]`)?.click();
        }
      };
      if (!o.editable) return;
      b.ondragover = (ev) => { ev.preventDefault(); b.classList.add('drop'); };
      b.ondragleave = () => b.classList.remove('drop');
      b.ondrop = (ev) => {
        ev.preventDefault(); b.classList.remove('drop');
        const k = Number(ev.dataTransfer.getData('text/x-ppx-event'));
        const list = draftEvents();
        if (!list[k]) return;
        list[k].frame = Number(b.dataset.i);
        events.frame = list[k].frame;
        state.i = events.frame;
        changed();
      };
    });
    each(strip, '[data-ev]', (c) => {
      c.ondragstart = (ev) => { ev.stopPropagation(); ev.dataTransfer.setData('text/x-ppx-event', c.dataset.ev); ev.dataTransfer.effectAllowed = 'move'; };
    });
  };

  const drawEditor = () => {
    const box = $('wsEvEdit');
    if (!box) return;
    const f = state.playing ? null : state.i;
    const list = o.events();
    const vfxIds = ctx.ids('vfx');
    const sfxIds = ctx.ids('sfx');
    const opts = (ids, v) => `<option value="">none</option>${ids.map((id) => `<option value="${esc(id)}"${id === v ? ' selected' : ''}>${esc(id)}</option>`).join('')}${v && !ids.includes(v) ? `<option value="${esc(v)}" selected>${esc(v)} (missing)</option>` : ''}`;
    const rows = f == null ? '' : list.map((e, k) => ({ e, k })).filter((x) => x.e.frame === f).map(({ e, k }) => `
      <div class="ws-evrow" data-k="${k}">
        <label>VFX <select data-f="vfx"${vfxIds.length || e.vfx ? '' : ' disabled'}>${opts(vfxIds, e.vfx)}</select></label>
        <label>Sound <select data-f="sfx"${sfxIds.length || e.sfx ? '' : ' disabled'}>${opts(sfxIds, e.sfx)}</select></label>
        <label>Tag <input data-f="tag" type="text" value="${esc(e.tag || '')}" placeholder="e.g. hitbox_on" spellcheck="false" /></label>
        <button type="button" class="btn ghost tiny" data-del aria-label="Remove this event">✕</button>
      </div>`).join('');
    const dirty = evDirty();
    box.innerHTML = `
      <div class="ws-evhead">
        <span class="sec-head">${f == null ? 'Frame events' : `Events on frame ${f}`}</span>
        <span class="spacer"></span>
        ${dirty ? '<span class="ws-dirty">Unsaved changes</span><button type="button" class="btn ghost tiny" id="wsEvRevert">Revert</button>' : ''}
        <button type="button" class="btn tiny${dirty ? ' primary' : ''}" id="wsEvSave"${dirty ? '' : ' disabled'}>Save events</button>
      </div>
      ${f == null
        ? `<p class="hint">${list.length ? `${list.length} event${list.length > 1 ? 's' : ''} in this animation. ` : ''}Click a frame to add or edit its events. Drag an event to move it to another frame.</p>`
        : `${rows || '<p class="hint">No events on this frame.</p>'}
           <div class="ws-row"><button type="button" class="btn tiny" id="wsEvAdd">+ Add event on frame ${f}</button>
           ${vfxIds.length || sfxIds.length ? '' : '<span class="hint">Add a VFX or sound to the game first to pick it here. Tags work without them.</span>'}</div>`}`;
    on('wsEvAdd', () => { draftEvents().push({ frame: f }); changed(true); });
    on('wsEvSave', () => saveEvents());
    on('wsEvRevert', () => { clearDrafts(); changed(); });
    each(box, '.ws-evrow', (row) => {
      const k = Number(row.dataset.k);
      each(row, '[data-f]', (inp) => {
        const set = () => {
          const list2 = draftEvents();
          const v = inp.value.trim();
          if (v) list2[k][inp.dataset.f] = v; else delete list2[k][inp.dataset.f];
          if (inp.tagName === 'SELECT') {
            if (inp.dataset.f === 'sfx' && v && events.sound !== false) playUrl(ctx.sfxUrl(v));
            if (inp.dataset.f === 'vfx' && v) spawnVfx(v);
            changed();
          } else { drawStrip(); markDirty(); }
        };
        if (inp.tagName === 'SELECT') inp.onchange = set; else { inp.oninput = set; inp.onchange = () => changed(); }
      });
      row.querySelector('[data-del]').onclick = () => { draftEvents().splice(k, 1); changed(); };
    });
  };

  // Typing a tag must not rebuild the row (it would lose focus), so only light up Save.
  const markDirty = () => {
    const btn = $('wsEvSave');
    if (btn) { btn.disabled = false; btn.classList.add('primary'); }
    syncDirtyBadge(true);
  };
  const changed = (focusNew) => {
    // Drop drafts that match game.yaml again, so "Unsaved" only shows real edits.
    for (const [a, list] of Object.entries(events.drafts || {})) {
      if (JSON.stringify(list) === JSON.stringify((cur.entry.events || {})[a] || [])) delete events.drafts[a];
    }
    drawStrip(); drawEditor(); draw(); syncDirtyBadge();
    if (focusNew) $('wsEvEdit')?.querySelector('.ws-evrow:last-of-type select')?.focus();
  };

  const vfxCache = new Map();
  const spawnVfx = async (id) => {
    if (events.showVfx === false) return;
    const m = ctx.meta('vfx', id);
    if (!m?.sheet) return;
    let sheet = vfxCache.get(id);
    if (!sheet) {
      try { sheet = await sliceSheet(gameFileUrl(m.sheet), m.frames, m.frame_size?.[0], m.frame_size?.[1]); } catch { return; }
      vfxCache.set(id, sheet);
    }
    if (player !== token) return;
    state.overlays.push({ ...sheet, fps: m.fps || 12, start: performance.now() });
  };
  const fire = (i, preview = false) => {
    for (const e of evAt(i)) {
      if (e.sfx && events.sound !== false && (state.playing || preview)) playUrl(ctx.sfxUrl(e.sfx));
      if (e.vfx) spawnVfx(e.vfx);
    }
  };

  const draw = () => {
    g.clearRect(0, 0, cv.width, cv.height);
    g.drawImage(frames[state.i], pad * scale, pad * scale, w * scale, h * scale);
    const now = performance.now();
    state.overlays = state.overlays.filter((ov) => {
      const k = Math.floor(((now - ov.start) / 1000) * ov.fps);
      if (k >= ov.canvases.length) return false;
      const x = (pad + (w - ov.w) / 2) * scale;
      const y = (pad + (h - ov.h) / 2) * scale;
      g.drawImage(ov.canvases[k], Math.round(x), Math.round(y), ov.w * scale, ov.h * scale);
      return true;
    });
    const lbl = $('wsFrameLbl');
    if (lbl) lbl.textContent = `${o.label || ''} · frame ${state.i + 1}/${frames.length} · ${o.fps || 10} fps`;
    each(strip, '.ws-frame', (b) => b.classList.toggle('active', Number(b.dataset.i) === state.i));
  };

  const loop = (t) => {
    if (player !== token) return;
    if (state.playing && t - state.last >= 1000 / Math.max(1, o.fps || 10)) {
      state.last = t;
      state.i = (state.i + 1) % frames.length;
      fire(state.i);
      draw();
    } else if (state.overlays.length) draw();
    token.raf = requestAnimationFrame(loop);
  };
  const pause = () => {
    state.playing = false;
    if ($('wsPlay')) $('wsPlay').textContent = '▶ Play';
  };
  token.stop = () => cancelAnimationFrame(token.raf);

  drawStrip();
  drawEditor();
  if (state.playing) fire(state.i);
  draw();
  if ($('wsPlay')) $('wsPlay').textContent = state.playing ? '❚❚ Pause' : '▶ Play';
  token.raf = requestAnimationFrame(loop);
  on('wsPlay', () => {
    state.playing = !state.playing;
    $('wsPlay').textContent = state.playing ? '❚❚ Pause' : '▶ Play';
    if (state.playing) { events.frame = null; state.last = performance.now(); }
    else events.frame = state.i;
    drawEditor();
  });
}

function clean(e) {
  const out = { frame: e.frame };
  for (const k of ['vfx', 'sfx', 'tag']) if (e[k]) out[k] = e[k];
  return out;
}

async function saveEvents() {
  const all = clone(cur.entry.events || {});
  for (const [a, list] of Object.entries(events.drafts || {})) {
    // An event with nothing on it means nothing to an engine: drop it.
    const kept = list.map(clean).filter((e) => e.vfx || e.sfx || e.tag).sort((x, y) => x.frame - y.frame);
    if (kept.length) all[a] = kept; else delete all[a];
  }
  const saved = clone(events.drafts);
  clearDrafts();
  const ok = await ctx.saveEntry(cur.section, cur.id, { events: Object.keys(all).length ? all : undefined });
  if (ok) ctx.toast(`Saved events for ${cur.id}`);
  else { Object.assign(events.drafts, saved); render(); }
}

function clearDrafts() {
  for (const k of Object.keys(events.drafts || {})) delete events.drafts[k];
}

function stopPlayer() {
  player?.stop?.();
  player = null;
}

// ---------------------------------------------------------------- audio
let audioCtx = null;
let soundNode = null;
function ac() {
  if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
  if (audioCtx.state === 'suspended') audioCtx.resume();
  return audioCtx;
}
const urlCache = new Map();
async function playUrl(url) {
  if (!url) return;
  try {
    let buf = urlCache.get(url);
    if (!buf) {
      const bytes = await (await fetch(url)).arrayBuffer();
      buf = await ac().decodeAudioData(bytes);
      urlCache.set(url, buf);
    }
    playBuffer(buf, false);
  } catch { /* a missing sound shouldn't stop the animation */ }
}
function playBuffer(buf, exclusive = true) {
  if (exclusive) stopSound();
  const src = ac().createBufferSource();
  src.buffer = buf;
  src.connect(ac().destination);
  src.start();
  if (exclusive) soundNode = src;
}
function stopSound() {
  try { soundNode?.stop(); } catch { /* already ended */ }
  soundNode = null;
}
function b64ToBuf(b64) {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out.buffer;
}

// ---------------------------------------------------------------- SFX workspace
// Shape controls override the preset's params; empty means "use the preset".
const SHAPE = [
  { key: 'wave', label: 'Wave', type: 'select', options: ['square', 'saw', 'triangle', 'sine', 'noise'] },
  { key: 'base_freq', label: 'Pitch', unit: 'Hz', min: 40, max: 2400, step: 10 },
  { key: 'freq_slide', label: 'Slide', unit: 'oct/s', min: -12, max: 12, step: 0.1 },
  { key: 'attack', label: 'Attack', unit: 's', min: 0, max: 0.5, step: 0.005 },
  { key: 'sustain', label: 'Sustain', unit: 's', min: 0, max: 1.5, step: 0.005 },
  { key: 'decay', label: 'Decay', unit: 's', min: 0, max: 2, step: 0.01 },
  { key: 'punch', label: 'Punch', min: 0, max: 1, step: 0.05 },
  { key: 'lpf', label: 'Muffle', unit: 'Hz (0 = off)', min: 0, max: 16000, step: 100 },
  { key: 'volume', label: 'Volume', min: 0, max: 1, step: 0.05 },
];

function sfxRequest(extra = {}) {
  const spec = cur.status?.spec || {};
  const body = {
    preset: cur.entry.preset || undefined,
    prompt: cur.entry.prompt || undefined,
    seed: sfx.seed,
    variation: cur.entry.variation,
    sample_rate: cur.entry.sample_rate,
    params: Object.keys(sfx.params).length ? sfx.params : undefined,
    variants: 1,
    ...extra,
  };
  if (body.seed == null) body.seed = spec.seed;
  return body;
}

function renderSfx(pane) {
  if (!sfx) {
    sfx = {
      seed: cur.entry.seed ?? cur.status?.spec?.seed,
      params: { ...(cur.entry.params || {}) },
      base: null,          // full params of the current sound, for slider positions
      buf: null,
      variants: null,      // { base, items: [{buf, duration_s}] }
      picked: -1,
      dirty: false,
      busy: false,
    };
  }
  const st = cur.status;
  pane.innerHTML = `
    <div class="ws-center ws-sfx">
      ${staleNote()}
      <canvas id="wsWave" class="ws-wave" width="760" height="180" aria-label="Waveform"></canvas>
      <div class="ws-row">
        <button type="button" class="btn primary" id="wsSfxPlay">▶ Play</button>
        <span class="hint" id="wsSfxInfo"></span>
        <span class="spacer"></span>
        <button type="button" class="btn ghost tiny" id="wsSfxVary">Try 4 variations</button>
      </div>
      <div class="ws-vars" id="wsVars"></div>
      <div class="ws-shape">
        <div class="sec-head">Shape</div>
        <div class="ws-shape-grid" id="wsShape"></div>
      </div>
      <div class="ws-row">
        <span class="hint" id="wsSfxDirty"></span>
        <span class="spacer"></span>
        <button type="button" class="btn ghost" id="wsSfxReset">Reset to preset</button>
        <button type="button" class="btn ghost" id="wsSfxRevert">Revert</button>
        <button type="button" class="btn primary" id="wsSfxSave">Save to game.yaml</button>
      </div>
    </div>`;
  wireCommon(pane);
  on('wsSfxPlay', () => { if (sfx.buf) playBuffer(sfx.buf); });
  on('wsSfxVary', tryVariations);
  on('wsSfxSave', saveSfx);
  on('wsSfxRevert', () => { sfx = null; renderSfx($('workspacePane')); });
  on('wsSfxReset', () => { sfx.params = {}; sfx.dirty = true; preview(); });
  renderShape();
  renderVars();
  updateDirty();
  // Start from the built sound when it matches the entry, else render a preview.
  if (st?.state === 'built' && st.meta?.wav && !sfx.dirty && !sfx.buf) {
    loadBuilt(st.meta);
  } else if (sfx.buf) {
    drawWave();
  } else {
    preview();
  }
}

async function loadBuilt(meta) {
  try {
    const [wavBytes, pj] = await Promise.all([
      fetch(gameFileUrl(meta.wav) + '?t=' + Date.now()).then((r) => r.arrayBuffer()),
      fetch(gameFileUrl(meta.params) + '?t=' + Date.now()).then((r) => r.json()).catch(() => null),
    ]);
    sfx.buf = await ac().decodeAudioData(wavBytes);
    sfx.base = pj?.params || sfx.base;
    drawWave();
    renderShape();
    info(meta.duration_s, pj?.preset);
  } catch { preview(); }
}

let previewTimer = null;
function schedulePreview() {
  clearTimeout(previewTimer);
  previewTimer = setTimeout(preview, 220);
}

async function preview() {
  if (!sfx || !cur) return;
  const mine = sfx;
  try {
    const res = await api.sfxGenerate(sfxRequest());
    if (sfx !== mine) return;
    const it = res.items?.[0];
    if (!it) return;
    sfx.base = it.params;
    sfx.buf = await ac().decodeAudioData(b64ToBuf(it.wav_b64));
    drawWave();
    renderShape();
    updateDirty();
    info(it.duration_s, it.preset);
  } catch (e) { ctx.toast(e.message, true); }
}

function info(duration, preset) {
  const el = $('wsSfxInfo');
  if (el) el.textContent = [preset && `preset ${preset}`, duration != null && `${Number(duration).toFixed(2)} s`, sfx.seed != null && `seed ${sfx.seed}`].filter(Boolean).join(' · ');
}

function drawWave(buf = sfx?.buf) {
  const cv = $('wsWave');
  if (!cv || !buf) return;
  const w = cv.clientWidth || cv.width;
  cv.width = w;
  const h = cv.height;
  const g = cv.getContext('2d');
  const css = getComputedStyle(document.documentElement);
  g.fillStyle = css.getPropertyValue('--bg2').trim() || '#1d1b2b';
  g.fillRect(0, 0, w, h);
  g.fillStyle = css.getPropertyValue('--line').trim() || '#433e60';
  g.fillRect(0, h / 2, w, 1);
  const data = buf.getChannelData(0);
  const bar = 4;
  const cols = Math.floor(w / bar);
  const per = Math.max(1, Math.floor(data.length / cols));
  const hi = css.getPropertyValue('--accent').trim() || '#ffd026';
  const lo = css.getPropertyValue('--accent-lo').trim() || '#a66214';
  for (let c = 0; c < cols; c++) {
    let peak = 0;
    const start = c * per;
    for (let k = start; k < Math.min(data.length, start + per); k += 4) peak = Math.max(peak, Math.abs(data[k]));
    const bh = Math.max(1, Math.round(peak * (h - 12)));
    g.fillStyle = c / cols < 0.5 ? hi : lo;
    g.fillRect(c * bar, Math.round((h - bh) / 2), bar - 1, bh);
  }
}

function renderShape() {
  const el = $('wsShape');
  if (!el || !sfx) return;
  const base = sfx.base || {};
  el.innerHTML = SHAPE.map((f) => {
    const set = sfx.params[f.key] !== undefined;
    const v = set ? sfx.params[f.key] : base[f.key];
    if (f.type === 'select') {
      return `<label class="field"><span class="label">${f.label}${set ? ' •' : ''}</span>
        <select data-shape="${f.key}">${f.options.map((o) => `<option value="${o}" ${o === v ? 'selected' : ''}>${cap(o)}</option>`).join('')}</select></label>`;
    }
    const num = Number(v ?? f.min);
    return `<label class="field"><span class="label">${f.label}${set ? ' •' : ''} <b>${fmt(num)}${f.unit ? ' ' + f.unit : ''}</b></span>
      <input type="range" data-shape="${f.key}" min="${f.min}" max="${f.max}" step="${f.step}" value="${num}" /></label>`;
  }).join('');
  each(el, '[data-shape]', (i) => {
    const handler = () => {
      const f = SHAPE.find((x) => x.key === i.dataset.shape);
      sfx.params[f.key] = f.type === 'select' ? i.value : Number(i.value);
      sfx.dirty = true;
      const b = i.closest('label')?.querySelector('b');
      if (b) b.textContent = `${fmt(Number(i.value))}${f.unit ? ' ' + f.unit : ''}`;
      updateDirty();
      schedulePreview();
    };
    if (i.tagName === 'SELECT') i.onchange = handler; else i.oninput = handler;
  });
}

function fmt(n) { return Math.abs(n) >= 100 ? String(Math.round(n)) : String(Math.round(n * 100) / 100); }

function updateDirty() {
  const d = $('wsSfxDirty');
  if (d) d.textContent = sfx?.dirty ? 'Unsaved changes: the build still uses the saved sound.' : (Object.keys(sfx?.params || {}).length ? 'Shape overrides saved in game.yaml (marked •).' : 'Using the preset as is.');
  const s = $('wsSfxSave'); if (s) s.disabled = !sfx?.dirty;
  const r = $('wsSfxRevert'); if (r) r.disabled = !sfx?.dirty;
}

async function tryVariations() {
  const base = Math.floor(Math.random() * 1e9);
  try {
    const res = await api.sfxGenerate(sfxRequest({ seed: base, variants: 4 }));
    const items = [];
    for (const it of res.items || []) items.push({ buf: await ac().decodeAudioData(b64ToBuf(it.wav_b64)), duration_s: it.duration_s, params: it.params });
    sfx.variants = { base, items };
    sfx.picked = -1;
    renderVars();
  } catch (e) { ctx.toast(e.message, true); }
}

function renderVars() {
  const el = $('wsVars');
  if (!el) return;
  const v = sfx?.variants;
  if (!v) { el.innerHTML = ''; return; }
  el.innerHTML = `<span class="hint">Click to hear, then keep the one you like:</span>
    ${v.items.map((it, k) => `<button type="button" class="ws-var${k === sfx.picked ? ' active' : ''}" data-k="${k}">#${k + 1} · ${Number(it.duration_s).toFixed(2)} s</button>`).join('')}
    <button type="button" class="btn tiny" id="wsKeepVar" ${sfx.picked < 0 ? 'disabled' : ''}>Keep this one</button>`;
  each(el, '[data-k]', (b) => {
    b.onclick = () => {
      sfx.picked = Number(b.dataset.k);
      playBuffer(v.items[sfx.picked].buf);
      drawWave(v.items[sfx.picked].buf);
      renderVars();
    };
  });
  on('wsKeepVar', () => {
    const k = sfx.picked;
    if (k < 0) return;
    sfx.seed = v.base + k;
    sfx.buf = v.items[k].buf;
    sfx.base = v.items[k].params;
    sfx.variants = null;
    sfx.dirty = true;
    renderVars(); renderShape(); updateDirty(); drawWave();
    info(v.items[k].duration_s, null);
  });
}

async function saveSfx() {
  const patch = { seed: sfx.seed, params: Object.keys(sfx.params).length ? { ...sfx.params } : undefined };
  // Keep the derived seed implicit unless it was changed here.
  if (cur.entry.seed == null && sfx.seed === cur.status?.spec?.seed) patch.seed = undefined;
  const ok = await ctx.saveEntry(cur.section, cur.id, patch);
  if (ok) { sfx.dirty = false; updateDirty(); ctx.toast(`Saved ${cur.id}. Build it to update the game's sound file.`); }
}
