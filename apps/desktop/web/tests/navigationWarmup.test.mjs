// Exercise the real API cache/warming queue; only the Tauri/network and artwork boundary is replaced.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import { performance } from 'node:perf_hooks';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';

const settle = () => new Promise(resolve => setImmediate(resolve));
const page = () => ({ header: { title: 'Collection' }, tracks: [], shelves: [], continuation: null });
const playlists = count => Array.from({ length: count }, (_, index) => ({ id: `PL${index}`, kind: 'playlist', title: `Playlist ${index}` }));
const deferred = () => { let resolve; const promise = new Promise(ok => { resolve = ok; }); return { promise, resolve }; };

async function harness(invoke, { saveData = false } = {}) {
  const i18n = { locale: 'fr' }, timers = new Map(), calls = [], artwork = [], offlineChanges = [];
  let nextTimer = 0;
  const context = vm.createContext({ console, DOMException, AbortController, URL,
    navigator: { connection: { saveData } },
    setTimeout: fn => { timers.set(++nextTimer, fn); return nextTimer; },
    clearTimeout: id => timers.delete(id)
  });
  const mocks = {
    '#lib/shared/links.ts': { artistHref: () => '' },
    '#lib/shared/catalog.ts': { hueOf: () => 0, preloadCovers: (items, px, limit) => artwork.push({ items, px, limit }), tilesOf: value => value, toTile: value => value, toTrack: value => value },
    '#lib/shared/i18n.svelte.ts': { i18n, t: value => value },
    '#lib/shared/mock.ts': { artist() {}, collection() {}, lyricsDemo: [], quickPicks: [], remixes: [], shelves: [] },
    '#lib/shared/settings.ts': { inTauri: true },
    '#lib/shared/suggest.ts': { suggest: () => [] },
    '#lib/shared/offlineSync.ts': { notifyOfflineCollectionChanged: id => offlineChanges.push(id) },
    '@tauri-apps/api/core': { invoke: (command, args) => { calls.push({ command, args }); return invoke(command, args); } }
  };
  const apiUrl = new URL('../src/lib/shared/api.ts', import.meta.url);
  const modules = new Map();
  async function dynamicDependency(name, referencing) {
    const mod = await dependency(name, referencing);
    if (mod.status === 'linked') await mod.evaluate();
    return mod;
  }
  function dependency(name, referencing) {
    const key = name.startsWith('./') && referencing?.identifier?.startsWith('file:') ? new URL(name, referencing.identifier).href : name;
    if (modules.has(key)) return modules.get(key);
    const pending = (async () => {
      if (!mocks[name] && name.startsWith('./') && name.endsWith('.ts') && referencing?.identifier?.startsWith('file:')) {
        const targetUrl = new URL(name, referencing.identifier);
        const targetSrc = await readFile(targetUrl, 'utf8');
        const targetCode = ts.transpileModule(targetSrc, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
        const mod = new vm.SourceTextModule(targetCode, { context, identifier: targetUrl.href, importModuleDynamically: dynamicDependency });
        await mod.link(dependency);
        return mod;
      }
      const values = mocks[name];
      if (!values) throw new Error(`Unexpected dependency ${name}`);
      const boundary = new vm.SyntheticModule(Object.keys(values), function () {
        for (const [k, value] of Object.entries(values)) this.setExport(k, value);
      }, { context, identifier: name });
      await boundary.link(() => {}); await boundary.evaluate();
      return boundary;
    })();
    modules.set(key, pending);
    return pending;
  }
  const source = await readFile(apiUrl, 'utf8');
  const code = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
  const module = new vm.SourceTextModule(code, { context, identifier: apiUrl.href, importModuleDynamically: dynamicDependency });
  await module.link(dependency); await module.evaluate();
  return { api: module.namespace.api, i18n, calls, artwork, timers, offlineChanges,
    async tick() {
      const first = timers.entries().next().value;
      if (!first) return false;
      timers.delete(first[0]); first[1](); await settle(); return true;
    },
    async drain() { for (let i = 0; i < 30 && timers.size; i++) await this.tick(); }
  };
}

test('library prewarming is bounded and reuses the same page cache on first navigation', async () => {
  let libraryReads = 0;
  const h = await harness(async command => command === 'ytm_library'
    ? playlists(40).map(item => ({ ...item, id: `PL${libraryReads > 0 ? 'new' : ''}${item.id.slice(2)}` }))
    : page());
  await h.api.library();
  assert.equal(h.calls.length, 1, 'library response is not delayed by page speculation');
  assert.deepEqual(h.artwork.map(item => [item.px, item.limit]), [[56, 30], [220, 12]]);
  await h.drain();
  assert.deepEqual(h.calls.filter(call => call.command === 'ytm_page').map(call => call.args.id), ['PL0', 'PL1', 'PL2', 'PL3']);
  const calls = h.calls.length;
  await h.api.page('playlist', 'VLPL0');
  assert.equal(h.calls.length, calls, 'VL aliases reuse the warmed page without a second IPC/network call');
  await h.api.home(); await h.drain();
  assert.equal(h.calls.filter(call => call.command === 'ytm_browse').length, 3);
  await h.api.home(); await h.api.library(); await h.drain();
  assert.equal(h.calls.filter(call => call.command === 'ytm_page').length, 4, 'repeat reads do not keep warming the catalog');
  libraryReads++;
  h.api.invalidate('library'); await h.api.library(); await h.drain();
  assert.equal(h.calls.filter(call => call.command === 'ytm_page').length, 5, 'only one remaining request fits the shared eight-page warm budget');
  assert.equal(h.calls.some(call => /playlist_(ids|tracks)/.test(call.command)), false, 'warming reads first pages only, never full playlist continuations');
});

test('route intent ignores foreign origins and unknown browse sections instead of spending requests', async () => {
  const h = await harness(async () => page());
  h.api.prefetchRoute('//other.example/playlist/PLprivate');
  h.api.prefetchRoute('/browse/not-a-section');
  h.api.prefetchRoute('https://other.example/browse/charts');
  await settle();
  assert.equal(h.calls.length, 0);
  h.api.prefetchRoute('/browse/charts'); await settle();
  assert.equal(h.calls.length, 1);
  assert.equal(h.calls[0].args.section, 'charts');
});

test('foreground navigation joins an in-flight warm request; its cancellation keeps the shared cache usable', async () => {
  const pending = deferred();
  const h = await harness(command => command === 'ytm_browse' ? pending.promise : Promise.resolve(page()));
  await h.api.home(); await h.tick();
  const ctl = new AbortController();
  const reading = h.api.browse('explore', ctl.signal);
  ctl.abort();
  await assert.rejects(reading, error => error.name === 'AbortError');
  assert.equal(h.calls.filter(call => call.command === 'ytm_browse').length, 1);
  pending.resolve(page()); await settle();
  const calls = h.calls.length;
  await h.api.browse('explore');
  assert.equal(h.calls.length, calls);
  h.api.clearCache();
});

test('sign-out invalidates queued work and cannot warm destinations from a late account response', async () => {
  const pending = deferred();
  const h = await harness(command => command === 'ytm_library' ? pending.promise : Promise.resolve(page()));
  const reading = h.api.library();
  await settle(); h.api.clearCache(); pending.resolve(playlists(8)); await reading;
  await h.drain();
  assert.equal(h.calls.filter(call => call.command === 'ytm_page').length, 0);
  assert.equal(h.api.getCached('library'), undefined);
  await h.api.home(); h.api.clearCache(); await h.drain();
  assert.equal(h.calls.filter(call => call.command === 'ytm_browse').length, 0);
});

test('a queued locale is never fetched under a different locale; data saver disables speculation', async () => {
  const h = await harness(async () => page());
  await h.api.home(); h.i18n.locale = 'en'; await h.drain();
  assert.equal(h.calls.filter(call => call.command === 'ytm_browse').length, 0);
  await h.api.home(); await h.drain();
  assert.equal(h.calls.filter(call => call.command === 'ytm_browse').length, 3);
  assert.equal(h.calls.filter(call => call.command === 'ytm_browse').every(call => call.args.lang === 'en'), true);
  const constrained = await harness(async command => command === 'ytm_library' ? playlists(8) : page(), { saveData: true });
  await constrained.api.home(); await constrained.api.library(); await constrained.drain();
  assert.equal(constrained.calls.length, 2);
});

test('IPC keeps the request locale even when it changes during the asynchronous bridge import', async () => {
  const h = await harness(async () => page());
  const reading = h.api.browse('charts');
  h.i18n.locale = 'en';
  await reading;
  assert.equal(h.calls[0].args.lang, 'fr');
  assert.equal(h.api.getCached('browse:charts'), undefined, 'the French response is not returned in the new English scope');
});

test('library startup and refresh never schedule full membership scans, even for a large collection', async () => {
  const warmed = [], art = [];
  let timers = 0, ids = Array.from({ length: 40 }, (_, i) => `PLmany${i}`);
  const mocks = {
    '#lib/shared/api.ts': { api: { library: async () => ids.map(id => ({ id, kind: 'playlist', title: id })) }, isAbort: e => e.name === 'AbortError' },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/catalog.ts': { hueOf: () => 0, preloadCovers: (_items, px, limit) => art.push([px, limit]) },
    '#lib/shared/i18n.svelte.ts': { t: key => key },
    '#lib/shared/membership.svelte.ts': { membership: { warm: ids => warmed.push(Array.from(ids)), clear() {} } },
    '#lib/shared/picker.svelte.ts': { clearPickerCache() {} },
    '#lib/shared/settings.ts': { inTauri: true, settings: {} },
    '#lib/shared/mock.ts': { addToCollection() {}, newPlaylist() {}, playlists: [], removeFromCollection() {} }
  };
  const context = vm.createContext({ console, AbortController,
    setTimeout: () => { timers++; return timers; }, clearTimeout() {}
  });
  const source = await readFile(new URL('../src/lib/shared/library.svelte.ts', import.meta.url), 'utf8');
  const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
  const code = compileModule(plain, { filename: 'library.svelte.ts', generate: 'client' }).js.code;
  const module = new vm.SourceTextModule(code, { context });
  await module.link(async name => {
    const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : null);
    if (!values) throw new Error(`Unexpected library dependency: ${name}`);
    return new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context });
  });
  await module.evaluate();
  const { library } = module.namespace;
  await library.load();
  assert.equal(library.playlists.length, 40, 'displayed library data excludes automatic system LM entry');
  assert.equal(warmed.length, 0);
  library.clear();
  ids = ['PLone']; await library.load();
  ids = ['PLtwo']; await library.load();
  assert.equal(warmed.length, 0);
  assert.equal(timers, 0, 'no delayed scan can begin after the first screen');
  assert.equal(art.some(([px, limit]) => px === 220 && limit === 12), true);
  library.clear();
});

test('the actual picker requests exact membership on opening without any automatic startup scan', async () => {
  const held = new Map(), reads = [], edits = [];
  let requests = 0;
  const mocks = {
    '#lib/icons/index.ts': { Plus() {} },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/api.ts': { api: {
      playlistsFor: async () => { requests++; return [
        { id: 'PLknown', title: 'Known', contains: true }, { id: 'PLother', title: 'Other', contains: false }
      ]; },
      editPlaylist: async (...args) => { edits.push(args); }
    } },
    '#lib/shared/duplicate.svelte.ts': { duplicatePrompt: { ask: async () => false } },
    '#lib/shared/i18n.svelte.ts': { t: key => key },
    '#lib/shared/library.svelte.ts': { library: { playlists: [{ id: 'PLknown' }, { id: 'PLother' }] } },
    '#lib/shared/membership.svelte.ts': { playlistKey: id => id.replace(/^VL/, ''), membership: {
      has: (playlist, track) => held.get(`${playlist}:${track}`) ?? false,
      set: (playlist, track, contains) => held.set(`${playlist}:${track}`, contains),
      read: id => { reads.push(id); return Promise.resolve(); }, announce() {}
    } },
    '#lib/shared/menu.svelte.ts': { menu: { close() {} } },
    '#lib/shared/settings.ts': { inTauri: true },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } },
    '#lib/shared/ui.svelte.ts': { ui: {} }
  };
  const context = vm.createContext({ console });
  const source = await readFile(new URL('../src/lib/shared/picker.svelte.ts', import.meta.url), 'utf8');
  const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
  const code = compileModule(plain, { filename: 'picker.svelte.ts', generate: 'client' }).js.code;
  const module = new vm.SourceTextModule(code, { context });
  await module.link(async name => {
    const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : null);
    if (!values) throw new Error(`Unexpected picker dependency: ${name}`);
    return new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context });
  });
  await module.evaluate();
  const picker = module.namespace.playlistPicker({ id: 'song', title: 'Song' });
  assert.equal(requests, 0);
  picker.onopen(); picker.onopen(); await settle();
  assert.equal(requests, 1);
  assert.deepEqual(reads, ['PLknown', 'PLother']);
  const rows = picker.submenu();
  assert.equal(rows[1].checked(), true, 'server contains=true marks the exact song before a whole-playlist read completes');
  assert.equal(rows[2].checked(), false);
  rows[1].onselect(); await settle();
  assert.equal(rows[1].checked(), false);
  assert.deepEqual(edits, [['PLknown', 'song', false]]);
});

test('controlled 60ms provider latency is paid during warming instead of on the first chart navigation', async t => {
  const latency = 60;
  const h = await harness(async () => { await new Promise(resolve => setTimeout(resolve, latency)); return page(); });
  const coldStart = performance.now(); await h.api.browse('charts'); const coldMs = performance.now() - coldStart;
  h.api.clearCache(); await h.api.home();
  await h.tick(); await new Promise(resolve => setTimeout(resolve, latency + 20));
  await h.tick(); await new Promise(resolve => setTimeout(resolve, latency + 20));
  const calls = h.calls.length;
  const warmStart = performance.now(); await h.api.browse('charts'); const warmMs = performance.now() - warmStart;
  assert.equal(h.calls.length, calls, 'first chart navigation reuses the earlier response');
  t.diagnostic(JSON.stringify({ providerLatencyMs: latency, coldNavigationMs: Number(coldMs.toFixed(2)), firstNavigationAfterWarmMs: Number(warmMs.toFixed(2)), extraNavigationRequests: h.calls.length - calls }));
  h.api.clearCache();
});

test('playlist edits notify offline tracking only after the server confirms success', async () => {
  const pending = deferred();
  const h = await harness(() => pending.promise);
  const editing = h.api.editPlaylist('VLPLtracked', 'new-song', true);
  assert.deepEqual(h.offlineChanges, []);
  pending.resolve();
  await editing;
  assert.deepEqual(h.offlineChanges, ['PLtracked']);
  assert.equal(h.calls[0].command, 'ytm_playlist_edit');
  h.api.clearCache();
});

test('a refused playlist mutation never schedules an offline sync', async () => {
  const h = await harness(async () => { throw new Error('server refused'); });
  await assert.rejects(h.api.editPlaylist('PLtracked', 'new-song', true), /server refused/);
  assert.deepEqual(h.offlineChanges, []);
  h.api.clearCache();
});

test('a late playlist success from the previous account does not sync the new account', async () => {
  for (const bulk of [false, true]) {
    const pending = deferred();
    const h = await harness(() => pending.promise);
    const editing = bulk ? h.api.addTracksToPlaylist('VLPLsame-id', ['song']) : h.api.editPlaylist('VLPLsame-id', 'song', true);
    h.api.clearCache();
    pending.resolve(1);
    await editing;
    assert.deepEqual(h.offlineChanges, [], bulk ? 'bulk mutation' : 'single mutation');
  }
});

test('bulk playlist imports sync successful additions, including a partial server result', async () => {
  let result = 0;
  const h = await harness(async () => result);
  assert.equal(await h.api.addTracksToPlaylist('VLPLtracked', ['one', 'two']), 0);
  assert.deepEqual(h.offlineChanges, []);
  result = 1;
  assert.equal(await h.api.addTracksToPlaylist('VLPLtracked', ['one', 'two']), 1);
  assert.deepEqual(h.offlineChanges, ['PLtracked']);
  h.api.clearCache();
});
