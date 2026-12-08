import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

// Drive the shipped handlers without booting the unrelated editor or starting a render.
const source = readFileSync(new URL('../web/js/app.js', import.meta.url), 'utf8')
  .replace(/^import [\s\S]*? from '[^']+';$/gm, '').replace(/\bboot\(\);\s*$/, '');
function editor(labels, packDirs = '4', kind = 'turnaround') {
  const inputs = {}, requests = [], messages = [];
  const el = (id) => inputs[id] ||= { value: '', checked: false };
  for (const id of ['animPack', 'animPackUseTurn', 'animUseRawSource', 'animPackFromCanvas']) el(id).checked = true;
  el('animPackDirs').value = packDirs;
  const state = { activeAsset: { id: 'fixture', kind, direction_labels: labels },
    project: { frames: labels.map(direction_label => ({ direction_label })) } };
  const ctx = vm.createContext({ state, document: { getElementById: el },
    api: { animatePack: async (body) => (requests.push(body), { frames: 16 }) },
    frameDataURL: (i) => `edited-${i}`, messages });
  vm.runInContext(source + `\nreadPostParams = () => ({}); renderAnimVariants = loadHistory = useAnimation = () => {};\nwithBusy = async (_, __, fn) => { try { await fn(); } catch (e) { toast(e.message, true); } };\ntoast = (s) => messages.push(s);`, ctx);
  return { run: () => vm.runInContext('animate()', ctx), requests, messages, state, ctx, el };
}

test('an explicitly selected incompatible timeline never submits a prompt or raw fallback', async () => {
  for (const [labels, mode, kind] of [
    [['right', 'front', 'back', 'left'], '4', 'turnaround'],
    [['front', 'right', 'back', 'left'], '4_iso', 'turnaround'],
    [['front', 'right', 'back'], '4', 'turnaround'],
    [['front', 'right', 'back', 'left'], '4', 'animation'],
  ]) {
    const ui = editor(labels, mode, kind); await ui.run();
    assert.equal(ui.requests.length, 0); assert.match(ui.messages.at(-1), /timeline|turnaround/i);
  }
});

test('compatible edited timeline takes precedence over a checked raw reference', async () => {
  for (const [mode, labels] of [['4', ['front', 'right', 'back', 'left']],
    ['8', ['south','south_east','east','north_east','north','north_west','west','south_west']],
    ['4_iso', ['south_east','south_west','north_west','north_east']]]) {
    const ui = editor(labels, mode); await ui.run(); assert.equal(ui.requests.length, 1);
    const req = ui.requests[0];
    assert.deepEqual([...req.turnaround_frames_b64], labels.map((_, i) => `edited-${i}`));
    assert.deepEqual([...req.turnaround_labels], labels);
    assert.equal(req.source_asset_id, null); assert.equal(req.image_b64, null);
  }
});
