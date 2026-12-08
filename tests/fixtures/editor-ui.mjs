// Boot the normal UI without a browser or a running studio. Only platform I/O is
// substituted; clicks dispatch the handlers registered by the real app.js.
import { api } from '../../web/js/api.js';
import { state } from '../../web/js/state.js';
import { readFileSync } from 'node:fs';

class Element extends EventTarget {
  children = []; dataset = {}; style = { removeProperty() {}, setProperty() {} }; options = []; value = ''; className = '';
  clientWidth = 160; clientHeight = 160;
  classList = {
    contains: (c) => this.className.split(' ').includes(c),
    add: (c) => { if (!this.classList.contains(c)) this.className += ' ' + c; },
    remove: (c) => { this.className = this.className.split(' ').filter(x => x !== c).join(' '); },
    toggle: (c, on = !this.classList.contains(c)) => { this.classList[on ? 'add' : 'remove'](c); return on; },
  };
  set innerHTML(s) { this.children = []; }
  appendChild(e) { this.children.push(e); return e; }
  querySelectorAll() { return []; }
  querySelector() { return null; }
  getBoundingClientRect() { return { left: 0, top: 0, width: this.clientWidth, height: this.clientHeight }; }
  click() { if (this.tagName !== 'a') return this.onclick({ target: this }); }
  remove() {}
  toDataURL() { return 'data:image/png;base64,fixture'; }
  getContext() {
    return {
      putImageData: ({ data }) => { this.pixels = data; },
      drawImage: (src) => { this.pixels = src.pixels; },
      getImageData: () => ({ data: this.pixels }),
      clearRect() {}, fillRect() {}, strokeRect() {}, beginPath() {}, moveTo() {}, lineTo() {}, stroke() {},
    };
  }
}

const html = readFileSync(new URL('../../web/index.html', import.meta.url), 'utf8');
const elements = new Map([...html.matchAll(/\bid="([\w-]+)"/g)].map(([, id]) => [id, new Element()]));
export const el = id => elements.get(id);
export { api, state };
export async function bootEditor() {
  globalThis.document = Object.assign(new Element(), {
    documentElement: new Element(), body: new Element(), getElementById: el,
    createElement: tagName => Object.assign(new Element(), { tagName }),
  });
  globalThis.window = new Element();
  globalThis.localStorage = { getItem: () => null, setItem() {} };
  globalThis.ImageData = class { constructor(data) { this.data = data; } };
  globalThis.requestAnimationFrame = () => 1;
  // Never contact a real service, read user configuration, or run background jobs.
  globalThis.fetch = () => { throw new Error('unexpected network request'); };
  globalThis.setInterval = () => 0;
  const timeout = globalThis.setTimeout;
  globalThis.setTimeout = (...args) => timeout(...args).unref();
  api.config = async () => ({ provider: 'mock', palettes: [], styles: [] });
  api.health = async () => ({ provider: 'mock' });
  api.assets = async () => ({ items: [] });
  await import('../../web/js/app.js');
  await new Promise(resolve => setImmediate(resolve));
}
