const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');
const { test } = require('node:test');

// These tests exercise the public store contract with real transpiled source.
// IPC, Svelte reactivity and presentation helpers are replaced, not the store.
const repo = path.resolve(__dirname, '../../..');
const ts = createRequire(path.join(repo, 'apps/desktop/web/package.json'))('typescript');
const compiled = ts.transpileModule(fs.readFileSync(path.join(repo, 'apps/desktop/web/src/lib/shared/offline.svelte.ts'), 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;
const flush = () => new Promise(resolve => setImmediate(resolve));
const plain = value => JSON.parse(JSON.stringify(value));
const syncCompiled = ts.transpileModule(fs.readFileSync(path.join(repo, 'apps/desktop/web/src/lib/shared/offlineSync.ts'), 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;

function snapshot(generation, revision, overrides = {}) {
  return { generation, revision, tracks: [], collections: [], queue: [], progress: {}, totalBytes: 0, ...overrides };
}

function saved(id) {
  return { entry: { kind: 'track', id, title: id }, sizeBytes: 10, downloadedAt: 1, hasLyrics: false };
}

function collection(id, trackIds, transferTrackIds) {
  const value = { id, kind: 'playlist', title: id, subtitle: '', artist: '', description: '', trackIds, downloadedCount: 0, totalCount: trackIds.length, downloadedAt: 1 };
  // Absent means no known batch, whereas [] is a resolved, fully reused batch.
  if (transferTrackIds !== undefined) value.transferTrackIds = transferTrackIds;
  return value;
}

function fixture(invoke) {
  const sync = {};
  vm.runInNewContext(syncCompiled, { exports: sync, setTimeout, clearTimeout });
  const calls = [];
  const messages = [];
  const auth = { gate: null, epoch: 0 };
  let listener;
  const state = value => value;
  state.raw = state;
  const deps = {
    '@tauri-apps/api/core': { invoke: (command, args) => { calls.push({ command, args }); return invoke(command, args); } },
    '#lib/shared/events.ts': { listen: async (_, callback) => { listener = callback; return () => {}; } },
    'svelte': { untrack: callback => callback() },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/catalog.ts': { toTrack: entry => ({ ...entry }), hueOf: () => 0 },
    '#lib/shared/i18n.svelte.ts': { i18n: { locale: 'fr' }, t: key => key },
    '#lib/shared/offlineSync.ts': sync,
    '#lib/shared/settings.ts': { inTauri: true },
    '#lib/shared/toast.svelte.ts': { toast: { show: message => messages.push(message) } }
  };
  const context = { exports: {}, $state: state, require: id => { assert.ok(deps[id], id); return deps[id]; } };
  vm.runInNewContext(compiled, context, { filename: 'offline.svelte.ts' });
  return { offline: context.exports.offline, auth, calls, messages, emit: payload => listener({ payload }) };
}

async function boot(initial, invoke = async command => command === 'offline_state' ? initial : undefined) {
  const f = fixture(invoke);
  f.offline.init();
  await flush();
  return f;
}

const stateEvent = (f, state) => f.emit({ type: 'state', state });
const progressEvent = (f, generation, revision, id, percent) => f.emit({ type: 'progress', generation, revision, id, percent });

test('track status distinguishes waiting, a zero-percent active transfer, and durable completion', async () => {
  const f = await boot(snapshot(1, 1, { queue: ['waiting', 'active', 'writing'], progress: { active: 0, writing: 100 }, tracks: [saved('done')] }));
  assert.deepEqual(plain(f.offline.trackDownloadState('missing')), { state: 'none', percent: 0 });
  assert.deepEqual(plain(f.offline.trackDownloadState('waiting')), { state: 'queued', percent: 0 });
  assert.deepEqual(plain(f.offline.trackDownloadState('active')), { state: 'downloading', percent: 0 });
  assert.deepEqual(plain(f.offline.trackDownloadState('writing')), { state: 'downloading', percent: 100 });
  assert.deepEqual(plain(f.offline.trackDownloadState('done')), { state: 'downloaded', percent: 100 });
});

test('the backend batch excludes both saved files and a shared track already queued elsewhere', async () => {
  const f = await boot(snapshot(1, 1, {
    tracks: [saved('cached')], queue: ['shared', 'new-a', 'new-b'], progress: { shared: 80, 'new-a': 50 },
    collections: [collection('mix', ['cached', 'shared', 'new-a', 'new-b'], ['new-a', 'new-b'])]
  }));
  const status = f.offline.collectionStatus('VLmix');
  assert.equal(status.registered, true);
  assert.equal(status.transferStarted, true);
  assert.equal(status.downloadedCount, 1);
  assert.equal(status.totalCount, 4);
  assert.equal(status.reusedCount, 2);
  assert.equal(status.transferDownloadedCount, 0);
  assert.equal(status.transferTotalCount, 2);
  assert.equal(status.percent, 25);
});

test('a batch denominator stays fixed as its files become durable', async () => {
  const col = collection('mix', ['cached', 'a', 'b'], ['a', 'b']);
  const f = await boot(snapshot(1, 1, { tracks: [saved('cached')], queue: ['a', 'b'], collections: [col] }));
  stateEvent(f, snapshot(1, 3, { tracks: [saved('cached'), saved('a')], queue: ['b'], progress: { b: 50 }, collections: [col] }));
  const partial = f.offline.collectionStatus('mix');
  assert.equal(partial.transferDownloadedCount, 1);
  assert.equal(partial.transferTotalCount, 2);
  assert.equal(partial.percent, 75);
  stateEvent(f, snapshot(1, 4, { tracks: [saved('cached'), saved('a'), saved('b')], collections: [col] }));
  const done = f.offline.collectionStatus('mix');
  assert.equal(done.transferDownloadedCount, 2);
  assert.equal(done.transferTotalCount, 2);
  assert.equal(done.state, 'downloaded');
  assert.equal(done.percent, 100);
});

test('overlapping collections keep independent batches while sharing one global track transfer', async () => {
  const f = await boot(snapshot(1, 1, {
    queue: ['shared', 'a', 'b'], progress: { shared: 40, a: 20, b: 60 },
    collections: [collection('A', ['shared', 'a'], ['shared', 'a']), collection('B', ['shared', 'b'], ['b'])]
  }));
  const a = f.offline.collectionStatus('A');
  const b = f.offline.collectionStatus('B');
  assert.equal(a.transferTotalCount, 2);
  assert.equal(a.percent, 30);
  assert.equal(b.transferTotalCount, 1);
  assert.equal(b.reusedCount, 1);
  assert.equal(b.percent, 60);
  assert.deepEqual([...f.offline.queueIds].sort(), ['a', 'b', 'shared']);
});

test('an absent backend batch after restart does not invent a new transfer from the current queue', async () => {
  const f = await boot(snapshot(4, 1, {
    tracks: [saved('cached')], queue: ['pending'], progress: { pending: 35 },
    collections: [collection('mix', ['cached', 'pending'])]
  }));
  const status = f.offline.collectionStatus('mix');
  assert.equal(status.registered, true);
  assert.equal(status.state, 'downloading');
  assert.equal(status.transferStarted, false);
  assert.equal(status.transferTotalCount, 0);
  assert.equal(status.transferDownloadedCount, 0);
  assert.equal(status.downloadedCount, 1);
  assert.equal(status.totalCount, 2);
});

test('an empty reused batch cannot mark its still-pending collection downloaded', async () => {
  const f = await boot(snapshot(1, 1, {
    tracks: [saved('cached')], queue: ['shared'], progress: { shared: 30 },
    collections: [collection('mix', ['cached', 'shared'], [])]
  }));
  const status = f.offline.getCollectionProgress('mix');
  assert.equal(status.transferStarted, true);
  assert.equal(status.transferTotalCount, 0);
  assert.equal(status.reusedCount, 2);
  // Overall completion may keep the existing percent capped while the shared
  // dependency finishes, although this collection added no new transfers.
  assert.ok(status.percent >= 0 && status.percent <= 99);
  assert.equal(status.downloaded, false);
  assert.equal(status.downloading, true);
});

test('an unresolved paginated view never declares a batch from fallback tracks', async () => {
  const f = await boot(snapshot(1, 1, { tracks: [saved('cached')], queue: ['pending'] }));
  const status = f.offline.collectionStatus('unregistered', [{ id: 'cached' }, { id: 'pending' }]);
  assert.equal(status.registered, false);
  assert.equal(status.transferStarted, false);
  assert.equal(status.transferTotalCount, 0);
  assert.equal(status.transferDownloadedCount, 0);
  assert.equal(status.state, 'none');
});

test('batch counts use unique collection members and disregard unrelated transfer IDs', async () => {
  const f = await boot(snapshot(1, 1, {
    queue: ['a', 'b', 'foreign'], progress: { a: 50, foreign: 100 },
    collections: [collection('mix', ['a', 'a', 'b'], ['a', 'a', 'foreign'])]
  }));
  const status = f.offline.collectionStatus('mix');
  assert.equal(status.totalCount, 2);
  assert.equal(status.transferTotalCount, 1);
  assert.equal(status.reusedCount, 1);
  assert.equal(status.percent, 50);
});

test('the latest retry replaces the old batch without counting already saved members again', async () => {
  const f = await boot(snapshot(1, 1, { queue: ['a', 'b'], collections: [collection('mix', ['a', 'b'], ['a', 'b'])] }));
  stateEvent(f, snapshot(1, 4, { tracks: [saved('a')], queue: ['b'], collections: [collection('mix', ['a', 'b'], ['b'])] }));
  const status = f.offline.collectionStatus('mix');
  assert.equal(status.transferTotalCount, 1);
  assert.equal(status.transferDownloadedCount, 0);
  assert.equal(status.reusedCount, 1);
});

test('a worker reporting 100 percent does not complete a batch before its durable state arrives', async () => {
  const f = await boot(snapshot(1, 1, { queue: ['song'], collections: [collection('mix', ['song'], ['song'])] }));
  progressEvent(f, 1, 2, 'song', 100);
  const status = f.offline.getCollectionProgress('mix');
  assert.equal(status.transferDownloadedCount, 0);
  assert.equal(status.downloaded, false);
  assert.ok(status.percent < 100);
});

test('late progress from a purged account cannot recreate its queue', async () => {
  const f = await boot(snapshot(1, 1, { queue: ['old'], progress: { old: 30 } }));
  stateEvent(f, snapshot(2, 5));
  progressEvent(f, 1, 9, 'old', 80);
  assert.deepEqual([...f.offline.queueIds], []);
  assert.deepEqual(plain(f.offline.trackDownloadState('old')), { state: 'none', percent: 0 });
});

test('an older generation snapshot cannot restore a previous account library', async () => {
  const f = await boot(snapshot(1, 1, { tracks: [saved('old')] }));
  stateEvent(f, snapshot(2, 5, { tracks: [saved('new')] }));
  stateEvent(f, snapshot(1, 100, { tracks: [saved('old')], queue: ['old-work'] }));
  assert.equal(f.offline.isDownloaded('new'), true);
  assert.equal(f.offline.isDownloaded('old'), false);
  assert.equal(f.offline.isDownloading('old-work'), false);
});

test('out-of-order progress within one generation cannot roll a transfer backwards', async () => {
  const f = await boot(snapshot(1, 1, { queue: ['song'] }));
  progressEvent(f, 1, 12, 'song', 70);
  progressEvent(f, 1, 11, 'song', 20);
  assert.equal(f.offline.trackDownloadState('song').percent, 70);
});

test('a stale full snapshot cannot replace a newer full snapshot', async () => {
  const f = await boot(snapshot(1, 1));
  stateEvent(f, snapshot(1, 20, { tracks: [saved('new')] }));
  stateEvent(f, snapshot(1, 19, { tracks: [saved('old')] }));
  assert.equal(f.offline.isDownloaded('new'), true);
  assert.equal(f.offline.isDownloaded('old'), false);
});

test('progress older than a completion snapshot cannot requeue the completed file', async () => {
  const f = await boot(snapshot(1, 1, { queue: ['song'] }));
  stateEvent(f, snapshot(1, 20, { tracks: [saved('song')] }));
  progressEvent(f, 1, 19, 'song', 75);
  assert.equal(f.offline.isDownloaded('song'), true);
  assert.equal(f.offline.isDownloading('song'), false);
  assert.deepEqual([...f.offline.queueIds], []);
});

test('a startup snapshot still loads metadata while merging newer stamped progress', async () => {
  let resolveSnapshot;
  const f = fixture(() => new Promise(resolve => { resolveSnapshot = resolve; }));
  f.offline.init();
  await flush();
  progressEvent(f, 1, 12, 'song', 65);
  resolveSnapshot(snapshot(1, 10, { tracks: [saved('cached')], queue: ['song'], progress: { song: 20 } }));
  await flush();
  assert.equal(f.offline.isDownloaded('cached'), true);
  assert.equal(f.offline.trackDownloadState('song').percent, 65);
});

test('a state event still loads durable metadata while preserving newer progress deltas', async () => {
  const f = await boot(snapshot(1, 1));
  progressEvent(f, 1, 4, 'pending', 70);
  stateEvent(f, snapshot(1, 3, {
    tracks: [saved('cached')], queue: ['pending'], progress: { pending: 20 },
    collections: [collection('mix', ['cached', 'pending'], ['pending'])]
  }));
  assert.equal(f.offline.isDownloaded('cached'), true);
  assert.equal(f.offline.collectionStatus('mix').registered, true);
  assert.equal(f.offline.collectionStatus('mix').transferTotalCount, 1);
  assert.equal(f.offline.trackDownloadState('pending').percent, 70);
});

test('progress older than a full state cannot overwrite that state transfer percentage', async () => {
  const f = await boot(snapshot(1, 1));
  stateEvent(f, snapshot(1, 3, { queue: ['pending'], progress: { pending: 50 } }));
  progressEvent(f, 1, 2, 'pending', 10);
  assert.equal(f.offline.trackDownloadState('pending').percent, 50);
});

test('progress observed during startup rejects a snapshot from an older account generation', async () => {
  let resolveSnapshot;
  const f = fixture(() => new Promise(resolve => { resolveSnapshot = resolve; }));
  f.offline.init();
  await flush();
  progressEvent(f, 2, 12, 'new-work', 15);
  resolveSnapshot(snapshot(1, 10, { tracks: [saved('old')] }));
  await flush();
  assert.equal(f.offline.isDownloaded('old'), false);
  assert.equal(f.offline.trackDownloadState('new-work').percent, 15);
});

test('a collection command finishing after purge does not announce an old account download', async () => {
  let finishDownload;
  const initial = snapshot(1, 1);
  const f = await boot(initial, command => command === 'offline_state'
    ? Promise.resolve(initial)
    : new Promise(resolve => { finishDownload = resolve; }));
  const download = f.offline.downloadCollection({ kind: 'playlist', id: 'old-mix', tracks: [{ id: 'song', title: 'song' }] });
  stateEvent(f, snapshot(2, 5));
  finishDownload();
  await download;
  assert.deepEqual(f.messages, []);
  assert.equal(f.offline.collectionStatus('old-mix').transferStarted, false);
});

test('an old account command failure after purge does not reopen its auth gate', async () => {
  let rejectDownload;
  const initial = snapshot(1, 1);
  const f = await boot(initial, command => command === 'offline_state'
    ? Promise.resolve(initial)
    : new Promise((_, reject) => { rejectDownload = reject; }));
  const download = f.offline.downloadCollection({ kind: 'playlist', id: 'mix', tracks: [{ id: 'song', title: 'song' }] });
  stateEvent(f, snapshot(2, 5));
  rejectDownload(new Error('premium_required'));
  await download;
  assert.equal(f.auth.gate, null);
  assert.deepEqual(f.messages, []);
});

test('a completed batch still waits for a previously queued shared member before showing a collection checkmark', async () => {
  const f = await boot(snapshot(1, 1, {
    tracks: [saved('own')], queue: ['shared'], progress: { shared: 60 },
    collections: [collection('mix', ['own', 'shared'], ['own'])]
  }));
  const status = f.offline.getCollectionProgress('mix');
  assert.equal(status.transferDownloadedCount, 1);
  assert.equal(status.transferTotalCount, 1);
  assert.equal(status.downloadedCount, 1);
  assert.equal(status.totalCount, 2);
  assert.equal(status.downloaded, false);
  assert.equal(status.downloading, true);
  assert.equal(status.percent, 99);
});

test('an older same-account collection response cannot clear a newer pending request for the same collection', async () => {
  const completions = [];
  const initial = snapshot(1, 1, { collections: [collection('mix', ['song'])] });
  const f = await boot(initial, command => command === 'offline_state'
    ? Promise.resolve(initial)
    : new Promise(resolve => { completions.push(resolve); }));
  const opts = { kind: 'playlist', id: 'mix', tracks: [{ id: 'song', title: 'song' }] };
  const first = f.offline.downloadCollection(opts);
  const second = f.offline.downloadCollection(opts);
  completions[0]();
  await first;
  stateEvent(f, snapshot(1, 2));
  assert.equal(f.offline.collectionStatus('mix', opts.tracks).transferStarted, true);
  assert.deepEqual(f.messages, []);
  completions[1]();
  await second;
  assert.deepEqual(f.messages, ['toast.downloadStarted']);
});

test('a purge command finishing late preserves a fresh collection request started in its new generation', async () => {
  let finishClear;
  let finishDownload;
  const initial = snapshot(1, 1);
  const f = await boot(initial, command => command === 'offline_state' ? Promise.resolve(initial)
    : command === 'offline_clear_all' ? new Promise(resolve => { finishClear = resolve; })
    : new Promise(resolve => { finishDownload = resolve; }));
  const clear = f.offline.clearAll();
  stateEvent(f, snapshot(2, 2));
  const opts = { kind: 'playlist', id: 'fresh', tracks: [{ id: 'new', title: 'new' }] };
  const download = f.offline.downloadCollection(opts);
  finishClear();
  await clear;
  assert.equal(f.offline.collectionStatus('fresh', opts.tracks).transferStarted, true);
  finishDownload();
  await download;
  assert.deepEqual(f.messages, ['toast.downloadsCleared', 'toast.downloadStarted']);
});
