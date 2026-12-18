const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');
const { afterEach, test } = require('node:test');
const repo = path.resolve(__dirname, '../../..');
const ts = createRequire(path.join(repo, 'apps/desktop/web/package.json'))('typescript');
const compile = file => ts.transpileModule(fs.readFileSync(path.join(repo, file), 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;
const helperCode = compile('apps/desktop/web/src/lib/shared/offlineSync.ts');
const storeCode = compile('apps/desktop/web/src/lib/shared/offline.svelte.ts');
const flush = () => new Promise(resolve => setImmediate(resolve));
const plain = value => JSON.parse(JSON.stringify(value));
const deferred = () => { let resolve, reject; const promise = new Promise((yes, no) => { resolve = yes; reject = no; }); return { promise, resolve, reject }; };
const fixtures = new Set();
afterEach(() => { for (const f of fixtures) f.offline?.destroy(); fixtures.clear(); });

function clock() {
  let now = 0, nextId = 0;
  const timers = new Map();
  return {
    now: () => now,
    setTimeout(callback, delay) { const id = ++nextId; timers.set(id, { at: now + delay, callback }); return id; },
    clearTimeout(id) { timers.delete(id); },
    get pending() { return timers.size; },
    async advance(delay) {
      const end = now + delay;
      for (;;) {
        const next = [...timers].sort((a, b) => a[1].at - b[1].at)[0];
        if (!next || next[1].at > end) break;
        now = next[1].at; timers.delete(next[0]); next[1].callback(); await flush();
      }
      now = end; await flush();
    }
  };
}

function events(extra = {}) {
  const listeners = new Map();
  return { ...extra,
    addEventListener(name, callback) { if (!listeners.has(name)) listeners.set(name, new Set()); listeners.get(name).add(callback); },
    removeEventListener(name, callback) { listeners.get(name)?.delete(callback); },
    emit(name) { for (const callback of listeners.get(name) ?? []) callback(); },
    count() { return [...listeners.values()].reduce((n, set) => n + set.size, 0); }
  };
}

const saved = id => ({ entry: { id, title: id, kind: 'track' }, sizeBytes: 1, downloadedAt: 1, hasLyrics: false });
const col = (id, ids, extra = {}) => ({ id, kind: 'playlist', title: id, subtitle: '', artist: '', description: '', trackIds: ids, downloadedCount: 0, totalCount: ids.length, downloadedAt: 1, sourceComplete: true, ...extra });
const state = extra => ({ generation: 1, tracks: [], collections: [], queue: [], progress: {}, totalBytes: 0, ...extra });

async function fixture(options = {}) {
  const time = clock();
  const window = events();
  const document = events({ visibilityState: 'visible' });
  const navigator = { onLine: true };
  const auth = { ready: true, allowed: true, busy: false, switching: false, gate: null, epoch: 0, ...options.auth };
  const effects = new Set();
  const effect = callback => { effects.add(callback); callback(); };
  effect.root = callback => { const before = new Set(effects); callback(); return () => { for (const item of effects) if (!before.has(item)) effects.delete(item); }; };
  const rune = value => value; rune.raw = rune;
  const context = vm.createContext({ exports: {}, window, document, navigator, $state: rune, $effect: effect,
    setTimeout: time.setTimeout, clearTimeout: time.clearTimeout, Date: class extends Date { static now() { return time.now(); } } });
  vm.runInContext(helperCode, context);
  const helper = context.exports;
  context.exports = {};
  let listener, revision = 0, reads = 0, native = options.state ?? state({ collections: [col('A', ['a'])], tracks: [saved('a')] });
  const calls = [], syncCalls = [], messages = [];
  const f = { time, window, document, navigator, auth, helper, calls, syncCalls, messages,
    effects() { for (const callback of effects) callback(); },
    setNative(value) { native = value; },
    emit(value) { native = value; listener({ payload: { type: 'state', state: { ...value, revision: ++revision } } }); }
  };
  const deps = {
    '@tauri-apps/api/core': { invoke: async (command, args) => {
      calls.push({ command, args });
      if (command === 'offline_state') {
        const snapshot = { ...native, revision: ++revision };
        return options.readState ? options.readState(snapshot, ++reads) : snapshot;
      }
      if (command === 'offline_sync_collections') {
        syncCalls.push({ ids: plain(args.ids), at: time.now() });
        return options.sync ? options.sync(plain(args.ids), f) : { syncedIds: args.ids, deferredIds: [] };
      }
    } },
    '#lib/shared/events.ts': { listen: async (_, callback) => { listener = callback; return () => {}; } },
    'svelte': { untrack: callback => callback() },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/catalog.ts': { toTrack: entry => ({ ...entry }), hueOf: () => 0 },
    '#lib/shared/i18n.svelte.ts': { i18n: { locale: 'fr' }, t: key => key },
    '#lib/shared/offlineSync.ts': helper,
    '#lib/shared/settings.ts': { inTauri: true },
    '#lib/shared/toast.svelte.ts': { toast: { show: value => messages.push(value) } }
  };
  context.require = id => { assert.ok(deps[id], id); return deps[id]; };
  vm.runInContext(storeCode, context);
  f.offline = context.exports.offline;
  fixtures.add(f);
  f.stop = f.offline.init(); await flush();
  return f;
}

test('mutation bus normalizes IDs, isolates subscribers and stops subscriptions', async () => {
  const f = await fixture(); const got = [];
  const stopThrow = f.helper.subscribeOfflineCollectionChanges(() => { throw new Error('listener'); });
  const stop = f.helper.subscribeOfflineCollectionChanges(id => got.push(id));
  assert.doesNotThrow(() => f.helper.notifyOfflineCollectionChanged(' VLA '));
  assert.deepEqual(got, ['A']);
  stop(); stopThrow(); f.helper.notifyOfflineCollectionChanged('A');
  assert.deepEqual(got, ['A']);
});

test('startup and the five-minute visible poll sync only pinned playlists', async () => {
  const f = await fixture({ state: state({ collections: [col('A', ['a']), col('album', ['b'], { kind: 'album' })], tracks: [saved('a'), saved('b')] }) });
  await f.time.advance(299); assert.equal(f.syncCalls.length, 0);
  await f.time.advance(1); assert.deepEqual(f.syncCalls[0].ids, ['A']);
  await f.time.advance(300000); assert.equal(f.syncCalls.length, 2);
  assert.equal(f.offline.collectionStatus('A').state, 'downloaded');
});

test('late initial auth eligibility starts sync without needing an epoch change', async () => {
  const f = await fixture({ auth: { ready: false } });
  await f.time.advance(500); assert.equal(f.syncCalls.length, 0);
  f.auth.ready = true; f.effects();
  await f.time.advance(300); assert.equal(f.syncCalls.length, 1);
});

test('offline and hidden pages pause work, while online and foreground events resume it', async () => {
  const f = await fixture(); await f.time.advance(300);
  f.document.visibilityState = 'hidden'; f.document.emit('visibilitychange');
  f.helper.notifyOfflineCollectionChanged('A');
  await f.time.advance(600000); assert.equal(f.syncCalls.length, 1);
  f.navigator.onLine = false; f.document.visibilityState = 'visible'; f.document.emit('visibilitychange');
  await f.time.advance(500); assert.equal(f.syncCalls.length, 1);
  f.navigator.onLine = true; f.window.emit('online'); f.window.emit('focus');
  await f.time.advance(300); assert.equal(f.syncCalls.length, 2);
});

test('mutations coalesce and never fetch an unpinned collection', async () => {
  const f = await fixture(); await f.time.advance(300);
  f.helper.notifyOfflineCollectionChanged('VLA'); f.helper.notifyOfflineCollectionChanged('A');
  f.helper.notifyOfflineCollectionChanged('not-pinned');
  await f.time.advance(300);
  assert.equal(f.syncCalls.length, 2); assert.deepEqual(f.syncCalls[1].ids, ['A']);
  assert.equal(f.offline.getCollection('not-pinned'), null);
});

test('a fresh mutation during an older sync keeps dirty until one coalesced successor completes', async () => {
  const pending = [];
  const f = await fixture({ sync: (ids, current) => {
    if (current.syncCalls.length === 1) return { syncedIds: ids, deferredIds: [] };
    const next = deferred(); pending.push(next); return next.promise;
  } });
  await f.time.advance(300);
  f.helper.notifyOfflineCollectionChanged('A'); await f.time.advance(300);
  f.helper.notifyOfflineCollectionChanged('A'); f.helper.notifyOfflineCollectionChanged('VLA');
  pending[0].resolve({ syncedIds: ['A'], deferredIds: [] }); await flush();
  assert.equal(f.offline.collectionStatus('A').syncing, true);
  assert.equal(f.offline.collectionStatus('A').state, 'none');
  await f.time.advance(300); assert.equal(f.syncCalls.length, 3);
  pending[1].resolve({ syncedIds: ['A'], deferredIds: [] }); await flush();
  assert.equal(f.offline.collectionStatus('A').state, 'downloaded');
});

test('deferred work backs off but a fresh mutation bypasses that delay', async () => {
  const f = await fixture({ sync: (ids, current) => ({ syncedIds: current.syncCalls.length > 1 ? ids : [], deferredIds: current.syncCalls.length === 1 ? ids : [] }) });
  await f.time.advance(300); await f.time.advance(1000); assert.equal(f.syncCalls.length, 1);
  f.helper.notifyOfflineCollectionChanged('A'); await f.time.advance(300);
  assert.equal(f.syncCalls.length, 2); assert.equal(f.syncCalls[1].at, 1600);
  assert.deepEqual(f.messages, []); assert.equal(f.auth.gate, null);
});

test('network failures retry after 15 and 30 seconds, then stop after destruction', async () => {
  const f = await fixture({ sync: async () => { throw new Error('offline'); } });
  await f.time.advance(300); await f.time.advance(14999); assert.equal(f.syncCalls.length, 1);
  await f.time.advance(1); assert.equal(f.syncCalls.length, 2);
  await f.time.advance(29999); assert.equal(f.syncCalls.length, 2);
  await f.time.advance(1); assert.equal(f.syncCalls.length, 3);
  f.stop(); assert.equal(f.time.pending, 0); assert.equal(f.window.count(), 0); assert.equal(f.document.count(), 0);
  f.helper.notifyOfflineCollectionChanged('A'); await f.time.advance(600000); assert.equal(f.syncCalls.length, 3);
});

test('a complete-looking subset and changes of order never cause an observation sync loop', async () => {
  const f = await fixture({ state: state({ collections: [col('A', ['a', 'b'])], tracks: [saved('a'), saved('b')] }) });
  await f.time.advance(300);
  for (let n = 0; n < 5; n++) {
    f.offline.observeCollection('A', [{ id: 'a' }], { complete: true });
    f.offline.observeCollection('A', [], { complete: true });
    f.offline.observeCollection('A', [{ id: 'b' }, { id: 'a' }], { complete: true });
  }
  await f.time.advance(300); assert.equal(f.syncCalls.length, 1);
  assert.equal(f.offline.collectionStatus('A').state, 'downloaded');
});

test('new visible members invalidate a stale check even when globally saved, without pinning others', async () => {
  const f = await fixture({ state: state({ collections: [col('A', ['a'])], tracks: [saved('a'), saved('b')] }), sync: (ids, current) => {
    if (current.syncCalls.length > 1) current.setNative(state({ collections: [col('A', ['a', 'b'])], tracks: [saved('a'), saved('b')] }));
    return { syncedIds: ids, deferredIds: [] };
  } });
  await f.time.advance(300);
  const visible = [{ id: 'a' }, { id: 'b' }];
  assert.equal(f.offline.collectionStatus('A', visible).state, 'none');
  f.offline.observeCollection('A', visible, { complete: false });
  f.offline.observeCollection('unknown', visible, { complete: true });
  assert.equal(f.offline.collectionStatus('A').syncing, true);
  await f.time.advance(300);
  assert.equal(f.offline.collectionStatus('A', visible).state, 'downloaded');
  assert.equal(f.offline.getCollection('unknown'), null);
});

test('strict empty pins are checked and removable while uncertain membership never earns a check', async () => {
  const f = await fixture({ state: state({ collections: [col('empty', []), col('uncertain', ['a'], { sourceComplete: false })], tracks: [saved('a')] }) });
  assert.equal(f.offline.collectionStatus('empty').state, 'downloaded');
  assert.equal(f.offline.collectionStatus('uncertain').syncing, true);
  assert.equal(f.offline.collectionStatus('uncertain').state, 'none');
  await f.offline.toggleCollection({ kind: 'playlist', id: 'uncertain' });
  assert.equal(f.calls.at(-1).command, 'offline_remove_collection');
});

test('sync acknowledgement updates membership but does not mark queued files downloaded', async () => {
  const f = await fixture({ sync: (ids, current) => {
    current.setNative(state({ collections: [col('A', ['a', 'b'], { transferTrackIds: ['b'] })], tracks: [saved('a')], queue: ['b'], progress: { b: 0 } }));
    return { syncedIds: ids, deferredIds: [] };
  } });
  await f.time.advance(300);
  const status = f.offline.getCollectionProgress('A');
  assert.equal(status.downloaded, false); assert.equal(status.downloading, true);
  assert.equal(status.transferTotalCount, 1); assert.equal(status.transferDownloadedCount, 0);
});

test('an old account sync cannot clear a new same-ID dirty marker or requeue old work', async () => {
  const old = deferred();
  const f = await fixture({ sync: (ids, current) => current.syncCalls.length === 1 ? old.promise : { syncedIds: ids, deferredIds: [] } });
  await f.time.advance(300);
  f.setNative(state({ generation: 2, collections: [col('A', ['new'])], tracks: [saved('new')] }));
  f.auth.epoch++; f.effects(); await flush();
  f.helper.notifyOfflineCollectionChanged('A');
  old.resolve({ syncedIds: ['A'], deferredIds: [] }); await flush();
  assert.equal(f.offline.collectionStatus('A').syncing, true);
  await f.time.advance(300);
  assert.equal(f.syncCalls.length, 2); assert.equal(f.offline.isDownloaded('a'), false);
  assert.equal(f.offline.collectionStatus('A').state, 'downloaded');
});

test('destroying during a sync prevents its reply from refreshing or changing store metadata', async () => {
  const pending = deferred(); const f = await fixture({ sync: () => pending.promise });
  await f.time.advance(300); const reads = f.calls.filter(v => v.command === 'offline_state').length;
  f.stop(); pending.resolve({ syncedIds: ['A'], deferredIds: [] }); await flush();
  assert.equal(f.calls.filter(v => v.command === 'offline_state').length, reads);
  assert.equal(f.time.pending, 0);
});

test('a partial acknowledgement clears only synced IDs and retries only deferred dirty collections', async () => {
  const f = await fixture({ state: state({ collections: [col('A', ['a']), col('B', ['b'])], tracks: [saved('a'), saved('b')] }), sync: (ids, current) => current.syncCalls.length === 2
    ? { syncedIds: ['A'], deferredIds: ['B'] } : { syncedIds: ids, deferredIds: [] } });
  await f.time.advance(300);
  f.helper.notifyOfflineCollectionChanged('A'); f.helper.notifyOfflineCollectionChanged('B');
  await f.time.advance(300);
  assert.equal(f.offline.collectionStatus('A').state, 'downloaded');
  assert.equal(f.offline.collectionStatus('B').syncing, true);
  await f.time.advance(15000);
  assert.deepEqual(f.syncCalls[2].ids, ['B']);
  assert.equal(f.offline.collectionStatus('B').state, 'downloaded');
});

test('an acknowledgement without a fresh native snapshot retains dirty and retries silently', async () => {
  const f = await fixture({ readState: (snapshot, reads) => {
    if (reads === 3) throw new Error('IPC temporarily unavailable');
    return snapshot;
  } });
  await f.time.advance(300);
  f.helper.notifyOfflineCollectionChanged('A'); await f.time.advance(300);
  assert.equal(f.offline.collectionStatus('A').syncing, true);
  assert.equal(f.offline.collectionStatus('A').state, 'none');
  await f.time.advance(15000);
  assert.equal(f.offline.collectionStatus('A').state, 'downloaded');
  assert.deepEqual(f.messages, []);
});

test('a fresh mutation takes priority over the deferred backlog of a bounded native batch', async () => {
  const ids = ['A', 'B', 'C', 'D'];
  const f = await fixture({ state: state({ collections: ids.map(id => col(id, [id])), tracks: ids.map(saved) }), sync: (requested, current) => current.syncCalls.length === 1
    ? { syncedIds: ['A'], deferredIds: ['B', 'C', 'D'] } : { syncedIds: requested, deferredIds: [] } });
  await f.time.advance(300);
  f.helper.notifyOfflineCollectionChanged('D'); await f.time.advance(300);
  assert.deepEqual(f.syncCalls[1].ids, ['D', 'B', 'C']);
});
