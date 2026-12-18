// Exercise the real TrackList reactive layout, scroll and keyboard code with DOM boundaries.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import { compileModule } from 'svelte/compiler';
import { effect_root, flush, proxy, tick, untrack } from 'svelte/internal/client';
import ts from 'typescript';

const filename = new URL('../src/lib/components/shared/tracks/TrackList.svelte', import.meta.url);
const markup = await readFile(filename, 'utf8');
const source = markup.match(/<script[^>]*>([\s\S]*?)<\/script>/)[1].replace(/\$props\(\)/g, '({ tracks: testTracks })') + `
export const controller = {
  attach(table, body) { tableEl = table; bodyEl = body; },
  key(index, key) { handleRowKeydown({ key, target: null, currentTarget: null, preventDefault() {} }, index, view[index]); },
  get snapshot() { return { height: rowHeight, start: startIndex, end: endIndex, top: topSpacerHeight, bottom: bottomSpacerHeight, visible: visibleTracks.length, focused: focusedIndex, roving: rovingIndex }; }
};`;
const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText.replace(/\$bindable\((.*?)\)/g, '($1)');
const code = compileModule(plain, { filename: 'TrackList.svelte.ts', generate: 'client' }).js.code;
const settle = async () => { await new Promise(setImmediate); flush(); await new Promise(setImmediate); flush(); };

async function trackList({ density = 'comfortable', desktop = true, android = false, total = 100, scroll = 720, windowScroll = false } = {}) {
  const mounts = [], cleanups = [], frames = new Map();
  const windowListeners = new Map(), mediaListeners = new Set();
  let nextFrame = 0, controller;
  const document = { activeElement: null, querySelector() { return null; } };
  const media = {
    matches: desktop,
    addEventListener(_name, listener) { mediaListeners.add(listener); },
    removeEventListener(_name, listener) { mediaListeners.delete(listener); }
  };
  const window = {
    innerHeight: 288, scrollY: scroll,
    matchMedia: () => media,
    getComputedStyle: () => ({ overflowY: '' }),
    addEventListener(name, listener) { windowListeners.set(name, listener); },
    removeEventListener(name, listener) { if (windowListeners.get(name) === listener) windowListeners.delete(name); },
    scrollTo({ top }) { this.scrollY = top; },
    scrollBy({ top }) { this.scrollY += top; }
  };
  class Element {
    parentElement = null;
    classList = { contains: () => false };
    listeners = new Map();
    addEventListener(name, listener) { this.listeners.set(name, listener); }
    removeEventListener(name, listener) { if (this.listeners.get(name) === listener) this.listeners.delete(name); }
  }
  const container = new Element();
  container.scrollTop = scroll;
  container.clientHeight = 288;
  container.classList.contains = (name) => name === 'overflow-y-auto';
  container.getBoundingClientRect = () => ({ top: 0, height: 288 });
  const scrollTop = () => windowScroll ? window.scrollY : container.scrollTop;
  const table = new Element();
  table.parentElement = windowScroll ? null : container;
  table.getBoundingClientRect = () => ({ top: -scrollTop() });
  const rows = new Map();
  const body = new Element();
  body.getBoundingClientRect = () => ({ top: -scrollTop() });
  body.querySelector = (selector) => {
    const index = Number(selector.match(/data-track-index="(\d+)"/)?.[1]);
    const state = controller.snapshot;
    if (index < state.start || index >= state.end) return null;
    if (!rows.has(index)) rows.set(index, {
      index, contains: (node) => node === rows.get(index),
      focus() { document.activeElement = this; }
    });
    return rows.get(index);
  };
  const ui = proxy({ displayDensity: density });
  const mocks = {
    svelte: { onMount: (callback) => mounts.push(callback), tick, untrack },
    '#lib/shared/i18n.svelte.ts': { i18n: { locale: 'fr' }, t: (key) => key },
    '#lib/shared/menu.svelte.ts': { menu: {} },
    '#lib/shared/menus.ts': { trackMenu() {} },
    '#lib/shared/player.svelte.ts': { player: { prefetch() {} } },
    '#lib/shared/search.svelte.ts': { pageSearch: { suggestionsBottom: 0, query: '' } },
    '#lib/shared/settings.ts': { isAndroid: android },
    '#lib/shared/ui.svelte.ts': { ui }
  };
  const context = vm.createContext({
    console, window, document, HTMLElement: Element,
    testTracks: Array.from({ length: total }, (_, index) => ({ id: String(index), title: String(index) })),
    setTimeout: () => 1, clearTimeout() {},
    requestAnimationFrame: (callback) => { frames.set(++nextFrame, callback); return nextFrame; },
    cancelAnimationFrame: (id) => frames.delete(id)
  });
  const module = new vm.SourceTextModule(code, { context, identifier: filename.href });
  await module.link(async (name) => {
    const values = mocks[name] ?? (name.startsWith('svelte/') ? await import(name) : null);
    assert.ok(values, `Missing boundary: ${name}`);
    return new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context });
  });
  let evaluated;
  const stop = effect_root(() => { evaluated = module.evaluate(); });
  await evaluated;
  controller = module.namespace.controller;
  controller.attach(table, body);
  flush();
  for (const mount of mounts) cleanups.push(mount());
  flush();
  return {
    controller, document, ui, scrollTop,
    setDesktop(value) { media.matches = value; for (const listener of mediaListeners) listener(); },
    resize() { windowListeners.get('resize')?.(); },
    listeners: () => mediaListeners.size + windowListeners.size + container.listeners.size,
    frames: () => frames.size,
    destroy() { for (const cleanup of cleanups) cleanup?.(); stop(); }
  };
}

function assertTotal(control, total, height) {
  const state = control.controller.snapshot;
  assert.equal(state.height, height);
  assert.equal(state.top + state.visible * height + state.bottom, total * height);
  assert.ok(state.start <= state.end);
  assert.ok(state.end <= total);
}

test('Desktop density updates the rendered window and spacers without changing the visible musical position', async () => {
  const control = await trackList();
  try {
    assertTotal(control, 100, 72);
    const comfortableRows = control.controller.snapshot.visible;
    control.ui.displayDensity = 'compact';
    await settle();
    assertTotal(control, 100, 56);
    assert.equal(control.scrollTop() / 56, 10);
    assert.ok(control.controller.snapshot.visible > comfortableRows);
    control.ui.displayDensity = 'comfortable';
    await settle();
    assertTotal(control, 100, 72);
    assert.equal(control.scrollTop(), 720);
  } finally { control.destroy(); }
});

test('crossing the Desktop breakpoint restores Mobile row size and cleans up listeners and scheduled frames', async () => {
  const control = await trackList({ density: 'compact', scroll: 560 });
  assertTotal(control, 100, 56);
  control.setDesktop(false);
  await settle();
  assertTotal(control, 100, 72);
  assert.equal(control.scrollTop() / 72, 10);
  control.setDesktop(true);
  await settle();
  assertTotal(control, 100, 56);
  control.resize();
  assert.equal(control.frames(), 1);
  assert.ok(control.listeners() > 0);
  control.destroy();
  assert.equal(control.listeners(), 0);
  assert.equal(control.frames(), 0);
});

test('Android tablets and narrow windows keep the full row size even with a saved compact preference', async () => {
  for (const platform of [{ android: true, desktop: true }, { android: false, desktop: false }]) {
    const control = await trackList({ density: 'compact', ...platform });
    try {
      assertTotal(control, 100, 72);
      control.ui.displayDensity = 'comfortable';
      await settle();
      assertTotal(control, 100, 72);
    } finally { control.destroy(); }
  }
});

test('keyboard End and PageUp retain a visible focused row when density changes', async () => {
  const control = await trackList({ density: 'compact', scroll: 560 });
  try {
    control.controller.key(10, 'End');
    await settle();
    assert.equal(control.document.activeElement.index, 99);
    control.ui.displayDensity = 'comfortable';
    await settle();
    assert.equal(control.controller.snapshot.focused, 99);
    assert.equal(control.controller.snapshot.roving, 99);
    assert.ok(100 * 72 - control.scrollTop() <= 288);
    control.controller.key(99, 'PageUp');
    await settle();
    assert.equal(control.document.activeElement.index, 89);
    assert.equal(control.controller.snapshot.roving, 89);
    assertTotal(control, 100, 72);
  } finally { control.destroy(); }
});

test('a focused row remains visible when expanding density at the top of the list', async () => {
  const control = await trackList({ density: 'compact', scroll: 0 });
  try {
    control.controller.key(3, 'ArrowDown');
    await settle();
    assert.equal(control.document.activeElement.index, 4);
    assert.equal(control.scrollTop(), 0);
    control.ui.displayDensity = 'comfortable';
    await settle();
    assert.equal(control.document.activeElement.index, 4);
    assert.ok(5 * 72 - control.scrollTop() <= 288);
  } finally { control.destroy(); }
});

test('window scrolling uses the same density geometry and keyboard navigation', async () => {
  const control = await trackList({ windowScroll: true });
  try {
    control.ui.displayDensity = 'compact';
    await settle();
    assertTotal(control, 100, 56);
    assert.equal(control.scrollTop(), 560);
    control.controller.key(10, 'End');
    await settle();
    assert.equal(control.document.activeElement.index, 99);
    assert.ok(100 * 56 - control.scrollTop() <= 288);
  } finally { control.destroy(); }
});

test('small lists have no virtual spacers in either density', async () => {
  const control = await trackList({ total: 12, scroll: 0 });
  try {
    assertTotal(control, 12, 72);
    control.ui.displayDensity = 'compact';
    await settle();
    assertTotal(control, 12, 56);
    assert.equal(control.controller.snapshot.visible, 12);
    assert.equal(control.controller.snapshot.top, 0);
    assert.equal(control.controller.snapshot.bottom, 0);
  } finally { control.destroy(); }
});

test('unmount cancels the pending density scroll correction', async () => {
  const control = await trackList();
  control.ui.displayDensity = 'compact';
  flush();
  control.destroy();
  await settle();
  assert.equal(control.scrollTop(), 720);
});
