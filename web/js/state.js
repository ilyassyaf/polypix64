// Project model + undo. Frames own layers; layers own raw RGBA.
export const DEFAULT_PALETTE = [
  '#0d0b12', '#1f1b2e', '#3b2f4f', '#5d275d', '#b13e53', '#ef7d57',
  '#ffcd75', '#a7f070', '#38b764', '#257179', '#3b5dc9', '#41a6f6',
  '#73eff7', '#f4f4f4', '#94b0c2', '#566c86',
];

export const state = {
  project: null,
  tool: 'pencil',
  color: '#a78bfa',
  brush: 1,
  zoom: 8,
  showGrid: true,
  onion: false,
  onionNext: false,
  playing: false,
  dirty: 0,
  symmetry: 'none', // none | h | v | hv
  shapeFill: false,
  pingPong: false,
  maskErase: false,
  maskShape: 'brush', // brush | rect
  rightClickMode: 'erase', // erase | eyedropper | menu
  activeAsset: null,
  activeAnimAsset: null,
};

const undoStack = [];
const redoStack = [];
const MAX_UNDO = 40;

export function newLayer(w, h, name) {
  return { name, visible: true, opacity: 1, data: new Uint8ClampedArray(w * h * 4) };
}

export function newFrame(w, h, name = 'Layer 1', duration_ms = null) {
  return { duration_ms, layers: [newLayer(w, h, name)] };
}

export function newProject(w = 64, h = 64, fps = 10) {
  return {
    name: 'untitled_rom', w, h, fps,
    palette: [...DEFAULT_PALETTE],
    tags: [],
    frames: [newFrame(w, h)],
    current: 0, layer: 0,
  };
}

export function resizeProject(p, w, h, mode = 'crop') {
  const ow = p.w, oh = p.h;
  p.frames = p.frames.map((f) => ({
    duration_ms: f.duration_ms ?? null, direction_label: f.direction_label,
    layers: f.layers.map((old) => {
      const nl = newLayer(w, h, old.name);
      nl.visible = old.visible;
      nl.opacity = old.opacity;
      if (mode === 'scale') {
        const sc = document.createElement('canvas');
        sc.width = ow; sc.height = oh;
        sc.getContext('2d').putImageData(new ImageData(old.data, ow, oh), 0, 0);
        const dc = document.createElement('canvas');
        dc.width = w; dc.height = h;
        const dx = dc.getContext('2d');
        dx.imageSmoothingEnabled = false;
        dx.drawImage(sc, 0, 0, w, h);
        nl.data.set(dx.getImageData(0, 0, w, h).data);
      } else {
        for (let y = 0; y < Math.min(h, oh); y++) {
          for (let x = 0; x < Math.min(w, ow); x++) {
            const si = (y * ow + x) * 4, di = (y * w + x) * 4;
            nl.data[di] = old.data[si];
            nl.data[di + 1] = old.data[si + 1];
            nl.data[di + 2] = old.data[si + 2];
            nl.data[di + 3] = old.data[si + 3];
          }
        }
      }
      return nl;
    }),
  }));
  p.w = w; p.h = h;
  markDirty();
  return p;
}

// ---------------------------------------------------------------- undo
function snap(p) {
  return {
    w: p.w, h: p.h, fps: p.fps, name: p.name,
    palette: [...p.palette], current: p.current, layer: p.layer,
    tags: (p.tags || []).map((t) => ({ ...t })),
    frames: p.frames.map((f) => ({
      duration_ms: f.duration_ms ?? null, direction_label: f.direction_label,
      layers: f.layers.map((l) => ({
        name: l.name, visible: l.visible, opacity: l.opacity,
        data: new Uint8ClampedArray(l.data),
      })),
    })),
  };
}

export function pushUndo() {
  if (!state.project) return;
  undoStack.push(snap(state.project));
  if (undoStack.length > MAX_UNDO) undoStack.shift();
  redoStack.length = 0;
  markDirty();
}

function restore(s) {
  const p = state.project;
  p.w = s.w; p.h = s.h; p.fps = s.fps; p.name = s.name;
  p.palette = [...s.palette]; p.current = s.current; p.layer = s.layer;
  p.tags = (s.tags || []).map((t) => ({ ...t }));
  p.frames = s.frames.map((f) => ({
    duration_ms: f.duration_ms ?? null, direction_label: f.direction_label,
    layers: f.layers.map((l) => ({
      name: l.name, visible: l.visible, opacity: l.opacity,
      data: new Uint8ClampedArray(l.data),
    })),
  }));
  markDirty();
}

export function undo() {
  if (!undoStack.length) return false;
  redoStack.push(snap(state.project));
  restore(undoStack.pop());
  return true;
}

export function redo() {
  if (!redoStack.length) return false;
  undoStack.push(snap(state.project));
  restore(redoStack.pop());
  return true;
}

export function canUndo() { return undoStack.length > 0; }
export function canRedo() { return redoStack.length > 0; }

// ---------------------------------------------------------------- frames
export function frame() { return state.project.frames[state.project.current]; }
export function layer() { return frame().layers[state.project.layer] || frame().layers[0]; }

export function addFrame(copy = false) {
  const p = state.project;
  const src = p.frames[p.current];
  const f = copy
    ? { duration_ms: src.duration_ms ?? null, layers: src.layers.map((l) => ({ ...l, data: new Uint8ClampedArray(l.data) })) }
    : newFrame(p.w, p.h, src.layers[0].name);
  p.frames.splice(p.current + 1, 0, f);
  p.current += 1;
  markDirty();
}

export function deleteFrame() {
  const p = state.project;
  if (p.frames.length <= 1) return;
  p.frames.splice(p.current, 1);
  p.current = Math.min(p.current, p.frames.length - 1);
  markDirty();
}

export function moveFrame(dir) {
  const p = state.project;
  const i = p.current, j = i + dir;
  if (j < 0 || j >= p.frames.length) return;
  [p.frames[i], p.frames[j]] = [p.frames[j], p.frames[i]];
  p.current = j;
  markDirty();
}

// ---------------------------------------------------------------- layer & canvas ops
export function moveLayer(dir) {
  const f = frame(), i = state.project.layer, j = i + dir;
  if (j < 0 || j >= f.layers.length) return false;
  pushUndo();
  [f.layers[i], f.layers[j]] = [f.layers[j], f.layers[i]];
  state.project.layer = j;
  markDirty();
  return true;
}

export function mergeLayerDown() {
  const f = frame(), p = state.project, i = p.layer;
  if (i <= 0 || f.layers.length < 2) return false;
  pushUndo();
  const top = f.layers[i], bot = f.layers[i - 1];
  const merged = composite({ layers: [bot, top] }, p.w, p.h);
  bot.data.set(merged);
  f.layers.splice(i, 1);
  p.layer = i - 1;
  markDirty();
  return true;
}

export function setLayerOpacity(op) {
  const l = layer();
  l.opacity = Math.max(0, Math.min(1, Number(op)));
  markDirty();
}

export function flipLayerH() {
  const p = state.project, l = layer(), w = p.w, h = p.h;
  pushUndo();
  const src = new Uint8ClampedArray(l.data);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const si = (y * w + x) * 4, di = (y * w + (w - 1 - x)) * 4;
      l.data[di] = src[si]; l.data[di + 1] = src[si + 1];
      l.data[di + 2] = src[si + 2]; l.data[di + 3] = src[si + 3];
    }
  }
  markDirty();
}

export function flipLayerV() {
  const p = state.project, l = layer(), w = p.w, h = p.h;
  pushUndo();
  const src = new Uint8ClampedArray(l.data);
  for (let y = 0; y < h; y++) {
    const si = y * w * 4, di = (h - 1 - y) * w * 4;
    l.data.set(src.subarray(si, si + w * 4), di);
  }
  markDirty();
}

export function rotateLayer90() {
  const p = state.project, l = layer(), w = p.w, h = p.h;
  if (w !== h) return false;
  pushUndo();
  const src = new Uint8ClampedArray(l.data);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const si = (y * w + x) * 4;
      const nx = h - 1 - y, ny = x;
      const di = (ny * w + nx) * 4;
      l.data[di] = src[si]; l.data[di + 1] = src[si + 1];
      l.data[di + 2] = src[si + 2]; l.data[di + 3] = src[si + 3];
    }
  }
  markDirty();
  return true;
}

export function nudgeLayer(dx, dy, wrap = true) {
  const p = state.project, l = layer(), w = p.w, h = p.h;
  pushUndo();
  const src = new Uint8ClampedArray(l.data);
  l.data.fill(0);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let nx = x + dx, ny = y + dy;
      if (wrap) {
        nx = ((nx % w) + w) % w;
        ny = ((ny % h) + h) % h;
      } else if (nx < 0 || ny < 0 || nx >= w || ny >= h) {
        continue;
      }
      const si = (y * w + x) * 4, di = (ny * w + nx) * 4;
      l.data[di] = src[si]; l.data[di + 1] = src[si + 1];
      l.data[di + 2] = src[si + 2]; l.data[di + 3] = src[si + 3];
    }
  }
  markDirty();
}

// ---------------------------------------------------------------- pixels
export function compositeInto(frameObj, w, h, out) {
  out.fill(0);
  for (const l of frameObj.layers) {
    if (!l.visible) continue;
    const src = l.data, op = l.opacity;
    for (let i = 0; i < out.length; i += 4) {
      const sa = (src[i + 3] / 255) * op;
      if (sa <= 0) continue;
      const da = out[i + 3] / 255;
      const oa = sa + da * (1 - sa);
      if (oa <= 0) continue;
      out[i] = (src[i] * sa + out[i] * (da * (1 - sa))) / oa;
      out[i + 1] = (src[i + 1] * sa + out[i + 1] * (da * (1 - sa))) / oa;
      out[i + 2] = (src[i + 2] * sa + out[i + 2] * (da * (1 - sa))) / oa;
      out[i + 3] = oa * 255;
    }
  }
  return out;
}

export function composite(frameObj, w, h) {
  return compositeInto(frameObj, w, h, new Uint8ClampedArray(w * h * 4));
}

export function setPixel(l, w, h, x, y, rgba) {
  if (x < 0 || y < 0 || x >= w || y >= h) return;
  const i = (y * w + x) * 4;
  l.data[i] = rgba[0]; l.data[i + 1] = rgba[1];
  l.data[i + 2] = rgba[2]; l.data[i + 3] = rgba[3];
}

export function getPixel(l, w, x, y) {
  const i = (y * w + x) * 4;
  return [l.data[i], l.data[i + 1], l.data[i + 2], l.data[i + 3]];
}

export function hexToRgba(hex, alpha = 255) {
  const h = hex.replace('#', '');
  return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), alpha];
}

export function rgbaToHex(c) {
  return '#' + [c[0], c[1], c[2]].map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')).join('');
}

// ---------------------------------------------------------------- persistence
const LS_KEY = 'polypix64.project.v1';
const IDB_NAME = 'polypix64_db';
const IDB_STORE = 'kv';
const IDB_KEY = 'current_project';

export function markDirty() { state.dirty++; }

function openDB() {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === 'undefined') return reject(new Error('no indexedDB'));
    const req = indexedDB.open(IDB_NAME, 1);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(IDB_STORE)) db.createObjectStore(IDB_STORE);
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error || new Error('idb open failed'));
  });
}

async function idbSave(key, val) {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(IDB_STORE, 'readwrite');
    tx.objectStore(IDB_STORE).put(val, key);
    tx.oncomplete = () => { db.close(); resolve(); };
    tx.onerror = () => { db.close(); reject(tx.error); };
  });
}

async function idbLoad(key) {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(IDB_STORE, 'readonly');
    const req = tx.objectStore(IDB_STORE).get(key);
    req.onsuccess = () => { db.close(); resolve(req.result || null); };
    req.onerror = () => { db.close(); reject(req.error); };
  });
}

function deserializeProject(d) {
  if (!d || !Array.isArray(d.frames)) return null;
  return {
    name: d.name, w: d.w, h: d.h, fps: d.fps || 10, palette: d.palette || [...DEFAULT_PALETTE],
    tags: Array.isArray(d.tags) ? d.tags : [],
    frames: d.frames.map((f) => ({
      duration_ms: f.duration_ms ?? null, direction_label: f.direction_label,
      layers: f.layers.map((l) => ({
        name: l.name, visible: l.visible !== false, opacity: l.opacity ?? 1,
        data: l.data instanceof Uint8ClampedArray ? new Uint8ClampedArray(l.data) : new Uint8ClampedArray(l.data),
      })),
    })),
    current: 0, layer: 0,
  };
}

export function saveLocal() {
  const p = state.project;
  if (!p) return;
  const payload = {
    name: p.name, w: p.w, h: p.h, fps: p.fps, palette: [...p.palette],
    tags: (p.tags || []).map((t) => ({ ...t })),
    frames: p.frames.map((f) => ({
      duration_ms: f.duration_ms ?? null, direction_label: f.direction_label,
      layers: f.layers.map((l) => ({
        name: l.name, visible: l.visible, opacity: l.opacity,
        data: new Uint8ClampedArray(l.data),
      })),
    })),
  };
  idbSave(IDB_KEY, payload).catch(() => {
    if (p.w * p.h > 65536) return;
    try {
      const legacy = {
        ...payload,
        frames: payload.frames.map((f) => ({
          ...f,
          layers: f.layers.map((l) => ({ ...l, data: Array.from(l.data) })),
        })),
      };
      localStorage.setItem(LS_KEY, JSON.stringify(legacy));
    } catch { /* quota */ }
  });
}

export function loadLocal() {
  try {
    const raw = localStorage.getItem(LS_KEY) || localStorage.getItem('pixart.project.v1');
    if (!raw) return null;
    return deserializeProject(JSON.parse(raw));
  } catch { return null; }
}

export async function loadLocalAsync() {
  try {
    const idbData = await idbLoad(IDB_KEY);
    const parsed = deserializeProject(idbData);
    if (parsed) return parsed;
  } catch { /* fallback */ }
  return loadLocal();
}

function u8ToB64(u8) {
  let bin = '';
  const chunk = 8192;
  for (let i = 0; i < u8.length; i += chunk) {
    bin += String.fromCharCode(...u8.subarray(i, i + chunk));
  }
  return btoa(bin);
}

export function exportProjectJSON() {
  const p = state.project;
  return {
    format: 'polypix64-project', version: 1,
    name: p.name, width: p.w, height: p.h, fps: p.fps, palette: p.palette,
    tags: p.tags || [],
    history: undoStack.map((s, idx) => ({ step: idx + 1, name: s.name, frames: s.frames.length })),
    frames: p.frames.map((f) => ({
      duration_ms: f.duration_ms ?? null, direction_label: f.direction_label,
      layers: f.layers.map((l) => ({
        name: l.name, visible: l.visible, opacity: l.opacity,
        pixels: u8ToB64(l.data),
      })),
    })),
  };
}

export function importProjectJSON(d) {
  return {
    name: d.name || 'project', w: d.width, h: d.height, fps: d.fps || 10,
    palette: d.palette || [...DEFAULT_PALETTE],
    tags: Array.isArray(d.tags) ? d.tags : [],
    frames: d.frames.map((f) => ({
      duration_ms: f.duration_ms ?? null, direction_label: f.direction_label,
      layers: f.layers.map((l) => ({
        name: l.name, visible: l.visible !== false, opacity: l.opacity ?? 1,
        data: new Uint8ClampedArray(atob(l.pixels).split('').map((c) => c.charCodeAt(0))),
      })),
    })),
    current: 0, layer: 0,
  };
}
