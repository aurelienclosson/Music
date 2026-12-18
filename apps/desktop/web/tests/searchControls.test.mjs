// Exercise the real search shortcut and field handlers at their DOM boundary.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';
import { effect_root, flush, proxy } from 'svelte/internal/client';

const store = await readFile(new URL('../src/lib/shared/search.svelte.ts', import.meta.url), 'utf8');
const fieldMarkup = await readFile(new URL('../src/lib/components/shared/ui/SearchField.svelte', import.meta.url), 'utf8');
const field = fieldMarkup.match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
function functions(source, names) {
  const ast = ts.createSourceFile('search.ts', source, ts.ScriptTarget.ESNext, true);
  return ast.statements.filter((node) => ts.isFunctionDeclaration(node) && names.includes(node.name.text)).map((node) => node.getText(ast).replace(/^export /, '')).join('\n');
}
const code = ts.transpileModule(functions(store, ['isSearchShortcut', 'focusSearch', 'handleSearchShortcut']) + '\n' + functions(field, ['onKey', 'popupKey', 'blurInput', 'clearRecents']), {
  compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.None }
}).outputText;

function setup() {
  const input = { focused: 0, blurred: 0, selected: 0, focus() { this.focused++; }, blur() { this.blurred++; }, select() { this.selected++; }, getClientRects: () => [{}] };
  const dialogs = [];
  const menu = { closed: 0, close() { this.closed++; } };
  const ui = { expanded: true, overPage: false, settingsOpen: true, soundOpen: false, discordOpen: false, cssOpen: false, newPlaylistOpen: true, libraryOpen: true, coverDialog: { open: true }, deleteDialog: { open: true } };
  const recentSearches = { items: ['Aster', 'Mira'], clear() { this.items = []; }, remove(value) { this.items = this.items.filter((item) => item !== value); } };
  const selected = { scrolls: 0, scrollIntoView() { this.scrolls++; } };
  const context = vm.createContext({ ui, menu, dialogs, input, recentSearches, selected, isMac: false, isAndroid: false, searchInputs: new Set([input]), requestAnimationFrame: (callback) => callback(), tick: () => Promise.resolve(), q: 'Mira', sel: -1, dismissed: false, focused: true, open: true, typed: true, count: 3, recents: recentSearches.items, listId: 'search', dropdownEl: { contains: (node) => node === selected }, document: { body: { contains: (node) => node === input }, querySelectorAll: () => dialogs, getElementById: () => selected } });
  vm.runInContext(code, context);
  return context;
}
function event(key, values = {}) {
  return { key, code: key === 'k' ? 'KeyK' : key, ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, isComposing: false, defaultPrevented: false, stopped: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this.stopped = true; }, stopImmediatePropagation() { this.stopped = true; }, ...values };
}

test('the search shortcut cannot dismiss an in-flight dialog', () => {
  const context = setup();
  context.dialogs.push({ closest: () => null, getClientRects: () => [{}] });
  const key = event('k', { ctrlKey: true });
  assert.equal(context.handleSearchShortcut(key), true);
  assert.equal(key.defaultPrevented, true);
  assert.equal(context.ui.newPlaylistOpen, true);
  assert.equal(context.ui.settingsOpen, true);
  assert.equal(context.ui.expanded, true);
  assert.equal(context.input.focused, 0);
  assert.equal(context.menu.closed, 0);
});

test('normal search focuses its field and dismisses available overlays', () => {
  const context = setup();
  context.focusSearch();
  assert.equal(context.ui.newPlaylistOpen, false);
  assert.equal(context.ui.settingsOpen, false);
  assert.equal(context.ui.expanded, false);
  assert.equal(context.ui.overPage, true);
  assert.ok(context.input.focused > 0);
  assert.ok(context.input.selected > 0);
  assert.equal(context.menu.closed, 1);
});

test('an inert or hidden outgoing busy dialog does not block search', () => {
  const context = setup();
  context.dialogs.push({ closest: () => ({}), getClientRects: () => [{}] }, { closest: () => null, getClientRects: () => [] });
  context.focusSearch();
  assert.equal(context.ui.settingsOpen, false);
  assert.ok(context.input.focused > 0);
});

test('composition and unrelated shortcut modifiers retain their native behavior', () => {
  const context = setup();
  for (const values of [{ ctrlKey: true, isComposing: true }, { ctrlKey: true, altKey: true }, { ctrlKey: true, shiftKey: true }, { metaKey: true }]) {
    const key = event('k', values);
    assert.equal(context.handleSearchShortcut(key), false);
    assert.equal(key.defaultPrevented, false);
  }
});

test('Escape dismisses suggestions first without closing another overlay', () => {
  const context = setup();
  const key = event('Escape');
  context.onKey(key);
  assert.equal(context.dismissed, true);
  assert.equal(context.q, 'Mira');
  assert.equal(context.input.blurred, 0);
  assert.equal(key.defaultPrevented, true);
  assert.equal(key.stopped, true);
});

test('Escape after suggestions close clears the field and releases focus', () => {
  const context = setup();
  context.open = false;
  context.onKey(event('Escape'));
  assert.equal(context.q, '');
  assert.equal(context.input.blurred, 1);
});

test('arrow navigation reveals the selected row without changing focus', async () => {
  const context = setup();
  context.sel = 2;
  const key = event('ArrowDown');
  context.onKey(key);
  await Promise.resolve();
  assert.equal(context.sel, 0);
  assert.equal(context.selected.scrolls, 1);
  assert.equal(context.input.blurred, 0);
  assert.equal(key.defaultPrevented, true);
  context.onKey(event('ArrowDown', { isComposing: true }));
  assert.equal(context.sel, 0);
});

test('clearing recent searches returns focus to the field', () => {
  const context = setup();
  context.clearRecents();
  assert.equal(context.recentSearches.items.length, 0);
  assert.equal(context.sel, -1);
  assert.equal(context.input.focused, 1);
});

test('Escape from a recent-search control restores the field and is consumed', () => {
  const context = setup();
  const key = event('Escape');
  context.popupKey(key);
  assert.equal(context.dismissed, true);
  assert.equal(context.input.focused, 1);
  assert.equal(key.defaultPrevented, true);
  assert.equal(key.stopped, true);
});

// Compile the field's real reactive effects; only the service, cache and DOM boundaries are controlled.
async function suggestionsControl(isAndroid, fetcher = async ({ locale, epoch }) => [`${locale}:${epoch}`]) {
  const moduleScript = fieldMarkup.match(/<script module[^>]*>([\s\S]*?)<\/script>/)[1];
  const source = moduleScript + '\n' + field
    .replaceAll('$bindable(false)', 'false').replaceAll('$props.id()', "'suggestion-test'").replaceAll('$props()', '({})')
    + '\nexport const controller = { setQ, get remote() { return remote; } };';
  const compiled = compileModule(ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText, { filename: 'SearchField.svelte.ts', generate: 'client' }).js.code;
  const auth = proxy({ epoch: 0 });
  const i18n = proxy({ locale: 'fr' });
  const cached = new Map();
  const requests = [];
  const timers = new Map();
  let nextTimer = 0, generation = 0;
  const suggestionCache = {
    clear() { generation++; cached.clear(); },
    get: (text) => cached.get(text),
    getPrefix: () => undefined,
    async fetch(text, signal) {
      const requestedGeneration = generation;
      const request = { text, locale: i18n.locale, epoch: auth.epoch };
      requests.push(request);
      const result = await fetcher(request, signal);
      if (generation === requestedGeneration) cached.set(text, result);
      return result;
    }
  };
  const boundaries = {
    'svelte': { tick: () => Promise.resolve() },
    '$app/navigation': { goto() {} },
    '$app/state': { page: { url: new URL('https://test.local/artist/demo') } },
    '#lib/icons/index.ts': { Disc3: {}, ListMusic: {}, Music2: {}, User: {} },
    '#lib/shared/i18n.svelte.ts': { i18n },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/player.svelte.ts': { player: {} },
    '#lib/shared/search.svelte.ts': { pageSearch: proxy({ query: '', suggestionsBottom: 0 }), recentSearches: { items: [] }, registerSearchInput() {}, SEARCH_DEBOUNCE_MS: 150, suggestionCache },
    '#lib/shared/settings.ts': { inTauri: true, isAndroid },
    '#lib/mobile/viewport.ts': { fitMobileMenu() {}, visibleViewport() {} },
    '#lib/mobile/back.ts': { registerMobileOverlay() {} },
    '#lib/shared/suggest.ts': { suggest: () => [] },
    '#lib/shared/ui.svelte.ts': { ui: {} }
  };
  const context = vm.createContext({ console, AbortController, DOMException,
    setTimeout(callback) { const id = ++nextTimer; timers.set(id, callback); return id; }, clearTimeout(id) { timers.delete(id); } });
  const module = new vm.SourceTextModule(compiled, { context });
  await module.link(async (name) => {
    const values = boundaries[name] ?? (name.startsWith('svelte/') ? await import(name) : null);
    assert.ok(values, `Missing boundary: ${name}`);
    return new vm.SyntheticModule(Object.keys(values), function () { for (const [key, value] of Object.entries(values)) this.setExport(key, value); }, { context });
  });
  let evaluated;
  const destroy = effect_root(() => { evaluated = module.evaluate(); });
  await evaluated;
  flush();
  return { setQ: module.namespace.controller.setQ, auth, i18n, requests, destroy,
    get remote() { return module.namespace.controller.remote; },
    async settle() {
      flush();
      const callbacks = [...timers.values()]; timers.clear();
      callbacks.forEach((callback) => callback());
      await new Promise(setImmediate); flush();
    }
  };
}

for (const isAndroid of [false, true]) test(`${isAndroid ? 'Android' : 'Desktop'} suggestions follow language and account changes for the same text`, async () => {
  const control = await suggestionsControl(isAndroid);
  try {
    control.setQ('same query'); await control.settle();
    assert.equal(control.remote[0], 'fr:0');
    control.i18n.locale = 'en'; await control.settle();
    assert.equal(control.remote[0], 'en:0');
    control.auth.epoch++; await control.settle();
    assert.equal(control.remote[0], 'en:1');
    assert.equal(control.requests.length, 3);
    control.setQ('another query'); await control.settle();
    control.setQ('same query'); await control.settle();
    assert.equal(control.remote[0], 'en:1');
    assert.equal(control.requests.length, 4, 'cached text stays reusable within the same account and language');
  } finally { control.destroy(); }
});

for (const isAndroid of [false, true]) test(`${isAndroid ? 'Android' : 'Desktop'} ignores suggestions arriving after their account scope changed`, async () => {
  let resolveOld;
  const old = new Promise((resolve) => { resolveOld = resolve; });
  const control = await suggestionsControl(isAndroid, ({ epoch }) => epoch === 0 ? old : Promise.resolve(['fresh account']));
  try {
    control.setQ('same query'); await control.settle();
    control.auth.epoch++; await control.settle();
    assert.equal(control.remote[0], 'fresh account');
    resolveOld(['old account']); await control.settle();
    assert.equal(control.remote[0], 'fresh account');
    assert.equal(control.requests.length, 2);
  } finally { control.destroy(); }
});
