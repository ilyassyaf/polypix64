// Interactive Playtest Stage (pure Canvas2D, zero GPU).
// Supports WASD / Arrow movement (4/8-dir tag auto-switching or horizontal flip),
// dynamic Action Buttons (Attack, Jump, Cast, Hurt, Death, custom), Gallery binding,
// and user-generated Tileset floors.

const $ = (id) => document.getElementById(id);

let deps = null;
let open = false;
let rafId = 0;
let lastTs = 0;

let clips = {}; // slotName -> { label, frames: HTMLCanvasElement[], durs: number[], mode: 'loop'|'oneshot'|'hold', dirMap?: Record<string, {frames, durs}> }
let activeAction = 'idle';
let actionFrameIdx = 0;
let actionTimerMs = 0;
let deadHeld = false;
let facing = 'south'; // south | east | north | west
let flipX = false;
let posX = 0;
let posY = 0;
let keysDown = new Set();
let floorTileImg = null;
let floorPattern = null;

const DIR_KEYS = ['south', 'south_east', 'east', 'north_east', 'north', 'north_west', 'west', 'south_west'];
const TERMINAL_ACTIONS = new Set(['death', 'die', 'defeat', 'collapse', 'explode', 'explosion', 'destroy']);
const ACTION_ICONS = {
  idle: '🧍',
  move: '🏃',
  attack: '⚔',
  slash: '⚔',
  jump: '⬆',
  cast: '✨',
  shoot: '🏹',
  hurt: '💥',
  death: '💀',
  custom: '★',
};

function frameToCanvas(frameObj, w, h) {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const ctx = c.getContext('2d');
  const buf = new Uint8ClampedArray(w * h * 4);
  // Composite visible layers bottom-to-top
  for (const ly of frameObj.layers || []) {
    if (!ly.visible || !ly.data) continue;
    const op = ly.opacity ?? 1;
    const d = ly.data;
    for (let i = 0; i < buf.length; i += 4) {
      const sa = (d[i + 3] / 255) * op;
      if (sa <= 0) continue;
      const da = buf[i + 3] / 255;
      const outA = sa + da * (1 - sa);
      if (outA > 0) {
        buf[i] = Math.round((d[i] * sa + buf[i] * da * (1 - sa)) / outA);
        buf[i + 1] = Math.round((d[i + 1] * sa + buf[i + 1] * da * (1 - sa)) / outA);
        buf[i + 2] = Math.round((d[i + 2] * sa + buf[i + 2] * da * (1 - sa)) / outA);
        buf[i + 3] = Math.round(outA * 255);
      }
    }
  }
  ctx.putImageData(new ImageData(buf, w, h), 0, 0);
  return c;
}

function computeOpaqueBounds(canvas) {
  if (canvas._bounds) return canvas._bounds;
  const w = canvas.width, h = canvas.height;
  const data = canvas.getContext('2d').getImageData(0, 0, w, h).data;
  let minX = w, minY = h, maxX = -1, maxY = -1;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (data[(y * w + x) * 4 + 3] > 10) {
        if (x < minX) minX = x;
        if (y < minY) minY = y;
        if (x > maxX) maxX = x;
        if (y > maxY) maxY = y;
      }
    }
  }
  if (maxX < minX) canvas._bounds = { minX: 0, minY: 0, maxX: w - 1, maxY: h - 1 };
  else canvas._bounds = { minX, minY, maxX, maxY };
  return canvas._bounds;
}

function buildClipsFromProject() {
  const p = deps.state.project;
  if (!p || !p.frames || !p.frames.length) return;
  const allCanvases = p.frames.map((f) => frameToCanvas(f, p.w, p.h));
  const defaultDur = Math.round(1000 / Math.max(1, p.fps || 10));
  const allDurs = p.frames.map((f) => (f.duration_ms && f.duration_ms > 0 ? f.duration_ms : defaultDur));

  clips = {};
  const tags = Array.isArray(p.tags) ? p.tags : [];
  const dirMap = {};
  const customActions = [];

  for (const t of tags) {
    const low = (t.name || '').toLowerCase().trim();
    const from = Math.max(0, Math.min(allCanvases.length - 1, t.from | 0));
    const to = Math.max(from, Math.min(allCanvases.length - 1, t.to | 0));
    const subFrames = allCanvases.slice(from, to + 1);
    const subDurs = allDurs.slice(from, to + 1);
    if (!subFrames.length) continue;

    if (DIR_KEYS.includes(low) || ['front', 'back', 'left', 'right'].includes(low)) {
      const norm = low === 'front' ? 'south' : low === 'back' ? 'north' : low === 'left' ? 'west' : low === 'right' ? 'east' : low;
      dirMap[norm] = { frames: subFrames, durs: subDurs };
    } else if (low === 'idle') {
      clips.idle = { label: 'Idle', frames: subFrames, durs: subDurs, mode: 'loop' };
    } else if (low === 'walk' || low === 'move' || low === 'run') {
      clips.move = { label: 'Move', frames: subFrames, durs: subDurs, mode: 'loop' };
    } else {
      const mode = TERMINAL_ACTIONS.has(low) ? 'hold' : 'oneshot';
      customActions.push({ key: low, label: t.name, frames: subFrames, durs: subDurs, mode });
    }
  }

  if (Object.keys(dirMap).length) {
    const firstDir = dirMap.south || Object.values(dirMap)[0];
    clips.move = {
      label: 'Move',
      frames: firstDir.frames,
      durs: firstDir.durs,
      mode: 'loop',
      dirMap,
    };
    if (!clips.idle) {
      const idleMap = {};
      for (const [k, v] of Object.entries(dirMap)) {
        idleMap[k] = { frames: [v.frames[0]], durs: [v.durs[0]] };
      }
      clips.idle = {
        label: 'Idle',
        frames: [firstDir.frames[0]],
        durs: [firstDir.durs[0]],
        mode: 'loop',
        dirMap: idleMap,
      };
    }
  } else {
    if (!clips.move) {
      clips.move = { label: 'Move', frames: allCanvases, durs: allDurs, mode: 'loop' };
    }
    if (!clips.idle) {
      clips.idle = { label: 'Idle', frames: [allCanvases[0]], durs: [allDurs[0]], mode: 'loop' };
    }
  }

  for (const act of customActions) {
    clips[act.key] = act;
  }
}

function renderActionButtons() {
  const bar = $('ptActionButtons');
  if (!bar) return;
  bar.innerHTML = '';
  const entries = Object.entries(clips);
  let hkIdx = 1;
  for (const [key, clip] of entries) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'pt-act-btn' + (activeAction === key ? ' active' : '');
    btn.dataset.action = key;
    const icon = ACTION_ICONS[key] || '▶';
    const hk = key !== 'idle' && key !== 'move' && hkIdx <= 9 ? `<kbd>${hkIdx++}</kbd>` : '';
    btn.innerHTML = `${icon} ${clip.label}${hk}`;
    btn.onclick = () => triggerAction(key);
    bar.appendChild(btn);
  }
  if ($('btnPtRespawn')) $('btnPtRespawn').hidden = !deadHeld;
}

export function triggerAction(key) {
  if (!clips[key]) return;
  deadHeld = false;
  activeAction = key;
  actionFrameIdx = 0;
  actionTimerMs = 0;
  renderActionButtons();
}

async function populateBindAssetsAndFloors() {
  try {
    const [anims, tiles] = await Promise.all([
      deps.api.assets(40, 'animation'),
      deps.api.assets(24, 'tile'),
    ]);
    const bindSel = $('ptBindAsset');
    if (bindSel) {
      const items = anims?.items || [];
      bindSel.innerHTML = '<option value="">Select saved animation…</option>';
      for (const it of items) {
        const opt = document.createElement('option');
        opt.value = it.id;
        opt.textContent = `${(it.title || it.id).slice(0, 26)} (${it.frames || '?'}f)`;
        bindSel.appendChild(opt);
      }
    }
    const floorSel = $('ptFloor');
    if (floorSel) {
      [...floorSel.querySelectorAll('option[data-asset="1"]')].forEach((o) => o.remove());
      for (const it of (tiles?.items || []).slice(0, 8)) {
        const opt = document.createElement('option');
        opt.value = `asset:${it.url || `/files/${it.id}/sprite.png`}`;
        opt.dataset.asset = '1';
        opt.textContent = `Tile: ${(it.title || it.id).slice(0, 18)}`;
        floorSel.appendChild(opt);
      }
    }
  } catch { /* ignore */ }
}

async function bindSelectedAsset() {
  const slotRaw = $('ptBindSlot')?.value || 'attack';
  const aid = $('ptBindAsset')?.value;
  if (!aid) { deps.toast('Pick a saved animation first', true); return; }
  try {
    const rec = await deps.api.asset(aid);
    const urls = rec.frame_urls || [];
    if (!urls.length) throw new Error('Asset has no frames');
    const imgs = await Promise.all(urls.map((u) => deps.loadImage(u)));
    const canvases = imgs.map((im) => {
      const c = document.createElement('canvas');
      c.width = im.naturalWidth || 64;
      c.height = im.naturalHeight || 64;
      const x = c.getContext('2d');
      x.imageSmoothingEnabled = false;
      x.drawImage(im, 0, 0);
      return c;
    });
    const defDur = Math.round(1000 / Math.max(1, rec.fps || 10));
    const durs = Array.isArray(rec.frame_durations) && rec.frame_durations.length === canvases.length
      ? rec.frame_durations
      : canvases.map(() => defDur);
    const key = slotRaw === 'custom'
      ? (rec.motion || rec.title || 'custom').toLowerCase().replace(/[^a-z0-9_]+/g, '_').slice(0, 16) || 'custom'
      : slotRaw;
    const mode = key === 'idle' || key === 'move'
      ? 'loop'
      : (TERMINAL_ACTIONS.has(key) ? 'hold' : 'oneshot');
    const label = slotRaw === 'custom'
      ? (rec.motion || rec.title || 'Custom').slice(0, 16)
      : (slotRaw.charAt(0).toUpperCase() + slotRaw.slice(1));
    clips[key] = { label, frames: canvases, durs, mode };
    renderActionButtons();
    deps.toast(`Bound "${label}" (${canvases.length}f)`);
  } catch (e) {
    deps.toast('Bind failed: ' + (e.message || e), true);
  }
}

async function updateFloorPattern() {
  const v = $('ptFloor')?.value || 'grid';
  floorTileImg = null;
  floorPattern = null;
  if (v.startsWith('asset:')) {
    try {
      floorTileImg = await deps.loadImage(v.slice(6));
    } catch { floorTileImg = null; }
  }
}

function activeSpriteFrame(clip) {
  if (clip.dirMap) {
    const d = clip.dirMap[facing] || clip.dirMap.south || Object.values(clip.dirMap)[0];
    if (d && d.frames.length) {
      const idx = Math.min(actionFrameIdx, d.frames.length - 1);
      return { canvas: d.frames[idx], dur: d.durs[idx] || 100, len: d.frames.length, flipped: false };
    }
  }
  const idx = Math.min(actionFrameIdx, clip.frames.length - 1);
  return { canvas: clip.frames[idx], dur: clip.durs[idx] || 100, len: clip.frames.length, flipped: flipX };
}

function stepPlaytest(ts) {
  if (!open) return;
  const dt = lastTs ? Math.min(50, ts - lastTs) : 16;
  lastTs = ts;

  const cv = $('playtestCanvas');
  if (cv) {
    const rect = cv.parentElement.getBoundingClientRect();
    const cw = Math.max(160, Math.floor(rect.width));
    const ch = Math.max(160, Math.floor(rect.height));
    if (cv.width !== cw || cv.height !== ch) {
      cv.width = cw;
      cv.height = ch;
      floorPattern = null;
    }

    let dx = 0, dy = 0;
    if (keysDown.has('KeyA') || keysDown.has('ArrowLeft')) dx -= 1;
    if (keysDown.has('KeyD') || keysDown.has('ArrowRight')) dx += 1;
    if (keysDown.has('KeyW') || keysDown.has('ArrowUp')) dy -= 1;
    if (keysDown.has('KeyS') || keysDown.has('ArrowDown')) dy += 1;

    const moving = dx !== 0 || dy !== 0;
    if (moving) {
      if (deadHeld) deadHeld = false;
      const len = Math.hypot(dx, dy);
      const spd = parseFloat($('ptSpeed')?.value || '120');
      posX += (dx / len) * spd * (dt / 1000);
      posY += (dy / len) * spd * (dt / 1000);
      const margin = 32;
      posX = Math.max(-cw / 2 + margin, Math.min(cw / 2 - margin, posX));
      posY = Math.max(-ch / 2 + margin, Math.min(ch / 2 - margin, posY));

      if (dx < 0) flipX = true;
      else if (dx > 0) flipX = false;

      if (clips.move?.dirMap) {
        if (dx === 0 && dy > 0) facing = 'south';
        else if (dx === 0 && dy < 0) facing = 'north';
        else if (dy === 0 && dx > 0) facing = 'east';
        else if (dy === 0 && dx < 0) facing = 'west';
        else if (clips.move.dirMap.south_east) {
          if (dy > 0 && dx > 0) facing = 'south_east';
          else if (dy > 0 && dx < 0) facing = 'south_west';
          else if (dy < 0 && dx > 0) facing = 'north_east';
          else if (dy < 0 && dx < 0) facing = 'north_west';
        } else {
          facing = Math.abs(dx) >= Math.abs(dy) ? (dx > 0 ? 'east' : 'west') : (dy > 0 ? 'south' : 'north');
        }
      }
    }

    const curClip = clips[activeAction] || clips.idle || clips.move;
    if (curClip && curClip.mode === 'loop') {
      const target = moving ? 'move' : 'idle';
      if (activeAction !== target && clips[target]) {
        activeAction = target;
        actionFrameIdx = 0;
        actionTimerMs = 0;
        renderActionButtons();
      }
    }

    const clip = clips[activeAction] || clips.idle || clips.move;
    const ctx = cv.getContext('2d');
    ctx.imageSmoothingEnabled = false;

    // Draw floor
    const fl = $('ptFloor')?.value || 'grid';
    if (fl === 'dark') {
      ctx.fillStyle = '#12111a';
      ctx.fillRect(0, 0, cw, ch);
    } else if (fl === 'grass') {
      ctx.fillStyle = '#1d3324';
      ctx.fillRect(0, 0, cw, ch);
      ctx.fillStyle = 'rgba(255,255,255,0.04)';
      for (let gx = 0; gx < cw; gx += 32) {
        for (let gy = 0; gy < ch; gy += 32) {
          if (((gx + gy) / 32) % 2 === 0) ctx.fillRect(gx, gy, 32, 32);
        }
      }
    } else if (fl.startsWith('asset:') && floorTileImg) {
      if (!floorPattern) floorPattern = ctx.createPattern(floorTileImg, 'repeat');
      if (floorPattern) {
        ctx.fillStyle = floorPattern;
        ctx.fillRect(0, 0, cw, ch);
      }
    } else {
      ctx.fillStyle = '#171624';
      ctx.fillRect(0, 0, cw, ch);
      ctx.strokeStyle = 'rgba(255,255,255,0.06)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let gx = 0; gx < cw; gx += 32) { ctx.moveTo(gx + 0.5, 0); ctx.lineTo(gx + 0.5, ch); }
      for (let gy = 0; gy < ch; gy += 32) { ctx.moveTo(0, gy + 0.5); ctx.lineTo(cw, gy + 0.5); }
      ctx.stroke();
    }

    if (clip && clip.frames.length) {
      const info = activeSpriteFrame(clip);
      if (!deadHeld) {
        actionTimerMs += dt;
        if (actionTimerMs >= info.dur) {
          actionTimerMs = 0;
          if (actionFrameIdx + 1 < info.len) {
            actionFrameIdx += 1;
          } else if (clip.mode === 'loop') {
            actionFrameIdx = 0;
          } else if (clip.mode === 'hold') {
            actionFrameIdx = info.len - 1;
            deadHeld = true;
            if ($('btnPtRespawn')) $('btnPtRespawn').hidden = false;
          } else {
            activeAction = moving ? 'move' : 'idle';
            actionFrameIdx = 0;
            renderActionButtons();
          }
        }
      }
      const drawInfo = activeSpriteFrame(clips[activeAction] || clip);
      const scale = parseInt($('ptScale')?.value || '4', 10) || 4;
      const dw = drawInfo.canvas.width * scale;
      const dh = drawInfo.canvas.height * scale;
      const sx = Math.round(cw / 2 + posX);
      const sy = Math.round(ch / 2 + posY);

      // Ground shadow
      ctx.fillStyle = 'rgba(0,0,0,0.35)';
      ctx.beginPath();
      ctx.ellipse(sx, sy + dh / 2 - 4, dw * 0.28, Math.max(4, dh * 0.08), 0, 0, Math.PI * 2);
      ctx.fill();

      ctx.save();
      ctx.translate(sx, sy);
      if (drawInfo.flipped && clip.mode !== 'hold') ctx.scale(-1, 1);
      ctx.drawImage(drawInfo.canvas, -dw / 2, -dh / 2, dw, dh);
      ctx.restore();

      if ($('ptShowBounds')?.checked) {
        const b = computeOpaqueBounds(drawInfo.canvas);
        const cwSpr = drawInfo.canvas.width;
        const chSpr = drawInfo.canvas.height;
        const flipped = drawInfo.flipped && clip.mode !== 'hold';
        const bx0 = flipped ? (cwSpr - 1 - b.maxX) : b.minX;
        const bx1 = flipped ? (cwSpr - 1 - b.minX) : b.maxX;
        const rx = sx - dw / 2 + bx0 * scale;
        const ry = sy - dh / 2 + b.minY * scale;
        const rw = (bx1 - bx0 + 1) * scale;
        const rh = (b.maxY - b.minY + 1) * scale;
        ctx.save();
        ctx.strokeStyle = '#22d3ee';
        ctx.lineWidth = 1.5;
        ctx.setLineDash([4, 3]);
        ctx.strokeRect(rx + 0.5, ry + 0.5, rw, rh);
        ctx.setLineDash([]);
        const pivY = sy - dh / 2 + (b.maxY + 1) * scale;
        ctx.strokeStyle = '#ffd026';
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(sx - 6, pivY); ctx.lineTo(sx + 6, pivY);
        ctx.moveTo(sx, pivY - 6); ctx.lineTo(sx, pivY + 6);
        ctx.stroke();
        const lbl = `${bx1 - bx0 + 1}×${b.maxY - b.minY + 1}px · ${activeAction} [${actionFrameIdx + 1}/${drawInfo.len}]`;
        ctx.font = 'bold 10px monospace';
        const tw = ctx.measureText(lbl).width + 8;
        ctx.fillStyle = 'rgba(18,16,28,0.85)';
        ctx.fillRect(rx, Math.max(4, ry - 16), tw, 14);
        ctx.fillStyle = '#22d3ee';
        ctx.fillText(lbl, rx + 4, Math.max(14, ry - 6));
        ctx.restore();
      }
    }
  }
  rafId = requestAnimationFrame(stepPlaytest);
}

export function isPlaytestOpen() {
  return open;
}

export function openPlaytest() {
  if (!deps?.state?.project) return;
  open = true;
  posX = 0;
  posY = 0;
  facing = 'south';
  flipX = false;
  deadHeld = false;
  activeAction = 'idle';
  actionFrameIdx = 0;
  actionTimerMs = 0;
  keysDown.clear();
  buildClipsFromProject();
  renderActionButtons();
  populateBindAssetsAndFloors();
  if ($('playtestOverlay')) $('playtestOverlay').hidden = false;
  lastTs = 0;
  cancelAnimationFrame(rafId);
  rafId = requestAnimationFrame(stepPlaytest);
}

export function closePlaytest() {
  open = false;
  keysDown.clear();
  cancelAnimationFrame(rafId);
  if ($('playtestOverlay')) $('playtestOverlay').hidden = true;
}

export function initPlaytest(config) {
  deps = config;
  if ($('btnPlaytestClose')) $('btnPlaytestClose').onclick = closePlaytest;
  if ($('btnPtBind')) $('btnPtBind').onclick = bindSelectedAsset;
  if ($('ptFloor')) $('ptFloor').onchange = updateFloorPattern;
  if ($('btnPtRespawn')) {
    $('btnPtRespawn').onclick = () => {
      deadHeld = false;
      activeAction = 'idle';
      actionFrameIdx = 0;
      actionTimerMs = 0;
      renderActionButtons();
    };
  }

  window.addEventListener('keydown', (e) => {
    if (!open) return;
    const tag = (e.target?.tagName || '').toLowerCase();
    if (tag === 'input' || tag === 'select' || tag === 'textarea') return;
    if (e.key === 'Escape') {
      e.preventDefault();
      closePlaytest();
      return;
    }
    if (['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.code)) {
      e.preventDefault();
      keysDown.add(e.code);
      return;
    }
    if (e.code === 'Space') {
      e.preventDefault();
      const extra = Object.keys(clips).find((k) => k !== 'idle' && k !== 'move');
      if (extra) triggerAction(extra);
      return;
    }
    if (e.key >= '1' && e.key <= '9') {
      const extras = Object.keys(clips).filter((k) => k !== 'idle' && k !== 'move');
      const target = extras[parseInt(e.key, 10) - 1];
      if (target) {
        e.preventDefault();
        triggerAction(target);
      }
    }
  });
  window.addEventListener('keyup', (e) => {
    keysDown.delete(e.code);
  });
}
