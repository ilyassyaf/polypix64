import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { before, beforeEach, test } from 'node:test';
import { api, bootEditor, el, state } from './fixtures/editor-ui.mjs';
import { canUndo, exportProjectJSON, importProjectJSON, moveLayer, pushUndo, switchDocument } from '../web/js/state.js';

before(bootEditor);
beforeEach(() => el('cvNewBlank').click());

test('Add Layer → Add Frame → Move Layer Down → Save → Open leaves both frames intact', async () => {
  let saved;
  api.saveProject = async project => { saved = structuredClone(project); return { id: 'saved' }; };
  api.projects = async () => ({ items: [{ id: 'saved' }] });
  api.project = async () => saved;
  el('btnAddLayer').click();
  el('btnAddFrame').click();
  const beforeMove = state.dirty;
  el('btnLayerDown').click();
  assert.equal(state.dirty, beforeMove, 'impossible move must not record an edit');
  assert.equal(state.project.layer, 0);
  await el('btnSave').click();
  assert.deepEqual(saved.data.frames.map(f => f.layers.length), [2, 1]);
  el('btnUndo').click();
  assert.deepEqual(state.project.frames.map(f => f.layers.length), [2]);
  assert.equal(state.project.layer, 1);
  await el('btnOpen').click();
  await el('projectsList').children[0].click();
  assert.deepEqual(state.project.frames.map(f => f.layers.length), [2, 1]);
  el('btnUndo').click();
  assert.deepEqual(state.project.frames.map(f => f.layers.map(l => l.name)), [['Layer 1', 'Layer 2']]);
  assert.deepEqual([state.project.current, state.project.layer], [0, 1]);
});

test('selecting a shorter frame updates both the layer index and the clickable layer rows', () => {
  el('btnAddFrame').click();
  el('btnAddLayer').click();
  el('frames').children[0].click();
  assert.equal(state.project.layer, 0);
  assert.equal(el('layers').children.length, 1);
  assert.equal(el('layers').children[0].classList.contains('active'), true);
});

test('deleting the selected multilayer frame clamps selection; Undo reselects its layer', () => {
  el('btnAddFrame').click();
  el('btnAddLayer').click();
  el('btnDelFrame').click();
  assert.equal(state.project.layer, 0);
  el('btnUndo').click();
  assert.deepEqual([state.project.current, state.project.layer], [1, 1]);
});

test('invalid source or destination indices never create a layer or an Undo step', () => {
  const p = state.project, dirty = state.dirty;
  for (const [source, dir] of [[1, -1], [-1, 1], [0, 0], [0, -1], [0, 0.5]]) {
    p.layer = source;
    assert.equal(moveLayer(dir), false);
    assert.equal(p.layer, source);
    assert.equal(p.frames[0].layers.length, 1);
    assert.equal(state.dirty, dirty);
  }
});

test('trying to move or delete the only frame does not consume Undo', () => {
  el('btnAddLayer').click();
  const dirty = state.dirty;
  for (const id of ['btnMoveFrameL', 'btnMoveFrameR', 'btnDelFrame']) el(id).click();
  assert.equal(state.dirty, dirty);
  el('btnUndo').click();
  assert.equal(state.project.frames[0].layers.length, 1);
});

async function gallery() {
  const items = ['A', 'B', 'missing'].map(id => ({
    id, kind: 'sprite', title: id, width: 2, height: 1, url: `/fixture/${id}`,
    source_url: `/raw/${id}`, can_reprocess: true,
  }));
  const pixels = { A: [255, 0, 0, 255, 0, 0, 0, 0], B: [0, 0, 255, 255, 0, 0, 0, 0] };
  globalThis.Image = class {
    set src(url) {
      const id = url.split('?')[0].split('/').pop();
      this.pixels = Uint8ClampedArray.from(pixels[id] || []);
      this.naturalWidth = 2; this.naturalHeight = 1;
      queueMicrotask(() => pixels[id] ? this.onload() : this.onerror());
    }
  };
  api.assets = async () => ({ items });
  await el('btnRefresh').click();
  return { items, pixels, open: index => el('history').children[index].click() };
}

test('edit A → open B → Undo → Pixel Lab uses only B pixels and B source', async () => {
  const { items, pixels, open } = await gallery();
  await open(0);
  el('btnFlipH').click();
  await open(1);
  el('btnUndo').click();
  const calls = [];
  api.reprocessAsset = async id => {
    calls.push({ id, pixels: Array.from(state.project.frames[0].layers[0].data) });
    return items[1];
  };
  await el('btnReprocessPost').click();
  assert.deepEqual(calls, [{ id: 'B', pixels: pixels.B }]);
  assert.equal(state.project.name, 'B');
});

test('Pixel Lab sends the revision of the pixels shown, not a newer implicit base', async () => {
  const { items, open } = await gallery();
  items[0].rev = 7;
  await open(0);
  const seen = [];
  api.reprocessAsset = async (id, body) => { seen.push([id, body.base_rev]); throw new Error('fixture: revision_conflict'); };
  await el('btnReprocessPost').click();
  assert.deepEqual(seen, [['A', 7]]);
  assert.equal(state.activeAsset, items[0]);
});

test('failure loading gallery pixels does not change active Pixel Lab source', async () => {
  const { open } = await gallery();
  await open(0);
  await assert.rejects(open(2), /image failed/);
  assert.equal(state.project.name, 'A');
  assert.equal(state.activeAsset.id, 'A');
});

test('a slow first gallery selection cannot replace the second selection', async () => {
  const { open } = await gallery();
  let release;
  globalThis.Image = class extends Image {
    set src(url) {
      if (url.startsWith('/fixture/A?')) release = () => { super.src = url; };
      else super.src = url;
    }
  };
  const slow = open(0);
  await open(1);
  release(); await slow;
  assert.equal(state.project.name, 'B');
  assert.equal(state.activeAsset.id, 'B');
});

test('a delayed file import cannot replace a more recently selected gallery asset', async () => {
  const { open } = await gallery();
  let finish;
  const data = exportProjectJSON();
  const file = { name: 'slow.json', text: () => new Promise(resolve => { finish = resolve; }) };
  const importing = el('jsonFileInput').onchange({ target: { files: [file] } });
  await open(1);
  finish(JSON.stringify(data)); await importing;
  assert.equal(state.activeAsset?.id, 'B');
  assert.equal(state.project.name, 'B');
});

test('an unsuccessful Clear Matte on A must not clear B’s saved mask on reprocess', async () => {
  const { items, open } = await gallery();
  items[0].has_matte_mask = true;
  await open(0);
  api.reprocessAsset = async () => { throw new Error('fixture: cannot clear A'); };
  el('btnMatteClear').click();
  await new Promise(resolve => setImmediate(resolve));
  await open(1);
  let request;
  api.reprocessAsset = async (id, payload) => { request = { id, payload }; return items[1]; };
  await el('btnReprocessPost').click();
  assert.equal(request.id, 'B');
  assert.ok(!request.payload.clear_matte_mask);
});

test('an unverified imported file cannot inherit the prior source or use its Undo/Redo', async () => {
  const { open } = await gallery();
  await open(1);
  el('btnAddFrame').click();
  el('btnUndo').click();
  const file = { name: 'portable.json', text: async () => JSON.stringify({
    name: 'portable', width: 1, height: 1, source_asset_id: 'B', activeAsset: { id: 'B' },
    frames: [{ layers: [{ pixels: 'AQIDBA==' }] }], history: [{ step: 1, name: 'old' }],
  }) };
  await el('jsonFileInput').onchange({ target: { files: [file] } });
  el('btnRedo').click();
  assert.equal(state.project.name, 'portable');
  el('btnUndo').click();
  assert.equal(state.project.name, 'portable');
  assert.deepEqual(Array.from(state.project.frames[0].layers[0].data), [1, 2, 3, 4]);
  assert.equal(state.activeAsset, null);
  assert.equal(state.activeAnimAsset, null);
  assert.equal(el('btnReprocessPost').disabled, true);
});

test('Undo and Redo a same-size Edit also restore its matching verified source', async () => {
  const { items, pixels, open } = await gallery();
  await open(0);
  api.edit = async () => ({ ...items[1], kind: 'edit' });
  el('editPrompt').value = 'paint blue';
  await el('btnEdit').click();
  const current = () => [state.activeAsset?.id, Array.from(state.project.frames[0].layers[0].data)];
  assert.deepEqual(current(), ['B', pixels.B]);
  el('btnUndo').click();
  assert.deepEqual(current(), ['A', pixels.A]);
  el('btnRedo').click();
  assert.deepEqual(current(), ['B', pixels.B]);
});

test('portable project data restores a pixel edit in a fresh editor', () => {
  const fixture = fileURLToPath(new URL('./fixtures/editor-archive.mjs', import.meta.url));
  const input = execFileSync(process.execPath, [fixture, 'export']);
  execFileSync(process.execPath, [fixture, 'reopen'], { input });
});

test('a pending layer Edit cannot overwrite a different document opened before it finishes', async () => {
  const { items, pixels, open } = await gallery();
  await open(0);
  let finish;
  api.edit = () => new Promise(resolve => { finish = resolve; });
  el('editPrompt').value = 'edit A';
  const editing = el('btnEdit').click();
  await open(1);
  finish({ ...items[0], kind: 'edit' });
  await editing;
  assert.equal(state.activeAsset.id, 'B');
  assert.deepEqual(Array.from(state.project.frames[0].layers[0].data), pixels.B);
  assert.equal(canUndo(), false);
});

test('a pending reprocess cannot edit or re-enable Pixel Lab on a new blank document', async () => {
  const { items, open } = await gallery();
  await open(0);
  let finish;
  api.reprocessAsset = () => new Promise(resolve => { finish = resolve; });
  const working = el('btnReprocessPost').click();
  el('cvNewBlank').click();
  finish(items[0]);
  await working;
  assert.equal(state.activeAsset, null);
  assert.equal(canUndo(), false);
  assert.equal(el('btnReprocessPost').disabled, true);
});

test('export carries the most recent eight Undo states, never a local asset reference', async () => {
  const { open } = await gallery();
  await open(0);
  for (let i = 1; i <= 12; ++i) {
    pushUndo(); state.project.frames[0].layers[0].data[0] = i;
  }
  const project = exportProjectJSON();
  assert.equal(project.undo?.version, 1);
  assert.equal(project.undo.snapshots.length, 8);
  assert.ok(!JSON.stringify(project).includes('/raw/A'));
  // The file cannot authorize a source even inside a restorable snapshot.
  project.undo.snapshots.at(-1).source = { id: 'forged', can_reprocess: true };
  switchDocument(importProjectJSON(project));
  for (let i = 11; i >= 4; --i) {
    el('btnUndo').click();
    assert.equal(state.project.frames[0].layers[0].data[0], i);
    assert.equal(state.activeAsset, null);
  }
  assert.equal(canUndo(), false);
});

test('portable snapshots have an aggregate 8 MiB byte budget, not only a step limit', () => {
  el('cvWidth').value = '512'; el('cvHeight').value = '512'; el('cvNewBlank').click();
  for (let i = 0; i < 8; i++) { pushUndo(); state.project.frames[0].layers[0].data[0] = i + 1; }
  const data = exportProjectJSON();
  assert.ok(data.undo?.snapshots.length > 0 && data.undo.snapshots.length < 8);
  assert.ok(Buffer.byteLength(JSON.stringify(data.undo)) <= 8 * 1024 * 1024);
  switchDocument(importProjectJSON(data));
  el('btnUndo').click();
  assert.equal(state.project.frames[0].layers[0].data[0], 7);
  el('cvWidth').value = '8'; el('cvHeight').value = '8';
});

test('legacy summaries round-trip as a log; absent, unknown or invalid optional Undo cannot replace canvas pixels', () => {
  const base = { name: 'v1', width: 1, height: 1, frames: [{ layers: [{ pixels: 'AQIDBA==' }] }],
    history: [{ step: 12, tool: 'pencil' }] };
  for (const undo of [undefined, { version: 2, snapshots: [base] }, { version: 1, snapshots: Array(9).fill(base) },
    { version: 1, snapshots: [{ ...base, frames: [{ layers: [{ pixels: 'AQ==' }] }] }] },
    { version: 1, snapshots: [{ ...base, palette: [42] }] }]) {
    switchDocument(importProjectJSON({ ...base, undo }));
    assert.equal(canUndo(), false);
    assert.deepEqual(Array.from(state.project.frames[0].layers[0].data), [1, 2, 3, 4]);
    assert.deepEqual(exportProjectJSON().history, base.history);
    assert.equal(exportProjectJSON().undo, undefined);
  }
});
