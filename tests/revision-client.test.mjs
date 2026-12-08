import assert from 'node:assert/strict';
import test from 'node:test';
import { api } from '../web/js/api.js';

test('version and asset mutations carry the displayed revision and never retry conflicts', async t => {
  const old = globalThis.fetch;
  t.after(() => { globalThis.fetch = old; });
  const seen = [];
  globalThis.fetch = async (url, opts) => {
    seen.push([String(url), opts.method]);
    return new Response(JSON.stringify({ code: 'revision_conflict', detail: 'expected 7, found 8' }), { status: 409 });
  };
  for (const action of [() => api.activateAssetVersion('hero', 2, 7), () => api.deleteAssetVersion('hero', 1, 7), () => api.deleteAsset('hero', 7)]) {
    await assert.rejects(action, e => e.status === 409 && e.code === 'revision_conflict' && /reopen/i.test(e.message));
  }
  assert.deepEqual(seen, [
    ['/api/assets/hero/versions/2/activate?base_rev=7','POST'],
    ['/api/assets/hero/versions/1?base_rev=7','DELETE'],
    ['/api/assets/hero?base_rev=7','DELETE'],
  ]);
});
