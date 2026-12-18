const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const { test } = require('node:test');
const { createRequire } = require('node:module');
const repo = path.resolve(__dirname, '../../..');
const requireUi = createRequire(path.join(repo, 'apps/desktop/web/package.json'));
const ts = requireUi('typescript');
const { compile, parse } = requireUi('svelte/compiler');
const read = file => fs.readFileSync(path.join(repo, file), 'utf8');
const script = file => read(file).match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
const libraryFile = 'apps/desktop/web/src/routes/library/+page.svelte';
const albumFile = 'apps/desktop/web/src/routes/album/[id]/+page.svelte';
const playlistFile = 'apps/desktop/web/src/routes/playlist/[id]/+page.svelte';
const exploreFile = 'apps/desktop/web/src/routes/explore/+page.svelte';
const headerFile = 'apps/desktop/web/src/lib/components/shared/navigation/CollectionHeader.svelte';

function declarations(file, names) {
  const source = script(file);
  const ast = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  return ast.statements.filter(node =>
    (node.name && names.includes(node.name.getText(ast))) ||
    (ts.isVariableStatement(node) && node.declarationList.declarations.some(d => names.includes(d.name.getText(ast))))
  ).map(node => node.getText(ast)).join('\n');
}
function context(file, names, globals) {
  const ctx = vm.createContext({ AbortController, console: { warn() {} }, $derived: x => x, ...globals });
  const js = ts.transpileModule(declarations(file, names), {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None }
  }).outputText;
  vm.runInContext(js, ctx);
  return ctx;
}
function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
const a = { id: 'a', title: 'Alpha', artist: 'Artist', duration: 120 };
const b = { id: 'b', title: 'Beta', artist: 'Artist', duration: 180 };
const ids = tracks => Array.from(tracks, x => x.id);
const isAbort = error => error?.name === 'AbortError';
const membership = { reconcile: (_id, tracks) => tracks, seed() {} };

// Evaluate the real parent binding as well as the handler: this catches a filtered
// track list accidentally being passed back into the collection download action.
function headerBinding(file, name, globals) {
  const source = read(file);
  const ast = parse(source, { modern: true });
  let header;
  function visit(node) {
    if (!node || typeof node !== 'object') return;
    if (node.type === 'Component' && node.name === 'CollectionHeader') header = node;
    for (const value of Object.values(node)) {
      if (Array.isArray(value)) value.forEach(visit);
      else if (value && typeof value === 'object') visit(value);
    }
  }
  visit(ast.fragment);
  const expression = header.attributes.find(attr => attr.name === name).value.expression;
  return vm.runInNewContext(source.slice(expression.start, expression.end), globals);
}

test('Collection routes and shared mobile cards compile without warnings', () => {
  for (const file of [libraryFile, albumFile, playlistFile, exploreFile, headerFile,
    'apps/desktop/web/src/routes/artist/[id]/+page.svelte', 'apps/desktop/web/src/lib/components/shared/cards/TileCard.svelte']) {
    const result = compile(read(file), { filename: path.join(repo, file), generate: 'client' });
    assert.deepEqual(result.warnings.map(w => ({ code: w.code, message: w.message })), [], file);
  }
});

function headerContext(extra = {}) {
  const downloads = [], toasts = [], played = [];
  const ctx = context(headerFile, ['handleDownload', 'handlePlay', 'handleShuffle', 'buildMenu'], {
    isAndroid: true, id: 'album-1', title: 'Album', byline: 'Artist', description: undefined, hue: 10, cover: null,
    round: false, collectionKind: 'album', tracks: [a, b], queueTracks: [b], generation: 1,
    loadingDownload: false, loadingPlay: false, loadingShuffle: false, hasMore: false,
    playlistId: undefined, onalltracksloaded: undefined, onplay: undefined, onshuffle: undefined,
    dlProgress: { downloaded: false, downloading: false }, library: { getCover: () => null },
    offline: { toggleCollection: async opts => downloads.push(opts) }, api: {},
    toast: { show: message => toasts.push(message) }, t: key => key,
    tileMenu: tile => ({ artist: tile }), collectionMenu: collection => [{ collection, label: 'offline.download', onselect() {} }],
    player: { play: tracks => played.push(ids(tracks)), playShuffled: tracks => played.push(ids(tracks)) },
    ...extra
  });
  return { ctx, downloads, toasts, played };
}

test('Album and playlist search only filters playback, never collection downloads on either platform', async () => {
  for (const file of [albumFile, playlistFile]) {
    for (const isAndroid of [true, false]) {
      const globals = { isAndroid, v: { tracks: [a, b] }, needle: 'Beta', defaultOrdered: [a, b], playableTracks: [b] };
      const tracks = headerBinding(file, 'tracks', globals);
      const queueTracks = headerBinding(file, 'playbackTracks', globals);
      const { ctx, downloads, played } = headerContext({ isAndroid, tracks, queueTracks });
      await ctx.handlePlay();
      await ctx.handleDownload();
      assert.deepEqual(played, [['b']]);
      assert.deepEqual(ids(downloads[0].tracks), ['a', 'b']);
      assert.equal(queueTracks, globals.playableTracks);
    }
  }
});

test('No matching songs does not silently fall back to all songs on either platform', () => {
  for (const file of [albumFile, playlistFile]) {
    const globals = { isAndroid: true, v: { tracks: [a, b] }, needle: 'Missing', shown: [], orderedTracks: [], defaultOrdered: [a, b] };
    const ctx = context(file, ['playableTracks'], globals);
    assert.deepEqual(ids(vm.runInContext('playableTracks', ctx)), []);
    const desktop = context(file, ['playableTracks'], { ...globals, isAndroid: false });
    assert.deepEqual(ids(vm.runInContext('playableTracks', desktop)), []);
  }
});

test('Artist header uses the artist menu on both Android and Desktop', () => {
  for (const isAndroid of [true, false]) {
    const { ctx } = headerContext({ isAndroid, round: true, id: 'UC-artist' });
    const menu = ctx.buildMenu();
    assert.equal(menu.artist.kind, 'artist');
    assert.equal(menu.artist.id, 'UC-artist');
  }
});

test('Collection menu downloads the complete refreshed list even if it has shrunk', async () => {
  const { ctx, downloads } = headerContext({ hasMore: true, api: { playlistTracks: async () => [b] } });
  await ctx.buildMenu()[0].onselect();
  assert.deepEqual(ids(downloads[0].tracks), ['b']);
  const failed = headerContext({ hasMore: true, api: { playlistTracks: async () => { throw new Error('offline'); } } });
  await failed.ctx.buildMenu()[0].onselect();
  assert.equal(failed.downloads.length, 0);
});

test('Failed full playlist load cannot download a partial collection on either platform', async () => {
  for (const isAndroid of [true, false]) {
    const fixture = headerContext({ isAndroid, hasMore: true, api: { playlistTracks: async () => { throw new Error('offline'); } } });
    await fixture.ctx.handleDownload();
    assert.equal(fixture.downloads.length, 0);
    assert.deepEqual(fixture.toasts, ['toast.loadFailed']);
    assert.equal(fixture.ctx.loadingDownload, false);
  }
});

test('Header download stays locked until the native request resolves and drops stale responses', async () => {
  const pending = deferred();
  let calls = 0;
  const { ctx } = headerContext({ offline: { toggleCollection: () => { calls++; return pending.promise; } } });
  const first = ctx.handleDownload();
  await ctx.handleDownload();
  assert.equal(calls, 1);
  assert.equal(ctx.loadingDownload, true);
  pending.resolve();
  await first;
  assert.equal(ctx.loadingDownload, false);
  const loading = deferred();
  const fixture = headerContext({ hasMore: true, api: { playlistTracks: () => loading.promise } });
  const stale = fixture.ctx.handleDownload();
  fixture.ctx.generation++;
  fixture.ctx.id = 'another-album';
  loading.resolve([a, b]);
  await stale;
  assert.equal(fixture.downloads.length, 0);
});

test('Liked songs with a continuation request the full native collection and block double taps', async () => {
  const pending = deferred(), downloads = [];
  const ctx = context(libraryFile, ['handleLikedDownload'], {
    isAndroid: true, loadingLikedDownload: false, likedContinuation: 'next', likedTracks: [a], t: key => key,
    offline: { toggleCollection: opts => { downloads.push(opts); return pending.promise; } }
  });
  const first = ctx.handleLikedDownload();
  await ctx.handleLikedDownload();
  assert.equal(downloads.length, 1);
  assert.equal(downloads[0].tracks, undefined, 'native resolves every playlist page');
  pending.resolve();
  await first;
  ctx.isAndroid = false;
  await ctx.handleLikedDownload();
  assert.equal(downloads[1].tracks, undefined, 'Desktop must also resolve every pending playlist page');
  ctx.likedContinuation = null;
  await ctx.handleLikedDownload();
  assert.deepEqual(ids(downloads[2].tracks), ['a'], 'a known complete collection can use its loaded tracks');
});

function libraryContext(extra = {}) {
  return context(libraryFile, ['uniqueTiles', 'uniqueTracks', 'loadMoreTracks', 'loadMoreBrowse'], {
    isAndroid: true, isAbort, membership,
    playlistKey: id => id.replace(/^VL/, ''),
    likedContinuation: 'next', likedTracks: [a], likedMoreController: null,
    loadingMoreTracks: false, moreTracksError: false,
    currentSection: 'library_albums', browseData: { library_albums: { view: { tracks: [], shelves: [], continuation: 'next' }, tiles: [] } },
    browseMoreController: null, loadingMoreBrowse: false, moreBrowseError: false,
    api: { more: async () => { throw new Error('offline'); }, getCached: () => null, setCached() {} }, ...extra
  });
}

test('Library pagination exposes an error, retains content, and recovers on retry', async () => {
  const ctx = libraryContext();
  await ctx.loadMoreTracks();
  assert.equal(ctx.moreTracksError, true);
  assert.equal(ctx.loadingMoreTracks, false);
  assert.deepEqual(ids(ctx.likedTracks), ['a']);
  ctx.api.more = async () => ({ tracks: [a, b, b], shelves: [], continuation: null });
  await ctx.loadMoreTracks();
  assert.equal(ctx.moreTracksError, false);
  assert.deepEqual(ids(ctx.likedTracks), ['a', 'b']);
  assert.equal(ctx.likedContinuation, null);
  const browse = libraryContext();
  await browse.loadMoreBrowse();
  assert.equal(browse.moreBrowseError, true);
  browse.api.more = ctx.api.more;
  await browse.loadMoreBrowse();
  assert.equal(browse.moreBrowseError, false);
  assert.equal(browse.browseData.library_albums.view.continuation, null);
});

test('Library tab cancellation ignores late pages and does not display an error', async () => {
  for (const isAndroid of [true, false]) {
    const pending = deferred();
    const ctx = libraryContext({ isAndroid, api: { more: () => pending.promise, getCached: () => null, setCached() { assert.fail('stale cache write'); } } });
    const request = ctx.loadMoreTracks();
    ctx.likedMoreController.abort();
    pending.resolve({ tracks: [b], shelves: [], continuation: null });
    await request;
    assert.deepEqual(ids(ctx.likedTracks), ['a']);
    assert.equal(ctx.moreTracksError, false);
    const browsePending = deferred();
    ctx.api.more = () => browsePending.promise;
    const browse = ctx.loadMoreBrowse();
    ctx.browseMoreController.abort();
    browsePending.resolve({ tracks: [b], shelves: [], continuation: null });
    await browse;
    assert.deepEqual(ids(ctx.browseData.library_albums.view.tracks), []);
    assert.equal(ctx.browseData.library_albums.view.continuation, 'next');
    assert.equal(ctx.moreBrowseError, false);
  }
});

function playlistContext(extra = {}) {
  const view = { id: 'PL1', tracks: [a], continuation: 'next' };
  return context(playlistFile, ['ensureAllLoaded'], {
    isAndroid: true, id: 'PL1', v: view, playlistKey: id => id, membership, auth: { epoch: 0 },
    loadingAll: false, allTracksError: false, allTracksInFlight: null,
    loader: { view, loadingMore: false, more: async () => {} },
    api: { playlistTracks: async () => { throw new Error('offline'); }, setCached() {} }, ...extra
  });
}

test('Playlist failure pauses automatic pagination; explicit fallback can recover', async () => {
  const ctx = playlistContext();
  await ctx.ensureAllLoaded();
  assert.equal(ctx.allTracksError, true);
  assert.equal(ctx.loadingAll, false);
  await ctx.ensureAllLoaded(true);
  assert.equal(ctx.allTracksError, true, 'failed fallback must not restart an automatic loop');
  ctx.loader.more = async () => { ctx.loader.view = { ...ctx.loader.view, tracks: [a, b], continuation: null }; };
  assert.deepEqual(ids(await ctx.ensureAllLoaded(true)), ['a', 'b']);
  assert.equal(ctx.allTracksError, false);
});

test('Playlist full loading remains single-flight and ignores cancelled navigation', async () => {
  const pending = deferred();
  let calls = 0;
  const ctx = playlistContext({ api: { playlistTracks: () => { calls++; return pending.promise; }, setCached() { assert.fail('stale cache write'); } } });
  const first = ctx.ensureAllLoaded();
  const second = ctx.ensureAllLoaded();
  assert.equal(calls, 1);
  ctx.allTracksInFlight.controller.abort();
  ctx.id = 'PL2';
  pending.resolve([a, b]);
  await Promise.all([first, second]);
  assert.deepEqual(ids(ctx.loader.view.tracks), ['a']);
  assert.equal(ctx.allTracksError, false);
});

function exploreContext(extra = {}) {
  return context(exploreFile, ['loadMore', 'retryExplore'], {
    isAndroid: true, isAbort, view: { tracks: [a], shelves: [], continuation: 'next' },
    loadingMore: false, moreError: false, moreController: null, status: 'ready', attempt: 0,
    api: { more: async () => { throw new Error('offline'); }, setCached() {}, invalidate() {} }, ...extra
  });
}

test('Explore pagination retains old discoveries through errors then appends distinct tracks', async () => {
  const ctx = exploreContext();
  await ctx.loadMore();
  assert.equal(ctx.moreError, true);
  assert.deepEqual(ids(ctx.view.tracks), ['a']);
  ctx.api.more = async () => ({ tracks: [a, b, b], shelves: [{ title: 'New', tiles: [], tracks: [b] }], continuation: null });
  await ctx.loadMore();
  assert.equal(ctx.moreError, false);
  assert.deepEqual(ids(ctx.view.tracks), ['a', 'b']);
  assert.equal(ctx.view.shelves.length, 1);
});

test('Explore ignores a stale continuation and stops an empty repeated token', async () => {
  const pending = deferred();
  const ctx = exploreContext({ api: { more: () => pending.promise, setCached() { assert.fail('stale cache write'); } } });
  const request = ctx.loadMore();
  ctx.view = { tracks: [b], shelves: [], continuation: 'new' };
  pending.resolve({ tracks: [a], shelves: [], continuation: null });
  await request;
  assert.deepEqual(ids(ctx.view.tracks), ['b']);
  assert.equal(ctx.moreError, false);
  const unchanged = exploreContext({ api: { more: async () => ({ tracks: [], shelves: [], continuation: 'next' }), setCached() {} } });
  await unchanged.loadMore();
  assert.equal(unchanged.moreError, true);
});

test('Explore empty retry invalidates only its cache and starts a fresh request on both platforms', () => {
  const invalidated = [];
  const ctx = exploreContext({ api: { invalidate: key => invalidated.push(key) } });
  ctx.retryExplore();
  assert.deepEqual(invalidated, ['browse:explore']);
  assert.equal(ctx.view, null);
  assert.equal(ctx.status, 'loading');
  assert.equal(ctx.attempt, 1);
  const desktopInvalidated = [];
  const desktop = exploreContext({ isAndroid: false, api: { invalidate(key) { desktopInvalidated.push(key); } } });
  desktop.retryExplore();
  assert.deepEqual(desktopInvalidated, ['browse:explore']);
  assert.equal(desktop.view, null);
  assert.equal(desktop.status, 'loading');
  assert.equal(desktop.attempt, 1);
});
