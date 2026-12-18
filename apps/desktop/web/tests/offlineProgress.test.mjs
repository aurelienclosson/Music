// Run the real Svelte store against controlled IPC snapshots and its real event listener.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { afterEach, test } from 'node:test';
import vm from 'node:vm';
import { compileModule } from 'svelte/compiler';
import { flush, proxy } from 'svelte/internal/client';
import ts from 'typescript';

const settle = () => new Promise(resolve => setImmediate(resolve));
const deferred = () => { let resolve, reject; const promise = new Promise((ok, fail) => { resolve = ok; reject = fail; }); return { promise, resolve, reject }; };
const track = id => ({ id, kind: 'track', title: id, artist: 'Artist', album: '', duration: 180 });
const stored = id => ({ entry: track(id), sizeBytes: 100, downloadedAt: 1, hasLyrics: false });
const collection = (id, trackIds, transferTrackIds) => ({ id, kind: 'playlist', title: id, subtitle: '', artist: '', description: '', trackIds, ...(transferTrackIds === undefined ? {} : { transferTrackIds }), downloadedCount: 0, totalCount: trackIds.length, downloadedAt: 1 });
const snapshot = (values = {}) => ({ tracks: [], collections: [], queue: [], progress: {}, totalBytes: 0, ...values });
const source = await readFile(new URL('../src/lib/shared/offline.svelte.ts', import.meta.url), 'utf8');
const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
const code = compileModule(plain, { filename: 'offline.svelte.ts', generate: 'client' }).js.code;
const syncCode = ts.transpileModule(await readFile(new URL('../src/lib/shared/offlineSync.ts', import.meta.url), 'utf8'), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
const stores = new Set();
afterEach(() => { for (const store of stores) store.destroy(); stores.clear(); });

async function harness(initial = snapshot(), invokeOther = async () => undefined, readState, listenReady) {
  let listener;
  let unlistens = 0;
  let revision = 0;
  let currentSnapshot = initial;
  const calls = [];
  const auth = proxy({ gate: null, epoch: 0 });
  const context = vm.createContext({ console, window: {} });
  const syncModule = new vm.SourceTextModule(syncCode, { context });
  await syncModule.link(() => { throw new Error('The pure sync helper must not import services'); });
  await syncModule.evaluate();
  const mocks = {
    '@tauri-apps/api/core': { invoke: (command, args) => {
      calls.push({ command, args });
      if (command !== 'offline_state') return invokeOther(command, args);
      // The native snapshot gets its stamp when captured, not when IPC settles.
      const capturedRevision = ++revision;
      return Promise.resolve(readState ? readState() : currentSnapshot).then(state => ({ generation: 0, revision: capturedRevision, ...state }));
    } },
    '#lib/shared/events.ts': { listen: async (_name, callback) => { listener = callback; if (listenReady) await listenReady; return () => { unlistens++; }; } },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/catalog.ts': { toTrack: entry => ({ ...entry, hue: 0 }), hueOf: () => 0 },
    '#lib/shared/i18n.svelte.ts': { i18n: { locale: 'fr' }, t: key => key },
    '#lib/shared/settings.ts': { inTauri: true },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } }
  };
  const boundaries = new Map();
  const module = new vm.SourceTextModule(code, { context });
  await module.link(async name => {
    if (name === '#lib/shared/offlineSync.ts') return syncModule;
    if (boundaries.has(name)) return boundaries.get(name);
    const values = mocks[name] ?? (name === 'svelte' || name.startsWith('svelte/') ? await import(name) : null);
    assert.ok(values, `Unexpected boundary ${name}`);
    const boundary = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context, identifier: name });
    boundaries.set(name, boundary);
    return boundary;
  });
  await module.evaluate();
  const offline = module.namespace.offline;
  stores.add(offline);
  const stop = offline.init();
  flush();
  await settle();
  return { offline, calls, auth, stop, get unlistens() { return unlistens; }, state: state => { currentSnapshot = state; listener({ payload: { type: 'state', state: { generation: 0, revision: ++revision, ...state } } }); }, progress: (id, percent) => listener({ payload: { type: 'progress', generation: 0, revision: ++revision, id, percent } }) };
}

test('queued tracks, partial bytes, 100-percent events and confirmed files have distinct states', async () => {
  const col = collection('list', ['a', 'b'], ['a', 'b']);
  const h = await harness(snapshot({ collections: [col], queue: ['a', 'b'] }));
  assert.deepEqual({ ...h.offline.trackDownloadState('a') }, { state: 'queued', percent: 0 });
  assert.equal(h.offline.getCollectionProgress('list').percent, 0);
  h.progress('a', 50);
  assert.deepEqual({ ...h.offline.trackDownloadState('a') }, { state: 'downloading', percent: 50 });
  assert.equal(h.offline.getCollectionProgress('list').percent, 25);
  h.progress('a', 100); h.progress('b', 100);
  const finishing = h.offline.getCollectionProgress('list');
  assert.equal(finishing.percent, 99);
  assert.equal(finishing.downloadedCount, 0);
  assert.equal(finishing.downloaded, false);
  assert.equal(h.offline.trackDownloadState('a').state, 'downloading');
  h.state(snapshot({ collections: [col], tracks: ['a', 'b'].map(stored), queue: ['a', 'b'], progress: { a: 100, b: 100 } }));
  const done = h.offline.getCollectionProgress('list');
  assert.equal(done.state, 'downloaded', 'confirmed files win over stale queue entries');
  assert.equal(done.downloadedCount, 2);
  assert.equal(done.transferDownloadedCount, 2);
  assert.equal(done.percent, 100);
  assert.deepEqual({ ...h.offline.trackDownloadState('a') }, { state: 'downloaded', percent: 100 });
});

test('new playlists reuse global files but are checked only after registration, including shared queued tracks', async () => {
  const a = collection('A', ['a', 'b']);
  const h = await harness(snapshot({ tracks: ['a', 'b'].map(stored), collections: [a] }));
  const fallback = [track('a'), track('a'), track('b'), track('b'), track('')];
  const before = h.offline.getCollectionProgress('B', fallback);
  assert.equal(before.state, 'none');
  assert.equal(before.registered, false);
  assert.equal(before.downloadedCount, 2);
  assert.equal(before.totalCount, 2);
  await h.offline.toggleCollection({ kind: 'playlist', id: 'VLB', tracks: fallback });
  assert.equal(h.calls.at(-1).command, 'offline_download_collection', 'all cached tracks still need the new playlist metadata registered');
  h.state(snapshot({ tracks: ['a', 'b'].map(stored), collections: [a, collection('B', ['a', 'a', 'b', 'b'], [])] }));
  assert.equal(h.offline.getCollectionProgress('VLB').state, 'downloaded');
  assert.equal(h.offline.getCollectionProgress('B').transferTotalCount, 0);
  await h.offline.removeCollection('B');
  h.state(snapshot({ tracks: ['a', 'b'].map(stored), collections: [a] }));
  assert.equal(h.offline.getCollectionProgress('B', fallback).state, 'none');
  assert.equal(h.offline.trackDownloadState('a').state, 'downloaded', 'removing B keeps files referenced by A');

  h.state(snapshot({ tracks: [stored('a')], collections: [a], queue: ['b'], progress: { b: 40 } }));
  assert.equal(h.offline.getCollectionProgress('C', fallback).state, 'none');
  await h.offline.toggleCollection({ kind: 'playlist', id: 'C', tracks: fallback });
  assert.equal(h.calls.at(-1).command, 'offline_download_collection', 'a queue owned by another playlist is joined instead of cancelled');
});

test('30 reused tracks leave a stable 50-track job as files finish through either playlist', async () => {
  const ids = Array.from({ length: 80 }, (_value, index) => `song-${index}`);
  const original = ids.slice(0, 30);
  const h = await harness(snapshot({ tracks: original.map(stored), collections: [collection('A', original)] }));
  await h.offline.downloadCollection({ kind: 'playlist', id: 'B', tracks: ids.map(track) });
  const b = collection('B', [...ids, ids[0], ids[30]], ids.slice(30));
  const state = (count, progress = {}) => snapshot({ tracks: ids.slice(0, count).map(stored), collections: [collection('A', ids.slice(0, count)), b], queue: ids.slice(count), progress });
  h.state(state(30));
  let value = h.offline.getCollectionProgress('B');
  assert.equal(value.reusedCount, 30);
  assert.equal(value.transferTotalCount, 50);
  assert.equal(value.transferDownloadedCount, 0);
  assert.equal(value.percent, 0);
  h.progress(ids[30], 50);
  assert.equal(h.offline.getCollectionProgress('B').percent, 1);
  h.state(state(31));
  value = h.offline.getCollectionProgress('B');
  assert.equal(value.downloadedCount, 31);
  assert.equal(value.transferDownloadedCount, 1);
  assert.equal(value.transferTotalCount, 50);
  h.state(state(32));
  value = h.offline.getCollectionProgress('B');
  assert.equal(value.reusedCount, 30, 'shared completions do not move the baseline');
  assert.equal(value.transferDownloadedCount, 2);
  assert.equal(value.percent, 4);
  h.state(state(80));
  value = h.offline.getCollectionProgress('B');
  assert.equal(value.transferDownloadedCount, 50);
  assert.equal(value.transferTotalCount, 50);
  assert.equal(value.percent, 100);
});

test('cancellation clears its job and retry captures the current global cache once', async () => {
  const col = collection('list', ['a', 'b', 'c'], ['b', 'c']);
  const h = await harness(snapshot({ tracks: [stored('a')], collections: [col], queue: ['b', 'c'] }));
  h.progress('b', 50);
  assert.equal(h.offline.getCollectionProgress('list').transferTotalCount, 2);
  await h.offline.removeCollection('list');
  h.state(snapshot({ tracks: ['a', 'b'].map(stored) }));
  assert.equal(h.offline.getCollectionProgress('list', col.trackIds.map(track)).transferStarted, false);
  assert.equal(h.offline.trackDownloadState('c').state, 'none');
  assert.equal(h.offline.trackProgress('b'), 0);
  await h.offline.downloadCollection({ kind: 'playlist', id: 'list', tracks: col.trackIds.map(track) });
  h.state(snapshot({ tracks: ['a', 'b'].map(stored), collections: [collection('list', col.trackIds, ['c'])], queue: ['c'], progress: { c: 20 } }));
  const retry = h.offline.getCollectionProgress('list');
  assert.equal(retry.reusedCount, 2);
  assert.equal(retry.transferTotalCount, 1);
  assert.equal(retry.transferDownloadedCount, 0);
  assert.equal(retry.percent, 20);
  await h.offline.clearAll();
  h.state(snapshot());
  assert.equal(h.offline.getCollectionProgress('list').transferStarted, false);
});

test('shared completions before the new collection metadata arrives cannot shrink its transfer total', async () => {
  const h = await harness(snapshot({ tracks: [stored('a')], collections: [collection('A', ['a'])] }));
  const tracks = ['a', 'b', 'c'].map(track);
  await h.offline.downloadCollection({ kind: 'playlist', id: 'B', tracks });
  h.state(snapshot({ tracks: ['a', 'b'].map(stored), collections: [collection('A', ['a', 'b'])] }));
  assert.equal(h.offline.getCollectionProgress('B', tracks).transferStarted, true);
  h.state(snapshot({ tracks: ['a', 'b'].map(stored), collections: [collection('A', ['a', 'b']), collection('B', ['a', 'b', 'c'], ['b', 'c'])], queue: ['c'] }));
  const value = h.offline.getCollectionProgress('B');
  assert.equal(value.reusedCount, 1);
  assert.equal(value.transferDownloadedCount, 1);
  assert.equal(value.transferTotalCount, 2);
  assert.equal(value.percent, 50);
});

test('an in-flight startup refresh merges newer progress while loading its authoritative remaining-job batch', async () => {
  const pending = deferred();
  const h = await harness(pending.promise);
  h.progress('b', 60);
  pending.resolve(snapshot({ tracks: [stored('a')], collections: [collection('list', ['a', 'b'], ['b'])], queue: ['b'], progress: { b: 10 } }));
  await settle();
  const value = h.offline.getCollectionProgress('list');
  assert.equal(h.offline.trackProgress('b'), 60);
  assert.equal(value.transferTotalCount, 1);
  assert.equal(value.transferDownloadedCount, 0);
  assert.equal(value.percent, 60);
  assert.equal(h.offline.trackDownloadState('a').state, 'downloaded');
});

test('authoritative cancellation beats a late snapshot and failed commands do not leave a transfer baseline', async () => {
  const pending = deferred();
  const h = await harness(pending.promise, async () => { throw new Error('offline'); });
  h.progress('old', 55);
  h.state(snapshot());
  pending.resolve(snapshot({ collections: [collection('old-list', ['old'])], queue: ['old'], progress: { old: 20 } }));
  await settle();
  assert.equal(h.offline.trackDownloadState('old').state, 'none');
  assert.equal(h.offline.getCollectionProgress('old-list').transferStarted, false);
  await h.offline.downloadCollection({ kind: 'playlist', id: 'new', tracks: [track('new-track')] });
  assert.equal(h.offline.getCollectionProgress('new', [track('new-track')]).transferStarted, false);
});

test('invalid percentages are clamped on snapshots and events without claiming completion', async () => {
  const progress = { negative: -30, over: 150, nan: NaN, infinite: Infinity, text: '25' };
  const h = await harness(snapshot({ collections: [collection('list', Object.keys(progress))], queue: Object.keys(progress), progress }));
  for (const [id, expected] of Object.entries({ negative: 0, over: 100, nan: 0, infinite: 0, text: 0 })) {
    assert.equal(h.offline.trackProgress(id), expected);
    assert.equal(h.offline.trackDownloadState(id).state, 'downloading');
  }
  h.progress('negative', 25.5); h.progress('nan', NaN); h.progress('infinite', -Infinity);
  assert.equal(h.offline.trackProgress('negative'), 25.5);
  assert.equal(h.offline.trackProgress('nan'), 0);
  assert.equal(h.offline.trackProgress('infinite'), 0);
  assert.equal(h.offline.getCollectionProgress('list').downloadedCount, 0);
  assert.deepEqual({ ...h.offline.trackDownloadState(null) }, { state: 'none', percent: 0 });
});

test('large fallback totals are scanned once and row status never scans the collection', async () => {
  const h = await harness();
  let reads = 0;
  const fallback = Array.from({ length: 1478 }, (_value, index) => ({ get id() { reads++; return `song-${index}`; } }));
  const value = h.offline.getCollectionProgress('large', fallback);
  assert.equal(value.totalCount, 1478);
  assert.equal(reads, 1478);
  for (let index = 0; index < 1478; index++) h.offline.trackDownloadState(`song-${index}`);
  assert.equal(reads, 1478, 'per-row status performs only keyed lookups');
});

test('logout hides the pending job immediately and its late completion cannot restore the old account', async () => {
  const pending = deferred();
  const h = await harness(snapshot({ tracks: [stored('private-a')], collections: [collection('A', ['private-a'])] }), () => pending.promise);
  const tracks = ['private-a', 'b'].map(track);
  const downloading = h.offline.downloadCollection({ kind: 'playlist', id: 'B', tracks });
  assert.equal(h.offline.getCollectionProgress('B', tracks).reusedCount, 1);
  h.auth.epoch++;
  const hidden = h.offline.getCollectionProgress('B', tracks);
  assert.equal(hidden.transferStarted, false, 'getters ignore old baselines before the next state event');
  assert.equal(hidden.reusedCount, 0);
  assert.equal(h.offline.trackDownloadState('private-a').state, 'none');
  assert.equal(h.offline.getCollection('A'), null);
  h.state(snapshot());
  pending.resolve();
  await downloading;
  assert.equal(h.offline.getCollectionProgress('B', tracks).transferStarted, false);
  assert.equal(h.offline.getCollectionProgress('B', tracks).reusedCount, 0);
});

test('an old-account failure cannot restore its baseline or remove a new same-id pending job', async () => {
  const old = deferred(), current = deferred();
  let requests = 0;
  const h = await harness(snapshot({ tracks: [stored('a')] }), () => ++requests === 1 ? old.promise : current.promise);
  const tracks = ['a', 'b'].map(track);
  const first = h.offline.downloadCollection({ kind: 'playlist', id: 'B', tracks });
  h.auth.epoch++;
  const second = h.offline.downloadCollection({ kind: 'playlist', id: 'B', tracks });
  assert.equal(h.offline.getCollectionProgress('B', tracks).reusedCount, 0, 'a new baseline must not capture the old account cache');
  h.state(snapshot({ collections: [collection('B', ['a', 'b'])], queue: ['a', 'b'] }));
  old.reject(new Error('premium_required'));
  await first;
  assert.equal(h.auth.gate, null, 'an obsolete account refusal does not gate the new account');
  h.state(snapshot());
  const value = h.offline.getCollectionProgress('B', tracks);
  assert.equal(value.transferStarted, true, 'the old finally block cannot clear the new pending marker');
  assert.equal(value.reusedCount, 0);
  assert.equal(value.transferTotalCount, 2);
  current.resolve();
  await second;
});

test('a startup snapshot requested before the account changed cannot import its files or jobs', async () => {
  const pending = deferred();
  let reads = 0;
  const h = await harness(pending.promise, undefined, () => ++reads === 1 ? pending.promise : snapshot());
  h.auth.epoch++;
  flush();
  pending.resolve(snapshot({ tracks: [stored('private')], collections: [collection('old', ['private', 'pending'])], queue: ['pending'] }));
  await settle();
  assert.equal(h.offline.tracks.length, 0);
  assert.equal(h.offline.getCollectionProgress('old').transferStarted, false);
  h.state(snapshot());
  assert.equal(h.offline.isTrackDownloaded('private'), false);
});

test('late auth initialization refreshes the existing cache without a native event and disposes its watcher', async () => {
  const pending = deferred();
  let reads = 0;
  const fresh = snapshot({ tracks: [stored('existing')], collections: [collection('kept', ['existing'])] });
  const h = await harness(pending.promise, undefined, () => ++reads === 1 ? pending.promise : fresh);
  assert.equal(reads, 1, 'initial mount requests exactly one snapshot');
  h.auth.epoch++;
  flush();
  await settle();
  assert.equal(reads, 2, 'auth initialization replaces the stale initial request');
  assert.equal(h.offline.isTrackDownloaded('existing'), true);
  assert.equal(h.offline.getCollectionProgress('kept').downloaded, true);
  pending.resolve(snapshot({ tracks: [stored('obsolete')] }));
  await settle();
  assert.equal(h.offline.isTrackDownloaded('existing'), true);
  assert.equal(h.offline.isTrackDownloaded('obsolete'), false);
  h.offline.destroy();
  h.auth.epoch++;
  flush();
  await settle();
  assert.equal(reads, 2, 'destroyed watchers cannot request another snapshot');
  h.state(snapshot({ tracks: [stored('obsolete')] }));
  assert.equal(h.offline.tracks[0].track.id, 'existing', 'destroyed native subscriptions cannot replace the cache');
});

test('late listener setup is released and an old cleanup cannot stop a later initialization', async () => {
  const gate = deferred();
  const h = await harness(snapshot(), undefined, undefined, gate.promise);
  h.stop();
  gate.resolve();
  await settle();
  assert.equal(h.unlistens, 1);
  assert.equal(h.calls.length, 0, 'destroyed late setup must not issue a refresh');
  const stopCurrent = h.offline.init();
  flush();
  await settle();
  assert.equal(h.calls.length, 1);
  h.stop();
  h.auth.epoch++;
  flush();
  await settle();
  assert.equal(h.calls.length, 2, 'cleanup belongs to its own initialization generation');
  stopCurrent();
  assert.equal(h.unlistens, 2);
  h.auth.epoch++;
  flush();
  await settle();
  assert.equal(h.calls.length, 2);
});

test('collections with permanently unavailable tracks still report downloaded once all downloadable tracks finish', async () => {
  const col = collection('PL3', ['a', 'b', 'dead-yt']);
  const h = await harness(snapshot({
    collections: [col],
    tracks: ['a', 'b'].map(stored),
    unavailableTrackIds: ['dead-yt']
  }));
  assert.equal(h.offline.isUnavailable('dead-yt'), true);
  assert.equal(h.offline.isUnavailable('a'), false);
  const st = h.offline.getCollectionProgress('PL3', ['a', 'b', 'dead-yt'].map(track));
  assert.equal(st.state, 'downloaded');
  assert.equal(st.downloaded, true);
  assert.equal(st.percent, 100);
  // A still-missing downloadable track must keep state === 'none'
  const col2 = collection('PL4', ['a', 'missing', 'dead-yt']);
  h.state(snapshot({
    collections: [col, col2],
    tracks: ['a', 'b'].map(stored),
    unavailableTrackIds: ['dead-yt']
  }));
  assert.equal(h.offline.getCollectionProgress('PL4').state, 'none');
});
