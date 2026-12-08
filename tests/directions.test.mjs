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

test('legitimate turnaround slots survive resize and Undo; reordered slots stay reordered', async () => {
  const s = await import('../web/js/state.js');
  const ui = editor(['front','right','back','left']);
  const p = s.newProject(2,2); s.state.project = p;
  p.frames = ui.state.project.frames.map(f => ({...s.newFrame(2,2), ...f}));
  s.pushUndo(); s.moveFrame(1);
  assert.deepEqual(p.frames.map(f=>f.direction_label), ['right','front','back','left']);
  s.undo(); s.resizeProject(p,3,3);
  assert.deepEqual(p.frames.map(f=>f.direction_label), ['front','right','back','left']);
});

test('Continue Spin keeps unapplied picks; Auto Even spans only the original revolution', async () => {
  const ui = editor(['front', 'right', 'back', 'left']);
  ui.state.activeAnimAsset = { ...ui.state.activeAsset, selected_indices: [0,8,16,24], raw_frame_urls: Array(33).fill('raw'), orbit_revolution_frames: 33 };
  const spun = { ...ui.state.activeAnimAsset, raw_frame_urls: Array(65).fill('raw') };
  ui.ctx.spun = spun;
  const start = source.indexOf("  if ($('clipDirAutoEven')) {");
  const end = source.indexOf("  document.querySelectorAll('[data-auto-frames]')", start);
  assert.ok(start !== -1 && end > start, 'production picker handlers');
  vm.runInContext(`clipDraftIndices = [1,7,15,22]; renderClipGrid = () => {}; api.continueSpin = async () => spun; useAnimation = async rec => {state.activeAnimAsset = rec};\n${source.slice(start, end)}`, ui.ctx);
  await ui.el('clipContinueSpin').onclick();
  assert.deepEqual([...vm.runInContext('clipDraftIndices', ui.ctx)], [1,7,15,22]);
  ui.el('clipDirAutoEven').onclick();
  assert.deepEqual([...vm.runInContext('clipDraftIndices', ui.ctx)], [0,8,16,24]);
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
