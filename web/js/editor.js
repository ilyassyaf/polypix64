// Canvas editor: rendering, tools, zoom/pan.
import {
  state, frame, layer, composite, compositeInto, setPixel, getPixel, hexToRgba, rgbaToHex,
  pushUndo, markDirty, saveLocal,
} from './state.js';

const $ = (id) => document.getElementById(id);
let els = null;
let ctxMain, ctxOverlay;
let drawing = false, lastCell = null, startCell = null, shape = null, shapeCur = null, shapeConstrain = false, pan = null, rmbErase = false;
let spaceDown = false, spaceDragged = false;
let hoverCell = null;
let offset = { x: 0, y: 0 };
let raf = 0;
let vpRaf = 0;
let overlayRaf = 0;
let strokeRaf = 0;
let spriteCanvas = null, spriteCtx = null;
let compBuf = null, compW = 0, compH = 0, mainImgData = null;
let onionCanvas = null, onionCtx = null, onionBuf = null, onionImgData = null;
let vpW = 0, vpH = 0;
export const hooks = {
  onChange: () => {},
  onColor: () => {},
  onStatus: () => {},
  onContextMenu: () => {},
  onHover: () => {},
  onSpaceTap: () => {},
};

// ---------------------------------------------------------------- mask (edit)
// A mask is painted straight onto the overlay: white cells are the only ones
// the img2img pass may touch, everything else is copied back untouched.
let maskMode = false;
let mask = null;
let maskPainting = false;
let maskEraseNow = false;
let maskRectStart = null;
let maskRectCur = null;
let compareImg = null;
let keyPickCb = null;
let keyPickCancel = null;
let pickPxCanvas = null;
let pickPxCtx = null;
let matteMode = null; // null | 'keep' | 'erase'
let mattePainting = false;
let matteEraseStroke = false;
let matteDirty = false;
let matteCanvas = null;
let matteCtx = null;
let matteLastPt = null;
let matteChangeCb = null;
let showAnimDiff = false;
let selection = null;
let clipboard = null;
let selDrag = null;

function ensureSelection() {
  const p = state.project;
  if (!p) return null;
  if (!selection || selection.length !== p.w * p.h) selection = new Uint8Array(p.w * p.h);
  return selection;
}

export function hasSelection() {
  if (!selection) return false;
  for (let i = 0; i < selection.length; i++) if (selection[i]) return true;
  return false;
}

export function clearSelection() {
  selection = null;
  selDrag = null;
  render();
}

export function selectAll() {
  const sel = ensureSelection();
  if (!sel) return;
  sel.fill(1);
  render();
}

export function deleteSelection() {
  if (!hasSelection()) return false;
  const p = state.project, l = layer();
  pushUndo();
  for (let i = 0; i < selection.length; i++) {
    if (selection[i]) {
      l.data[i * 4] = 0; l.data[i * 4 + 1] = 0; l.data[i * 4 + 2] = 0; l.data[i * 4 + 3] = 0;
    }
  }
  afterEdit();
  return true;
}

export function copySelection() {
  const p = state.project, l = layer();
  if (!p || !hasSelection()) return false;
  let minX = p.w, minY = p.h, maxX = -1, maxY = -1;
  for (let y = 0; y < p.h; y++) {
    for (let x = 0; x < p.w; x++) {
      if (selection[y * p.w + x]) {
        if (x < minX) minX = x;
        if (y < minY) minY = y;
        if (x > maxX) maxX = x;
        if (y > maxY) maxY = y;
      }
    }
  }
  if (maxX < minX) return false;
  const cw = maxX - minX + 1, ch = maxY - minY + 1;
  const data = new Uint8ClampedArray(cw * ch * 4);
  for (let y = 0; y < ch; y++) {
    for (let x = 0; x < cw; x++) {
      const si = (minY + y) * p.w + (minX + x);
      if (!selection[si]) continue;
      const di = (y * cw + x) * 4;
      data[di] = l.data[si * 4];
      data[di + 1] = l.data[si * 4 + 1];
      data[di + 2] = l.data[si * 4 + 2];
      data[di + 3] = l.data[si * 4 + 3];
    }
  }
  clipboard = { w: cw, h: ch, x: minX, y: minY, data };
  return true;
}

export function cutSelection() {
  if (!copySelection()) return false;
  return deleteSelection();
}

export function pasteSelection() {
  if (!clipboard || !state.project) return false;
  const p = state.project, l = layer();
  pushUndo();
  const sel = ensureSelection();
  sel.fill(0);
  const ox = Math.min(clipboard.x, Math.max(0, p.w - clipboard.w));
  const oy = Math.min(clipboard.y, Math.max(0, p.h - clipboard.h));
  for (let y = 0; y < clipboard.h; y++) {
    const py = oy + y;
    if (py < 0 || py >= p.h) continue;
    for (let x = 0; x < clipboard.w; x++) {
      const px = ox + x;
      if (px < 0 || px >= p.w) continue;
      const si = (y * clipboard.w + x) * 4;
      const di = (py * p.w + px) * 4;
      if (clipboard.data[si + 3] > 0) {
        l.data[di] = clipboard.data[si];
        l.data[di + 1] = clipboard.data[si + 1];
        l.data[di + 2] = clipboard.data[si + 2];
        l.data[di + 3] = clipboard.data[si + 3];
        sel[py * p.w + px] = 1;
      }
    }
  }
  afterEdit();
  return true;
}

export function nudgeSelection(dx, dy) {
  if (!hasSelection() || !state.project) return false;
  const p = state.project, l = layer();
  pushUndo();
  const oldData = new Uint8ClampedArray(l.data);
  const oldSel = new Uint8Array(selection);
  for (let i = 0; i < oldSel.length; i++) {
    if (oldSel[i]) {
      l.data[i * 4] = 0; l.data[i * 4 + 1] = 0; l.data[i * 4 + 2] = 0; l.data[i * 4 + 3] = 0;
    }
  }
  selection.fill(0);
  for (let y = 0; y < p.h; y++) {
    for (let x = 0; x < p.w; x++) {
      const si = y * p.w + x;
      if (!oldSel[si]) continue;
      const nx = x + dx, ny = y + dy;
      if (nx < 0 || ny < 0 || nx >= p.w || ny >= p.h) continue;
      const di = ny * p.w + nx;
      selection[di] = 1;
      if (oldData[si * 4 + 3] > 0) {
        l.data[di * 4] = oldData[si * 4];
        l.data[di * 4 + 1] = oldData[si * 4 + 1];
        l.data[di * 4 + 2] = oldData[si * 4 + 2];
        l.data[di * 4 + 3] = oldData[si * 4 + 3];
      }
    }
  }
  afterEdit();
  return true;
}

export function selectionToEditMask() {
  if (!hasSelection() || !state.project) return false;
  ensureMask();
  mask.set(selection);
  setMaskMode(true);
  render();
  hooks.onStatus();
  return true;
}

function magicWandSelect(sx, sy, add = false) {
  const p = state.project, l = layer();
  if (!p || sx < 0 || sy < 0 || sx >= p.w || sy >= p.h) return;
  const sel = ensureSelection();
  if (!add) sel.fill(0);
  const target = getPixel(l, p.w, sx, sy);
  const seen = new Uint8Array(p.w * p.h);
  const q = [[sx, sy]];
  seen[sy * p.w + sx] = 1;
  while (q.length) {
    const [x, y] = q.pop();
    sel[y * p.w + x] = 1;
    for (const [nx, ny] of [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]]) {
      if (nx < 0 || ny < 0 || nx >= p.w || ny >= p.h) continue;
      const idx = ny * p.w + nx;
      if (seen[idx]) continue;
      const c = getPixel(l, p.w, nx, ny);
      if (c[0] === target[0] && c[1] === target[1] && c[2] === target[2] && c[3] === target[3]) {
        seen[idx] = 1;
        q.push([nx, ny]);
      }
    }
  }
}

function rasterizeLasso(pts, w, h, add = false, sub = false) {
  const sel = ensureSelection();
  if (!add && !sub) sel.fill(0);
  if (pts.length < 3) return;
  for (let y = 0; y < h; y++) {
    const py = y + 0.5;
    for (let x = 0; x < w; x++) {
      const px = x + 0.5;
      let inside = false;
      for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
        const xi = pts[i].x + 0.5, yi = pts[i].y + 0.5;
        const xj = pts[j].x + 0.5, yj = pts[j].y + 0.5;
        if (((yi > py) !== (yj > py)) && (px < ((xj - xi) * (py - yi)) / ((yj - yi) || 1e-6) + xi)) {
          inside = !inside;
        }
      }
      if (inside) sel[y * w + x] = sub ? 0 : 1;
    }
  }
}

function drawSelectionOverlay(m) {
  const { w, h, z, ox, oy, visX0, visY0, visX1, visY1 } = m;
  if (selection && selection.length === w * h) {
    ctxOverlay.fillStyle = 'rgba(56, 217, 255, 0.22)';
    for (let y = visY0; y < visY1; y++) {
      let run = -1;
      for (let x = visX0; x <= visX1; x++) {
        const on = x < visX1 && selection[y * w + x];
        if (on && run < 0) run = x;
        else if (!on && run >= 0) {
          ctxOverlay.fillRect(ox + run * z, oy + y * z, (x - run) * z, z);
          run = -1;
        }
      }
    }
    ctxOverlay.save();
    ctxOverlay.strokeStyle = '#38d9ff';
    ctxOverlay.lineWidth = 1;
    ctxOverlay.setLineDash([3, 3]);
    ctxOverlay.beginPath();
    for (let y = visY0; y < visY1; y++) {
      for (let x = visX0; x < visX1; x++) {
        if (!selection[y * w + x]) continue;
        const sx = ox + x * z, sy = oy + y * z;
        if (y === 0 || !selection[(y - 1) * w + x]) {
          ctxOverlay.moveTo(sx, sy + 0.5); ctxOverlay.lineTo(sx + z, sy + 0.5);
        }
        if (y === h - 1 || !selection[(y + 1) * w + x]) {
          ctxOverlay.moveTo(sx, sy + z - 0.5); ctxOverlay.lineTo(sx + z, sy + z - 0.5);
        }
        if (x === 0 || !selection[y * w + (x - 1)]) {
          ctxOverlay.moveTo(sx + 0.5, sy); ctxOverlay.lineTo(sx + 0.5, sy + z);
        }
        if (x === w - 1 || !selection[y * w + (x + 1)]) {
          ctxOverlay.moveTo(sx + z - 0.5, sy); ctxOverlay.lineTo(sx + z - 0.5, sy + z);
        }
      }
    }
    ctxOverlay.stroke();
    ctxOverlay.restore();
  }
  if (selDrag) {
    ctxOverlay.save();
    ctxOverlay.strokeStyle = '#38d9ff';
    ctxOverlay.lineWidth = 1.5;
    ctxOverlay.setLineDash([4, 3]);
    if (selDrag.mode === 'rect') {
      const x0 = ox + Math.min(selDrag.start.x, selDrag.cur.x) * z;
      const y0 = oy + Math.min(selDrag.start.y, selDrag.cur.y) * z;
      const rw = (Math.abs(selDrag.start.x - selDrag.cur.x) + 1) * z;
      const rh = (Math.abs(selDrag.start.y - selDrag.cur.y) + 1) * z;
      ctxOverlay.strokeRect(x0 + 0.5, y0 + 0.5, rw, rh);
    } else if (selDrag.mode === 'lasso' && selDrag.pts.length > 1) {
      ctxOverlay.beginPath();
      ctxOverlay.moveTo(ox + (selDrag.pts[0].x + 0.5) * z, oy + (selDrag.pts[0].y + 0.5) * z);
      for (let i = 1; i < selDrag.pts.length; i++) {
        ctxOverlay.lineTo(ox + (selDrag.pts[i].x + 0.5) * z, oy + (selDrag.pts[i].y + 0.5) * z);
      }
      ctxOverlay.stroke();
    }
    ctxOverlay.restore();
  }
}

export function setCompareImage(url) {
  if (!url) { compareImg = null; render(); return; }
  const img = new Image();
  img.crossOrigin = 'anonymous';
  img.onload = () => { compareImg = img; render(); };
  img.src = url;
}

export function clearCompare() {
  compareImg = null;
  render();
}

export function startKeyColorPick(onPick, onCancel) {
  keyPickCb = typeof onPick === 'function' ? onPick : null;
  keyPickCancel = typeof onCancel === 'function' ? onCancel : null;
  els?.main?.classList.toggle('picking-key', !!keyPickCb);
}

export function cancelKeyColorPick() {
  const cb = keyPickCancel;
  keyPickCb = null;
  keyPickCancel = null;
  els?.main?.classList.remove('picking-key');
  if (cb) cb();
}

function ensureMatteCanvas() {
  const w = Math.min(256, Math.max(64, compareImg?.naturalWidth || state.project?.w || 64));
  const h = Math.min(256, Math.max(64, compareImg?.naturalHeight || state.project?.h || 64));
  if (!matteCanvas) {
    matteCanvas = document.createElement('canvas');
    matteCanvas.width = w;
    matteCanvas.height = h;
    matteCtx = matteCanvas.getContext('2d');
  } else if (matteCanvas.width !== w || matteCanvas.height !== h) {
    const tmp = document.createElement('canvas');
    tmp.width = w;
    tmp.height = h;
    tmp.getContext('2d').drawImage(matteCanvas, 0, 0, w, h);
    matteCanvas.width = w;
    matteCanvas.height = h;
    matteCtx = matteCanvas.getContext('2d');
    if (matteDirty) matteCtx.drawImage(tmp, 0, 0);
  }
  return matteCanvas;
}

export function setMatteBrushMode(mode, onChange = null) {
  matteMode = mode === 'keep' || mode === 'erase' ? mode : null;
  matteChangeCb = typeof onChange === 'function' ? onChange : matteChangeCb;
  els?.main?.classList.toggle('matte-keep', matteMode === 'keep');
  els?.main?.classList.toggle('matte-erase', matteMode === 'erase');
  if (matteMode) ensureMatteCanvas();
  scheduleOverlay();
}

export function getMatteBrushMode() { return matteMode; }
export function hasMatteBrush() { return !!(matteCanvas && matteDirty); }

export function clearMatteBrush() {
  matteDirty = false;
  if (matteCtx && matteCanvas) matteCtx.clearRect(0, 0, matteCanvas.width, matteCanvas.height);
  scheduleOverlay();
  if (matteChangeCb) matteChangeCb();
}

export function matteBrushDataURL() {
  if (!matteCanvas || !matteDirty) return null;
  return matteCanvas.toDataURL('image/png');
}

export function setAnimDiffMode(on) {
  showAnimDiff = !!on;
  scheduleOverlay();
}

export function getAnimDiffPct() {
  const p = state.project;
  if (!p || !p.frames || p.frames.length < 2) return null;
  const prevIdx = (p.current - 1 + p.frames.length) % p.frames.length;
  const cur = (compBuf && compW === p.w && compH === p.h) ? compBuf : composite(frame(p), p.w, p.h);
  const prev = composite(p.frames[prevIdx], p.w, p.h);
  let changed = 0, unionOpaque = 0;
  for (let i = 0; i < cur.length; i += 4) {
    const ca = cur[i + 3] > 0, pa = prev[i + 3] > 0;
    if (!ca && !pa) continue;
    unionOpaque++;
    if (ca !== pa || cur[i] !== prev[i] || cur[i + 1] !== prev[i + 1] || cur[i + 2] !== prev[i + 2]) {
      changed++;
    }
  }
  return unionOpaque > 0 ? Math.round((changed * 1000) / unionOpaque) / 10 : 0;
}

function mattePointFromEvent(e) {
  const r = els?.main?.getBoundingClientRect();
  if (!r || !state.project) return null;
  const mc = ensureMatteCanvas();
  const { ox, oy, cssW, cssH } = getStageMetrics();
  const u = Math.max(0, Math.min(1, (e.clientX - r.left - ox) / Math.max(1, cssW)));
  const v = Math.max(0, Math.min(1, (e.clientY - r.top - oy) / Math.max(1, cssH)));
  return { x: u * mc.width, y: v * mc.height };
}

function paintMatteStroke(a, b, erase) {
  const mc = ensureMatteCanvas();
  const ctx = matteCtx;
  const p = state.project;
  const scale = mc.width / Math.max(1, p?.w || 64);
  const lw = Math.max(2, (state.brush || 1) * scale);
  ctx.save();
  ctx.globalCompositeOperation = erase ? 'destination-out' : 'source-over';
  ctx.strokeStyle = matteMode === 'erase' ? '#ff2040' : '#00ff40';
  ctx.fillStyle = ctx.strokeStyle;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  ctx.lineWidth = lw;
  ctx.beginPath();
  ctx.moveTo(a.x, a.y);
  ctx.lineTo(b.x, b.y);
  ctx.stroke();
  if (a.x === b.x && a.y === b.y) {
    ctx.beginPath();
    ctx.arc(a.x, a.y, lw / 2, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
  if (!erase) matteDirty = true;
}

function sampleRawOrCanvasAtEvent(e) {
  const r = els?.main?.getBoundingClientRect();
  if (!r || !state.project) return null;
  if (compareImg && compareImg.naturalWidth > 0 && compareImg.naturalHeight > 0) {
    const { ox, oy, cssW, cssH } = getStageMetrics();
    const u = Math.max(0, Math.min(0.999999, (e.clientX - r.left - ox) / Math.max(1, cssW)));
    const v = Math.max(0, Math.min(0.999999, (e.clientY - r.top - oy) / Math.max(1, cssH)));
    const sx = Math.floor(u * compareImg.naturalWidth);
    const sy = Math.floor(v * compareImg.naturalHeight);
    if (!pickPxCanvas) {
      pickPxCanvas = document.createElement('canvas');
      pickPxCanvas.width = 1;
      pickPxCanvas.height = 1;
      pickPxCtx = pickPxCanvas.getContext('2d', { willReadFrequently: true });
    }
    pickPxCtx.clearRect(0, 0, 1, 1);
    pickPxCtx.drawImage(compareImg, sx, sy, 1, 1, 0, 0, 1, 1);
    const px = pickPxCtx.getImageData(0, 0, 1, 1).data;
    return rgbaToHex([px[0], px[1], px[2]]);
  }
  return sampleCanvasColor(cellFromEvent(e));
}

export function setMaskMode(on) {
  maskMode = !!on;
  if (maskMode) ensureMask();
  render();
}

export function maskActive() { return maskMode; }

export function clearMask() {
  if (mask) mask.fill(0);
  render();
}

export function hasMask() {
  return !!mask && mask.some((v) => v > 0);
}

export function maskPixelCount() {
  if (!mask) return 0;
  let n = 0;
  for (let i = 0; i < mask.length; i++) if (mask[i]) n++;
  return n;
}

export function maskDataURL() {
  const p = state.project;
  ensureMask();
  const c = document.createElement('canvas');
  c.width = p.w; c.height = p.h;
  const x = c.getContext('2d');
  const img = x.createImageData(p.w, p.h);
  for (let i = 0; i < mask.length; i++) {
    const v = mask[i] ? 255 : 0;
    img.data[i * 4] = v; img.data[i * 4 + 1] = v; img.data[i * 4 + 2] = v;
    img.data[i * 4 + 3] = 255;
  }
  x.putImageData(img, 0, 0);
  return c.toDataURL('image/png');
}

function ensureMask() {
  const p = state.project;
  if (!p) return;
  if (!mask || mask.length !== p.w * p.h) mask = new Uint8Array(p.w * p.h);
}

function paintMask(x, y, size, val = 1) {
  const p = state.project;
  const half = Math.floor(size / 2);
  for (let dy = -half; dy < size - half; dy++) {
    for (let dx = -half; dx < size - half; dx++) {
      const px = x + dx, py = y + dy;
      if (px < 0 || py < 0 || px >= p.w || py >= p.h) continue;
      mask[py * p.w + px] = val;
    }
  }
}

function paintMaskRect(a, b, val = 1) {
  const p = state.project;
  const x0 = Math.max(0, Math.min(a.x, b.x)), x1 = Math.min(p.w - 1, Math.max(a.x, b.x));
  const y0 = Math.max(0, Math.min(a.y, b.y)), y1 = Math.min(p.h - 1, Math.max(a.y, b.y));
  for (let y = y0; y <= y1; y++) {
    for (let x = x0; x <= x1; x++) mask[y * p.w + x] = val;
  }
}

function maskLine(a, b, size, val = 1) {
  let x0 = a.x, y0 = a.y;
  const dx = Math.abs(b.x - x0), dy = Math.abs(b.y - y0);
  const sx = x0 < b.x ? 1 : -1, sy = y0 < b.y ? 1 : -1;
  let err = dx - dy, guard = 0;
  while (guard++ < 4096) {
    paintMask(x0, y0, size, val);
    if (x0 === b.x && y0 === b.y) break;
    const e2 = 2 * err;
    if (e2 > -dy) { err -= dy; x0 += sx; }
    if (e2 < dx) { err += dx; y0 += sy; }
  }
}

function drawMaskOverlay(m) {
  const { w, h, z, ox, oy, visX0, visY0, visX1, visY1 } = m;
  if (!mask || mask.length !== w * h) return;
  ctxOverlay.fillStyle = 'rgba(255,64,86,0.42)';
  for (let y = visY0; y < visY1; y++) {
    let run = -1;
    for (let x = visX0; x <= visX1; x++) {
      const on = x < visX1 && mask[y * w + x];
      if (on && run < 0) run = x;
      else if (!on && run >= 0) {
        ctxOverlay.fillRect(ox + run * z, oy + y * z, (x - run) * z, z);
        run = -1;
      }
    }
  }
}

function syncViewportSize() {
  if (!els?.viewport || !els?.main || !els?.overlay) return false;
  const nw = Math.max(1, Math.floor(els.viewport.clientWidth));
  const nh = Math.max(1, Math.floor(els.viewport.clientHeight));
  if (nw !== vpW || nh !== vpH || els.main.width !== nw || els.main.height !== nh) {
    vpW = nw;
    vpH = nh;
    els.main.width = nw;
    els.main.height = nh;
    els.overlay.width = nw;
    els.overlay.height = nh;
    ctxMain = els.main.getContext('2d');
    ctxOverlay = els.overlay.getContext('2d');
    ctxMain.imageSmoothingEnabled = false;
    return true;
  }
  return false;
}

function getStageMetrics() {
  const p = state.project;
  const w = p ? p.w : 1;
  const h = p ? p.h : 1;
  const z = state.zoom;
  const cw = vpW || els?.viewport?.clientWidth || 1;
  const ch = vpH || els?.viewport?.clientHeight || 1;
  const cssW = Math.max(1, Math.round(w * z));
  const cssH = Math.max(1, Math.round(h * z));
  const ox = Math.round((cw - cssW) / 2 + offset.x);
  const oy = Math.round((ch - cssH) / 2 + offset.y);
  const visX0 = Math.max(0, Math.floor(-ox / z));
  const visY0 = Math.max(0, Math.floor(-oy / z));
  const visX1 = Math.min(w, Math.ceil((cw - ox) / z));
  const visY1 = Math.min(h, Math.ceil((ch - oy) / z));
  return { w, h, z, vpW: cw, vpH: ch, cssW, cssH, ox, oy, visX0, visY0, visX1, visY1 };
}

export function initEditor() {
  els = {
    main: $('mainCanvas'), overlay: $('overlayCanvas'),
    wrap: $('canvasWrap'), viewport: $('viewport'), cursor: $('cursorPos'),
  };
  syncViewportSize();
  if (typeof ResizeObserver !== 'undefined') {
    new ResizeObserver(() => {
      if (syncViewportSize()) scheduleViewport();
    }).observe(els.viewport);
  }

  els.main.addEventListener('pointerdown', onDown);
  els.main.addEventListener('pointermove', onMove);
  els.main.addEventListener('pointerleave', () => {
    hoverCell = null;
    hooks.onHover(null, null);
    scheduleOverlay();
  });
  els.main.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (!state.project) return;
    const c = cellFromEvent(e);
    if (!inBounds(c) || (!maskMode && (e.shiftKey || state.rightClickMode === 'menu'))) {
      hooks.onContextMenu(e.clientX, e.clientY, c);
    }
  });
  els.viewport.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    if (state.project && e.target !== els.main && !e.target.closest?.('.zoom, .playtest-overlay')) {
      hooks.onContextMenu(e.clientX, e.clientY, cellFromEvent(e));
    }
  });
  els.viewport.addEventListener('pointerdown', (e) => {
    if (!state.project) return;
    if (e.button === 1 || (e.button === 0 && (state.tool === 'pan' || spaceDown) && e.target !== els.main)) {
      e.preventDefault();
      if (spaceDown) spaceDragged = true;
      pan = { x: e.clientX, y: e.clientY, ox: offset.x, oy: offset.y };
      els.viewport.classList.add('panning');
      try { els.viewport.setPointerCapture(e.pointerId); } catch { /* synthetic */ }
      return;
    }
  });
  els.viewport.addEventListener('pointermove', (e) => {
    if (pan && e.target !== els.main) {
      offset = { x: pan.ox + (e.clientX - pan.x), y: pan.oy + (e.clientY - pan.y) };
      scheduleViewport();
    }
  });
  window.addEventListener('pointerup', onUp);
  els.viewport.addEventListener('wheel', onWheel, { passive: false });
  window.addEventListener('keydown', (e) => {
    if (e.code !== 'Space') return;
    const tag = (e.target?.tagName || '').toLowerCase();
    if (tag === 'input' || tag === 'textarea' || tag === 'select' || e.target?.isContentEditable) return;
    if (document.querySelector('.modal.open, .drawer.open')) return;
    e.preventDefault();
    if (!e.repeat && !spaceDown) {
      spaceDown = true;
      spaceDragged = false;
      els.viewport.classList.add('space-pan');
    }
  });
  window.addEventListener('keyup', (e) => {
    if (e.code === 'Space' && spaceDown) {
      const tapped = !spaceDragged;
      spaceDown = false;
      spaceDragged = false;
      els.viewport.classList.remove('space-pan');
      if (tapped) hooks.onSpaceTap();
    }
  });
}

// ---------------------------------------------------------------- geometry
function cellFromEvent(e) {
  const p = state.project;
  const r = els?.main?.getBoundingClientRect();
  if (!p || !r || r.width <= 0 || r.height <= 0) return { x: -1, y: -1 };
  const { ox, oy, z } = getStageMetrics();
  return {
    x: Math.floor((e.clientX - r.left - ox) / z),
    y: Math.floor((e.clientY - r.top - oy) / z),
  };
}

function inBounds(c) {
  return c.x >= 0 && c.y >= 0 && c.x < state.project.w && c.y < state.project.h;
}

// ---------------------------------------------------------------- render
export function render() {
  const p = state.project;
  if (!p || !els) return;
  const { w, h } = p;
  syncViewportSize();

  if (compW !== w || compH !== h || !compBuf) {
    compW = w;
    compH = h;
    compBuf = new Uint8ClampedArray(w * h * 4);
    mainImgData = new ImageData(compBuf, w, h);
    if (!spriteCanvas) spriteCanvas = document.createElement('canvas');
    spriteCanvas.width = w;
    spriteCanvas.height = h;
    spriteCtx = spriteCanvas.getContext('2d');
    onionBuf = new Uint8ClampedArray(w * h * 4);
    onionImgData = new ImageData(onionBuf, w, h);
    if (!onionCanvas) onionCanvas = document.createElement('canvas');
    onionCanvas.width = w;
    onionCanvas.height = h;
    onionCtx = onionCanvas.getContext('2d');
  }
  compositeInto(frame(p), w, h, compBuf);
  spriteCtx.putImageData(mainImgData, 0, 0);
  renderViewport();
}

function scheduleViewport() {
  if (vpRaf) return;
  vpRaf = requestAnimationFrame(() => {
    vpRaf = 0;
    renderViewport();
  });
}

function renderViewport() {
  const p = state.project;
  if (!p || !els || !ctxMain || !spriteCanvas) return;
  syncViewportSize();
  const m = getStageMetrics();
  const { w, h, z, vpW: cw, vpH: ch, cssW, cssH, ox, oy, visX0, visY0, visX1, visY1 } = m;

  ctxMain.clearRect(0, 0, cw, ch);

  // Stage frame exterior shadow (keeps transparent sprite pixels clean) + viewport-clamped border
  const bx0 = Math.max(-4, ox);
  const by0 = Math.max(-4, oy);
  const bx1 = Math.min(cw + 4, ox + cssW);
  const by1 = Math.min(ch + 4, oy + cssH);
  ctxMain.fillStyle = 'rgba(0,0,0,0.45)';
  if (ox + cssW + 2 < cw && ox + cssW + 8 > 0) {
    const sy0 = Math.max(0, oy + 6);
    const sy1 = Math.min(ch, oy + cssH + 8);
    if (sy1 > sy0) ctxMain.fillRect(ox + cssW + 2, sy0, 6, sy1 - sy0);
  }
  if (oy + cssH + 2 < ch && oy + cssH + 8 > 0) {
    const sx0 = Math.max(0, ox + 6);
    const sx1 = Math.min(cw, ox + cssW + 2);
    if (sx1 > sx0) ctxMain.fillRect(sx0, oy + cssH + 2, sx1 - sx0, 6);
  }
  if (bx1 > bx0 && by1 > by0) {
    ctxMain.strokeStyle = '#3f3d56';
    ctxMain.lineWidth = 2;
    ctxMain.strokeRect(bx0 - 1, by0 - 1, (bx1 - bx0) + 2, (by1 - by0) + 2);
  }

  const visW = visX1 - visX0;
  const visH = visY1 - visY0;
  if (visW > 0 && visH > 0) {
    const dx = ox + visX0 * z;
    const dy = oy + visY0 * z;
    const dw = visW * z;
    const dh = visH * z;

    if (state.onion && p.current > 0) {
      compositeInto(p.frames[p.current - 1], w, h, onionBuf);
      onionCtx.putImageData(onionImgData, 0, 0);
      ctxMain.globalAlpha = 0.28;
      ctxMain.imageSmoothingEnabled = false;
      ctxMain.drawImage(onionCanvas, visX0, visY0, visW, visH, dx, dy, dw, dh);
      ctxMain.globalAlpha = 1;
    }
    if (state.onion && state.onionNext && p.current < p.frames.length - 1) {
      compositeInto(p.frames[p.current + 1], w, h, onionBuf);
      onionCtx.putImageData(onionImgData, 0, 0);
      ctxMain.globalAlpha = 0.22;
      ctxMain.imageSmoothingEnabled = false;
      ctxMain.drawImage(onionCanvas, visX0, visY0, visW, visH, dx, dy, dw, dh);
      ctxMain.globalAlpha = 1;
    }

    ctxMain.imageSmoothingEnabled = false;
    ctxMain.drawImage(spriteCanvas, visX0, visY0, visW, visH, dx, dy, dw, dh);

    if (state.showGrid && z >= 5) {
      const gx0 = Math.max(0, ox);
      const gy0 = Math.max(0, oy);
      const gx1 = Math.min(cw, ox + cssW);
      const gy1 = Math.min(ch, oy + cssH);
      const sxStart = Math.max(1, visX0);
      const sxEnd = Math.min(w - 1, visX1);
      const syStart = Math.max(1, visY0);
      const syEnd = Math.min(h - 1, visY1);
      ctxMain.lineWidth = 1;
      ctxMain.strokeStyle = 'rgba(255,255,255,0.055)';
      ctxMain.beginPath();
      for (let x = sxStart; x <= sxEnd; x++) {
        const px = ox + x * z + 0.5;
        ctxMain.moveTo(px, gy0); ctxMain.lineTo(px, gy1);
      }
      for (let y = syStart; y <= syEnd; y++) {
        const py = oy + y * z + 0.5;
        ctxMain.moveTo(gx0, py); ctxMain.lineTo(gx1, py);
      }
      ctxMain.stroke();

      ctxMain.strokeStyle = 'rgba(255,255,255,0.12)';
      ctxMain.beginPath();
      const bxStart = Math.max(8, Math.ceil(sxStart / 8) * 8);
      for (let x = bxStart; x <= sxEnd; x += 8) {
        const px = ox + x * z + 0.5;
        ctxMain.moveTo(px, gy0); ctxMain.lineTo(px, gy1);
      }
      const byStart = Math.max(8, Math.ceil(syStart / 8) * 8);
      for (let y = byStart; y <= syEnd; y += 8) {
        const py = oy + y * z + 0.5;
        ctxMain.moveTo(gx0, py); ctxMain.lineTo(gx1, py);
      }
      ctxMain.stroke();
    }
  }

  renderOverlay(m);
  $('docSize').textContent = `${w} × ${h}`;
  $('zoomLabel').textContent = z < 1 ? Math.round(z * 100) + '%' : z + '×';
}

function scheduleOverlay() {
  if (overlayRaf) return;
  overlayRaf = requestAnimationFrame(() => {
    overlayRaf = 0;
    renderOverlay();
  });
}

function drawBrushOutline(m, x, y, size, strokeOuter, strokeInner) {
  const half = Math.floor(size / 2);
  const rx = m.ox + (x - half) * m.z;
  const ry = m.oy + (y - half) * m.z;
  const rw = size * m.z;
  const rh = size * m.z;
  ctxOverlay.strokeStyle = strokeOuter;
  ctxOverlay.lineWidth = 2;
  ctxOverlay.strokeRect(rx + 0.5, ry + 0.5, Math.max(1, rw - 1), Math.max(1, rh - 1));
  ctxOverlay.strokeStyle = strokeInner;
  ctxOverlay.lineWidth = 1;
  ctxOverlay.strokeRect(rx + 0.5, ry + 0.5, Math.max(1, rw - 1), Math.max(1, rh - 1));
}

function renderOverlay(metrics = null) {
  const p = state.project;
  if (!p || !els || !ctxOverlay) return;
  const m = metrics || getStageMetrics();
  const { w, h, z, vpW: cw, vpH: ch, cssW, cssH, ox, oy } = m;
  ctxOverlay.clearRect(0, 0, cw, ch);
  if (compareImg) {
    ctxOverlay.imageSmoothingEnabled = false;
    ctxOverlay.drawImage(compareImg, ox, oy, cssW, cssH);
  }
  if (matteCanvas && matteDirty) {
    ctxOverlay.save();
    ctxOverlay.globalAlpha = 0.55;
    ctxOverlay.imageSmoothingEnabled = false;
    ctxOverlay.drawImage(matteCanvas, ox, oy, cssW, cssH);
    ctxOverlay.restore();
  }
  if (showAnimDiff && state.project?.frames?.length > 1) {
    const p = state.project;
    const prevIdx = (p.current - 1 + p.frames.length) % p.frames.length;
    const cur = (compBuf && compW === p.w && compH === p.h) ? compBuf : composite(frame(p), p.w, p.h);
    const prev = composite(p.frames[prevIdx], p.w, p.h);
    const { visX0, visY0, visX1, visY1 } = m;
    ctxOverlay.fillStyle = 'rgba(255, 0, 220, 0.52)';
    for (let y = visY0; y < visY1; y++) {
      for (let x = visX0; x < visX1; x++) {
        const i = (y * p.w + x) * 4;
        if (cur[i] !== prev[i] || cur[i + 1] !== prev[i + 1] || cur[i + 2] !== prev[i + 2] || cur[i + 3] !== prev[i + 3]) {
          ctxOverlay.fillRect(ox + x * z, oy + y * z, z, z);
        }
      }
    }
  }
  if (state.symmetry !== 'none') {
    ctxOverlay.save();
    ctxOverlay.strokeStyle = 'rgba(34,211,238,0.55)';
    ctxOverlay.setLineDash([4, 4]);
    ctxOverlay.lineWidth = 1;
    if (state.symmetry === 'h' || state.symmetry === 'hv') {
      const mx = ox + Math.floor((w * z) / 2) + 0.5;
      ctxOverlay.beginPath(); ctxOverlay.moveTo(mx, Math.max(0, oy)); ctxOverlay.lineTo(mx, Math.min(ch, oy + cssH)); ctxOverlay.stroke();
    }
    if (state.symmetry === 'v' || state.symmetry === 'hv') {
      const my = oy + Math.floor((h * z) / 2) + 0.5;
      ctxOverlay.beginPath(); ctxOverlay.moveTo(Math.max(0, ox), my); ctxOverlay.lineTo(Math.min(cw, ox + cssW), my); ctxOverlay.stroke();
    }
    ctxOverlay.restore();
  }
  if (shape) drawShapePreview(shapeCur, m);
  if (selection || selDrag) drawSelectionOverlay(m);
  if (maskMode) {
    drawMaskOverlay(m);
    if (maskRectStart && maskRectCur) {
      const x0 = ox + Math.min(maskRectStart.x, maskRectCur.x) * z;
      const y0 = oy + Math.min(maskRectStart.y, maskRectCur.y) * z;
      const rw = (Math.abs(maskRectStart.x - maskRectCur.x) + 1) * z;
      const rh = (Math.abs(maskRectStart.y - maskRectCur.y) + 1) * z;
      ctxOverlay.strokeStyle = maskEraseNow ? '#22d3ee' : '#ff4056';
      ctxOverlay.lineWidth = 1.5;
      ctxOverlay.strokeRect(x0 + 0.5, y0 + 0.5, rw, rh);
    }
  }
  if (hoverCell && !pan && !drawing && !spaceDown && (maskMode || ['pencil', 'eraser', 'shade'].includes(state.tool))) {
    ctxOverlay.save();
    const inner = maskMode ? '#ff4056' : '#ffffff';
    drawBrushOutline(m, hoverCell.x, hoverCell.y, state.brush, 'rgba(0,0,0,0.75)', inner);
    if (!maskMode && state.symmetry !== 'none') {
      if (state.symmetry === 'h' || state.symmetry === 'hv') {
        drawBrushOutline(m, p.w - 1 - hoverCell.x, hoverCell.y, state.brush, 'rgba(0,0,0,0.45)', 'rgba(34,211,238,0.8)');
      }
      if (state.symmetry === 'v' || state.symmetry === 'hv') {
        drawBrushOutline(m, hoverCell.x, p.h - 1 - hoverCell.y, state.brush, 'rgba(0,0,0,0.45)', 'rgba(34,211,238,0.8)');
      }
      if (state.symmetry === 'hv') {
        drawBrushOutline(m, p.w - 1 - hoverCell.x, p.h - 1 - hoverCell.y, state.brush, 'rgba(0,0,0,0.45)', 'rgba(34,211,238,0.8)');
      }
    }
    ctxOverlay.restore();
  }
}

export function setZoom(z, anchor = null) {
  const p = state.project;
  if (!p) return;
  const oldZ = state.zoom;
  const nextZ = z < 1 ? Math.max(0.25, Math.round(z * 4) / 4) : Math.min(48, Math.round(z));
  if (anchor && els?.viewport) {
    const cw = vpW || els.viewport.clientWidth || 1;
    const ch = vpH || els.viewport.clientHeight || 1;
    const oldOx = (cw - p.w * oldZ) / 2 + offset.x;
    const oldOy = (ch - p.h * oldZ) / 2 + offset.y;
    const sx = (anchor.x - oldOx) / oldZ;
    const sy = (anchor.y - oldOy) / oldZ;
    const newOx = anchor.x - sx * nextZ;
    const newOy = anchor.y - sy * nextZ;
    offset.x = Math.round(newOx - (cw - p.w * nextZ) / 2);
    offset.y = Math.round(newOy - (ch - p.h * nextZ) / 2);
  }
  state.zoom = nextZ;
  scheduleViewport();
}

export function fitZoom() {
  const p = state.project;
  if (!p || !els) return;
  syncViewportSize();
  const r = els.viewport.getBoundingClientRect();
  const raw = Math.min((r.width - 80) / p.w, (r.height - 80) / p.h);
  state.zoom = raw >= 1 ? Math.min(40, Math.floor(raw)) : Math.max(0.25, Math.floor(raw * 4) / 4);
  offset = { x: 0, y: 0 };
  scheduleViewport();
}

// ---------------------------------------------------------------- primitives
function stampRaw(l, w, h, x, y, size, rgba) {
  const half = Math.floor(size / 2);
  for (let dy = -half; dy < size - half; dy++) {
    for (let dx = -half; dx < size - half; dx++) {
      setPixel(l, w, h, x + dx, y + dy, rgba);
    }
  }
}

function stamp(x, y, size, rgba) {
  const l = layer();
  const p = state.project;
  stampRaw(l, p.w, p.h, x, y, size, rgba);
  if (state.symmetry === 'h' || state.symmetry === 'hv') {
    stampRaw(l, p.w, p.h, p.w - 1 - x, y, size, rgba);
  }
  if (state.symmetry === 'v' || state.symmetry === 'hv') {
    stampRaw(l, p.w, p.h, x, p.h - 1 - y, size, rgba);
  }
  if (state.symmetry === 'hv') {
    stampRaw(l, p.w, p.h, p.w - 1 - x, p.h - 1 - y, size, rgba);
  }
}

function colorReplace(x, y, rgba) {
  const p = state.project, l = layer();
  const target = getPixel(l, p.w, x, y);
  if (target[3] === 0 && rgba[3] === 0) return;
  if (target[0] === rgba[0] && target[1] === rgba[1] && target[2] === rgba[2] && target[3] === rgba[3]) return;
  for (let i = 0; i < l.data.length; i += 4) {
    if (l.data[i] === target[0] && l.data[i + 1] === target[1] && l.data[i + 2] === target[2] && l.data[i + 3] === target[3]) {
      l.data[i] = rgba[0]; l.data[i + 1] = rgba[1]; l.data[i + 2] = rgba[2]; l.data[i + 3] = rgba[3];
    }
  }
}

function shadePixel(x, y, size, darken) {
  const p = state.project, l = layer();
  const factor = darken ? 0.86 : 1.15;
  const half = Math.floor(size / 2);
  for (let dy = -half; dy < size - half; dy++) {
    for (let dx = -half; dx < size - half; dx++) {
      const px = x + dx, py = y + dy;
      if (px < 0 || py < 0 || px >= p.w || py >= p.h) continue;
      const c = getPixel(l, p.w, px, py);
      if (c[3] === 0) continue;
      const out = [
        Math.max(0, Math.min(255, Math.round(darken ? c[0] * factor : c[0] + (255 - c[0]) * 0.14))),
        Math.max(0, Math.min(255, Math.round(darken ? c[1] * factor : c[1] + (255 - c[1]) * 0.14))),
        Math.max(0, Math.min(255, Math.round(darken ? c[2] * factor : c[2] + (255 - c[2]) * 0.14))),
        c[3],
      ];
      setPixel(l, p.w, p.h, px, py, out);
    }
  }
}

function lineTo(a, b, size, rgba) {
  let x0 = a.x, y0 = a.y;
  const x1 = b.x, y1 = b.y;
  const dx = Math.abs(x1 - x0), dy = Math.abs(y1 - y0);
  const sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1;
  let err = dx - dy;
  let guard = 0;
  while (guard++ < 4096) {
    stamp(x0, y0, size, rgba);
    if (x0 === x1 && y0 === y1) break;
    const e2 = 2 * err;
    if (e2 > -dy) { err -= dy; x0 += sx; }
    if (e2 < dx) { err += dx; y0 += sy; }
  }
}

function floodFill(x, y, rgba) {
  const p = state.project, l = layer();
  const target = getPixel(l, p.w, x, y);
  if (target[0] === rgba[0] && target[1] === rgba[1] && target[2] === rgba[2] && target[3] === rgba[3]) return;
  const match = (c) => c[0] === target[0] && c[1] === target[1] && c[2] === target[2] && c[3] === target[3];
  const stack = [[x, y]];
  const seen = new Uint8Array(p.w * p.h);
  while (stack.length) {
    const [cx, cy] = stack.pop();
    if (cx < 0 || cy < 0 || cx >= p.w || cy >= p.h) continue;
    const idx = cy * p.w + cx;
    if (seen[idx]) continue;
    seen[idx] = 1;
    const c = getPixel(l, p.w, cx, cy);
    if (!match(c)) continue;
    setPixel(l, p.w, p.h, cx, cy, rgba);
    stack.push([cx + 1, cy], [cx - 1, cy], [cx, cy + 1], [cx, cy - 1]);
  }
}

function shapePixels(a, b, kind, size, rgba) {
  const x0 = Math.min(a.x, b.x), x1 = Math.max(a.x, b.x);
  const y0 = Math.min(a.y, b.y), y1 = Math.max(a.y, b.y);
  const put = (x, y) => stamp(x, y, size, rgba);
  if (kind === 'line') {
    lineTo(a, b, size, rgba);
  } else if (kind === 'rect') {
    if (state.shapeFill) {
      for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) put(x, y);
    } else {
      for (let x = x0; x <= x1; x++) { put(x, y0); put(x, y1); }
      for (let y = y0; y <= y1; y++) { put(x0, y); put(x1, y); }
    }
  } else {
    const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
    const rx = Math.max(0.5, (x1 - x0) / 2), ry = Math.max(0.5, (y1 - y0) / 2);
    if (state.shapeFill) {
      for (let y = y0; y <= y1; y++) {
        for (let x = x0; x <= x1; x++) {
          const nx = (x - cx) / rx, ny = (y - cy) / ry;
          if (nx * nx + ny * ny <= 1.05) put(x, y);
        }
      }
    } else {
      let prev = null;
      for (let a2 = 0; a2 <= 360; a2 += 2) {
        const rad = (a2 * Math.PI) / 180;
        const x = Math.round(cx + rx * Math.cos(rad));
        const y = Math.round(cy + ry * Math.sin(rad));
        if (!prev) put(x, y); else lineTo(prev, { x, y }, size, rgba);
        prev = { x, y };
      }
    }
  }
}

function sampleCanvasColor(c) {
  const p = state.project;
  if (!p || !inBounds(c)) return null;
  const data = (compBuf && compW === p.w && compH === p.h) ? compBuf : composite(frame(p), p.w, p.h);
  const i = (c.y * p.w + c.x) * 4;
  if (data[i + 3] > 0) return rgbaToHex([data[i], data[i + 1], data[i + 2]]);
  return null;
}

// ---------------------------------------------------------------- events
function onDown(e) {
  e.preventDefault();
  const p = state.project;
  if (!p) return;
  if (keyPickCb) {
    if (e.button !== 0) {
      cancelKeyColorPick();
      return;
    }
    const hex = sampleRawOrCanvasAtEvent(e);
    const cb = keyPickCb;
    keyPickCb = null;
    keyPickCancel = null;
    els?.main?.classList.remove('picking-key');
    if (hex) cb(hex);
    return;
  }
  if (matteMode && e.button !== 1 && !spaceDown && state.tool !== 'pan') {
    mattePainting = true;
    matteEraseStroke = (e.button === 2);
    const pt = mattePointFromEvent(e);
    if (pt) {
      matteLastPt = pt;
      paintMatteStroke(pt, pt, matteEraseStroke);
      scheduleOverlay();
      if (matteChangeCb) matteChangeCb();
    }
    try { els.main.setPointerCapture(e.pointerId); } catch { /* synthetic */ }
    return;
  }
  const c = cellFromEvent(e);

  if (e.button === 1 || state.tool === 'pan' || spaceDown) {
    if (spaceDown) spaceDragged = true;
    pan = { x: e.clientX, y: e.clientY, ox: offset.x, oy: offset.y };
    els.viewport.classList.add('panning');
    try { els.main.setPointerCapture(e.pointerId); } catch { /* synthetic events */ }
    return;
  }
  if (maskMode) {
    ensureMask();
    if (!inBounds(c)) return;
    drawing = true;
    maskPainting = true;
    maskEraseNow = (e.button === 2) || state.maskErase;
    try { els.main.setPointerCapture(e.pointerId); } catch { /* synthetic events */ }
    if (state.maskShape === 'rect') {
      maskRectStart = c;
      maskRectCur = c;
    } else {
      paintMask(c.x, c.y, state.brush, maskEraseNow ? 0 : 1);
      lastCell = c;
    }
    render();
    hooks.onStatus();
    return;
  }
  if (e.button === 2) {
    if (!inBounds(c) || e.shiftKey || state.rightClickMode === 'menu') {
      e.stopPropagation();
      return;
    }
    if (state.rightClickMode === 'eyedropper') {
      const hex = sampleCanvasColor(c);
      if (hex) hooks.onColor(hex);
      return;
    }
    if (!inBounds(c)) return;
    pushUndo();
    drawing = true;
    rmbErase = true;
    try { els.main.setPointerCapture(e.pointerId); } catch { /* synthetic events */ }
    stamp(c.x, c.y, state.brush, [0, 0, 0, 0]);
    lastCell = c;
    afterEdit();
    return;
  }

  if (e.altKey && ['pencil', 'eraser', 'fill', 'replace', 'line', 'rect', 'ellipse'].includes(state.tool)) {
    const hex = sampleCanvasColor(c);
    if (hex) hooks.onColor(hex);
    return;
  }

  if (state.tool === 'eyedropper') {
    const hex = sampleCanvasColor(c);
    if (hex) hooks.onColor(hex);
    return;
  }

  if (state.tool === 'wand') {
    if (inBounds(c)) {
      magicWandSelect(c.x, c.y, e.shiftKey);
      render();
    }
    return;
  }
  if (state.tool === 'select' || state.tool === 'lasso') {
    if (!inBounds(c)) return;
    drawing = true;
    try { els.main.setPointerCapture(e.pointerId); } catch { /* synthetic events */ }
    selDrag = state.tool === 'select'
      ? { mode: 'rect', start: c, cur: c, add: e.shiftKey, sub: e.altKey }
      : { mode: 'lasso', pts: [c], add: e.shiftKey, sub: e.altKey };
    render();
    return;
  }

  if (!inBounds(c)) return;
  pushUndo();
  drawing = true;
  try { els.main.setPointerCapture(e.pointerId); } catch { /* synthetic events */ }
  const rgba = hexToRgba(state.color, 255);
  const clear = [0, 0, 0, 0];

  if (state.tool === 'pencil') { stamp(c.x, c.y, state.brush, rgba); lastCell = c; }
  else if (state.tool === 'eraser') { stamp(c.x, c.y, state.brush, clear); lastCell = c; }
  else if (state.tool === 'fill') { floodFill(c.x, c.y, rgba); drawing = false; }
  else if (state.tool === 'replace') { colorReplace(c.x, c.y, rgba); drawing = false; }
  else if (state.tool === 'shade') { shadePixel(c.x, c.y, state.brush, e.altKey); lastCell = c; }
  else { startCell = c; shape = state.tool; shapeCur = c; shapeConstrain = e.shiftKey; }
  afterEdit();
}

function onMove(e) {
  const p = state.project;
  if (!p || !els) return;
  if (pan) {
    offset = { x: pan.ox + (e.clientX - pan.x), y: pan.oy + (e.clientY - pan.y) };
    scheduleViewport();
    return;
  }
  if (mattePainting) {
    const pt = mattePointFromEvent(e);
    if (pt) {
      paintMatteStroke(matteLastPt || pt, pt, matteEraseStroke);
      matteLastPt = pt;
      scheduleOverlay();
    }
    return;
  }
  const c = cellFromEvent(e);
  hoverCell = inBounds(c) ? c : null;
  const hoveredHex = hoverCell ? sampleCanvasColor(hoverCell) : null;
  hooks.onHover(hoverCell, hoveredHex);
  if (!drawing) {
    scheduleOverlay();
    return;
  }
  if (selDrag) {
    const cx = Math.max(0, Math.min(p.w - 1, c.x));
    const cy = Math.max(0, Math.min(p.h - 1, c.y));
    if (selDrag.mode === 'rect') {
      selDrag.cur = { x: cx, y: cy };
    } else {
      const last = selDrag.pts[selDrag.pts.length - 1];
      if (!last || last.x !== cx || last.y !== cy) selDrag.pts.push({ x: cx, y: cy });
    }
    render();
    return;
  }
  if (maskPainting) {
    if (!inBounds(c)) return;
    if (maskRectStart) {
      maskRectCur = c;
    } else {
      maskLine(lastCell || c, c, state.brush, maskEraseNow ? 0 : 1);
      lastCell = c;
    }
    render();
    hooks.onStatus();
    return;
  }
  const rgba = hexToRgba(state.color, 255);
  const clear = [0, 0, 0, 0];
  if (rmbErase || state.tool === 'pencil' || state.tool === 'eraser') {
    if (!inBounds(c)) return;
    const isPencil = !rmbErase && state.tool === 'pencil';
    lineTo(lastCell || c, c, state.brush, isPencil ? rgba : clear);
    lastCell = c;
    afterEdit(true);
  } else if (state.tool === 'shade') {
    if (!inBounds(c) || (lastCell && lastCell.x === c.x && lastCell.y === c.y)) return;
    shadePixel(c.x, c.y, state.brush, e.altKey);
    lastCell = c;
    afterEdit(true);
  } else if (shape) {
    shapeCur = c;
    shapeConstrain = e.shiftKey;
    renderOverlay();
  }
}

function onUp(e) {
  if (mattePainting) {
    mattePainting = false;
    matteLastPt = null;
    if (matteChangeCb) matteChangeCb();
    return;
  }
  if (pan) {
    pan = null;
    els?.viewport?.classList.remove('panning');
    return;
  }
  if (selDrag) {
    const p = state.project;
    if (selDrag.mode === 'rect') {
      const x0 = Math.max(0, Math.min(selDrag.start.x, selDrag.cur.x));
      const x1 = Math.min(p.w - 1, Math.max(selDrag.start.x, selDrag.cur.x));
      const y0 = Math.max(0, Math.min(selDrag.start.y, selDrag.cur.y));
      const y1 = Math.min(p.h - 1, Math.max(selDrag.start.y, selDrag.cur.y));
      if (x0 === x1 && y0 === y1 && !selDrag.add && !selDrag.sub) {
        selection = null;
      } else {
        const sel = ensureSelection();
        if (!selDrag.add && !selDrag.sub) sel.fill(0);
        for (let y = y0; y <= y1; y++) {
          for (let x = x0; x <= x1; x++) sel[y * p.w + x] = selDrag.sub ? 0 : 1;
        }
      }
    } else if (selDrag.mode === 'lasso') {
      rasterizeLasso(selDrag.pts, p.w, p.h, selDrag.add, selDrag.sub);
    }
    selDrag = null;
    drawing = false;
    render();
    return;
  }
  if (maskPainting) {
    if (maskRectStart && maskRectCur) {
      paintMaskRect(maskRectStart, maskRectCur, maskEraseNow ? 0 : 1);
    }
    maskPainting = false;
    maskRectStart = null;
    maskRectCur = null;
    drawing = false;
    lastCell = null;
    render();
    hooks.onStatus();
    return;
  }
  if (!drawing) return;
  if (shape && startCell) {
    let c = cellFromEvent(e);
    if (e.shiftKey || shapeConstrain) c = constrainShapeEnd(startCell, c, shape);
    shapePixels(startCell, c, shape, state.brush, hexToRgba(state.color, 255));
    shape = null;
    shapeCur = null;
    shapeConstrain = false;
  }
  drawing = false; rmbErase = false; lastCell = null; startCell = null;
  afterEdit();
}

function constrainShapeEnd(a, b, kind) {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  if (kind === 'line') {
    const ax = Math.abs(dx), ay = Math.abs(dy);
    if (ax > ay * 2) return { x: b.x, y: a.y };
    if (ay > ax * 2) return { x: a.x, y: b.y };
    const d = Math.max(ax, ay);
    return { x: a.x + Math.sign(dx) * d, y: a.y + Math.sign(dy) * d };
  }
  const d = Math.max(Math.abs(dx), Math.abs(dy));
  return {
    x: a.x + (dx >= 0 ? d : -d),
    y: a.y + (dy >= 0 ? d : -d),
  };
}

function drawShapePreview(cur, m = null) {
  if (!shape || !startCell) return;
  const { z, ox, oy } = m || getStageMetrics();
  const a = startCell;
  let b = cur || startCell;
  if (shapeConstrain) b = constrainShapeEnd(a, b, shape);
  ctxOverlay.save();
  ctxOverlay.strokeStyle = state.color;
  ctxOverlay.lineWidth = 1;
  if (shape === 'line') {
    ctxOverlay.beginPath();
    ctxOverlay.moveTo(ox + (a.x + 0.5) * z, oy + (a.y + 0.5) * z);
    ctxOverlay.lineTo(ox + (b.x + 0.5) * z, oy + (b.y + 0.5) * z);
    ctxOverlay.stroke();
    ctxOverlay.restore();
    return;
  }
  const x0 = ox + Math.min(a.x, b.x) * z, y0 = oy + Math.min(a.y, b.y) * z;
  const w = (Math.abs(a.x - b.x) + 1) * z, h = (Math.abs(a.y - b.y) + 1) * z;
  if (shape === 'rect') ctxOverlay.strokeRect(x0 + 0.5, y0 + 0.5, w, h);
  else {
    ctxOverlay.beginPath();
    ctxOverlay.ellipse(x0 + w / 2, y0 + h / 2, Math.abs(w / 2), Math.abs(h / 2), 0, 0, Math.PI * 2);
    ctxOverlay.stroke();
  }
  ctxOverlay.restore();
}

function onWheel(e) {
  if (!state.project) return;
  e.preventDefault();
  const dir = e.deltaY < 0 ? 1 : -1;
  const z = state.zoom;
  let next;
  if (z < 1 || (z === 1 && dir < 0)) {
    next = z + dir * 0.25;
  } else if (z > 8 || (z === 8 && dir > 0)) {
    next = z + dir * 2;
  } else {
    next = z + dir;
  }
  const r = els?.viewport?.getBoundingClientRect();
  const anchor = r ? { x: e.clientX - r.left, y: e.clientY - r.top } : null;
  setZoom(next, anchor);
}

function afterEdit(light = false) {
  markDirty();
  if (light) {
    if (!strokeRaf) {
      strokeRaf = requestAnimationFrame(() => {
        strokeRaf = 0;
        render();
      });
    }
  } else {
    if (strokeRaf) {
      cancelAnimationFrame(strokeRaf);
      strokeRaf = 0;
    }
    render();
    hooks.onChange();
  }
  if (!raf) {
    raf = requestAnimationFrame(() => { raf = 0; saveLocal(); });
  }
}

// ---------------------------------------------------------------- export helpers
export function frameCanvas(frameObj, scale = 1) {
  const p = state.project;
  const c = document.createElement('canvas');
  c.width = p.w * scale; c.height = p.h * scale;
  const ctx = c.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  const tmp = document.createElement('canvas');
  tmp.width = p.w; tmp.height = p.h;
  tmp.getContext('2d').putImageData(new ImageData(composite(frameObj, p.w, p.h), p.w, p.h), 0, 0);
  ctx.drawImage(tmp, 0, 0, c.width, c.height);
  return c;
}

export function frameDataURL(frameIdx = state.project.current, scale = 1) {
  return frameCanvas(state.project.frames[frameIdx], scale).toDataURL('image/png');
}

export function loadPixelsIntoFrame(imgData, frameIdx = 0) {
  const p = state.project;
  const f = p.frames[frameIdx] || p.frames[0];
  const l = f.layers[0];
  for (let y = 0; y < Math.min(p.h, imgData.height); y++) {
    for (let x = 0; x < Math.min(p.w, imgData.width); x++) {
      const si = (y * imgData.width + x) * 4;
      const di = (y * p.w + x) * 4;
      l.data[di] = imgData.data[si];
      l.data[di + 1] = imgData.data[si + 1];
      l.data[di + 2] = imgData.data[si + 2];
      l.data[di + 3] = imgData.data[si + 3];
    }
  }
}

export function resetView() { offset = { x: 0, y: 0 }; }
