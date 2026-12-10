import assert from 'node:assert/strict';
import test from 'node:test';
import { Worker } from 'node:worker_threads';
import { gunzipSync } from 'node:zlib';
import { api } from '../web/js/api.js';
import { bootUI } from './helpers/save-ui.mjs';
import { state, newProject, saveLocal, loadLocalAsync, markDirty } from '../web/js/state.js';

// Drive the transaction boundary explicitly: a successful put is not a commit.
function browserStores(t) {
  const fallback = new Map();
  const writes = [];
  let record;
  const storage = {
    getItem: key => fallback.get(key) ?? null,
    setItem: (key, value) => fallback.set(key, value),
  };
  const idb = { open() {
    const req = { result: {
      close() {},
      transaction(_name, mode) {
        const tx = { objectStore: () => ({
          put(value) {
            writes.push({
              commit() { record = structuredClone(value); tx.oncomplete?.(); },
              abort() { tx.error = new Error('storage full'); tx.onabort?.(); },
            });
          },
          get() {
            const read = { result: record };
            queueMicrotask(() => read.onsuccess());
            return read;
          },
        }) };
        return tx;
      },
    } };
    queueMicrotask(() => req.onsuccess());
    return req;
  } };
  const replace = (key, value) => {
    const old = Object.getOwnPropertyDescriptor(globalThis, key);
    Object.defineProperty(globalThis, key, { configurable: true, writable: true, value });
    t.after(() => { if (old) Object.defineProperty(globalThis, key, old); else delete globalThis[key]; });
  };
  replace('indexedDB', idb);
  replace('localStorage', storage);
  return { writes, storage, fallback };
}

const nextTask = () => new Promise(resolve => setImmediate(resolve));

test('saveLocal acknowledges IndexedDB only after the transaction commits', async t => {
  const { writes } = browserStores(t);
  state.project = newProject(2, 2);
  state.project.name = 'at-click';
  const pending = saveLocal();
  state.project.name = 'after-click';
  let settled = false;
  Promise.resolve(pending).then(() => { settled = true; });
  await nextTask();
  assert.equal(writes.length, 1);
  assert.equal(settled, false, 'a pending transaction is not a durable copy');
  writes[0].commit();
  assert.deepEqual(await pending, { ok: true, store: 'IndexedDB' });
  assert.equal((await loadLocalAsync()).name, 'at-click');
});

test('an aborted write falls back; reopening chooses it over an older IndexedDB copy', async t => {
  const { writes } = browserStores(t);
  state.project = newProject(2, 2);
  state.project.name = 'older';
  const first = saveLocal();
  await nextTask();
  writes[0].commit();
  await first;
  state.project.name = 'newer';
  const fallback = saveLocal();
  await nextTask();
  let outcome;
  fallback.then(v => { outcome = v; });
  writes[1].abort();
  await nextTask();
  assert.deepEqual(outcome, { ok: true, store: 'localStorage' });
  assert.equal((await loadLocalAsync()).name, 'newer');
});

test('the fallback measures all layers, writes a 512² canvas if space permits, and reports quota errors', async t => {
  const { storage } = browserStores(t);
  globalThis.indexedDB = undefined;
  state.project = newProject(512, 512);
  state.project.frames[0].layers[0].data.set([3, 1, 4, 255]);
  assert.deepEqual(await saveLocal(), { ok: true, store: 'localStorage' });
  assert.deepEqual([...(await loadLocalAsync()).frames[0].layers[0].data.subarray(0, 4)], [3, 1, 4, 255]);
  storage.setItem = () => { throw new Error('quota'); };
  const denied = await saveLocal();
  assert.equal(denied.ok, false);
  assert.match(denied.error, /quota/);
  state.project = newProject(256, 256);
  const fr = state.project.frames[0];
  fr.layers = Array(5).fill(fr.layers[0]);
  const oversized = await saveLocal();
  assert.equal(oversized.ok, false);
  assert.match(oversized.error, /too large/i);
});

test('a blocked IndexedDB open uses the fallback and closes a late connection', async t => {
  browserStores(t);
  let req, closed = false;
  globalThis.indexedDB = { open: () => (req = { result: { close() { closed = true; } } }) };
  state.project = newProject(2, 2);
  let result;
  saveLocal().then(v => { result = v; });
  req.onblocked?.();
  await nextTask();
  assert.deepEqual(result, { ok: true, store: 'localStorage' });
  req.onsuccess();
  assert.equal(closed, true);
});

test('the Save button does not claim a durable copy when both stores fail', async t => {
  browserStores(t);
  globalThis.indexedDB = undefined;
  localStorage.setItem = () => { throw new Error('quota'); };
  const ui = await bootUI(t);
  state.project = newProject(512, 512);
  markDirty();
  await ui.get('btnSave').click();
  const text = ui.get('toast').textContent;
  assert.doesNotMatch(text, /\bsaved\b/i);
  assert.match(text, /local: failed/i);
  assert.match(text, /server: failed/i);
  assert.ok(state.dirty);
});

for (const [localOK, serverOK] of [[true, false], [false, true], [true, true]]) {
  test(`Save clears dirty only with a confirmed copy: local=${localOK}, server=${serverOK}`, async t => {
    const { writes } = browserStores(t);
    localStorage.setItem = () => { throw new Error('quota'); };
    const ui = await bootUI(t, url => {
      if (url === '/api/projects' && serverOK) return Response.json({ ok: true, id: 'project-receipt' });
      throw new Error('offline');
    });
    state.project = newProject(2, 2);
    markDirty();
    const pending = ui.get('btnSave').click();
    await nextTask();
    if (localOK) writes[0].commit(); else writes[0].abort();
    const result = await pending;
    assert.equal(result.local.ok, localOK);
    assert.equal(result.server.ok, serverOK);
    assert.match(ui.get('toast').textContent, new RegExp(`Local: ${localOK ? 'saved' : 'failed'}`, 'i'));
    assert.match(ui.get('toast').textContent, new RegExp(`Server: ${serverOK ? 'saved' : 'failed'}`, 'i'));
    assert.equal(state.dirty, 0);
  });
}

for (const change of ['rename', 'switch']) {
  test(`an earlier Save cannot clean the document after a ${change}`, async t => {
    const { writes } = browserStores(t);
    const ui = await bootUI(t, url => {
      if (url === '/api/projects') return Response.json({ ok: true, id: 'before' });
      throw new Error('offline');
    });
    state.project = newProject(2, 2);
    markDirty();
    const pending = ui.get('btnSave').click();
    if (change === 'switch') state.project = newProject(3, 3); // same generation, different identity
    else ui.get('projectName').onchange({ target: { value: 'renamed while saving' } });
    await nextTask();
    writes[0].commit();
    await pending;
    assert.ok(state.dirty, 'new or changed document must not be declared clean');
    assert.match(ui.get('toast').textContent, /earlier snapshot/i);
  });
}

test('both writes fail: the offered recovery download reopens in a fresh offline editor', async t => {
  browserStores(t);
  globalThis.indexedDB = undefined;
  localStorage.setItem = () => { throw new Error('quota'); };
  const ui = await bootUI(t);
  const p = state.project = newProject(512, 512, 17);
  p.name = 'Recovery canvas';
  p.tags = [{ name: 'idle', from: 0, to: 0 }];
  p.frames[0].duration_ms = 145;
  const layer = p.frames[0].layers[0];
  layer.name = 'Ink'; layer.opacity = 0.75;
  for (let i = 0; i < layer.data.length; i++) layer.data[i] = (i * 17 + (i >>> 10)) & 255;
  markDirty();
  await ui.get('btnSave').click();
  assert.equal(ui.get('exportModal').classList.contains('open'), true, 'offer the download after failure');
  assert.match(ui.get('expJson').textContent, /recovery/i);
  ui.calls.length = 0;
  await ui.get('expJson').click();
  assert.deepEqual(ui.calls, []);
  assert.equal(ui.downloads.length, 1);
  assert.match(ui.downloads[0].name, /\.json$/);
  assert.ok(state.dirty, 'requesting a download is not a durable acknowledgement');
  const reopened = await new Promise((resolve, reject) => {
    const worker = new Worker(new URL('./helpers/reopen-recovery.mjs', import.meta.url), { workerData: ui.downloads[0] });
    worker.once('error', reject);
    worker.once('message', resolve);
    worker.once('exit', code => reject(new Error(`no recovery result (exit ${code})`)));
  });
  assert.deepEqual(reopened.requests, [], 'file import must not contact the server');
  assert.deepEqual([reopened.width, reopened.height, reopened.name, reopened.fps, reopened.duration], [512, 512, p.name, 17, 145]);
  assert.deepEqual(reopened.tags, p.tags);
  assert.equal(reopened.layer.name, layer.name);
  assert.equal(reopened.layer.opacity, layer.opacity);
  assert.ok(Buffer.from(reopened.layer.data).equals(Buffer.from(layer.data)), 'all RGBA bytes survive');
});

test('an in-flight .pp64 export keeps its source document name', async t => {
  browserStores(t);
  const gate = Promise.withResolvers();
  const ui = await bootUI(t, url => {
    if (url === '/api/projects/export-pp64') return gate.promise;
    throw new Error('offline');
  });
  state.project = newProject(2, 2); state.project.name = 'Source';
  const pending = ui.get('expPp64').click();
  state.project = newProject(3, 3); state.project.name = 'Next';
  gate.resolve(new Response('archive fixture'));
  await pending;
  assert.equal(ui.downloads[0].name, 'Source.pp64');
});

test('large project Save and .pp64 export send gzip that decodes to the original JSON', async t => {
  const limit = 32 * 1024 * 1024;
  const pixels = Buffer.alloc(512 * 512 * 4, 127).toString('base64');
  const project = { format: 'polypix64-project', name: 'large', width: 512, height: 512,
    frames: Array.from({ length: 25 }, (_, i) => ({ duration_ms: 60 + i, layers: [{ name: 'Ink', pixels }] })) };
  const envelope = { name: project.name, data: project };
  const requests = [];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    requests.push([url, init]);
    return Response.json({ ok: true, id: 'large' });
  });
  await api.saveProject(envelope);
  await api.exportPp64(project);
  assert.deepEqual(requests.map(([url]) => url), ['/api/projects', '/api/projects/export-pp64']);
  for (const [url, init] of requests) {
    const expected = JSON.stringify(url === '/api/projects' ? envelope : project);
    assert.ok(Buffer.byteLength(expected) > limit);
    assert.equal(new Headers(init.headers).get('content-encoding'), 'gzip');
    const wire = Buffer.from(await new Response(init.body).arrayBuffer());
    assert.ok(wire.length < limit);
    assert.ok(gunzipSync(wire).toString() === expected, 'payload must include every frame');
  }
});

test('small projects stay plain JSON without CompressionStream; unsupported large writes never send', async t => {
  const original = globalThis.CompressionStream;
  globalThis.CompressionStream = undefined;
  t.after(() => { globalThis.CompressionStream = original; });
  const requests = [];
  t.mock.method(globalThis, 'fetch', async (_url, init) => { requests.push(init); return Response.json({ ok: true, id: 'v1' }); });
  const legacy = { name: 'legacy', data: { version: 1 } };
  await api.saveProject(legacy);
  assert.equal(new Headers(requests[0].headers).get('content-encoding'), null);
  assert.deepEqual(await new Response(requests[0].body).json(), legacy);
  await assert.rejects(api.exportPp64({ pixels: 'A'.repeat(32 * 1024 * 1024) }), /gzip support/);
  await assert.rejects(api.saveProject({ data: 'A'.repeat(64 * 1024 * 1024) }), /exceeds 64 MiB/);
  assert.equal(requests.length, 1);
});
