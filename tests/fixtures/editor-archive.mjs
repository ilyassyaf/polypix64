// Drive both ends of the pp64 codec test in separate, clean Node processes.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { api, bootEditor, el, state } from './editor-ui.mjs';
import { canUndo } from '../../web/js/state.js';

await bootEditor();
const pixels = [21, 42, 63, 255, 4, 5, 6, 0];
const layer = (name, bytes) => ({ name, opacity: 0.5, visible: true, pixels: Buffer.from(bytes).toString('base64') });
const legacy = {
  name: 'roundtrip', width: 2, height: 1, fps: 12, palette: ['#123456'],
  tags: [{ name: 'idle', from: 0, to: 1 }], history: [{ step: 1, tool: 'pencil' }],
  frames: [
    { layers: [layer('base', Array(8).fill(0))] },
    { duration_ms: 180, direction_label: 'south_west', layers: [layer('shadow', Array(8).fill(11)), layer('ink', pixels)] },
  ],
};
if (process.argv[2] === 'export') {
  await el('jsonFileInput').onchange({ target: { files: [{ name: 'old.json', text: async () => JSON.stringify(legacy) }] } });
  assert.equal(canUndo(), false, 'a legacy summary is not a snapshot');
  el('frames').children[1].click();
  el('layers').children[1].click();
  el('btnFlipH').click();
  // Capture the export button's request at the codec boundary; Rust encodes
  // these exact bytes in pp64_roundtrip_restores_edit_in_a_fresh_editor.
  let submitted;
  api.exportPp64 = async project => { submitted = project; return new Blob(); };
  await el('btnExportPp64').click();
  assert.equal(submitted.history[0].tool, 'pencil');
  process.stdout.write(JSON.stringify(submitted));
} else {
  const data = JSON.parse(readFileSync(0, 'utf8'));
  api.importPp64 = async () => ({ data });
  await el('jsonFileInput').onchange({ target: { files: [{ name: 'roundtrip.pp64' }] } });
  const ink = () => Array.from(state.project.frames[1].layers[1].data);
  const flipped = [...pixels.slice(4), ...pixels.slice(0, 4)];
  assert.deepEqual(ink(), flipped);
  assert.equal(state.project.frames[1].direction_label, 'south_west', 'archive retains direction metadata');
  assert.deepEqual([state.project.current, state.project.layer], [1, 1]);
  el('btnUndo').click();
  assert.deepEqual(ink(), pixels, 'a fresh editor must restore the last edit from the artifact');
  assert.equal(state.project.frames[1].direction_label, 'south_west', 'portable undo retains direction metadata');
  assert.deepEqual([state.project.current, state.project.layer], [1, 1]);
  assert.deepEqual(state.project.tags, legacy.tags);
  assert.deepEqual(state.project.palette, legacy.palette);
  assert.equal(state.project.frames[1].duration_ms, 180);
  assert.equal(state.project.frames[1].layers[1].opacity, 0.5);
  assert.equal(canUndo(), false, 'the remaining legacy log is not undoable');
  assert.equal(state.activeAsset, null);
  el('btnRedo').click();
  assert.deepEqual(ink(), flipped);
}
