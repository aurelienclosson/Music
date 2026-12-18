// Actual library store and page scripts; only network/platform boundaries are replaced.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import { compileModule } from 'svelte/compiler';
import { effect_root, flush, untrack } from 'svelte/internal/client';
import ts from 'typescript';

const settle = () => new Promise((resolve) => setImmediate(resolve));
const deferred = () => {
  let resolve, reject;
  const promise = new Promise((ok, fail) => { resolve = ok; reject = fail; });
  return { promise, resolve, reject };
};
const track = (id) => ({ id, title: id, artist: '', album: '', duration: 120, hue: 0 });
const tile = (id, kind = 'album') => ({ id, kind, title: id, subtitle: '', hue: 0 });
const membership = () => ({ last: null, clear() {}, seed() {}, warm() {}, reconcile: (_id, tracks) => tracks });

async function load(path, mocks, exports = '') {
  const filename = new URL(`../${path}`, import.meta.url);
  let source = await readFile(filename, 'utf8');
  if (exports) source = source.match(/<script[^>]*>([\s\S]*?)<\/script>/)[1] + '\n' + exports;
  const plain = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText;
  const code = compileModule(plain, { filename: filename.pathname, generate: 'client' }).js.code;
  const context = vm.createContext({
    console: { warn() {}, error() {} }, AbortController, DOMException, setTimeout, clearTimeout,
    navigator: { onLine: true }
  });
  const boundaries = new Map();
  const linkBoundary = (name, referencing) => {
    const resolvedUrl = !mocks[name] && (name === '#lib/shared/libraryData.ts' || name === '#lib/shared/libraryDrag.ts')
      ? new URL(`../src/lib/${name.slice(5)}`, import.meta.url)
      : !mocks[name] && name.startsWith('./') && name.endsWith('.ts') && referencing?.identifier?.startsWith('file:')
        ? new URL(name, referencing.identifier)
        : null;
    const key = resolvedUrl ? resolvedUrl.href : name;
    if (boundaries.has(key)) return boundaries.get(key);
    const pending = (async () => {
      if (resolvedUrl) {
        const depSrc = await readFile(resolvedUrl, 'utf8');
        const depCode = ts.transpileModule(depSrc, {
          compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
        }).outputText;
        const mod = new vm.SourceTextModule(depCode, { context, identifier: resolvedUrl.href });
        await mod.link(linkBoundary);
        return mod;
      }
      const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : undefined);
      if (!values) throw new Error(`Missing boundary mock: ${name}`);
      return new vm.SyntheticModule(Object.keys(values), function () {
        for (const [k, value] of Object.entries(values)) this.setExport(k, value);
      }, { context, identifier: name });
    })();
    boundaries.set(key, pending);
    return pending;
  };
  const module = new vm.SourceTextModule(code, { context, identifier: filename.href });
  await module.link(linkBoundary);
  let evaluated;
  const destroy = effect_root(() => { evaluated = module.evaluate(); });
  await evaluated;
  flush();
  return { ...module.namespace, destroy };
}

async function loadStore(api, member = membership()) {
  return load('src/lib/shared/library.svelte.ts', {
    '#lib/shared/api.ts': { api, isAbort: (e) => e.name === 'AbortError' },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/catalog.ts': { hueOf: () => 0, preloadCovers() {} },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/shared/membership.svelte.ts': { membership: member },
    '#lib/shared/picker.svelte.ts': { clearPickerCache() {} },
    '#lib/shared/settings.ts': { inTauri: true, settings: {} },
    '#lib/shared/mock.ts': { addToCollection() {}, newPlaylist() {}, playlists: [], removeFromCollection() {} }
  });
}

async function loadPage(api, isAndroid = false, offlineOverrides = {}) {
  const cache = new Map();
  return load('src/routes/library/+page.svelte', {
    svelte: { untrack },
    '#lib/shared/api.ts': { api: {
      getCached: (key) => cache.get(key), setCached: (key, value) => cache.set(key, value),
      page: async () => {
        const view = { tracks: [track('a')], continuation: 'next' };
        cache.set('page:playlist:LM', view);
        return view;
      },
      playlistTracks: async () => [],
      browse: async () => ({ tracks: [], shelves: [], continuation: null }),
      ...api
    }, isAbort: (e) => e.name === 'AbortError' },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key, tn: (key) => key, i18n: { locale: 'fr' } },
    '#lib/shared/library.svelte.ts': { library: { shown: [], playlists: [] } },
    '#lib/shared/membership.svelte.ts': { membership: membership(), playlistKey: (id) => id.replace(/^VL/, '') },
    '#lib/shared/menu.svelte.ts': { menu: {} },
    '#lib/shared/menus.ts': { collectionMenu() {} },
    '#lib/shared/offline.svelte.ts': { offline: { tracks: [], collections: [], queueIds: [], getCollectionProgress: () => ({}), ...offlineOverrides } },
    '#lib/shared/player.svelte.ts': { player: {} },
    '#lib/shared/settings.ts': { inTauri: true, isAndroid },
    '#lib/shared/ui.svelte.ts': { ui: {} }
  }, `export const controller = {
    select(value) { tab = value; }, moreTracks: loadMoreTracks, moreBrowse: loadMoreBrowse,
    get tracks() { return likedTracks; }, get tracksError() { return moreTracksError; },
    get tracksLoading() { return loadingMoreTracks; }, get tiles() { return activeBrowseTiles; },
    get browseTracks() { return activeBrowseTracks; }, get browseError() { return moreBrowseError; },
    get browseLoading() { return loadingMoreBrowse; },
    downloadLiked: handleLikedDownload, get downloadBusy() { return loadingLikedDownload; },
    browseView(section) { return browseData[section]?.view; }
  };`);
}

test('initial library failure is visible and explicit retry invalidates stale cache', async () => {
  const first = deferred();
  const invalidated = [];
  const cache = new Map();
  let calls = 0;
  const { library, destroy } = await loadStore({
    library: () => ++calls === 1 ? first.promise : Promise.resolve(cache.get('library') ?? [tile('PLfresh', 'playlist')]),
    invalidate: (key) => { invalidated.push(key); cache.delete(key); }
  });
  try {
    const loading = library.load();
    assert.equal(library.isLoading, true);
    assert.equal(library.loadError, false);
    first.reject(new Error('offline'));
    await loading;
    assert.equal(library.loadError, true);
    assert.equal(library.isLoading, false);
    assert.equal(library.playlists.length, 0);
    cache.set('library', []);
    await library.retry();
    assert.deepEqual(invalidated, ['library']);
    assert.equal(library.loadError, false);
    assert.equal(Array.from(library.playlists, (item) => item.id).join(','), 'LM,PLfresh');
  } finally { destroy(); }
});

test('failed library refresh keeps existing playlists and another retry clears the failure', async () => {
  const refresh = deferred();
  let calls = 0;
  const { library, destroy } = await loadStore({
    library: () => ++calls === 1 ? refresh.promise : Promise.resolve([tile('PLupdated', 'playlist')]),
    invalidate() {}
  });
  try {
    library.playlists = [{ id: 'PLkept', title: 'Kept' }];
    const request = library.load();
    assert.equal(library.playlists[0].id, 'PLkept');
    refresh.reject(new Error('offline'));
    await request;
    assert.equal(library.loadError, true);
    assert.equal(library.playlists[0].id, 'PLkept');
    await library.retry();
    assert.equal(library.loadError, false);
    assert.equal(library.playlists.at(-1).id, 'PLupdated');
  } finally { destroy(); }
});

test('clearing the account ignores a late library result even when the service ignores cancellation', async () => {
  const old = deferred();
  const warmed = [];
  const { library, destroy } = await loadStore({ library: () => old.promise }, { ...membership(), warm: (ids) => warmed.push(ids) });
  try {
    const request = library.load();
    library.clear();
    old.resolve([tile('PLold', 'playlist')]);
    await request;
    assert.equal(library.playlists.length, 0);
    assert.equal(library.loadError, false);
    assert.equal(library.isLoading, false);
    assert.equal(warmed.length, 0);
  } finally { destroy(); }
});

test('liked-song pagination pauses after failure, retries explicitly and stops a repeated token on both platforms', async () => {
  for (const isAndroid of [false, true]) {
    let calls = 0;
    const component = await loadPage({ more: async () => {
      if (++calls === 1) throw new Error('offline');
      return { tracks: [track('a'), track('b'), track('b')], shelves: [], continuation: 'next' };
    } }, isAndroid);
    try {
      component.controller.select('tracks'); flush(); await settle();
      await component.controller.moreTracks();
      assert.equal(component.controller.tracksError, true);
      assert.equal(component.controller.tracksLoading, false);
      assert.equal(component.controller.tracks.length, 1);
      assert.equal(calls, 1);
      await component.controller.moreTracks();
      assert.equal(Array.from(component.controller.tracks, (item) => item.id).join(','), 'a,b');
      assert.equal(component.controller.tracksError, true);
      assert.equal(component.controller.tracksLoading, false);
      assert.equal(calls, 2);
    } finally { component.destroy(); }
  }
});

test('library browse deduplicates collections and songs while preserving a recoverable continuation error', async () => {
  for (const isAndroid of [false, true]) {
    let calls = 0;
    const component = await loadPage({
      browse: async () => ({ tracks: [track('a')], shelves: [{ title: 'First', tracks: [track('a')], tiles: [tile('PLsame', 'playlist')] }], continuation: 'next' }),
      more: async () => {
        if (++calls === 1) throw new Error('offline');
        return { tracks: [track('a'), track('b')], shelves: [{ title: 'Next', tracks: [track('b')], tiles: [tile('VLPLsame', 'playlist'), tile('new'), tile('new')] }], continuation: calls === 2 ? 'next' : null };
      }
    }, isAndroid);
    try {
      component.controller.select('albums'); flush(); await settle();
      await component.controller.moreBrowse();
      assert.equal(component.controller.browseError, true);
      assert.equal(component.controller.tiles.length, 1);
      assert.equal(component.controller.browseLoading, false);
      await component.controller.moreBrowse();
      assert.equal(Array.from(component.controller.tiles, (item) => item.id).join(','), 'PLsame,new');
      assert.equal(Array.from(component.controller.browseTracks, (item) => item.id).join(','), 'a,b');
      assert.equal(component.controller.browseError, true);
      await component.controller.moreBrowse();
      assert.equal(component.controller.browseError, false);
      assert.equal(component.controller.tiles.length, 2);
      assert.equal(component.controller.browseView('library_albums').continuation, null);
    } finally { component.destroy(); }
  }
});

test('a canceled library continuation cannot append data after changing tabs', async () => {
  const old = deferred();
  let signal;
  const component = await loadPage({
    browse: async (section) => ({ tracks: [], shelves: [{ title: section, tracks: [], tiles: [tile(section)] }], continuation: section === 'library_albums' ? 'next' : null }),
    more: (_token, received) => { signal = received; return old.promise; }
  });
  try {
    component.controller.select('albums'); flush(); await settle();
    const request = component.controller.moreBrowse();
    component.controller.select('artists'); flush(); await settle();
    assert.equal(signal.aborted, true);
    old.resolve({ tracks: [track('old')], shelves: [], continuation: null });
    await request;
    assert.equal(component.controller.browseView('library_albums').tracks.length, 0);
    assert.equal(component.controller.tiles[0].id, 'library_artists');
    assert.equal(component.controller.browseError, false);
    assert.equal(component.controller.browseLoading, false);
  } finally { component.destroy(); }
});

test('downloading a paginated liked collection resolves the full list and prevents duplicate requests', async () => {
  for (const isAndroid of [false, true]) {
    const pending = deferred();
    const requests = [];
    const component = await loadPage({
      more: async () => ({ tracks: [track('b')], shelves: [], continuation: null })
    }, isAndroid, { toggleCollection: (request) => { requests.push(request); return requests.length === 1 ? pending.promise : Promise.resolve(); } });
    try {
      component.controller.select('tracks'); flush(); await settle();
      const request = component.controller.downloadLiked();
      await component.controller.downloadLiked();
      assert.equal(requests.length, 1);
      assert.equal(requests[0].id, 'LM');
      assert.equal(requests[0].tracks, undefined);
      assert.equal(component.controller.downloadBusy, true);
      pending.resolve(); await request;
      assert.equal(component.controller.downloadBusy, false);
      await component.controller.moreTracks();
      await component.controller.downloadLiked();
      assert.equal(requests.length, 2);
      assert.equal(Array.from(requests[1].tracks, (item) => item.id).join(','), 'a,b');
    } finally { component.destroy(); }
  }
});

test('a rejected liked-download preparation releases the control for an explicit retry', async () => {
  let calls = 0;
  const component = await loadPage({}, false, { toggleCollection: async () => { if (++calls === 1) throw new Error('unavailable'); } });
  try {
    component.controller.select('tracks'); flush(); await settle();
    await assert.rejects(component.controller.downloadLiked(), /unavailable/);
    assert.equal(component.controller.downloadBusy, false);
    await component.controller.downloadLiked();
    assert.equal(calls, 2);
    assert.equal(component.controller.downloadBusy, false);
  } finally { component.destroy(); }
});

test('library.clear cancels the post-create refresh timer and PageLoader stops repeated empty continuations', async () => {
  const timers = new Map();
  let nextId = 1;
  const filename = new URL('../src/lib/shared/library.svelte.ts', import.meta.url);
  const source = await readFile(filename, 'utf8');
  const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
  const code = compileModule(plain, { filename: filename.pathname, generate: 'client' }).js.code;
  let libraryCalls = 0;
  const context = vm.createContext({
    console: { warn() {}, error() {} },
    AbortController,
    DOMException,
    setTimeout(fn) { const id = nextId++; timers.set(id, fn); return id; },
    clearTimeout(id) { timers.delete(id); },
    navigator: { onLine: true }
  });
  const boundaries = new Map();
  const mocks = {
    '#lib/shared/api.ts': {
      api: {
        createPlaylist: async () => 'PLcreated',
        library: async () => { libraryCalls++; return []; }
      },
      isAbort: (e) => e.name === 'AbortError'
    },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/catalog.ts': { hueOf: () => 0, preloadCovers() {} },
    '#lib/shared/i18n.svelte.ts': { t: (k) => k },
    '#lib/shared/membership.svelte.ts': { membership: membership() },
    '#lib/shared/picker.svelte.ts': { clearPickerCache() {} },
    '#lib/shared/settings.ts': { inTauri: true, settings: { save: async () => {} } },
    '#lib/shared/mock.ts': { addToCollection() {}, newPlaylist() {}, playlists: [], removeFromCollection() {} }
  };
  const mod = new vm.SourceTextModule(code, { context, identifier: filename.href });
  await mod.link(async (name) => {
    if (boundaries.has(name)) return boundaries.get(name);
    const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : undefined);
    const boundary = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [k, v] of Object.entries(values)) this.setExport(k, v);
    }, { context, identifier: name });
    boundaries.set(name, boundary);
    return boundary;
  });
  const destroy = effect_root(() => mod.evaluate());
  await settle();
  try {
    const { library } = mod.namespace;
    await library.make({ title: 'Test', description: '', privacy: 'PRIVATE' }, null);
    assert.equal(timers.size, 1);
    library.clear();
    assert.equal(timers.size, 0, 'clear() must cancel the delayed library reload');
    assert.equal(libraryCalls, 0);
  } finally { destroy(); }

  // Verify PageLoader clears repeated identical continuation tokens when no new data arrives
  const cached = new Map();
  const pageLoaderMod = await load('src/lib/shared/page.svelte.ts', {
    svelte: { untrack },
    '#lib/shared/api.ts': {
      api: {
        getCached: (k) => cached.get(k),
        setCached: (k, v) => cached.set(k, v),
        subscribe: () => () => {},
        page: async () => ({ id: 'PL1', kind: 'playlist', title: 'PL1', byline: '', stats: '', description: '', cover: null, hue: 0, tracks: [track('a')], shelves: [], continuation: 'SAME_TOK' }),
        more: async () => ({ tracks: [track('a')], shelves: [], continuation: 'SAME_TOK' })
      },
      isAbort: (e) => e.name === 'AbortError'
    },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/membership.svelte.ts': { membership: membership(), playlistKey: (id) => id },
    '#lib/shared/offline.svelte.ts': { offline: { getCollection: () => null } }
  });
  try {
    const loader = new pageLoaderMod.PageLoader('playlist', 'PL1');
    const stop = loader.load('playlist', 'PL1');
    await settle();
    await loader.more();
    assert.equal(loader.view.continuation, null);
    stop();
  } finally { pageLoaderMod.destroy(); }
});

test('PageLoader, library.make, and pickers respect account epoch and reset asked state across clearPickerCache', async () => {
  // 1. PageLoader ignores late api.page response after auth.epoch advances
  const authMock = { epoch: 0 };
  const pageDeferred = deferred();
  const cachedPages = new Map();
  const pageMod = await load('src/lib/shared/page.svelte.ts', {
    svelte: { untrack },
    '#lib/shared/api.ts': {
      api: {
        getCached: (k) => cachedPages.get(k),
        setCached: (k, v) => cachedPages.set(k, v),
        subscribe: () => () => {},
        page: () => pageDeferred.promise
      },
      isAbort: (e) => e.name === 'AbortError'
    },
    '#lib/shared/auth.svelte.ts': { auth: authMock },
    '#lib/shared/membership.svelte.ts': { membership: membership(), playlistKey: (id) => id },
    '#lib/shared/offline.svelte.ts': { offline: { getCollection: () => null } }
  });
  try {
    const loader = new pageMod.PageLoader();
    const stop = loader.load('album', 'OLD_ALBUM');
    authMock.epoch += 1;
    pageDeferred.resolve({ id: 'OLD_ALBUM', kind: 'album', title: 'Stale Account', tracks: [track('s1')], shelves: [], continuation: null });
    await settle();
    assert.equal(loader.view, null);
    assert.equal(loader.status, 'loading');
    assert.equal(cachedPages.size, 0);
    stop();
  } finally { pageMod.destroy(); }

  // 2. library.make aborts state updates, membership mutations, and reloadTimer when auth.epoch advances
  const libAuth = { epoch: 0 };
  const makeDeferred = deferred();
  const timers = new Map();
  let nextTimer = 1;
  const libFilename = new URL('../src/lib/shared/library.svelte.ts', import.meta.url);
  const libPlain = ts.transpileModule(await readFile(libFilename, 'utf8'), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
  const libCode = compileModule(libPlain, { filename: libFilename.pathname, generate: 'client' }).js.code;
  const libContext = vm.createContext({
    console: { warn() {}, error() {} },
    AbortController,
    DOMException,
    setTimeout(fn) { const id = nextTimer++; timers.set(id, fn); return id; },
    clearTimeout(id) { timers.delete(id); },
    navigator: { onLine: true }
  });
  const libMember = membership();
  const libMocks = {
    '#lib/shared/api.ts': { api: { createPlaylist: () => makeDeferred.promise }, isAbort: (e) => e.name === 'AbortError' },
    '#lib/shared/auth.svelte.ts': { auth: libAuth },
    '#lib/shared/catalog.ts': { hueOf: () => 0, preloadCovers() {} },
    '#lib/shared/i18n.svelte.ts': { t: (k) => k },
    '#lib/shared/membership.svelte.ts': { membership: libMember },
    '#lib/shared/picker.svelte.ts': { clearPickerCache() {} },
    '#lib/shared/settings.ts': { inTauri: true, settings: { save: async () => {} } },
    '#lib/shared/mock.ts': { addToCollection() {}, newPlaylist() {}, playlists: [], removeFromCollection() {} }
  };
  const libBoundaries = new Map();
  const libMod = new vm.SourceTextModule(libCode, { context: libContext, identifier: `${libFilename.href}#epoch` });
  await libMod.link(async (name) => {
    if (libBoundaries.has(name)) return libBoundaries.get(name);
    const values = libMocks[name] ?? (name.startsWith('svelte') ? await import(name) : undefined);
    const b = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [k, v] of Object.entries(values)) this.setExport(k, v);
    }, { context: libContext, identifier: name });
    libBoundaries.set(name, b);
    return b;
  });
  const destroyLib = effect_root(() => libMod.evaluate());
  await settle();
  try {
    let beforeCalled = false;
    const creating = libMod.namespace.library.make({ title: 'Old Account PL', description: '', privacy: 'PRIVATE' }, track('t1'), () => { beforeCalled = true; });
    libAuth.epoch += 1;
    makeDeferred.resolve('PL_STALE');
    await creating;
    assert.equal(beforeCalled, false);
    assert.equal(libMod.namespace.library.playlists.length, 0);
    assert.equal(timers.size, 0);
  } finally { destroyLib(); }

  // 3. playlistPicker refetches after clearPickerCache() and collectionPlaylistPicker respects auth.epoch + announces
  const pickerAuth = { epoch: 0 };
  let playlistsForCalls = 0;
  let addCalls = 0;
  const announced = [];
  const held = new Map();
  const idsDeferred = deferred();
  const pickerMod = await load('src/lib/shared/picker.svelte.ts', {
    '#lib/icons/index.ts': { Plus() {} },
    '#lib/shared/api.ts': {
      api: {
        playlistsFor: async () => {
          playlistsForCalls += 1;
          return [{ id: `PL${playlistsForCalls}`, title: `List ${playlistsForCalls}`, contains: false }];
        },
        playlistIds: () => idsDeferred.promise,
        addTracksToPlaylist: async () => { addCalls += 1; }
      }
    },
    '#lib/shared/auth.svelte.ts': { auth: pickerAuth },
    '#lib/shared/duplicate.svelte.ts': { duplicatePrompt: { ask: async () => false } },
    '#lib/shared/i18n.svelte.ts': { t: (k) => k },
    '#lib/shared/library.svelte.ts': { library: { playlists: [{ id: 'PLtarget', title: 'Target' }] } },
    '#lib/shared/membership.svelte.ts': {
      playlistKey: (id) => id,
      membership: {
        has: (pl, id) => held.get(`${pl}:${id}`) ?? false,
        set: (pl, id, holds) => held.set(`${pl}:${id}`, holds),
        read: async () => {},
        announce: (...args) => announced.push(args)
      }
    },
    '#lib/shared/menu.svelte.ts': { menu: { close() {} } },
    '#lib/shared/settings.ts': { inTauri: true },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } },
    '#lib/shared/ui.svelte.ts': { ui: {} }
  });
  try {
    const p = pickerMod.playlistPicker(track('song1'));
    p.onopen();
    await settle();
    assert.equal(playlistsForCalls, 1);
    assert.equal(p.submenu()[1].label, 'List 1');

    pickerMod.clearPickerCache();
    // Reusing the same closure after clearPickerCache() must refetch rather than hanging on Loading...
    assert.match(p.submenu()[1].label, /common\.loading/);
    p.onopen();
    await settle();
    assert.equal(playlistsForCalls, 2);
    assert.equal(p.submenu()[1].label, 'List 2');

    // collectionPlaylistPicker ignores stale api.playlistIds after auth.epoch change
    const colPicker = pickerMod.collectionPlaylistPicker([track('x1')], 'PLsource');
    const row = colPicker.submenu().find((r) => r.label === 'Target');
    row.onselect();
    pickerAuth.epoch += 1;
    idsDeferred.resolve(['x1']);
    await settle();
    assert.equal(addCalls, 0);
    assert.equal(announced.length, 0);
  } finally { pickerMod.destroy(); }
});
