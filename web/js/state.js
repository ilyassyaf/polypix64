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
  editGeneration: 0,
  symmetry: 'none', // none | h | v | hv
  shapeFill: false,
  pingPong: false,
  maskErase: false,
  maskShape: 'brush', // brush | rect
  rightClickMode: 'erase', // erase | eyedropper | menu
  get activeAsset() { return sessions.get(this.project)?.source || null; },
  get activeAnimAsset() {
    const a = this.activeAsset;
    return Array.isArray(a?.raw_frame_urls) && a.raw_frame_urls.length ? a : null;
  },
};

// Never serialize a verified local source (or mistake a file-supplied ID for one).
// Opening a project selects its own history, not the last canvas's stacks.
const sessions = new WeakMap();
const MAX_UNDO = 40;

function session(p = state.project) {
  if (!sessions.has(p)) sessions.set(p, { undo: [], redo: [], log: [], source: null });
  return sessions.get(p);
}

export function setDocumentSource(source) {
  session().source = source?.id ? source : null;
}

export function switchDocument(p, source = null, revise = false) {
  if (!p.frames.length || p.frames.some(f => !f.layers.length)) throw new Error('Project needs a layer in every frame');
  selectFrame(p.current, p);
  if (revise) {
    // A reprocess is undoable, but only inside the document that requested it.
    if (!source?.id || state.activeAsset?.id !== source.id) return false;
    pushUndo();
    Object.assign(state.project, p);
  } else {
    state.project = p;
  }
  setDocumentSource(source);
  return true;
}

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
    palette: [...p.palette], current: p.current, layer: p.layer, source: session(p).source,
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
  const h = session();
  h.undo.push(snap(state.project));
  if (h.undo.length > MAX_UNDO) h.undo.shift();
  h.redo.length = 0;
  const last = h.log.at(-1)?.step;
  h.log.push({ step: Number.isSafeInteger(last) ? last + 1 : h.log.length + 1,
    name: state.project.name, frames: state.project.frames.length });
  if (h.log.length > MAX_UNDO) h.log.shift();
  markDirty();
}

function restore(s) {
  // Popped snapshots already own their pixel buffers.
  const { source, ...pixelsAndMetadata } = s;
  Object.assign(state.project, pixelsAndMetadata);
  selectFrame(s.current);
  setDocumentSource(source);
  markDirty();
}

export function undo() {
  if (!canUndo()) return false;
  const h = session();
  h.redo.push(snap(state.project));
  restore(h.undo.pop());
  return true;
}

export function redo() {
  if (!canRedo()) return false;
  const h = session();
  h.undo.push(snap(state.project));
  restore(h.redo.pop());
  return true;
}

export function canUndo() { return !!sessions.get(state.project)?.undo.length; }
export function canRedo() { return !!sessions.get(state.project)?.redo.length; }

// ---------------------------------------------------------------- frames
export function frame() { return state.project.frames[state.project.current]; }
export function layer() { return frame().layers[state.project.layer] || frame().layers[0]; }

function clampIndex(index, length) {
  return Number.isInteger(index) ? Math.max(0, Math.min(index, length - 1)) : 0;
}

export function selectFrame(index, p = state.project) {
  p.current = clampIndex(index, p.frames.length);
  p.layer = clampIndex(p.layer, p.frames[p.current].layers.length);
}

export function addFrame(copy = false) {
  const p = state.project;
  const src = p.frames[p.current];
  const f = copy
    ? { duration_ms: src.duration_ms ?? null, layers: src.layers.map((l) => ({ ...l, data: new Uint8ClampedArray(l.data) })) }
    : newFrame(p.w, p.h, src.layers[0].name);
  pushUndo();
  p.frames.splice(p.current + 1, 0, f);
  selectFrame(p.current + 1);
}

export function deleteFrame() {
  const p = state.project;
  if (p.frames.length <= 1) return false;
  pushUndo();
  p.frames.splice(p.current, 1);
  selectFrame(p.current);
  return true;
}

export function moveFrame(dir) {
  const p = state.project;
  const i = p.current, j = i + dir;
  if (!p.frames[i] || (dir !== 1 && dir !== -1) || j < 0 || j >= p.frames.length) return false;
  pushUndo();
  [p.frames[i], p.frames[j]] = [p.frames[j], p.frames[i]];
  selectFrame(j);
  return true;
}

// ---------------------------------------------------------------- layer & canvas ops
export function moveLayer(dir) {
  const f = frame(), i = state.project.layer, j = i + dir;
  if (!f || !Number.isInteger(i) || i < 0 || i >= f.layers.length ||
      (dir !== 1 && dir !== -1) || j < 0 || j >= f.layers.length) return false;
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
// Keep the legacy localStorage format readable by older clients, but never
// expand more than this much RGBA into JSON number arrays across all layers.
const MAX_FALLBACK_RGBA = 1024 * 1024;
let lastSnapshot = 0;
let lastFallbackWrite = 0;

export function markDirty() { state.dirty = ++state.editGeneration; }

function openDB() {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === 'undefined') return reject(new Error('no indexedDB'));
    const req = indexedDB.open(IDB_NAME, 1);
    let blocked = false;
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(IDB_STORE)) db.createObjectStore(IDB_STORE);
    };
    req.onblocked = () => { blocked = true; reject(new Error('IndexedDB open blocked')); };
    req.onsuccess = () => { if (blocked) req.result.close(); else resolve(req.result); };
    req.onerror = () => reject(req.error || new Error('idb open failed'));
  });
}

async function idbSave(key, val) {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(IDB_STORE, 'readwrite');
    tx.objectStore(IDB_STORE).put(val, key);
    tx.oncomplete = () => resolve();
    tx.onabort = tx.onerror = () => reject(tx.error || new Error('IndexedDB write aborted'));
  }).finally(() => db.close());
}

async function idbLoad(key) {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(IDB_STORE, 'readonly');
    const req = tx.objectStore(IDB_STORE).get(key);
    req.onsuccess = () => resolve(req.result || null);
    req.onerror = () => reject(req.error);
    tx.onabort = () => reject(tx.error || new Error('IndexedDB read aborted'));
  }).finally(() => db.close());
}

function copyLocalProject(d) {
  if (!d || !Array.isArray(d.frames)) return null;
  return {
    name: d.name, w: d.w, h: d.h, fps: d.fps || 10, palette: [...(d.palette || DEFAULT_PALETTE)],
    tags: Array.isArray(d.tags) ? d.tags.map(t => ({ ...t })) : [],
    frames: d.frames.map((f) => ({
      duration_ms: f.duration_ms ?? null, direction_label: f.direction_label,
      layers: f.layers.map((l) => ({
        name: l.name, visible: l.visible !== false, opacity: l.opacity ?? 1,
        data: new Uint8ClampedArray(l.data),
      })),
    })),
    current: 0, layer: 0,
  };
}

export async function saveLocal() {
  let payload;
  try { payload = copyLocalProject(state.project); }
  catch (e) { return { ok: false, error: e.message }; }
  if (!payload) return { ok: false, error: 'No project' };
  lastSnapshot = Math.max(Date.now(), lastSnapshot + 1);
  payload.savedAt = lastSnapshot;
  try {
    await idbSave(IDB_KEY, payload);
    return { ok: true, store: 'IndexedDB' };
  } catch (idbError) {
    try {
      if (payload.savedAt < lastFallbackWrite) throw new Error('Superseded by a newer local copy');
      let bytes = 0;
      for (const f of payload.frames) for (const l of f.layers) bytes += l.data.byteLength;
      if (bytes > MAX_FALLBACK_RGBA) throw new Error('Project too large for localStorage fallback');
      for (const f of payload.frames) for (const l of f.layers) l.data = Array.from(l.data);
      localStorage.setItem(LS_KEY, JSON.stringify(payload));
      lastFallbackWrite = payload.savedAt;
      return { ok: true, store: 'localStorage' };
    } catch (fallbackError) {
      return { ok: false, error: `IndexedDB: ${idbError?.message || idbError}; localStorage: ${fallbackError.message}` };
    }
  }
}

function fallbackRecord() {
  try {
    const raw = localStorage.getItem(LS_KEY) || localStorage.getItem('pixart.project.v1');
    if (!raw) return null;
    return JSON.parse(raw);
  } catch { return null; }
}

export function loadLocal() {
  return restoreNewest([fallbackRecord()]);
}

export async function loadLocalAsync() {
  let idbData;
  try { idbData = await idbLoad(IDB_KEY); } catch { /* fallback may still be readable */ }
  return restoreNewest([idbData, fallbackRecord()]);
}

function restoreNewest(records) {
  // Untimestamped legacy copies retain their original IndexedDB-first priority.
  const stamp = r => Number.isSafeInteger(r?.savedAt) ? r.savedAt : 0;
  for (const record of records.sort((a, b) => stamp(b) - stamp(a))) {
    try {
      const project = copyLocalProject(record);
      if (project) { lastSnapshot = Math.max(lastSnapshot, stamp(record)); return project; }
    } catch { /* try the other durable copy */ }
  }
  return null;
}

function u8ToB64(u8) {
  let bin = '';
  const chunk = 8192;
  for (let i = 0; i < u8.length; i += chunk) {
    bin += String.fromCharCode(...u8.subarray(i, i + chunk));
  }
  return btoa(bin);
}

// Portable Undo v1: a contiguous suffix of complete before-edit states, oldest
// first. Both limits apply to undo.json *before* ZIP compression (src/pp64.rs).
const MAX_FILE_STEPS = 8;
const MAX_UNDO_BYTES = 8 * 1024 * 1024;
const utf8 = new TextEncoder();
function jsonBytes(value) {
  const text = JSON.stringify(value);
  return text.length > MAX_UNDO_BYTES ? text.length : utf8.encode(text).length;
}

function encodeSnapshot(p) {
  return {
    name: p.name, width: p.w, height: p.h, fps: p.fps, palette: [...p.palette],
    current: p.current, layer: p.layer, tags: (p.tags || []).map(t => ({ ...t })),
    frames: p.frames.map((f) => ({
      duration_ms: f.duration_ms ?? null, direction_label: f.direction_label,
      layers: f.layers.map((l) => ({
        name: l.name, visible: l.visible, opacity: l.opacity,
        pixels: u8ToB64(l.data),
      })),
    })),
  };
}

export function exportProjectJSON() {
  const p = state.project, h = session(p);
  const file = { format: 'polypix64-project', version: 1, ...encodeSnapshot(p), history: [...h.log] };
  const undo = { version: 1, snapshots: [] };
  let remaining = MAX_UNDO_BYTES - jsonBytes(undo);
  for (const s of h.undo.slice(-MAX_FILE_STEPS).reverse()) {
    // Don't allocate base64 for a large snapshot that cannot possibly fit.
    const pixelChars = s.frames.reduce((n, f) => n + f.layers.reduce((m, l) => m + 4 * Math.ceil(l.data.length / 3), 0), 0);
    if (pixelChars > remaining) break;
    const encoded = encodeSnapshot(s);
    remaining -= jsonBytes(encoded) + (undo.snapshots.length ? 1 : 0);
    if (remaining < 0) break;
    undo.snapshots.unshift(encoded);
  }
  if (undo.snapshots.length) file.undo = undo;
  return file;
}

function decodeSnapshot(d) {
  if (!Number.isSafeInteger(d.width) || !Number.isSafeInteger(d.height) || d.width < 1 || d.height < 1 ||
      !Array.isArray(d.frames) || !d.frames.length) throw new Error('Invalid project dimensions or frames');
  if (d.palette != null && (!Array.isArray(d.palette) || d.palette.some(c => typeof c !== 'string'))) {
    throw new Error('Invalid project palette');
  }
  if ((d.name != null && typeof d.name !== 'string') || (Array.isArray(d.tags) && d.tags.some(t => !t || typeof t !== 'object'))) {
    throw new Error('Invalid project metadata');
  }
  const bytes = d.width * d.height * 4;
  const p = {
    name: d.name || 'project', w: d.width, h: d.height, fps: d.fps || 10,
    palette: d.palette || [...DEFAULT_PALETTE],
    tags: Array.isArray(d.tags) ? d.tags : [],
    frames: d.frames.map(f => {
      if (!Array.isArray(f.layers) || !f.layers.length) throw new Error('Frame has no layers');
      return { duration_ms: f.duration_ms ?? null, direction_label: f.direction_label, layers: f.layers.map(l => {
        if (typeof l.pixels !== 'string') throw new Error('Layer missing RGBA');
        const raw = atob(l.pixels);
        if (raw.length !== bytes) throw new Error('Invalid RGBA byte length');
        const data = new Uint8ClampedArray(bytes);
        for (let i = 0; i < bytes; i++) data[i] = raw.charCodeAt(i);
        return { name: l.name, visible: l.visible !== false, opacity: l.opacity ?? 1, data };
      }) };
    }),
    current: d.current, layer: d.layer,
  };
  selectFrame(p.current, p);
  return p;
}

export function importProjectJSON(d) {
  const p = decodeSnapshot(d), h = session(p);
  h.log = Array.isArray(d.history) ? [...d.history] : [];
  const u = d.undo;
  if (u?.version === 1 && Array.isArray(u.snapshots) && u.snapshots.length <= MAX_FILE_STEPS) {
    try { if (jsonBytes(u) <= MAX_UNDO_BYTES) h.undo = u.snapshots.map(decodeSnapshot); }
    catch { /* Optional history is unusable; the saved canvas is still intact. */ }
  }
  return p;
}
