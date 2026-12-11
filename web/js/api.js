// Thin API client. Every call surfaces the server's error text: generation
// failures are usually actionable (model missing, engine not booted).
const BASE = '';
const revisionQuery = rev => Number.isSafeInteger(rev) && rev > 0 ? `?base_rev=${rev}` : '';

// Small requests stay compatible with older servers/browsers. Only the two
// project writers opt into gzip; never send an oversized ordinary JSON body.
const MAX_PROJECT_WIRE = 32 * 1024 * 1024;
const MAX_PROJECT_JSON = 64 * 1024 * 1024;

async function projectPost(value) {
  const headers = { 'Content-Type': 'application/json' };
  const text = JSON.stringify(value);
  // At most three UTF-8 bytes per UTF-16 code unit: ordinary saves do not
  // need a second byte buffer just to measure their length.
  if (text.length <= MAX_PROJECT_WIRE / 3) return { method: 'POST', headers, body: text };
  const json = new Blob([text]);
  if (json.size <= MAX_PROJECT_WIRE) return { method: 'POST', headers, body: text };
  if (json.size > MAX_PROJECT_JSON) throw new Error('Project JSON exceeds 64 MiB; use a recovery JSON download');
  if (typeof CompressionStream === 'undefined') throw new Error('Large project needs gzip support; use a recovery JSON download');
  const reader = json.stream().pipeThrough(new CompressionStream('gzip')).getReader();
  const chunks = [];
  let size = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > MAX_PROJECT_WIRE) {
        await reader.cancel();
        throw new Error('Compressed project exceeds 32 MiB; use a recovery JSON download');
      }
      chunks.push(value);
    }
  } finally { reader.releaseLock(); }
  headers['Content-Encoding'] = 'gzip';
  return { method: 'POST', headers, body: new Blob(chunks) };
}

async function req(path, opts = {}) {
  const res = await fetch(BASE + path, {
    headers: opts.body instanceof FormData ? {} : { 'Content-Type': 'application/json' },
    ...opts,
  });
  const text = await res.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = { detail: text }; }
  if (!res.ok) {
    let msg = data && (data.detail || data.message);
    if (Array.isArray(msg)) msg = msg.map((d) => `${(d.loc || []).slice(1).join('.')}: ${d.msg}`).join('; ');
    if (msg && typeof msg === 'object') msg = JSON.stringify(msg);
    const conflict = res.status === 409 && data?.code === 'revision_conflict';
    const err = new Error(conflict
      ? `${msg || 'Asset changed'}. Reopen the asset to review the latest revision before retrying.`
      : (msg || `HTTP ${res.status}`));
    err.status = res.status; err.code = data?.code;
    throw err;
  }
  return data;
}

export const api = {
  health: () => req('/api/health'),
  config: () => req('/api/config'),
  settings: () => req('/api/settings'),
  saveSettings: (body) => req('/api/settings', { method: 'POST', body: JSON.stringify(body) }),
  updateSettings: (body) => req('/api/settings', { method: 'PATCH', body: JSON.stringify(body) }),
  resetSettings: () => req('/api/settings/reset', { method: 'POST' }),
  exportSettings: () => req('/api/settings/export'),
  importSettings: (body) => req('/api/settings/import', { method: 'POST', body: JSON.stringify(body) }),
  models: () => req('/api/models'),
  comfyHealth: (url = '') => req('/api/comfy/health' + (url ? `?url=${encodeURIComponent(url)}` : '')),
  comfyModels: (url = '', comfyDir = '') => {
    const qs = new URLSearchParams();
    if (url) qs.set('url', url);
    if (comfyDir) qs.set('comfy_dir', comfyDir);
    const s = qs.toString();
    return req('/api/comfy/models' + (s ? `?${s}` : ''));
  },
  startEngine: () => req('/api/engine/start', { method: 'POST' }),
  interrupt: () => req('/api/engine/interrupt', { method: 'POST' }),
  cancelEngine: () => req('/api/engine/cancel', { method: 'POST' }),
  progress: () => req('/api/engine/progress'),
  promptPreview: (body) => req('/api/prompt/preview', { method: 'POST', body: JSON.stringify(body) }),
  enhanceMotion: (body) => req('/api/prompt/enhance-motion', { method: 'POST', body: JSON.stringify(body) }),
  generate: (body) => req('/api/generate', { method: 'POST', body: JSON.stringify(body) }),
  edit: (body) => req('/api/edit', { method: 'POST', body: JSON.stringify(body) }),
  tileset: (body) => req('/api/tileset', { method: 'POST', body: JSON.stringify(body) }),
  biomeTileset: (body) => req('/api/tiles/biome', { method: 'POST', body: JSON.stringify(body) }),
  isoTile: (body) => req('/api/tiles/isometric', { method: 'POST', body: JSON.stringify(body) }),
  autotile: (body) => req('/api/autotile', { method: 'POST', body: JSON.stringify(body) }),
  animate: (body) => req('/api/animate', { method: 'POST', body: JSON.stringify(body) }),
  animateVideo: (body) => req('/api/animate-video', { method: 'POST', body: JSON.stringify(body) }),
  animatePack: (body) => req('/api/animate-pack', { method: 'POST', body: JSON.stringify(body) }),
  turnaround: (body) => req('/api/turnaround', { method: 'POST', body: JSON.stringify(body) }),
  characterPack: (body) => req('/api/character-pack', { method: 'POST', body: JSON.stringify(body) }),
  downloads: (dir = '') => req('/api/downloads' + (dir ? `?comfy_dir=${encodeURIComponent(dir)}` : '')),
  startDownload: (body) => req('/api/downloads/start', { method: 'POST', body: JSON.stringify(body) }),
  cancelDownload: (body) => req('/api/downloads/cancel', { method: 'POST', body: JSON.stringify(body) }),
  pixelate: (body) => req('/api/pixelate', { method: 'POST', body: JSON.stringify(body) }),
  repalette: (body) => req('/api/repalette', { method: 'POST', body: JSON.stringify(body) }),
  savePalette: (body) => req('/api/palettes', { method: 'POST', body: JSON.stringify(body) }),
  deletePalette: (id) => req(`/api/palettes/${id}`, { method: 'DELETE' }),
  importPalette: (body) => req('/api/palettes/import', { method: 'POST', body: JSON.stringify(body) }),
  assets: (limit = 60, kind = '') => req(`/api/assets?limit=${limit}${kind ? `&kind=${encodeURIComponent(kind)}` : ''}`),
  asset: (id) => req(`/api/assets/${id}`),
  deleteAsset: (id, rev) => req(`/api/assets/${id}${revisionQuery(rev)}`, { method: 'DELETE' }),
  saveProject: async (body) => req('/api/projects', await projectPost(body)),
  exportPp64: async (project) => {
    const res = await fetch('/api/projects/export-pp64', await projectPost(project));
    if (!res.ok) {
      let msg = res.statusText;
      try { const j = await res.json(); msg = j.detail || msg; } catch {}
      throw new Error(msg);
    }
    return res.blob();
  },
  importPp64: async (file) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await fetch('/api/projects/import-pp64', { method: 'POST', body: fd });
    const data = await res.json();
    if (!res.ok) throw new Error(data.detail || res.statusText);
    return data;
  },
  projects: () => req('/api/projects'),
  project: (id) => req(`/api/projects/${id}`),
  repackAsset: (id, body) => req(`/api/assets/${id}/repack`, { method: 'POST', body: JSON.stringify(body) }),
  continueSpin: (id, body = {}) => req(`/api/assets/${id}/continue-spin`, { method: 'POST', body: JSON.stringify(body) }),
  reprocessAsset: (id, body) => req(`/api/assets/${id}/reprocess`, { method: 'POST', body: JSON.stringify(body) }),
  activateAssetVersion: (id, v, rev) => req(`/api/assets/${id}/versions/${v}/activate${revisionQuery(rev)}`, { method: 'POST' }),
  deleteAssetVersion: (id, v, rev) => req(`/api/assets/${id}/versions/${v}${revisionQuery(rev)}`, { method: 'DELETE' }),
  ben3Status: () => req('/api/ben3/status'),
  ben3Download: () => req('/api/ben3/download', { method: 'POST', body: '{}' }),
  exportAnim: (body) => req('/api/export', { method: 'POST', body: JSON.stringify(body) }),
  vfxCatalog: () => req('/api/vfx/catalog'),
  vfxScripts: () => req('/api/vfx/scripts'),
  vfxGetScript: (id) => req(`/api/vfx/scripts/${encodeURIComponent(id)}`),
  vfxSaveScript: (body) => req('/api/vfx/scripts', { method: 'POST', body: JSON.stringify(body) }),
  vfxDeleteScript: (id) => req(`/api/vfx/scripts/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  vfxSave: (body) => req('/api/vfx/save', { method: 'POST', body: JSON.stringify(body) }),
  sfxPresets: () => req('/api/sfx/presets'),
  sfxGenerate: (body) => req('/api/sfx/generate', { method: 'POST', body: JSON.stringify(body) }),
  game: () => req('/api/game'),
  saveGame: (body) => req('/api/game', { method: 'PUT', body: JSON.stringify(body) }),
  openGame: (path) => req('/api/game/open', { method: 'POST', body: JSON.stringify({ path }) }),
  initGame: (path = '') => req('/api/game/init', { method: 'POST', body: JSON.stringify({ path }) }),
  buildGame: (body = {}) => req('/api/game/build', { method: 'POST', body: JSON.stringify(body) }),
  buildProgress: () => req('/api/game/build'),
};

/** URL of a file in the game's build folder (path relative to that folder). */
export const gameFileUrl = (rel) => '/api/game/files/' + String(rel).split('/').map(encodeURIComponent).join('/');

export function fileToDataURL(file) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(r.result);
    r.onerror = reject;
    r.readAsDataURL(file);
  });
}

export function loadImage(src) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('image failed to load'));
    img.src = src;
  });
}
