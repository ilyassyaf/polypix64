// Game workspace: the assets rail (every entry of game.yaml with its build
// state), the Asset inspector that edits one entry, and Build game.
import { api, gameFileUrl, loadImage } from './api.js';

const $ = (id) => document.getElementById(id);
// Bind a handler only if the element is there (tests run with a stub DOM).
const on = (id, fn, ev = 'onclick') => { const el = $(id); if (el) el[ev] = fn; };
const each = (root, sel, fn) => (root?.querySelectorAll?.(sel) || []).forEach(fn);
const esc = (v) => String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

// Manifest section → kind used in build keys, with display names.
const KINDS = [
  { section: 'characters', kind: 'character', title: 'Characters', one: 'character' },
  { section: 'sprites', kind: 'sprite', title: 'Sprites', one: 'sprite' },
  { section: 'tilesets', kind: 'tileset', title: 'Tiles', one: 'tileset' },
  { section: 'vfx', kind: 'vfx', title: 'VFX', one: 'VFX' },
  { section: 'sfx', kind: 'sfx', title: 'SFX', one: 'sound' },
];
const bySection = Object.fromEntries(KINDS.map((k) => [k.section, k]));
const byKind = Object.fromEntries(KINDS.map((k) => [k.kind, k]));

// Form fields per kind. `more: true` fields sit under "More options".
// Types: text, area, num, bool, list (comma separated), select (options / optionsFrom).
const FIELDS = {
  character: [
    { key: 'prompt', label: 'Character', type: 'area', placeholder: 'young knight with a blue cape and a short sword' },
    { key: 'attack_prompt', label: 'Attack', type: 'text', placeholder: 'quick forward sword slash' },
    { key: 'actions', label: 'Actions', type: 'list', placeholder: 'idle, walk, attack' },
    { key: 'directions', label: 'Directions', type: 'select', num: true, options: [['', 'Default (4)'], ['1', '1 (front only)'], ['4', '4 (S E N W)'], ['8', '8 (RPG)']] },
    { key: 'video_walk', label: 'Walk cycle', type: 'select', bool: true, options: [['', 'Default (video)'], ['true', 'Video (best motion)'], ['false', 'Sprite sheet (faster)']] },
    { key: 'flip_east', label: 'Mirror west to make east', type: 'bool', more: true },
    { key: 'iso', label: 'Isometric directions', type: 'bool', more: true },
    { key: 'non_humanoid', label: 'Not humanoid (creature, object)', type: 'bool', more: true },
    { key: 'style', label: 'Style', type: 'text', more: true, placeholder: 'game default' },
    { key: 'view', label: 'View', type: 'text', more: true, placeholder: 'side' },
  ],
  sprite: [
    { key: 'prompt', label: 'Sprite', type: 'area', placeholder: 'wooden treasure chest' },
    { key: 'style', label: 'Style', type: 'text', placeholder: 'prop, item, character…' },
    { key: 'view', label: 'View', type: 'text', more: true, placeholder: 'side' },
  ],
  tileset: [
    { key: 'prompt', label: 'Tile', type: 'area', placeholder: 'mossy dungeon stone floor' },
    { key: 'mode', label: 'Seamless mode', type: 'select', options: [['', 'Default (offset blend)'], ['offset_blend', 'Offset blend'], ['blend', 'Edge blend'], ['mirror', 'Mirrored'], ['none', 'Raw']] },
  ],
  vfx: [
    { key: 'effect', label: 'Effect', type: 'select', optionsFrom: 'vfx' },
    { key: 'frames', label: 'Frames', type: 'num', placeholder: 'auto' },
    { key: 'fps', label: 'FPS', type: 'num', placeholder: 'auto' },
    { key: 'palette', label: 'Colours (hex, dark to light)', type: 'list', placeholder: '#102040, #3080ff, #e0f0ff' },
    { key: 'width', label: 'Width', type: 'num', more: true, placeholder: 'native' },
    { key: 'height', label: 'Height', type: 'num', more: true, placeholder: 'native' },
    { key: 'scale', label: 'Scale', type: 'num', more: true, placeholder: '1' },
    { key: 'light', label: 'Glow', type: 'num', more: true, placeholder: '1' },
    { key: 'angle', label: 'Angle', type: 'num', more: true, placeholder: '0' },
    { key: 'layer', label: 'Layer', type: 'select', more: true, options: [['', 'Back + front'], ['front', 'Front only'], ['back', 'Back only']] },
    { key: 'flip', label: 'Flip horizontally', type: 'select', bool: true, more: true, options: [['', 'No'], ['true', 'Yes']] },
  ],
  sfx: [
    { key: 'preset', label: 'Preset', type: 'select', optionsFrom: 'sfx' },
    { key: 'prompt', label: 'Or describe it', type: 'text', placeholder: 'soft short footstep' },
    { key: 'variation', label: 'Variation (0–1)', type: 'num', more: true, placeholder: '0' },
    { key: 'sample_rate', label: 'Sample rate', type: 'num', more: true, placeholder: '44100' },
  ],
};
// Overrides of the game defaults, shown for the kinds that use them.
const SHARED = {
  character: ['size', 'palette', 'colors', 'seed'],
  sprite: ['size', 'palette', 'colors', 'seed'],
  tileset: ['size', 'palette', 'colors', 'seed'],
  vfx: ['seed'],
  sfx: ['seed'],
};
const SHARED_FIELDS = {
  size: { key: 'size', label: 'Size (px)', type: 'num', more: true },
  palette: { key: 'palette', label: 'Palette', type: 'text', more: true },
  colors: { key: 'colors', label: 'Colours', type: 'num', more: true },
  seed: { key: 'seed', label: 'Seed', type: 'num', more: true, placeholder: 'derived from the game seed' },
};
// The field a new entry needs before it can be saved.
const REQUIRED = { character: 'prompt', sprite: 'prompt', tileset: 'prompt', vfx: 'effect', sfx: 'preset' };

let ctx = null;          // { toast, switchRightTab, openSprite, openFrames }
let view = null;         // GET /api/game
let selected = null;     // { section, id } | { game: true } | { yaml: true } | { add: section }
let filter = '';
let pollTimer = null;
let catalogs = { vfx: [], sfx: [] };
let commentsWarned = false;

export async function initGame(context) {
  ctx = context;
  $('btnBuildGame')?.addEventListener('click', () => startBuild());
  loadCatalogs();
  await refresh();
}

async function loadCatalogs() {
  try {
    const v = await api.vfxCatalog();
    catalogs.vfx = [...(v.builtin || []).map((f) => [f.id, `${f.name} (${f.category})`]), ...(v.custom || []).map((f) => [f.id, `${f.name || f.id} (custom)`])];
  } catch { /* the select falls back to a text box */ }
  try {
    const s = await api.sfxPresets();
    catalogs.sfx = (s.presets || []).map((p) => [p.id, `${p.name} (${p.category})`]);
  } catch { /* same */ }
  if (selected?.section === 'vfx' || selected?.section === 'sfx' || selected?.add) renderInspector();
}

async function refresh() {
  try {
    view = await api.game();
  } catch (e) {
    view = { error: e.message, exists: false, path: '' };
  }
  if (selected?.section && !findEntry(selected.section, selected.id)) selected = null;
  render();
  if (view.build?.running) schedulePoll();
}

function render() {
  renderRail();
  renderInspector();
  renderBuildButton();
}

function findEntry(section, id) {
  return (view?.manifest?.[section] || []).find((e) => e.id === id) || null;
}

function entryStatus(kind, id) {
  const key = `${kind}:${id}`;
  const b = view?.build;
  if (b?.running) {
    if (b.current === key) return 'building';
    const done = (b.done || []).find((d) => d.key === key);
    if (done) return done.phase === 'built' ? 'built' : (done.phase === 'skipped' ? 'skipped' : 'built');
    const st = (view.entries || []).find((e) => e.kind === kind && e.id === id)?.state;
    return st === 'built' ? 'built' : 'queued';
  }
  return (view?.entries || []).find((e) => e.kind === kind && e.id === id)?.state || 'new';
}

const STATUS_LABEL = { built: '', changed: 'changed', new: 'not built', building: 'building…', queued: 'queued', skipped: '' };

// ---------------------------------------------------------------- rail
function renderRail() {
  const el = $('gameRail');
  if (!el) return;
  if (!view) { el.innerHTML = '<p class="hint">Loading game…</p>'; return; }
  const g = view.manifest?.game;
  const head = `
    <div class="gr-head">
      <button type="button" class="gr-game" id="grGameBtn" title="${esc(view.path)}">
        <span class="gr-name">${esc(g?.name || 'No game open')}</span>
        <span class="gr-path">${esc(shortPath(view.path))}</span>
      </button>
      <button type="button" class="btn ghost tiny" id="grSwitch" title="Open or create another game.yaml">Switch</button>
    </div>`;
  if (!view.exists) {
    el.innerHTML = head + `
      <div class="gr-empty">
        <p><b>No game.yaml here yet.</b></p>
        <p class="hint">A game file lists every character, sprite, tile, VFX and sound your game needs, so you can build them all at once.</p>
        <button type="button" class="btn primary" id="grCreate">Create game.yaml</button>
        <p class="hint">${esc(view.path || '')}</p>
      </div>`;
    on('grCreate', createGame);
    wireRailHead();
    return;
  }
  if (view.error && !view.manifest) {
    el.innerHTML = head + `
      <div class="gr-empty gr-error">
        <p><b>game.yaml has a problem</b></p>
        <pre class="gr-err">${esc(view.error)}</pre>
        <button type="button" class="btn" id="grFix">Edit game.yaml</button>
      </div>`;
    on('grFix', () => select({ yaml: true }));
    wireRailHead();
    return;
  }
  const q = filter.trim().toLowerCase();
  const groups = KINDS.map((k) => {
    const items = (view.manifest[k.section] || []).filter((e) => !q || e.id.toLowerCase().includes(q) || String(e.prompt || e.effect || e.preset || '').toLowerCase().includes(q));
    const rows = items.map((e) => {
      const st = entryStatus(k.kind, e.id);
      const active = selected?.section === k.section && selected.id === e.id;
      return `<button type="button" class="gr-item${active ? ' active' : ''}" data-section="${k.section}" data-id="${esc(e.id)}">
        <i class="gr-dot st-${st}" aria-hidden="true"></i><span class="gr-id">${esc(e.id)}</span><span class="gr-st">${STATUS_LABEL[st] || ''}</span>
      </button>`;
    }).join('');
    return `<div class="gr-group">
      <div class="gr-group-head"><span>${k.title}</span><button type="button" class="link gr-add" data-add="${k.section}" title="Add ${k.one}" aria-label="Add ${k.one}">+</button></div>
      ${rows || (q ? '' : `<button type="button" class="gr-none" data-add="${k.section}">Add a ${k.one}</button>`)}
    </div>`;
  }).join('');
  const counts = countStates();
  el.innerHTML = head + `
    <div class="gr-tools">
      <input id="grSearch" placeholder="Search assets" aria-label="Search assets" value="${esc(filter)}" />
    </div>
    <div class="gr-groups">${groups}</div>
    <div class="gr-foot">
      <span>${counts.total} assets · ${counts.built} built${counts.pending ? ` · <b>${counts.pending} to build</b>` : ''}</span>
      <button type="button" class="link" id="grSettings">Game settings</button>
    </div>`;
  wireRailHead();
  on('grSearch', (e) => {
    filter = e.target.value;
    const pos = e.target.selectionStart;
    renderRail();
    const s = $('grSearch'); s?.focus?.(); s?.setSelectionRange?.(pos, pos);
  }, 'oninput');
  each(el, '.gr-item', (b) => { b.onclick = () => select({ section: b.dataset.section, id: b.dataset.id }); });
  each(el, '[data-add]', (b) => { b.onclick = () => select({ add: b.dataset.add }); });
  on('grSettings', () => select({ game: true }));
}

function wireRailHead() {
  on('grSwitch', () => select({ switch: true }));
  on('grGameBtn', () => select(view?.exists && view.manifest ? { game: true } : { switch: true }));
}

function shortPath(p) {
  const parts = String(p || '').split(/[\\/]/).filter(Boolean);
  return parts.length > 2 ? '…/' + parts.slice(-2).join('/') : (p || '');
}

function countStates() {
  const e = view?.entries || [];
  const built = e.filter((x) => x.state === 'built').length;
  return { total: e.length, built, pending: e.length - built };
}

function renderBuildButton() {
  const b = $('btnBuildGame');
  if (!b) return;
  const ok = view?.exists && view.manifest;
  b.hidden = !ok;
  if (!ok) return;
  const run = view.build?.running;
  const { pending, total } = countStates();
  b.disabled = !!run;
  b.classList.toggle('primary', !!pending && !run);
  if (run) {
    const done = (view.build.done || []).length;
    b.textContent = `Building ${Math.min(done + 1, view.build.total || total)}/${view.build.total || total}…`;
  } else {
    b.textContent = pending ? `Build game (${pending})` : 'Build game';
    b.dataset.tip = pending ? `Build game|${pending} assets are new or changed since the last build` : 'Build game|Everything is up to date. Pick an asset to rebuild just that one.';
  }
}

function select(sel) {
  selected = sel;
  renderRail();
  renderInspector();
  ctx.switchRightTab('asset');
}

// ---------------------------------------------------------------- inspector
function renderInspector() {
  const el = $('assetInspector');
  if (!el) return;
  const tabBtn = $('rtabAsset');
  if (tabBtn) tabBtn.textContent = selected?.section ? selected.id : 'Asset';
  if (selected?.switch) return renderSwitch(el);
  if (!view?.exists) {
    el.innerHTML = `<p class="hint">Create or open a game.yaml from the list on the left to manage your game's assets here.</p>`;
    return;
  }
  if (selected?.yaml || (view.error && !view.manifest)) return renderYaml(el);
  if (!view.manifest) { el.innerHTML = ''; return; }
  if (selected?.game) return renderGameSettings(el);
  if (selected?.add) return renderAdd(el, selected.add);
  if (selected?.section) return renderEntry(el, selected.section, selected.id);
  el.innerHTML = `<div class="ai-empty">
      <p><b>Pick an asset on the left</b> to edit what it should look or sound like, build it, and open the result.</p>
      <p class="hint">Use <b>Generate</b> to try ideas freely on the canvas. Assets in game.yaml are what <b>Build game</b> produces.</p>
    </div>`;
}

function renderSwitch(el) {
  el.innerHTML = `
    <div class="sec-head">Open a game</div>
    <label class="field"><span class="label">Path to game.yaml</span>
      <input id="aiPath" value="${esc(view?.path || '')}" spellcheck="false" /></label>
    <div class="btn-row">
      <button type="button" class="btn primary" id="aiOpen">Open</button>
      <button type="button" class="btn ghost" id="aiNew">Create new here</button>
      <button type="button" class="btn ghost" id="aiCancel">Cancel</button>
    </div>
    <p class="hint">Relative paths are resolved from the folder the Studio was started in. Create writes a commented starter file and won't overwrite an existing one.</p>`;
  on('aiOpen', async () => {
    try { view = await api.openGame($('aiPath').value); selected = null; render(); ctx.toast('Game opened'); } catch (e) { ctx.toast(e.message, true); }
  });
  on('aiNew', async () => {
    try { view = await api.initGame($('aiPath').value); selected = null; render(); ctx.toast('Created game.yaml'); } catch (e) { ctx.toast(e.message, true); }
  });
  on('aiCancel', () => { selected = null; renderInspector(); });
}

async function createGame() {
  try {
    view = await api.initGame('');
    selected = null;
    render();
    ctx.toast('Created game.yaml with a few example assets');
  } catch (e) { ctx.toast(e.message, true); }
}

function renderYaml(el) {
  el.innerHTML = `
    <div class="sec-head">game.yaml</div>
    ${view.error ? `<pre class="gr-err">${esc(view.error)}</pre>` : ''}
    <textarea id="aiYaml" class="ai-yaml" spellcheck="false">${esc(view.yaml || '')}</textarea>
    <div class="btn-row">
      <button type="button" class="btn primary" id="aiYamlSave">Save</button>
      ${view.manifest ? '<button type="button" class="btn ghost" id="aiYamlCancel">Cancel</button>' : ''}
    </div>
    <p class="hint">Saved as written, comments included. Invalid files are refused with the reason.</p>`;
  on('aiYamlSave', async () => {
    try { view = await api.saveGame({ yaml: $('aiYaml').value }); selected = { game: true }; render(); ctx.toast('game.yaml saved'); } catch (e) { ctx.toast(e.message, true); }
  });
  on('aiYamlCancel', () => { selected = { game: true }; renderInspector(); });
}

function renderGameSettings(el) {
  const g = view.manifest.game || {};
  el.innerHTML = `
    <div class="sec-head">Game settings</div>
    <label class="field"><span class="label">Name</span><input data-g="name" value="${esc(g.name)}" /></label>
    <div class="row2">
      <label class="field"><span class="label">Default size (px)</span><input data-g="size" data-num="1" inputmode="numeric" value="${esc(g.size)}" /></label>
      <label class="field"><span class="label">Colours</span><input data-g="colors" data-num="1" inputmode="numeric" value="${esc(g.colors)}" /></label>
    </div>
    <div class="row2">
      <label class="field"><span class="label">Palette</span><input data-g="palette" value="${esc(g.palette)}" /></label>
      <label class="field"><span class="label">Era</span><input data-g="era" value="${esc(g.era)}" /></label>
    </div>
    <div class="row2">
      <label class="field"><span class="label">Seed</span><input data-g="seed" data-num="1" inputmode="numeric" value="${esc(g.seed)}" /></label>
      <label class="field"><span class="label">Output folder</span><input data-g="out_dir" value="${esc(g.out_dir)}" /></label>
    </div>
    <div class="btn-row"><button type="button" class="btn primary" id="aiGameSave">Save settings</button></div>
    <p class="hint">Every asset uses these unless it sets its own. Changing size, palette, colours, era or seed marks the affected assets as changed.</p>
    <div class="sec-head">File</div>
    <p class="hint">${esc(view.path)}<br />Builds go to ${esc(view.out_dir || '')}</p>
    <div class="btn-row">
      <button type="button" class="btn ghost" id="aiEditYaml">Edit game.yaml as text</button>
      <button type="button" class="btn ghost" id="aiRebuildAll">Rebuild everything</button>
    </div>`;
  on('aiGameSave', async () => {
    const m = clone(view.manifest);
    each(el, '[data-g]', (i) => {
      const v = i.value.trim();
      m.game[i.dataset.g] = i.dataset.num ? Number(v) : v;
    });
    await saveManifest(m, 'Game settings saved');
  });
  on('aiEditYaml', () => select({ yaml: true }));
  on('aiRebuildAll', () => {
    if (confirm('Regenerate every asset, even ones that are up to date?')) startBuild({ force: true });
  });
}

function fieldsFor(kind) {
  return [...FIELDS[kind], ...SHARED[kind].map((k) => SHARED_FIELDS[k])];
}

function fieldHtml(f, value, gameDefaults) {
  const id = `af_${f.key}`;
  const ph = f.placeholder ?? (gameDefaults?.[f.key] != null ? `game default: ${gameDefaults[f.key]}` : '');
  if (f.type === 'bool') {
    return `<label class="check"><input type="checkbox" id="${id}" data-key="${f.key}" data-type="bool" ${value ? 'checked' : ''} /> ${esc(f.label)}</label>`;
  }
  let input;
  if (f.type === 'area') {
    input = `<textarea id="${id}" data-key="${f.key}" data-type="text" rows="3" spellcheck="false" placeholder="${esc(ph)}">${esc(value ?? '')}</textarea>`;
  } else if (f.type === 'select') {
    let opts = f.options;
    if (f.optionsFrom) {
      const list = catalogs[f.optionsFrom];
      opts = [['', f.optionsFrom === 'sfx' ? 'None (use the description)' : 'Pick an effect…'], ...list];
      if (value && !list.some(([v]) => v === value)) opts.push([value, value]);
    }
    const cur = value == null ? '' : String(value);
    input = `<select id="${id}" data-key="${f.key}" data-type="${f.num ? 'num' : (f.bool ? 'tri' : 'text')}">${opts.map(([v, l]) => `<option value="${esc(v)}" ${v === cur ? 'selected' : ''}>${esc(l)}</option>`).join('')}</select>`;
  } else {
    const v = f.type === 'list' ? (Array.isArray(value) ? value.join(', ') : '') : (value ?? '');
    input = `<input id="${id}" data-key="${f.key}" data-type="${f.type === 'num' ? 'num' : f.type}" value="${esc(v)}" placeholder="${esc(ph)}" ${f.type === 'num' ? 'inputmode="decimal"' : ''} spellcheck="false" />`;
  }
  return `<label class="field"><span class="label">${esc(f.label)}</span>${input}</label>`;
}

function readFields(root, entry) {
  each(root, '[data-key]', (i) => {
    const k = i.dataset.key;
    const t = i.dataset.type;
    let v;
    if (t === 'bool') v = i.checked ? true : undefined;
    else if (t === 'tri') v = i.value === '' ? undefined : i.value === 'true';
    else if (t === 'num') v = i.value.trim() === '' ? undefined : Number(i.value);
    else if (t === 'list') {
      const parts = i.value.split(',').map((s) => s.trim()).filter(Boolean);
      v = parts.length ? parts : undefined;
    } else v = i.value.trim() === '' ? undefined : i.value.trim();
    if (t === 'num' && v !== undefined && !Number.isFinite(v)) throw new Error(`${k} must be a number`);
    if (v === undefined) delete entry[k];
    else entry[k] = v;
  });
  return entry;
}

function renderEntry(el, section, id) {
  const k = bySection[section];
  const entry = findEntry(section, id);
  if (!entry) { selected = null; renderInspector(); return; }
  const st = entryStatus(k.kind, id);
  const fields = fieldsFor(k.kind);
  const main = fields.filter((f) => !f.more).map((f) => fieldHtml(f, entry[f.key], view.manifest.game)).join('');
  const more = fields.filter((f) => f.more).map((f) => fieldHtml(f, entry[f.key], view.manifest.game)).join('');
  const events = k.kind === 'character' ? eventSummary(entry) : '';
  el.innerHTML = `
    <div class="ai-title">
      <span class="ai-id">${esc(id)}</span>
      <span class="ai-kind">${esc(k.one)}</span>
      <span class="ai-st st-${st}">${esc(STATUS_LABEL[st] || 'built')}</span>
    </div>
    <div class="ai-form" id="aiForm">
      ${main}
      <details class="ai-more"><summary>More options</summary><div class="ai-more-body">${more}</div></details>
    </div>
    <div class="btn-row ai-actions">
      <button type="button" class="btn ghost" id="aiSave">Save</button>
      <button type="button" class="btn primary" id="aiBuild">${st === 'built' ? 'Rebuild' : 'Save &amp; build'}</button>
    </div>
    ${events}
    <div class="sec-head">Result</div>
    <div class="ai-outputs" id="aiOutputs">${outputsHtml(k.kind, id)}</div>
    <div class="ai-danger"><button type="button" class="link" id="aiDelete">Remove from game.yaml</button></div>`;
  const form = $('aiForm');
  on('aiSave', () => saveEntry(section, id, form));
  on('aiBuild', async () => {
    if (await saveEntry(section, id, form, true)) startBuild({ only: [id], force: st === 'built' });
  });
  on('aiDelete', () => deleteEntry(section, id));
  wireOutputs(k.kind, id);
}

function eventSummary(entry) {
  const ev = entry.events || {};
  const rows = Object.entries(ev).flatMap(([anim, list]) => (list || []).map((e) => {
    const bits = [e.vfx && `VFX ${e.vfx}`, e.sfx && `sound ${e.sfx}`, e.tag && `tag ${e.tag}`].filter(Boolean).join(' · ');
    return `<li><b>${esc(anim)}</b> frame ${esc(e.frame)}: ${esc(bits)}</li>`;
  }));
  return `<div class="sec-head">Frame events</div>
    ${rows.length ? `<ul class="ai-events">${rows.join('')}</ul>` : '<p class="hint">None yet.</p>'}
    <p class="hint">Events tie VFX and sounds to animation frames. For now, edit them in game.yaml as text.</p>`;
}

function outputsHtml(kind, id) {
  const e = (view.entries || []).find((x) => x.kind === kind && x.id === id);
  if (!e || !e.outputs?.length) return '<p class="hint">Not built yet. Build it to see the result here.</p>';
  const m = e.meta || {};
  const stale = e.state === 'changed' ? '<p class="hint">This is the last build. The settings above have changed since then.</p>' : '';
  if (kind === 'sfx') {
    return stale + `<audio controls preload="none" src="${gameFileUrl(m.wav)}"></audio>
      <p class="hint">${m.preset ? esc(m.preset) + ' · ' : ''}${m.duration_s ? Number(m.duration_s).toFixed(2) + ' s' : ''}</p>`;
  }
  if (kind === 'sprite' || kind === 'tileset') {
    return stale + `<button type="button" class="ai-thumb" data-open="image"><img src="${gameFileUrl(m.image)}" alt="${esc(id)}" /></button>
      <div class="btn-row"><button type="button" class="btn ghost tiny" data-open="image">Open in editor</button></div>`;
  }
  if (kind === 'vfx') {
    return stale + `<div class="ai-thumb"><img src="${gameFileUrl(m.webp || m.gif)}" alt="${esc(id)}" /></div>
      <p class="hint">${esc(m.frames)} frames · ${esc(m.fps)} fps</p>
      <div class="btn-row"><button type="button" class="btn ghost tiny" data-open="vfx">Open frames in editor</button></div>`;
  }
  if (kind === 'character') {
    const anims = Object.entries(m.animations || {});
    return stale + (anims.length ? `<div class="ai-anims">${anims.map(([name, a]) => `
      <div class="ai-anim">
        ${a.gif ? `<img src="${gameFileUrl(a.gif)}" alt="${esc(name)}" />` : ''}
        <span>${esc(name)} · ${esc(a.frames)}f</span>
        ${a.sheet ? `<button type="button" class="btn ghost tiny" data-open="anim" data-anim="${esc(name)}">Open</button>` : ''}
      </div>`).join('')}</div>` : `<p class="hint">${e.outputs.length} files in the build folder.</p>`);
  }
  return '';
}

function wireOutputs(kind, id) {
  const e = (view.entries || []).find((x) => x.kind === kind && x.id === id);
  if (!e) return;
  const m = e.meta || {};
  each(document, '#aiOutputs [data-open]', (b) => {
    b.onclick = async () => {
      try {
        if (b.dataset.open === 'image') {
          const [w, h] = m.size || [];
          await ctx.openSprite({ url: gameFileUrl(m.image), width: w, height: h, title: id });
        } else if (b.dataset.open === 'vfx') {
          const [fw, fh] = m.frame_size || [];
          await openSheet(gameFileUrl(m.sheet), m.frames, fw, fh, m.fps, id);
        } else if (b.dataset.open === 'anim') {
          const a = m.animations[b.dataset.anim];
          const [fw, fh] = a.frame_size || [];
          await openSheet(gameFileUrl(a.sheet), a.frames, fw, fh, a.fps, `${id}_${b.dataset.anim}`);
        }
      } catch (err) { ctx.toast(err.message, true); }
    };
  });
}

/** Cut a sprite sheet into frames and open them as an animation. */
async function openSheet(url, frames, fw, fh, fps, title) {
  const img = await loadImage(url + (url.includes('?') ? '&' : '?') + 't=' + Date.now());
  const w = fw || img.naturalHeight;
  const h = fh || img.naturalHeight;
  const cols = Math.max(1, Math.floor(img.naturalWidth / w));
  const n = frames || cols * Math.max(1, Math.floor(img.naturalHeight / h));
  const urls = [];
  for (let i = 0; i < n; i++) {
    const c = document.createElement('canvas');
    c.width = w; c.height = h;
    const x = c.getContext('2d');
    x.imageSmoothingEnabled = false;
    x.drawImage(img, (i % cols) * w, Math.floor(i / cols) * h, w, h, 0, 0, w, h);
    urls.push(c.toDataURL('image/png'));
  }
  await ctx.openFrames({ frame_urls: urls, fps: fps || 10, title, width: w, height: h });
}

async function saveEntry(section, id, form, quiet = false) {
  const m = clone(view.manifest);
  const list = m[section] || [];
  const idx = list.findIndex((e) => e.id === id);
  if (idx < 0) return false;
  try {
    list[idx] = readFields(form, { ...list[idx] });
  } catch (e) { ctx.toast(e.message, true); return false; }
  return saveManifest(m, quiet ? '' : `Saved ${id}`);
}

async function saveManifest(m, msg) {
  if (!commentsWarned && /(^|\n)\s*#/.test(view.yaml || '')) {
    if (!confirm('Saving from the form rewrites game.yaml as plain YAML, so its comments are dropped. Continue?\n\n(Use "Edit game.yaml as text" in Game settings to keep comments.)')) return false;
    commentsWarned = true;
  }
  try {
    view = await api.saveGame({ manifest: m });
    render();
    if (msg) ctx.toast(msg);
    return true;
  } catch (e) { ctx.toast(e.message, true); return false; }
}

function renderAdd(el, section) {
  const k = bySection[section];
  const req = REQUIRED[k.kind];
  const f = FIELDS[k.kind].find((x) => x.key === req);
  el.innerHTML = `
    <div class="sec-head">New ${esc(k.one)}</div>
    <div class="ai-form" id="aiAddForm">
      <label class="field"><span class="label">Id</span><input id="aiNewId" placeholder="lowercase-with-dashes" spellcheck="false" /></label>
      ${fieldHtml(f, '', view.manifest.game)}
    </div>
    <div class="btn-row">
      <button type="button" class="btn primary" id="aiAdd">Add ${esc(k.one)}</button>
      <button type="button" class="btn ghost" id="aiAddCancel">Cancel</button>
    </div>
    <p class="hint">The id names the files in the build folder and is how frame events refer to it. Letters, digits, - and _.</p>`;
  $('aiNewId')?.focus?.();
  on('aiAdd', async () => {
    const id = $('aiNewId').value.trim().toLowerCase();
    if (!/^[a-z0-9][a-z0-9_-]*$/.test(id)) { ctx.toast('Use lowercase letters, digits, - and _ for the id', true); return; }
    const m = clone(view.manifest);
    m[section] = m[section] || [];
    if (m[section].some((e) => e.id === id)) { ctx.toast(`There is already a ${k.one} called ${id}`, true); return; }
    let entry;
    try { entry = readFields($('aiAddForm'), { id }); } catch (e) { ctx.toast(e.message, true); return; }
    m[section].push(entry);
    if (await saveManifest(m, `Added ${id}`)) select({ section, id });
  });
  on('aiAddCancel', () => { selected = null; renderInspector(); });
}

async function deleteEntry(section, id) {
  if (!confirm(`Remove ${id} from game.yaml? Files already built stay in the build folder.`)) return;
  const m = clone(view.manifest);
  m[section] = (m[section] || []).filter((e) => e.id !== id);
  if (await saveManifest(m, `Removed ${id}`)) { selected = null; render(); }
}

// ---------------------------------------------------------------- build
async function startBuild(body = {}) {
  try {
    const b = await api.buildGame(body);
    view.build = b;
    render();
    schedulePoll();
  } catch (e) { ctx.toast(e.message, true); }
}

function schedulePoll() {
  clearTimeout(pollTimer);
  pollTimer = setTimeout(poll, 700);
}

async function poll() {
  let b;
  try { b = await api.buildProgress(); } catch { schedulePoll(); return; }
  const was = view.build;
  view.build = b;
  if (b.running) {
    if (JSON.stringify(was?.done) !== JSON.stringify(b.done) || was?.current !== b.current) { renderRail(); renderBuildButton(); }
    schedulePoll();
    return;
  }
  await refresh();
  if (b.error) ctx.toast('Build failed: ' + b.error, true);
  else {
    const r = b.report || {};
    ctx.toast(`Build finished: ${(r.built || []).length} built, ${(r.cached || []).length} already up to date`);
  }
}

function clone(v) { return JSON.parse(JSON.stringify(v)); }
