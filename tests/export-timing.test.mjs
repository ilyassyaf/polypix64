import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import test from 'node:test';

test('the editor sends only authored holds, leaving FPS fallback to the encoder', async () => {
  // Exercise the actual export handler without booting the rest of the studio.
  const source = readFileSync(new URL('../web/js/app.js', import.meta.url), 'utf8');
  const [handler] = source.match(/^async function exportFormat\([\s\S]*?^\}/m);
  let request;
  const run = vm.runInNewContext(`(${handler})`, {
    $: () => null,
    state: { project: { fps: 15, frames: [{}, { duration_ms: 0 }, { duration_ms: 66 }] } },
    frameCanvas: () => ({ toDataURL: () => 'data:image/png;base64,fixture' }),
    api: { exportAnim: async (payload) => { request = payload; return {}; } },
    toast: () => {},
  });
  await run('gif');
  assert.equal(request.fps, 15);
  assert.deepEqual(Array.from(request.frame_durations), [0, 0, 66]);
});
