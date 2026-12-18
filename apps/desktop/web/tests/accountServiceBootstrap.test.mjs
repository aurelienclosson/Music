// Run the real profile bootstrap with a controlled DOM; no real website or GUI is driven.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import vm from 'node:vm';

const source = await readFile(new URL('../../shell/src/desktop/account_service.js', import.meta.url), 'utf8');

function harness({ host = 'music.youtube.com', protocol = 'https:', topFrame = true, storage = new Map() } = {}) {
  const frames = new Map(), timers = new Map(), listeners = new Map(), observers = [], clicks = [];
  let uid = 0, menu = [], assigned = null;
  const node = (name, text = '') => ({
    name, textContent: text, style: {}, hidden: false, children: [],
    getClientRects: () => [{}], getAttribute: () => null, querySelector: () => null,
    querySelectorAll() { return this.items ?? []; }, matches: () => false, setAttribute() {},
    append(...items) { this.children.push(...items); }, addEventListener() {},
    remove() { this.removed = true; }, focus() { this.focused = true; },
    click() { clicks.push(this.name); this.onClick?.(); }
  });
  const avatar = node('avatar'), body = node('body');
  const document = {
    readyState: 'complete', body, documentElement: node('html'),
    createElement() { throw new Error('The workflow must not inject an overlay, badge or notification'); },
    querySelectorAll: selector => selector.startsWith('ytmusic-menu-popup') ? menu : [avatar],
    addEventListener: (type, fn) => listeners.set(type, fn),
    removeEventListener: (type, fn) => { if (listeners.get(type) === fn) listeners.delete(type); }
  };
  const location = { protocol, hostname: host, assign: url => { assigned = url; } };
  const window = { __TAURI_INTERNALS__: { secret: true }, __TAURI__: {}, ipc: {} };
  window.top = topFrame ? window : {};
  const context = {
    window, location, document,
    sessionStorage: { getItem: key => storage.get(key), setItem: (key, value) => storage.set(key, value) },
    getComputedStyle: () => ({ visibility: 'visible' }),
    MutationObserver: class {
      constructor(fn) { this.fn = fn; observers.push(this); }
      observe() {} disconnect() { this.stopped = true; }
    },
    requestAnimationFrame: fn => { frames.set(++uid, fn); return uid; }, cancelAnimationFrame: id => frames.delete(id),
    setTimeout: (fn, ms) => { timers.set(++uid, { fn, ms }); return uid; }, clearTimeout: id => timers.delete(id)
  };
  const notify = () => observers.filter(observer => !observer.stopped).forEach(observer => observer.fn());
  vm.runInNewContext(source, context);
  return {
    node, avatar, body, clicks, window, observers, timers, storage,
    menu(items) { const root = node('menu'); root.items = items; menu = [root]; notify(); },
    frames() {
      for (let count = 0; count < 20 && frames.size; count++) {
        const [id, callback] = frames.entries().next().value;
        frames.delete(id); callback();
      }
      assert.equal(frames.size, 0, 'observer work remains bounded instead of looping');
      assert.equal(body.children.length, 0, 'no aside, toast, badge or floating bar is injected');
    },
    expire() { for (const { fn, ms } of [...timers.values()]) { assert.equal(ms, 10000); fn(); } },
    manual: () => listeners.get('click')?.({ isTrusted: true }),
    get assigned() { return assigned; }
  };
}

test('profile opens the account menu once, removes the native bridge and cannot loop after navigation', () => {
  const h = harness(), profile = h.node('profile', 'Your channel');
  h.avatar.onClick = () => h.menu([profile]);
  h.frames();
  assert.deepEqual(h.clicks, ['avatar', 'profile']);
  assert.equal(h.window.__TAURI_INTERNALS__, undefined);
  assert.equal(h.window.ipc, undefined);
  assert.equal(h.timers.size, 0);
  assert.equal(h.body.children.length, 0);
  const navigated = harness({ storage: h.storage });
  navigated.frames();
  assert.deepEqual(navigated.clicks, []);
  assert.equal(navigated.observers.length, 0);
});

test('profile uses an exact menu entry and preserves an already-open account menu', () => {
  const h = harness(), fuzzy = h.node('fuzzy', 'Your channel Premium'), exact = h.node('profile', 'Your channel');
  h.menu([fuzzy, exact]);
  h.frames();
  assert.deepEqual(h.clicks, ['profile']);
  assert.equal(h.assigned, null);
});

test('French profile labels accept normalized spaces and ignore hidden or disabled entries', () => {
  const h = harness(), hidden = h.node('hidden', 'Votre chaîne'), disabled = h.node('disabled', 'Votre chaîne');
  const profile = h.node('profile', '  Votre\u00a0chaîne  '), unrelated = h.node('unrelated', 'Settings');
  hidden.hidden = true;
  disabled.matches = () => true;
  h.menu([hidden, disabled, unrelated, profile]);
  h.frames();
  assert.deepEqual(h.clicks, ['profile']);
  assert.equal(h.timers.size, 0);
});

test('missing profile entry stops after ten seconds and leaves the official page unchanged', () => {
  const h = harness();
  h.menu([h.node('unrelated', 'Settings')]);
  h.frames(); h.expire();
  assert.equal(h.assigned, null);
  assert.deepEqual(h.clicks, []);
  assert.equal(h.timers.size, 0);
  assert.ok(h.observers.every(observer => observer.stopped));
});

test('a real user gesture takes over and cancels pending profile automation', () => {
  const h = harness();
  h.manual(); h.frames(); h.expire();
  assert.equal(h.assigned, null);
  assert.equal(h.timers.size, 0);
  assert.deepEqual(h.clicks, []);
});

test('foreign hosts, insecure pages and subframes never receive site automation', () => {
  for (const options of [{ host: 'music.youtube.com.evil.example' }, { protocol: 'http:' }, { topFrame: false }]) {
    const h = harness(options);
    h.frames();
    assert.equal(h.body.children.length, 0);
    assert.deepEqual(h.clicks, []);
    assert.equal(h.observers.length, 0);
  }
});
