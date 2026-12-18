// Run from the repository: node --experimental-vm-modules apps/desktop/web/tests/frontendRegressions.test.mjs
// Compile the actual Svelte stores, mocking only their platform/service boundaries.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { webcrypto } from 'node:crypto';
import vm from 'node:vm';
import { test } from 'node:test';
import { compileModule } from 'svelte/compiler';
import { effect_root, flush, proxy, untrack } from 'svelte/internal/client';
import ts from 'typescript';

const root = new URL('../', import.meta.url);
const deferred = () => {
  let resolve, reject;
  const promise = new Promise((ok, fail) => { resolve = ok; reject = fail; });
  return { promise, resolve, reject };
};
const settle = () => new Promise((resolve) => setImmediate(resolve));
const track = (id) => ({ id, title: id, artist: '', album: '', duration: 120, hue: 0 });
const ids = (tracks) => Array.from(tracks, (item) => item.id).sort().join(',');

async function load(relativePath, mocks = {}, scriptExports = '', extraGlobals = {}) {
  const filename = new URL(relativePath, root);
  let source = await readFile(filename, 'utf8');
  if (scriptExports) source = source.match(/<script[^>]*>([\s\S]*?)<\/script>/)[1] + '\n' + scriptExports;
  let code = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText;
  if (relativePath.endsWith('.svelte.ts') || scriptExports) code = compileModule(code, { filename: filename.pathname, generate: 'client' }).js.code;
  const storage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };
  const context = vm.createContext({ console, setTimeout, clearTimeout, setInterval, clearInterval,
    AbortController, DOMException, crypto: webcrypto, performance, localStorage: storage, sessionStorage: storage, ...extraGlobals });
  const modules = new Map();
  const dynamicDependency = async (name, referencing) => {
    const mod = await dependency(name, referencing);
    if (mod.status === 'linked') await mod.evaluate();
    return mod;
  };
  const dependency = (name, referencing) => {
    const key = name.startsWith('./') && referencing?.identifier?.startsWith('file:') ? new URL(name, referencing.identifier).href : name;
    if (modules.has(key)) return modules.get(key);
    const pending = (async () => {
      if (!mocks[name] && name.startsWith('./') && name.endsWith('.ts') && referencing?.identifier?.startsWith('file:')) {
        const targetUrl = new URL(name, referencing.identifier);
        const targetSrc = await readFile(targetUrl, 'utf8');
        let targetCode = ts.transpileModule(targetSrc, {
          compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
        }).outputText;
        if (targetUrl.pathname.endsWith('.svelte.ts')) {
          targetCode = compileModule(targetCode, { filename: targetUrl.pathname, generate: 'client' }).js.code;
        }
        const mod = new vm.SourceTextModule(targetCode, { context, identifier: targetUrl.href, importModuleDynamically: dynamicDependency });
        await mod.link(dependency);
        return mod;
      }
      const exports = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : undefined);
      if (!exports) throw new Error(`Missing boundary mock: ${name} imported by ${relativePath}`);
      const module = new vm.SyntheticModule(Object.keys(exports), function () {
        for (const [k, value] of Object.entries(exports)) this.setExport(k, value);
      }, { context, identifier: name });
      await module.link(() => { throw new Error('Unexpected dependency'); });
      await module.evaluate();
      return module;
    })();
    modules.set(key, pending);
    return pending;
  };
  const module = new vm.SourceTextModule(code, { context, identifier: filename.href, importModuleDynamically: dynamicDependency });
  await module.link(dependency);
  if (scriptExports) {
    let evaluated;
    const destroy = effect_root(() => { evaluated = module.evaluate(); });
    await evaluated;
    flush();
    return { ...module.namespace, destroy };
  }
  await module.evaluate();
  return module.namespace;
}

async function loadPlayer(invoke = async () => undefined, { isAndroid = false, listeners = null } = {}) {
  return load('src/lib/shared/player.svelte.ts', {
    '#lib/shared/audio.svelte.ts': { audio: { crossfade: false } },
    '#lib/shared/auth.svelte.ts': { auth: { allowed: false, gate: null, epoch: 0 } },
    '#lib/shared/mock.ts': { demoQueue: [] },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/shared/catalog.ts': { preloadTrackArtwork: () => {} },
    '#lib/shared/settings.ts': { inTauri: true, inMini: true, inVideo: false, isAndroid },
    '#lib/shared/toast.svelte.ts': { toast: { show: () => {} } },
    '#lib/shared/ui.svelte.ts': { ui: {} },
    '#lib/mobile/webAudioEngine.ts': { initWebAudioEngine: () => {}, webAudioHasTrack: () => true },
    ...(listeners ? {
      '#lib/shared/events.ts': {
        listen: async (name, cb) => {
          const list = listeners.get(name) ?? [];
          list.push(cb);
          listeners.set(name, list);
          return () => {};
        }
      }
    } : {}),
    '@tauri-apps/api/core': { invoke }
  });
}

async function loadApi(invoke, i18n = { locale: 'fr' }) {
  return load('src/lib/shared/api.ts', {
    '#lib/shared/links.ts': { artistHref: () => '' },
    '#lib/shared/catalog.ts': { hueOf: () => 0, preloadCovers: () => {}, tilesOf: (v) => v, toTile: (v) => v, toTrack: (v) => v },
    '#lib/shared/i18n.svelte.ts': { i18n, t: (v) => v },
    '#lib/shared/mock.ts': { artist: () => {}, collection: () => {}, lyricsDemo: [], quickPicks: [], remixes: [], shelves: [] },
    '#lib/shared/settings.ts': { inTauri: true },
    '#lib/shared/suggest.ts': { suggest: () => [] },
    '#lib/shared/offlineSync.ts': { notifyOfflineCollectionChanged() {} },
    '@tauri-apps/api/core': { invoke }
  });
}

test('queue additions and duplicates survive shuffle on/off', async () => {
  const { player } = await loadPlayer();
  player.play([track('a'), track('b')]);
  player.enqueue([track('c'), track('a')]);
  player.playNext([track('d')]);
  player.toggleShuffle();
  player.toggleShuffle();
  assert.equal(ids(player.queue), 'a,a,b,c,d');
});

test('manual queue order is restored after shuffle; cleared upcoming tracks stay removed', async () => {
  const { player } = await loadPlayer();
  player.play([track('a'), track('b'), track('c')]);
  player.move(2, 1);
  player.toggleShuffle();
  player.toggleShuffle();
  assert.equal(Array.from(player.queue, (t) => t.id).join(','), 'a,c,b');
  player.jump(1);
  player.clearUpcoming();
  player.toggleShuffle();
  player.toggleShuffle();
  assert.equal(ids(player.queue), 'a,c');
});

test('stopping a pending load resets busy state and ignores its later rejection', async () => {
  const pending = deferred();
  const { player } = await loadPlayer((command) => command === 'player_load' ? pending.promise : Promise.resolve(false));
  player.play([track('a')]);
  await settle();
  player.clear();
  assert.equal(player.loading, false);
  assert.equal(player.buffering, false);
  pending.reject(new Error('old request'));
  await settle();
  player.toggle();
  assert.equal(player.playing, false);
  assert.equal(player.current, undefined);
});

test('late failure of an older track cannot stop a newer track', async () => {
  const old = deferred();
  const { player } = await loadPlayer((command, args) => command === 'player_load' && args.id === 'a' ? old.promise : Promise.resolve(false));
  player.play([track('a')]);
  await settle();
  player.play([track('b')]);
  old.reject(new Error('old track failed'));
  await settle();
  assert.equal(player.current.id, 'b');
  assert.equal(player.playing, true);
});

test('large libraries can be shuffled within the Web Crypto request limit', async () => {
  const { shuffle } = await loadPlayer();
  const input = Array.from({ length: 20_000 }, (_, i) => i);
  const result = shuffle(input);
  assert.equal(result.length, input.length);
  assert.equal(new Set(result).size, input.length);
});

test('membership cannot restore data or continue warming after account reset', async () => {
  const old = deferred();
  const fresh = deferred();
  let calls = 0;
  const { membership } = await load('src/lib/shared/membership.svelte.ts', {
    '#lib/shared/api.ts': { api: { playlistIds: () => ++calls === 1 ? old.promise : fresh.promise } },
    '#lib/shared/settings.ts': { inTauri: true }
  });
  const warming = membership.warm(['LM', 'old-playlist']);
  membership.clear();
  const reading = membership.read('LM');
  old.resolve(['old-track']);
  await warming;
  assert.equal(calls, 2);
  assert.equal(membership.has('LM', 'old-track'), false);
  fresh.resolve(['new-track']);
  await reading;
  assert.equal(membership.has('LM', 'new-track'), true);
});

test('cache epoch and per-key versions cannot collide after sign-out', async () => {
  const pending = deferred();
  const { api } = await loadApi(() => pending.promise);
  api.invalidate('suggest:term');
  const request = api.suggest('term');
  await settle();
  api.clearCache();
  pending.resolve(['old account']);
  await request;
  assert.equal(api.getCached('suggest:term'), undefined);
});

test('cache responses notify the language scope in which they were requested', async () => {
  const pending = deferred();
  const i18n = { locale: 'fr' };
  const { api } = await loadApi(() => pending.promise, i18n);
  let fr = 0, en = 0;
  api.subscribe('suggest:term', () => fr++);
  const request = api.suggest('term');
  await settle();
  i18n.locale = 'en';
  api.subscribe('suggest:term', () => en++);
  pending.resolve(['bonjour']);
  await request;
  assert.equal(fr, 1);
  assert.equal(en, 0);
});

test('a late network response cannot overwrite an explicit cache edit', async () => {
  const pending = deferred();
  const { api } = await loadApi(() => pending.promise);
  const request = api.suggest('term');
  await settle();
  api.setCached('suggest:term', ['edited']);
  pending.resolve(['stale']);
  await request;
  assert.equal(api.getCached('suggest:term')[0], 'edited');
});

test('abort listeners are removed when a request settles', async () => {
  const { raceAbort } = await loadApi(() => Promise.resolve());
  const ctl = new AbortController();
  let added = 0, removed = 0;
  const add = ctl.signal.addEventListener.bind(ctl.signal);
  const remove = ctl.signal.removeEventListener.bind(ctl.signal);
  ctl.signal.addEventListener = (...args) => { added++; return add(...args); };
  ctl.signal.removeEventListener = (...args) => { removed++; return remove(...args); };
  assert.equal(await raceAbort(Promise.resolve('ok'), ctl.signal), 'ok');
  assert.equal(added, removed);
});

test('canceling one autocomplete consumer does not cancel another', async () => {
  const pending = deferred();
  const { raceAbort } = await loadApi(() => Promise.resolve());
  let calls = 0;
  const { suggestionCache } = await load('src/lib/shared/search.svelte.ts', {
    '#lib/shared/api.ts': { api: { suggest: () => { calls++; return pending.promise; } }, raceAbort },
    '#lib/shared/settings.ts': { settings: {} },
    '#lib/shared/ui.svelte.ts': { ui: {} },
    '#lib/shared/menu.svelte.ts': { menu: { close: () => {} } }
  });
  const ctl = new AbortController();
  const canceled = suggestionCache.fetch('term', ctl.signal);
  const alive = suggestionCache.fetch('term');
  ctl.abort();
  await assert.rejects(canceled, { name: 'AbortError' });
  pending.resolve(['result']);
  assert.equal((await alive)[0], 'result');
  assert.equal(calls, 1);
});

test('page loading ignores A responses arriving after A to B to A navigation', async () => {
  const requests = [];
  const { PageLoader } = await load('src/lib/shared/page.svelte.ts', {
    '#lib/shared/api.ts': { api: { getCached: () => undefined, subscribe: () => () => {},
      page: () => { const pending = deferred(); requests.push(pending); return pending.promise; }, setCached: () => {} }, isAbort: () => false },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/membership.svelte.ts': { membership: {}, playlistKey: (id) => id },
    '#lib/shared/offline.svelte.ts': { offline: { getCollection: () => null } }
  });
  const loader = new PageLoader();
  const stopA = loader.load('album', 'A');
  stopA();
  const stopB = loader.load('album', 'B');
  stopB();
  loader.load('album', 'A');
  requests[2].resolve({ id: 'A', kind: 'album', title: 'fresh', tracks: [], shelves: [], continuation: null });
  await settle();
  requests[0].resolve({ id: 'A', kind: 'album', title: 'old', tracks: [], shelves: [], continuation: null });
  await settle();
  assert.equal(loader.view.title, 'fresh');
});

test('late tile playback lookup cannot replace a newer selection', async () => {
  const pending = deferred();
  const { player, shuffle } = await loadPlayer();
  const { playTile } = await load('src/lib/shared/play.ts', {
    '#lib/shared/api.ts': { api: { page: () => pending.promise } },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/shared/membership.svelte.ts': { membership: {}, playlistKey: (id) => id },
    '#lib/shared/player.svelte.ts': { player, shuffle },
    '#lib/shared/toast.svelte.ts': { toast: { show: () => {} } }
  });
  const first = playTile({ kind: 'album', id: 'old' });
  player.play([track('new')]);
  pending.resolve({ tracks: [track('old')], shelves: [], continuation: null });
  await first;
  assert.equal(player.current.id, 'new');
});

for (const isAndroid of [false, true]) test(`${isAndroid ? 'Android' : 'Desktop'} search results follow the current language and account`, async () => {
  const page = proxy({ url: new URL('https://test.local/search?q=term') });
  const i18n = proxy({ locale: 'fr' });
  const auth = proxy({ epoch: 0 });
  const cache = new Map();
  let calls = 0;
  const component = await load('src/routes/search/+page.svelte', {
    'svelte': { untrack }, '$app/state': { page }, '$app/navigation': { goto: () => {} },
    '#lib/icons/index.ts': { Disc3: {}, ListMusic: {}, Music2: {}, User: {} },
    '#lib/shared/api.ts': { api: { search: async () => ({ top: null, tracks: [track(`request-${++calls}`)], albums: [], artists: [], playlists: [], podcasts: [], episodes: [] }) }, isAbort: () => false },
    '#lib/shared/player.svelte.ts': { player: { prefetch: () => {} } },
    '#lib/shared/links.ts': { tileHref: () => null },
    '#lib/shared/search.svelte.ts': { searchResultsCache: cache, recentSearches: { add: () => {}, items: [] } },
    '#lib/shared/settings.ts': { isAndroid },
    '#lib/shared/auth.svelte.ts': { auth }, '#lib/shared/i18n.svelte.ts': { i18n }
  }, 'export const controller = { get results() { return results; } };');
  try {
    await settle();
    assert.equal(component.controller.results.tracks[0].id, 'request-1');
    i18n.locale = 'en'; flush(); await settle();
    assert.equal(component.controller.results.tracks[0].id, 'request-2');
    auth.epoch++; flush(); await settle();
    assert.equal(component.controller.results.tracks[0].id, 'request-3');
    assert.equal(calls, 3);
    assert.equal(cache.size, 3);
  } finally { component.destroy(); }
});

test('artist header playback respects the active filter without expanding the collection', async () => {
  const all = [track('match-a'), track('other'), track('match-b')];
  const pageSearch = proxy({ query: '', use: () => () => {} });
  const played = [], shuffled = [];
  const player = {
    shuffle: true,
    play: (tracks, index) => played.push({ ids: ids(tracks), index }),
    playShuffled: (tracks) => shuffled.push(ids(tracks))
  };
  const component = await load('src/routes/artist/[id]/+page.svelte', {
    '$app/state': { page: { params: { id: 'artist' } } },
    '#lib/shared/api.ts': { api: { setCached: () => {} } },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/shared/page.svelte.ts': { PageLoader: class {
      status = 'ready';
      view = { id: 'artist', title: 'Artist', tracks: all, shelves: [], continuation: 'next', songsPlaylistId: 'PLall' };
      load() { return () => {}; }
    } },
    '#lib/shared/player.svelte.ts': { player },
    '#lib/shared/search.svelte.ts': {
      pageSearch,
      filterRank: (items, needle, fields) => items.filter((item) => fields(item).some((value) => value.toLowerCase().includes(needle.toLowerCase())))
    }
  }, `export const controller = { playFiltered, get playable() { return playbackTracks; }, get all() { return allTracks; }, get more() { return hasMore; } };`);
  try {
    assert.equal(ids(component.controller.playable), 'match-a,match-b,other');
    pageSearch.query = 'match'; flush();
    assert.equal(ids(component.controller.playable), 'match-a,match-b');
    component.controller.playFiltered();
    component.controller.playFiltered(true);
    assert.deepEqual(played, [{ ids: 'match-a,match-b', index: 0 }]);
    assert.equal(player.shuffle, false);
    assert.deepEqual(shuffled, ['match-a,match-b']);
    assert.equal(ids(component.controller.all), 'match-a,match-b,other');
    assert.equal(component.controller.more, true);
    pageSearch.query = 'missing'; flush();
    assert.equal(component.controller.playable.length, 0);
    component.controller.playFiltered();
    component.controller.playFiltered(true);
    assert.equal(played.length, 1);
    assert.equal(shuffled.length, 1);
    pageSearch.query = ''; flush();
    assert.equal(ids(component.controller.playable), 'match-a,match-b,other');
    assert.equal(component.controller.more, true);
  } finally { component.destroy(); }
});

async function loadHome(api, auth = proxy({ epoch: 0, switching: false, signedIn: true, name: 'Demo' })) {
  return load('src/routes/+page.svelte', {
    'svelte': { untrack, onMount: () => {} },
    '#lib/shared/api.ts': { api: { getCached: () => undefined, subscribe: () => () => {}, invalidate: () => {}, setCached: () => {}, ...api }, isAbort: (e) => e.name === 'AbortError' },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/shared/links.ts': { tileHref: () => null },
    '#lib/shared/play.ts': { playTile: () => {} },
    '#lib/shared/player.svelte.ts': { player: {} },
    '#lib/shared/ui.svelte.ts': { ui: { displayName: '' } },
    '#lib/shared/settings.ts': { isAndroid: true }
  }, 'export const controller = { more, retry() { attempt++; }, get view() { return view; }, get loadingMore() { return loadingMore; }, get moreError() { return moreError; } };');
}

test('home pagination preserves content after error and clears error on explicit retry', async () => {
  const initial = { tracks: [], shelves: [{ title: 'Existing', tiles: [], tracks: [] }], continuation: 'next' };
  let calls = 0;
  const component = await loadHome({ home: async () => initial, more: async () => {
    if (++calls === 1) throw new Error('offline');
    return { tracks: [], shelves: [{ title: 'Next', tiles: [], tracks: [] }], continuation: null };
  } });
  try {
    await settle();
    await component.controller.more();
    assert.equal(component.controller.moreError, true);
    assert.equal(component.controller.loadingMore, false);
    assert.equal(component.controller.view.shelves.length, 1);
    assert.equal(component.controller.view.continuation, 'next');
    await component.controller.more();
    assert.equal(component.controller.moreError, false);
    assert.equal(component.controller.view.shelves.length, 2);
    assert.equal(component.controller.view.continuation, null);
  } finally { component.destroy(); }
});

test('home pagination ignores responses from a previous account', async () => {
  const pending = deferred();
  const auth = proxy({ epoch: 0, switching: false });
  const component = await loadHome({ home: async () => ({ tracks: [], shelves: [], continuation: 'next' }), more: () => pending.promise }, auth);
  try {
    await settle();
    const old = component.controller.more();
    auth.epoch++; flush(); await settle();
    pending.resolve({ tracks: [], shelves: [{ title: 'Old account', tiles: [], tracks: [] }], continuation: null });
    await old;
    assert.equal(component.controller.view.shelves.length, 0);
    assert.equal(component.controller.loadingMore, false);
    assert.equal(component.controller.moreError, false);
  } finally { component.destroy(); }
});

test('Android home keeps root-level songs across continuation pages', async () => {
  const component = await loadHome({
    home: async () => ({ tracks: [track('first')], shelves: [], continuation: 'next' }),
    more: async () => ({ tracks: [track('next')], shelves: [], continuation: null })
  });
  try {
    await settle();
    await component.controller.more();
    assert.equal(ids(component.controller.view.tracks), 'first,next');
  } finally { component.destroy(); }
});

test('Android home pauses a repeated continuation that brings no new content', async () => {
  const component = await loadHome({
    home: async () => ({ tracks: [track('same')], shelves: [], continuation: 'stuck' }),
    more: async () => ({ tracks: [track('same')], shelves: [], continuation: 'stuck' })
  });
  try {
    await settle();
    await component.controller.more();
    assert.equal(ids(component.controller.view.tracks), 'same');
    assert.equal(component.controller.moreError, true);
    assert.equal(component.controller.loadingMore, false);
  } finally { component.destroy(); }
});

test('Android home retry bypasses an empty cached response', async () => {
  const bypasses = [];
  const component = await loadHome({ home: async (_signal, bypass) => { bypasses.push(bypass); return { tracks: [], shelves: [], continuation: null }; } });
  try {
    await settle();
    component.controller.retry(); flush(); await settle();
    assert.deepEqual(bypasses, [false, true]);
  } finally { component.destroy(); }
});

test('the search retry button works on the first request for a query', async () => {
  let calls = 0;
  const page = proxy({ url: new URL('https://test.local/search?q=term') });
  const empty = { top: null, tracks: [], albums: [], artists: [], playlists: [], podcasts: [], episodes: [] };
  const component = await load('src/routes/search/+page.svelte', {
    'svelte': { untrack },
    '$app/state': { page },
    '$app/navigation': { goto: () => {} },
    '#lib/icons/index.ts': { Disc3: {}, ListMusic: {}, Music2: {}, User: {} },
    '#lib/shared/api.ts': { api: { search: async () => { if (++calls === 1) throw new Error('offline'); return empty; } }, isAbort: () => false },
    '#lib/shared/player.svelte.ts': { player: { prefetch: () => {} } },
    '#lib/shared/links.ts': { tileHref: () => null },
    '#lib/shared/search.svelte.ts': { searchResultsCache: new Map(), recentSearches: { add: () => {}, items: [] } },
    '#lib/shared/settings.ts': { isAndroid: false },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/i18n.svelte.ts': { i18n: { locale: 'fr' } }
  }, 'export const controller = { retry() { attempt++; }, get status() { return status; } };');
  try {
    await settle();
    assert.equal(component.controller.status, 'error');
    component.controller.retry();
    flush();
    await settle();
    assert.equal(calls, 2);
    assert.equal(component.controller.status, 'ready');
  } finally { component.destroy(); }
});

async function loadDiscovery(kind, api, page = proxy({ params: { section: 'new' } })) {
  const component = await load(kind === 'explore' ? 'src/routes/explore/+page.svelte' : 'src/routes/browse/[section]/+page.svelte', {
    'svelte': { untrack },
    '$app/state': { page },
    '#lib/icons/index.ts': { ChartNoAxesColumn: {}, MicVocal: {}, Smile: {}, Sparkles: {} },
    '#lib/shared/api.ts': {
      api: { getCached: () => undefined, subscribe: () => () => {}, invalidate: () => {}, setCached: () => {}, ...api },
      isAbort: (e) => e.name === 'AbortError',
      sectionKeys: { new: 'explore.new', charts: 'explore.charts', podcasts: 'search.tab.podcasts' }
    },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/shared/mock.ts': { moods: [] },
    '#lib/shared/settings.ts': { inTauri: true, isAndroid: false }
  }, `export const controller = {
    more: loadMore, retry: ${kind === 'explore' ? 'retryExplore' : 'retryBrowse'},
    get view() { return view; }, get status() { return status; },
    get loadingMore() { return loadingMore; }, get moreError() { return moreError; }
  };`);
  return { ...component, page };
}

test('discovery continuation preserves existing songs and appends each new song once', async () => {
  for (const kind of ['browse', 'explore']) {
    const cache = new Map();
    const first = { tracks: [track('a'), track('b')], shelves: [{ title: 'First', tracks: null, tiles: [] }], continuation: 'next' };
    const component = await loadDiscovery(kind, {
      browse: async () => first,
      more: async () => ({ tracks: [track('b'), track('c'), track('c')], shelves: [{ title: 'Next', tracks: null, tiles: [] }], continuation: null }),
      setCached: (key, view) => cache.set(key, view)
    });
    try {
      await settle();
      await component.controller.more();
      const view = component.controller.view;
      assert.equal(Array.from(view.tracks, (item) => item.id).join(','), 'a,b,c', kind);
      assert.equal(Array.from(view.shelves, (shelf) => shelf.title).join(','), 'First,Next', kind);
      assert.equal(view.continuation, null, kind);
      assert.equal(component.controller.moreError, false, kind);
      assert.equal(component.controller.loadingMore, false, kind);
      assert.equal(cache.get(`browse:${kind === 'explore' ? 'explore' : 'new'}`), view, kind);
    } finally { component.destroy(); }
  }
});

test('discovery reports repeated continuation tokens without losing current content', async () => {
  for (const kind of ['browse', 'explore']) {
    const component = await loadDiscovery(kind, {
      browse: async () => ({ tracks: [track('existing')], shelves: [], continuation: 'stuck' }),
      // A server can repeat a token even while returning more content. Automatic loading must still pause.
      more: async () => ({ tracks: [track('existing'), track('extra')], shelves: [{ title: 'More', tracks: null, tiles: [] }], continuation: 'stuck' })
    });
    try {
      await settle();
      await component.controller.more();
      assert.equal(Array.from(component.controller.view.tracks, (item) => item.id).join(','), 'existing,extra', kind);
      assert.equal(component.controller.view.shelves.length, 1, kind);
      assert.equal(component.controller.moreError, true, kind);
      assert.equal(component.controller.loadingMore, false, kind);
    } finally { component.destroy(); }
  }
});

test('leaving discovery cancels pagination and ignores its late response', async () => {
  for (const kind of ['browse', 'explore']) {
    const pending = deferred();
    const cacheWrites = [];
    let paginationSignal;
    let destroyed = false;
    const component = await loadDiscovery(kind, {
      browse: async (section) => ({ tracks: [track(section)], shelves: [], continuation: section === 'charts' ? null : 'next' }),
      more: (_token, signal) => { paginationSignal = signal; return pending.promise; },
      setCached: (key, view) => cacheWrites.push({ key, view })
    });
    try {
      await settle();
      const request = component.controller.more();
      if (kind === 'browse') {
        component.page.params.section = 'charts';
        flush();
        await settle();
      } else {
        component.destroy();
        destroyed = true;
      }
      assert.equal(paginationSignal.aborted, true, kind);
      pending.resolve({ tracks: [track('late')], shelves: [], continuation: null });
      await request;
      assert.equal(ids(component.controller.view.tracks), kind === 'browse' ? 'charts' : 'explore', kind);
      assert.equal(component.controller.loadingMore, false, kind);
      assert.equal(component.controller.moreError, false, kind);
      assert.equal(cacheWrites.length, 0, kind);
    } finally { if (!destroyed) component.destroy(); }
  }
});

test('discovery retry after an error invalidates a stale cached response', async () => {
  for (const kind of ['browse', 'explore']) {
    const cache = new Map();
    const invalidations = [];
    const key = `browse:${kind === 'explore' ? 'explore' : 'new'}`;
    let calls = 0;
    const component = await loadDiscovery(kind, {
      getCached: (cacheKey) => cache.get(cacheKey),
      invalidate: (cacheKey) => { invalidations.push(cacheKey); cache.delete(cacheKey); },
      browse: async () => {
        if (++calls === 1) throw new Error('offline');
        return cache.get(key) ?? { tracks: [track('fresh')], shelves: [], continuation: null };
      }
    });
    try {
      await settle();
      assert.equal(component.controller.status, 'error', kind);
      // A stale background cache entry must not replace the explicit retry with an empty success.
      cache.set(key, { tracks: [], shelves: [], continuation: null });
      component.controller.retry();
      flush();
      await settle();
      assert.deepEqual(invalidations, [key], kind);
      assert.equal(calls, 2, kind);
      assert.equal(component.controller.status, 'ready', kind);
      assert.equal(ids(component.controller.view.tracks), 'fresh', kind);
    } finally { component.destroy(); }
  }
});

for (const turnShuffleOff of [false, true]) test(`changing shuffle during playlist pagination still extends the active queue (off=${turnShuffleOff})`, async () => {
  const full = deferred();
  const { player, shuffle } = await loadPlayer();
  const first = [track('a'), track('b')];
  const pageView = { id: 'PLtest', kind: 'playlist', tracks: first, shelves: [], continuation: 'next', addedOrder: 'newest-first' };
  const loader = proxy({ view: pageView, loadingMore: false, load: () => () => {} });
  const component = await load('src/routes/playlist/[id]/+page.svelte', {
    'svelte': { untrack, onMount: () => {} },
    '$app/state': { page: proxy({ params: { id: 'PLtest' } }) },
    '#lib/shared/api.ts': { api: { playlistTracks: () => full.promise, setCached: () => {} } },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/shared/membership.svelte.ts': { playlistKey: (id) => id, membership: { last: null, reconcile: (_id, tracks) => tracks, seed: () => {} } },
    '#lib/shared/library.svelte.ts': { library: { setServerCover: () => {} } },
    '#lib/shared/settings.ts': { isAndroid: false },
    '#lib/shared/page.svelte.ts': { PageLoader: class { constructor() { return loader; } } },
    '#lib/shared/player.svelte.ts': { player, shuffle },
    '#lib/shared/search.svelte.ts': { filterRank: (tracks) => tracks, pageSearch: { query: '', use: () => () => {} } }
  }, 'export const controller = { play: handlePlay };');
  try {
    component.controller.play();
    flush();
    if (turnShuffleOff) {
      player.jump(1);
      flush();
    }
    player.toggleShuffle();
    flush();
    if (turnShuffleOff) {
      player.toggleShuffle();
      flush();
    }
    full.resolve([...first, track('c'), track('d')]);
    await settle();
    flush();
    assert.equal(ids(player.queue), 'a,b,c,d');
    assert.equal(player.shuffle, !turnShuffleOff);
    assert.equal(player.current.id, turnShuffleOff ? 'b' : 'a');
  } finally { component.destroy(); }
});

test('Last.fm queues transient scrobble failures, flushes on recovery, and clears on disconnect', async () => {
  const md5Mod = await load('src/lib/shared/md5.ts');
  let mode = 'network_fail';
  const posted = [];
  const lfmMod = await load('src/lib/shared/lastfm.svelte.ts', {
    '#lib/shared/md5.ts': md5Mod,
    '#lib/shared/player.svelte.ts': { player: { current: null, playing: false, buffering: false, elapsed: 0, length: 0 } },
    '#lib/shared/settings.ts': { inTauri: true, settings: { save: async () => {} } },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } },
    '#lib/shared/i18n.svelte.ts': { t: (k) => k },
    '@tauri-apps/api/core': {
      invoke: async (_cmd, { params }) => {
        posted.push(params);
        if (mode === 'network_fail') throw new Error('Last.fm network error: timeout');
        if (mode === 'auth_fail') return JSON.stringify({ error: 9, message: 'Invalid session key' });
        return JSON.stringify({ scrobbles: { '@attr': { accepted: 1 } } });
      }
    }
  });
    const { lastfm } = lfmMod;
    lastfm.connectWithSession('alice', 'sk123', 'key123', 'sec123');
    await lastfm.scrobble({ title: 'Track 1', artist: 'Artist', duration: 200 }, 1700000000);
    assert.equal(lastfm.pendingCount, 1);

    // Flush succeeds when network recovers
    mode = 'ok';
    await lastfm.flushPendingScrobbles();
    assert.equal(lastfm.pendingCount, 0);
    assert.equal(posted.length, 2);

    // Non-transient API rejection (invalid session key) is NOT queued
    mode = 'auth_fail';
    await lastfm.scrobble({ title: 'Track 2', artist: 'Artist', duration: 180 }, 1700000300);
    assert.equal(lastfm.pendingCount, 0);

    // Transient failure queued then cleared on disconnect
    mode = 'network_fail';
    await lastfm.scrobble({ title: 'Track 3', artist: 'Artist', duration: Infinity }, 1700000600);
    assert.equal(lastfm.pendingCount, 1);
    assert.equal(posted.at(-1).duration, undefined);
    lastfm.disconnect();
    assert.equal(lastfm.pendingCount, 0);
});

test('Last.fm ignores late scrobble failures after disconnect and removes flushed entries by identity at capacity', async () => {
  const md5Mod = await load('src/lib/shared/md5.ts');
  const inflight = deferred();
  let failMode = true;
  let holdFirstFlush = false;
  const succeeded = [];
  const lfmMod = await load('src/lib/shared/lastfm.svelte.ts', {
    '#lib/shared/md5.ts': md5Mod,
    '#lib/shared/player.svelte.ts': { player: { current: null, playing: false, buffering: false, elapsed: 0, length: 0 } },
    '#lib/shared/settings.ts': { inTauri: true, settings: { save: async () => {} } },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } },
    '#lib/shared/i18n.svelte.ts': { t: (k) => k },
    '@tauri-apps/api/core': {
      invoke: async (_cmd, { params }) => {
        if (holdFirstFlush && params.track === 'Queued 0') {
          holdFirstFlush = false;
          await inflight.promise;
          succeeded.push(params.track);
          return JSON.stringify({ scrobbles: { '@attr': { accepted: 1 } } });
        }
        if (failMode) throw new Error('Last.fm network error: timeout');
        succeeded.push(params.track);
        return JSON.stringify({ scrobbles: { '@attr': { accepted: 1 } } });
      }
    }
  });
  const { lastfm } = lfmMod;
  lastfm.connectWithSession('alice', 'sk123', 'key123', 'sec123');

  // Disconnect while a scrobble call is in-flight -> transient catch must NOT re-queue
  holdFirstFlush = true;
  const inFlightScrobble = lastfm.scrobble({ title: 'Queued 0', artist: 'Artist' }, 1700000000);
  await settle();
  lastfm.disconnect();
  failMode = true;
  inflight.reject(new Error('Last.fm network error: aborted'));
  await inFlightScrobble;
  assert.equal(lastfm.pendingCount, 0);

  // Fill queue to capacity (50) and race a capacity-evicting scrobble during flushPendingScrobbles
  const raceGate = deferred();
  let gateCap0 = false;
  let allowOverflow = false;
  const lfmRace = await load('src/lib/shared/lastfm.svelte.ts', {
    '#lib/shared/md5.ts': md5Mod,
    '#lib/shared/player.svelte.ts': { player: { current: null, playing: false, buffering: false, elapsed: 0, length: 0 } },
    '#lib/shared/settings.ts': { inTauri: true, settings: { save: async () => {} } },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } },
    '#lib/shared/i18n.svelte.ts': { t: (k) => k },
    '@tauri-apps/api/core': {
      invoke: async (_cmd, { params }) => {
        if (gateCap0 && params.track === 'Cap 0') {
          gateCap0 = false;
          await raceGate.promise;
          succeeded.push(params.track);
          return JSON.stringify({ scrobbles: { '@attr': { accepted: 1 } } });
        }
        if (params.track === 'Overflow 50') {
          if (!allowOverflow) throw new Error('Last.fm network error: transient');
          succeeded.push(params.track);
          return JSON.stringify({ scrobbles: { '@attr': { accepted: 1 } } });
        }
        if (gateCap0 === false && !failMode && params.track.startsWith('Cap ')) {
          succeeded.push(params.track);
          return JSON.stringify({ scrobbles: { '@attr': { accepted: 1 } } });
        }
        throw new Error('Last.fm network error: transient');
      }
    }
  });
  succeeded.length = 0;
  lfmRace.lastfm.connectWithSession('alice', 'sk123', 'key123', 'sec123');
  for (let i = 0; i < 50; i++) {
    await lfmRace.lastfm.scrobble({ title: `Cap ${i}`, artist: 'Artist' }, 1700000100 + i);
  }
  assert.equal(lfmRace.lastfm.pendingCount, 50);

  failMode = false;
  gateCap0 = true;
  const flushing = lfmRace.lastfm.flushPendingScrobbles();
  await settle();
  // Concurrent scrobble fails at capacity (shifts Cap 0 out of index 0 before Cap 0's flush resolves)
  await lfmRace.lastfm.scrobble({ title: 'Overflow 50', artist: 'Artist' }, 1700000200);
  raceGate.resolve();
  await flushing;
  assert.equal(lfmRace.lastfm.pendingCount, 1, 'Overflow 50 remains pending while all surviving Cap 1..49 flushed');
  assert.ok(succeeded.includes('Cap 1'), 'Cap 1 must NOT be shifted/dropped when Cap 0 was evicted during flush');
  assert.ok(succeeded.includes('Cap 49'));

  allowOverflow = true;
  await lfmRace.lastfm.flushPendingScrobbles();
  assert.equal(lfmRace.lastfm.pendingCount, 0);
  assert.ok(succeeded.includes('Overflow 50'));
});

test('player advances on ended even when loaded was missed if track played, and advances on near-EOF error', async () => {
  const calls = [];
  const listeners = new Map();
  const { player } = await loadPlayer(async (command, args) => {
    calls.push({ command, args });
  }, { isAndroid: true, listeners });
  await player.listen();
  const emit = (name, payload) => {
    for (const cb of listeners.get(name) ?? []) cb({ payload });
  };

  player.play([track('t1'), track('t2'), track('t3')]);
  await settle();
  assert.equal(player.loading, true);

  // An id-less ended while loading must still be ignored.
  emit('seaow://playback', { type: 'ended' });
  await settle();
  assert.equal(player.index, 0);

  // Once position > 0 arrives for the active track, currentPlayed is true even if loaded was delayed/missed.
  emit('seaow://playback', { type: 'position', id: 't1', position: 4.5, duration: 120 });
  emit('seaow://playback', { type: 'ended', id: 't1' });
  await settle();
  assert.equal(player.index, 1);
  assert.equal(player.current.id, 't2');

  // Near-EOF error (>= length - 2.5 when length > 10) advances via next(true) instead of retrying begin(elapsed).
  emit('seaow://playback', { type: 'loaded', id: 't2' });
  emit('seaow://playback', { type: 'position', id: 't2', position: 118.2, duration: 120 });
  const loadsBeforeError = calls.filter((c) => c.command === 'player_load').length;
  emit('seaow://playback', { type: 'error', id: 't2', message: 'stream_truncated' });
  await settle();
  assert.equal(player.index, 2);
  assert.equal(player.current.id, 't3');
  const t3Loads = calls.filter((c) => c.command === 'player_load').slice(loadsBeforeError);
  assert.equal(t3Loads.length, 1);
  assert.equal(t3Loads[0].args.id, 't3');
});

test('player resumePlayback wakes paused audio even when playing drifted true, and refused stops engine', async () => {
  const calls = [];
  const { player } = await loadPlayer(async (command, args) => {
    calls.push({ command, args });
    if (command === 'player_load' && args.id === 'gate') {
      throw new Error('signin_required');
    }
  }, { isAndroid: true });

  player.play([track('a')]);
  await settle();
  player.loading = false;
  // Simulate stale player.playing === true while AudioFocus / BT glitched <audio>.
  assert.equal(player.playing, true);
  player.resumePlayback();
  await settle();
  assert.ok(calls.some((c) => c.command === 'player_pause' && c.args.paused === false));

  // Refused playback must call player_stop so Android transitionPending/locks are never leaked.
  calls.length = 0;
  player.play([track('gate')]);
  await settle();
  assert.equal(player.playing, false);
  assert.ok(calls.some((c) => c.command === 'player_stop'));
});

test('Android media sync registers MediaSession handlers, suppresses metadata, wakes resumePlayback, and dedupes within 300ms', async () => {
  let now = 1000;
  const mediaUpdates = [];
  const activeFlags = [];
  const handlers = new Map();
  let metadataWrites = 0;
  let positionCalls = 0;
  let playbackStateValue = 'none';
  const playerMock = proxy({
    current: track('m1'),
    playing: true,
    loading: false,
    buffering: false,
    elapsed: 12,
    length: 180,
    epoch: 0,
    resumeCalls: 0,
    toggleCalls: 0,
    nextCalls: 0,
    prevCalls: 0,
    seekCalls: [],
    resumePlayback() { this.resumeCalls++; },
    toggle() { this.toggleCalls++; this.playing = !this.playing; },
    next() { this.nextCalls++; },
    prev() { this.prevCalls++; },
    seek(s) { this.seekCalls.push(s); }
  });
  const win = {
    __SEAOW_ANDROID__: {
      updateMedia: (json) => mediaUpdates.push(JSON.parse(json)),
      setPlaybackActive: (active) => activeFlags.push(active)
    }
  };
  const nav = {
    mediaSession: {
      get playbackState() { return playbackStateValue; },
      set playbackState(v) { playbackStateValue = v; },
      set metadata(_v) { metadataWrites++; },
      setPositionState() { positionCalls++; },
      setActionHandler(action, fn) { handlers.set(action, fn); }
    }
  };
  const mod = await load('src/lib/shared/media.svelte.ts', {
    'svelte': { untrack },
    '#lib/shared/catalog.ts': { coverSrc: (c) => c ?? null },
    '#lib/shared/offline.svelte.ts': { offline: { getTrack: () => null } },
    '#lib/shared/player.svelte.ts': { player: playerMock },
    '#lib/shared/settings.ts': { inTauri: true, isAndroid: true }
  }, '', {
    window: win,
    navigator: nav,
    performance: { now: () => now }
  });
  const stop = mod.startMediaSync();
  try {
    flush();
    assert.equal(metadataWrites, 0, 'Android must suppress ms.metadata');
    assert.equal(positionCalls, 0, 'Android must suppress ms.setPositionState');
    assert.equal(playbackStateValue, 'playing');
    assert.equal(mediaUpdates.at(-1).title, 'm1');
    for (const action of ['play', 'pause', 'previoustrack', 'nexttrack', 'seekto', 'stop']) {
      assert.equal(typeof handlers.get(action), 'function', `handler ${action} must be registered on Android`);
    }

    // Play wakes player.resumePlayback() even if player.playing drifted true, and dedupes MediaSession within 300ms.
    win.__SEAOW_MEDIA_ACTION__('play');
    now += 50;
    handlers.get('play')();
    assert.equal(playerMock.resumeCalls, 1);

    // Next / previous dedupe across __SEAOW_MEDIA_ACTION__ and navigator.mediaSession within 300ms.
    win.__SEAOW_MEDIA_ACTION__('next');
    now += 100;
    handlers.get('nexttrack')();
    assert.equal(playerMock.nextCalls, 1);
    now += 350;
    handlers.get('nexttrack')();
    assert.equal(playerMock.nextCalls, 2);

    win.__SEAOW_MEDIA_ACTION__('previous');
    now += 80;
    handlers.get('previoustrack')();
    assert.equal(playerMock.prevCalls, 1);

    // Different actions within 300ms are NOT suppressed, and pause/toggle dedupe per action.
    handlers.get('pause')();
    now += 40;
    win.__SEAOW_MEDIA_ACTION__('pause');
    assert.equal(playerMock.toggleCalls, 1);

    now += 350;
    win.__SEAOW_MEDIA_ACTION__('toggle');
    now += 40;
    win.__SEAOW_MEDIA_ACTION__('toggle');
    assert.equal(playerMock.toggleCalls, 2);

    // If player.current is null on play, immediately clear playbackActive.
    now += 350;
    playerMock.current = null;
    handlers.get('play')();
    assert.deepEqual(activeFlags, [false]);
  } finally {
    stop();
  }
});

test('Desktop presence and tray sync are completely gated off on Android', async () => {
  const invoked = [];
  const mocks = {
    '#lib/shared/catalog.ts': { coverSrc: () => null },
    '#lib/desktop/discord.ts': { cardDefaults: {}, readCard: (v) => v ?? {} },
    '#lib/desktop/channel.svelte.ts': { channel: { name: 'Seaow' } },
    '#lib/shared/i18n.svelte.ts': { t: (k) => k },
    '#lib/shared/player.svelte.ts': { player: { current: track('x'), playing: true, elapsed: 1, length: 10, epoch: 0 } },
    '#lib/shared/settings.ts': { inTauri: true, isAndroid: true, settings: { save: async () => {} } },
    '#lib/shared/events.ts': { listen: async () => { invoked.push('listen'); return () => {}; } },
    '@tauri-apps/api/core': { invoke: async (cmd) => { invoked.push(cmd); } }
  };
  const { startPresenceSync } = await load('src/lib/desktop/presence.svelte.ts', mocks);
  const { startTraySync } = await load('src/lib/desktop/tray.svelte.ts', mocks);
  const stopPresence = startPresenceSync();
  const stopTray = startTraySync();
  flush();
  await settle();
  stopPresence();
  stopTray();
  assert.deepEqual(invoked, []);
});
