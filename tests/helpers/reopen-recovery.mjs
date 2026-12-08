// Fresh JS realm, no gallery/server and no readable or writable browser storage.
import { parentPort, workerData } from 'node:worker_threads';
import { bootUI } from './save-ui.mjs';
import { state } from '../../web/js/state.js';

Object.defineProperty(globalThis, 'localStorage', { get() { throw new Error('storage denied'); } });
const ui = await bootUI({ after() {} });
ui.calls.length = 0;
const picker = ui.get('jsonFileInput');
picker.files = [new File([workerData.blob], workerData.name)];
await picker.onchange({ target: picker });
const p = state.project;
parentPort.postMessage({ name: p.name, width: p.w, height: p.h, fps: p.fps, tags: p.tags,
  duration: p.frames[0].duration_ms, layer: p.frames[0].layers[0], requests: ui.calls });
