const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');
const { test } = require('node:test');

const repo = path.resolve(__dirname, '../../..');
const ts = createRequire(path.join(repo, 'apps/desktop/web/package.json'))('typescript');
const compiled = ts.transpileModule(fs.readFileSync(path.join(repo, 'apps/desktop/web/src/lib/shared/offline.svelte.ts'), 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;
const emptyState = () => ({ tracks: [], collections: [], queue: [], progress: {}, totalBytes: 0 });
const flush = () => new Promise(resolve => setImmediate(resolve));
const syncCompiled = ts.transpileModule(fs.readFileSync(path.join(repo, 'apps/desktop/web/src/lib/shared/offlineSync.ts'), 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;

function fixture(invoke) {
  const sync = {};
  vm.runInNewContext(syncCompiled, { exports: sync, setTimeout, clearTimeout });
  const calls = [];
  const messages = [];
  const auth = { gate: null, epoch: 0 };
  let revision = 0;
  let listener;
  const state = value => value;
  state.raw = state;
  const deps = {
    '@tauri-apps/api/core': { invoke: (command, args) => {
      calls.push(command);
      if (command !== 'offline_state') return invoke(command, args);
      const capturedRevision = ++revision;
      return Promise.resolve(invoke(command, args)).then(state => ({ generation: 0, revision: capturedRevision, ...state }));
    } },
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
  return { offline: context.exports.offline, calls, messages, auth, emit: payload => listener({ payload: payload.type === 'state'
    ? { ...payload, state: { generation: 0, revision: ++revision, ...payload.state } }
    : { generation: 0, revision: ++revision, ...payload } }) };
}

test('failed downloads do not leave a track or collection stuck in the queue', async () => {
  const f = fixture(async () => { throw new Error('network unavailable'); });
  await f.offline.downloadTrack({ id: 'song', title: 'Song' });
  assert.equal(f.offline.isDownloading('song'), false);
  await f.offline.downloadCollection({ kind: 'playlist', id: 'playlist', tracks: [{ id: 'song', title: 'Song' }] });
  assert.equal(f.offline.isDownloading('song'), false);
  assert.deepEqual(f.messages, ['toast.loadFailed', 'toast.loadFailed']);
});

test('an auth refusal opens the gate without reporting a started download', async () => {
  const f = fixture(async () => { throw new Error('premium_required'); });
  await f.offline.downloadTrack({ id: 'song', title: 'Song' });
  assert.equal(f.auth.gate, 'premium');
  assert.equal(f.messages.length, 0);
  assert.equal(f.offline.isDownloading('song'), false);
});

test('failed removals never announce success', async () => {
  const f = fixture(async () => { throw new Error('IPC unavailable'); });
  await f.offline.removeTrack('song');
  await f.offline.removeCollection('playlist');
  await f.offline.clearAll();
  assert.deepEqual(f.messages, Array(3).fill('toast.loadFailed'));
});

test('a partly downloaded collection can be resumed and is not marked complete', async () => {
  const f = fixture(async () => ({}));
  f.offline.collections = [{ id: 'playlist', trackIds: ['one', 'two'] }];
  f.offline.downloadedSet = new Set(['one']);
  const partial = f.offline.collectionStatus('playlist');
  assert.equal(partial.state, 'none');
  assert.equal(partial.downloadedCount, 1);
  assert.equal(partial.totalCount, 2);
  await f.offline.toggleCollection({ kind: 'playlist', id: 'playlist' });
  assert.deepEqual(f.calls, ['offline_download_collection']);
  f.offline.downloadedSet = new Set(['one', 'two']);
  assert.equal(f.offline.collectionStatus('playlist').state, 'downloaded');
});

test('a late startup snapshot cannot overwrite a newer purge event', async () => {
  let resolveSnapshot;
  const f = fixture(() => new Promise(resolve => { resolveSnapshot = resolve; }));
  f.offline.init();
  await flush();
  f.emit({ type: 'state', state: emptyState() });
  resolveSnapshot({ ...emptyState(), tracks: [{ entry: { id: 'old', title: 'Old' }, sizeBytes: 10, downloadedAt: 1 }] });
  await flush();
  assert.equal(f.offline.isDownloaded('old'), false);
  assert.equal(f.offline.tracks.length, 0);
});

test('progress arriving during initial state loading remains visible', async () => {
  let resolveSnapshot;
  const f = fixture(() => new Promise(resolve => { resolveSnapshot = resolve; }));
  f.offline.init();
  await flush();
  f.emit({ type: 'progress', id: 'song', percent: 55 });
  resolveSnapshot({ ...emptyState(), tracks: [{ entry: { id: 'existing', title: 'Existing' }, sizeBytes: 10, downloadedAt: 1 }] });
  await flush();
  assert.equal(f.offline.trackProgress('song'), 55);
  assert.equal(f.offline.isDownloading('song'), true);
  assert.equal(f.offline.isDownloaded('existing'), true);
});
