// Boot the real UI and invoke its registered handlers, without a DOM package,
// renderer, disk storage or listening server. Only rendering is inert.
import { readFileSync } from 'node:fs';
import { resolveObjectURL } from 'node:buffer';

const ids = [...readFileSync(new URL('../../web/index.html', import.meta.url), 'utf8').matchAll(/\bid="([\w-]+)"/g)].map(m => m[1]);
let session = 0;

export async function bootUI(t, request = () => { throw new Error('offline'); }) {
  const noop = () => {};
  const calls = [], downloads = [];
  const canvas = new Proxy({}, { get: () => noop });
  function element(tag = 'div') {
    const classes = new Set();
    return {
      tagName: tag.toUpperCase(), value: '', textContent: '', dataset: {}, style: {}, children: [], options: [],
      classList: { add: v => classes.add(v), remove: v => classes.delete(v), contains: v => classes.has(v), toggle: noop },
      addEventListener: noop, querySelectorAll: () => [], querySelector: () => null, remove: noop, focus: noop,
      appendChild(child) { this.children.push(child); return child; },
      getContext: () => canvas, getBoundingClientRect: () => ({ left: 0, top: 0, width: 64, height: 64 }),
      click() {
        if (this.tagName === 'A') downloads.push({ name: this.download, blob: resolveObjectURL(this.href) });
        return this.onclick?.({ target: this });
      },
    };
  }
  const controls = new Map(ids.map(id => [id, element()]));
  const get = id => controls.get(id) || null;
  const globals = {
    document: { body: element(), documentElement: element(), getElementById: get, createElement: element,
      addEventListener: noop, querySelectorAll: () => [], querySelector: () => null },
    window: { addEventListener: noop }, ImageData: class {}, requestAnimationFrame: noop,
    setTimeout: noop, setInterval: noop,
    fetch: async (url, init) => { calls.push(url); return request(url, init); },
  };
  for (const [key, value] of Object.entries(globals)) {
    const original = Object.getOwnPropertyDescriptor(globalThis, key);
    Object.defineProperty(globalThis, key, { configurable: true, writable: true, value });
    t.after(() => { if (original) Object.defineProperty(globalThis, key, original); else delete globalThis[key]; });
  }
  await import(`../../web/js/app.js?save-test=${++session}`);
  await new Promise(resolve => setImmediate(resolve));
  return { get, calls, downloads };
}
