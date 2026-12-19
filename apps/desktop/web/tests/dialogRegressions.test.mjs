// Execute the actual dialog scripts with deferred service/platform boundaries.
// Run: node --experimental-vm-modules apps/desktop/web/tests/dialogRegressions.test.mjs
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';
import { effect_root, flush, proxy, untrack } from 'svelte/internal/client';

const deferred = () => {
  let resolve, reject;
  const promise = new Promise((ok, fail) => { resolve = ok; reject = fail; });
  return { promise, resolve, reject };
};

async function load(name, exports, overrides = {}, globals = {}) {
  const file = new URL(`../src/lib/components/${name}`, import.meta.url);
  const markup = await readFile(file, 'utf8');
  const script = markup.match(/<script[^>]*>([\s\S]*?)<\/script>/)[1].replace(/\$props\(\)/g, 'globalThis.__props') + '\n' + exports;
  const code = compileModule(ts.transpileModule(script, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText, { filename: file.pathname, generate: 'client' }).js.code;
  const cleanup = [];
  const ui = proxy({ newPlaylistOpen: true, newPlaylistTrack: null, deleteDialog: { open: true, playlistId: 'one', playlistTitle: 'First' }, coverDialog: { open: true, playlistId: 'one', playlistTitle: 'First', tracks: [] }, cssOpen: true });
  const auth = proxy({ epoch: 0, switching: false });
  const messages = [];
  const navigated = [];
  const mocks = {
    '#lib/shared/ui.svelte.ts': { ui },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/i18n.svelte.ts': { t: (key, args) => args ? `${key}:${JSON.stringify(args)}` : key },
    '#lib/shared/toast.svelte.ts': { toast: { show: (message) => messages.push(message) } },
    '#lib/shared/settings.ts': { inTauri: true, hasTauri: true, isAndroid: false },
    '$app/navigation': { goto: (path) => navigated.push(path) },
    '$app/state': { page: { url: { pathname: '/playlist/one' } } },
    '#lib/icons/index.ts': { RotateCcw: () => {}, Upload: () => {} },
    '#lib/mobile/darkMode.svelte.ts': { mobileDark: { dark: true } },
    ...overrides
  };
  const context = vm.createContext({ console, setTimeout, clearTimeout, DOMException, ...globals });
  const mod = new vm.SourceTextModule(code, { context });
  const linkCache = new Map();
  const linkDep = async (depName) => {
    if (linkCache.has(depName)) return linkCache.get(depName);
    if (
      !mocks[depName] &&
      (depName === '#lib/shared/catalog.ts' ||
        depName === '#lib/shared/coverPalette.ts' ||
        depName === '#lib/components/desktop/views/immersiveArtwork.ts')
    ) {
      const depUrl = new URL(`../src/lib/${depName.slice(5)}`, import.meta.url);
      const depSrc = await readFile(depUrl, 'utf8');
      const depCode = ts.transpileModule(depSrc, {
        compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
      }).outputText;
      const depMod = new vm.SourceTextModule(depCode, { context, identifier: depUrl.href });
      linkCache.set(depName, depMod);
      await depMod.link(linkDep);
      return depMod;
    }
    const values = mocks[depName] ?? (depName === 'svelte' ? { onDestroy: (callback) => cleanup.push(callback), untrack } : depName.startsWith('svelte/') ? await import(depName) : depName.endsWith('.svelte') ? { default: () => {} } : null);
    assert.ok(values, `Mock missing: ${depName}`);
    const synMod = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context });
    linkCache.set(depName, synMod);
    return synMod;
  };
  await mod.link(linkDep);
  let evaluation;
  const stop = effect_root(() => { evaluation = mod.evaluate(); });
  await evaluation;
  flush();
  return { ...mod.namespace, ui, auth, messages, navigated, destroy: () => { cleanup.forEach((callback) => callback()); stop(); } };
}

const newExports = 'export { submit, close }; export function editTitle(value) { title = value; } export function state() { return { title, busy, error }; }';

test('creation is single-flight, cannot close while pending and reports the submitted title', async () => {
  const wait = deferred();
  let calls = 0;
  const dialog = await load('shared/dialogs/NewPlaylistDialog.svelte', newExports, {
    '#lib/shared/library.svelte.ts': { library: { make: async (_input, _track, beforeApply) => { calls++; await wait.promise; beforeApply(); return { id: 'made' }; } } }
  });
  dialog.editTitle('Submitted');
  const result = dialog.submit();
  await dialog.submit();
  dialog.close();
  assert.equal(dialog.ui.newPlaylistOpen, true);
  assert.equal(calls, 1);
  dialog.editTitle('A later edit');
  wait.resolve();
  await result;
  assert.match(dialog.messages[0], /Submitted/);
  assert.equal(dialog.ui.newPlaylistOpen, false);
  assert.deepEqual(dialog.navigated, ['/playlist/made']);
  dialog.destroy();
});

test('a creation finishing after account change cannot apply data or navigate', async () => {
  const wait = deferred();
  let applied = false;
  const dialog = await load('shared/dialogs/NewPlaylistDialog.svelte', newExports, {
    '#lib/shared/library.svelte.ts': { library: { make: async (_input, _track, beforeApply) => { await wait.promise; beforeApply(); applied = true; return { id: 'old' }; } } }
  });
  dialog.editTitle('Old account');
  const result = dialog.submit();
  dialog.auth.epoch++;
  flush();
  wait.resolve();
  await result;
  assert.equal(applied, false);
  assert.equal(dialog.messages.length, 0);
  assert.equal(dialog.navigated.length, 0);
  dialog.destroy();
});

test('failed creation preserves the form for retry', async () => {
  const dialog = await load('shared/dialogs/NewPlaylistDialog.svelte', newExports, {
    '#lib/shared/library.svelte.ts': { library: { make: async () => { throw new Error('offline'); } } }
  });
  dialog.editTitle('Keep my draft');
  await dialog.submit();
  assert.equal(dialog.state().title, 'Keep my draft');
  assert.equal(dialog.state().error, true);
  assert.equal(dialog.state().busy, false);
  assert.equal(dialog.ui.newPlaylistOpen, true);
  dialog.destroy();
});

test('deletion cannot be cancelled or submitted again while pending', async () => {
  const wait = deferred();
  let calls = 0;
  const dialog = await load('shared/dialogs/PlaylistDeleteDialog.svelte', 'export { confirm, close };', {
    '#lib/shared/library.svelte.ts': { library: { delete: async (_id, beforeApply) => { calls++; await wait.promise; beforeApply(); } } }
  });
  const result = dialog.confirm();
  dialog.close();
  await dialog.confirm();
  assert.equal(dialog.ui.deleteDialog.open, true);
  assert.equal(calls, 1);
  wait.resolve();
  await result;
  assert.equal(dialog.ui.deleteDialog.open, false);
  assert.deepEqual(dialog.navigated, ['/library']);
  dialog.destroy();
});

test('deletion failure stays visible and permits a retry', async () => {
  const dialog = await load('shared/dialogs/PlaylistDeleteDialog.svelte', 'export { confirm }; export function state() { return { busy, error }; }', {
    '#lib/shared/library.svelte.ts': { library: { delete: async () => { throw new Error('offline'); } } }
  });
  await dialog.confirm();
  assert.equal(dialog.ui.deleteDialog.open, true);
  assert.equal(dialog.state().error, true);
  assert.equal(dialog.state().busy, false);
  dialog.destroy();
});

test('a late deletion cannot close a replacement confirmation or update its library', async () => {
  const wait = deferred();
  let applied = false;
  const dialog = await load('shared/dialogs/PlaylistDeleteDialog.svelte', 'export { confirm };', {
    '#lib/shared/library.svelte.ts': { library: { delete: async (_id, beforeApply) => { await wait.promise; beforeApply(); applied = true; } } }
  });
  const result = dialog.confirm();
  dialog.ui.deleteDialog = { open: true, playlistId: 'two', playlistTitle: 'Second' };
  flush();
  wait.resolve();
  await result;
  assert.equal(applied, false);
  assert.equal(dialog.ui.deleteDialog.open, true);
  assert.equal(dialog.ui.deleteDialog.playlistId, 'two');
  assert.equal(dialog.navigated.length, 0);
  dialog.destroy();
});

test('a late image cannot populate a closed or reopened cover dialog', async () => {
  const images = [];
  const revoked = [];
  class Image { constructor() { images.push(this); } }
  const dialog = await load('shared/dialogs/PlaylistCoverDialog.svelte', 'export { handleFile, close }; export function state() { return { selectedCover, processing, error }; }', {
    '#lib/shared/api.ts': { api: { setPlaylistCover: async () => {} } },
    '#lib/shared/library.svelte.ts': { library: { getCover: () => null } }
  }, { window: { Image }, URL: { createObjectURL: () => 'blob:image', revokeObjectURL: (value) => revoked.push(value) } });
  dialog.handleFile({ target: { value: 'file', files: [{ size: 20, type: 'image/png' }] } });
  const staleCallback = images[0].onload;
  dialog.close();
  dialog.ui.coverDialog = { open: true, playlistId: 'two', playlistTitle: 'Second', tracks: [] };
  flush();
  staleCallback();
  assert.equal(dialog.state().selectedCover, null);
  assert.equal(dialog.state().processing, false);
  assert.deepEqual(revoked, ['blob:image']);
  dialog.destroy();
});

test('oversized artwork reports a retryable error before decoding', async () => {
  const dialog = await load('shared/dialogs/PlaylistCoverDialog.svelte', 'export { handleFile }; export function state() { return { processing, error }; }', {
    '#lib/shared/api.ts': { api: {} },
    '#lib/shared/library.svelte.ts': { library: { getCover: () => null } }
  });
  const input = { value: 'same-file', files: [{ size: 21 * 1024 * 1024, type: 'image/png' }] };
  dialog.handleFile({ target: input });
  assert.equal(dialog.state().error, 'size');
  assert.equal(dialog.state().processing, false);
  assert.equal(input.value, '');
  dialog.destroy();
});

test('late artwork conversion cannot overwrite a newer selected cover', async () => {
  const images = [];
  const sent = [];
  let cover = null;
  class Image { constructor() { this.width = this.height = 600; images.push(this); } }
  const dialog = await load('shared/dialogs/PlaylistCoverDialog.svelte', 'export { save }; export function select(value) { selectedCover = value; }', {
    '#lib/shared/api.ts': { api: { setPlaylistCover: async (...args) => sent.push(args) } },
    '#lib/shared/library.svelte.ts': { library: { getCover: () => cover, setCover: (_id, value) => { cover = value; } } }
  }, {
    window: { Image, dispatchEvent: () => {} },
    CustomEvent: class {},
    document: { createElement: () => ({ getContext: () => ({ drawImage: () => {} }), toDataURL: () => 'data:converted' }) }
  });
  dialog.select('https://example.test/art.jpg');
  dialog.save();
  cover = 'data:newer';
  images[0].onload();
  await Promise.resolve();
  assert.equal(cover, 'data:newer');
  assert.equal(sent.length, 0);
  dialog.destroy();
});

async function pendingCoverSync(initial = null) {
  const wait = deferred();
  let cover = initial;
  const dialog = await load('shared/dialogs/PlaylistCoverDialog.svelte', 'export { save, reset }; export function select(value) { selectedCover = value; }', {
    '#lib/shared/api.ts': { api: { setPlaylistCover: async () => wait.promise } },
    '#lib/shared/library.svelte.ts': { library: { getCover: () => cover, setCover: (_id, value) => { cover = value; } } }
  }, { window: { dispatchEvent: () => {} }, CustomEvent: class {}, console: { warn() {} } });
  return { dialog, wait, cover: () => cover };
}
const settle = () => new Promise(setImmediate);

test('artwork save reports local persistence before a verified remote success', async () => {
  const { dialog, wait, cover } = await pendingCoverSync();
  dialog.select('data:image/jpeg;base64,AA==');
  dialog.save();
  assert.deepEqual(dialog.messages, ['library.coverSavedLocally']);
  assert.equal(cover(), 'data:image/jpeg;base64,AA==');
  wait.resolve();
  await settle();
  assert.deepEqual(dialog.messages, ['library.coverSavedLocally', 'library.coverSynced']);
  dialog.destroy();
});

test('unconfirmed and rejected artwork sync preserve the local image with distinct feedback', async () => {
  for (const [reason, expected] of [['cover_sync_unconfirmed:timeout', 'library.coverSyncUnconfirmed'], ['cover_sync_failed:rejected', 'library.coverSyncFailed']]) {
    const { dialog, wait, cover } = await pendingCoverSync();
    dialog.select('data:image/jpeg;base64,AA==');
    dialog.save();
    wait.reject(reason);
    await settle();
    assert.equal(cover(), 'data:image/jpeg;base64,AA==');
    assert.deepEqual(dialog.messages, ['library.coverSavedLocally', expected]);
    dialog.destroy();
  }
});

test('failed artwork reset reports reset-specific feedback and retains the local reset', async () => {
  const { dialog, wait, cover } = await pendingCoverSync('data:image/jpeg;base64,AA==');
  dialog.reset();
  assert.equal(cover(), null);
  assert.deepEqual(dialog.messages, ['library.coverResetLocally']);
  wait.reject('cover_sync_failed:rejected');
  await settle();
  assert.deepEqual(dialog.messages, ['library.coverResetLocally', 'library.coverResetSyncFailed']);
  assert.equal(cover(), null);
  dialog.destroy();
});

test('a late cloud failure from an old account does not announce an error in the new account', async () => {
  const { dialog, wait } = await pendingCoverSync();
  dialog.select('data:image/jpeg;base64,AA==');
  dialog.save();
  dialog.auth.epoch++;
  flush();
  wait.reject('cover_sync_failed:rejected');
  await settle();
  assert.deepEqual(dialog.messages, ['library.coverSavedLocally']);
  dialog.destroy();
});

test('editing a playlist renames it, updates description, and survives async track hydration', async () => {
  const updated = [];
  const renamed = [];
  const dispatched = [];
  const dialog = await load(
    'shared/dialogs/PlaylistCoverDialog.svelte',
    'export { save }; export function edit(title, desc) { titleInput = title; if (desc !== undefined) { descriptionInput = desc; descriptionDirty = true; } } export function state() { return { titleInput, descriptionInput, saving, error, canSave }; }',
    {
      '#lib/shared/api.ts': { api: { updatePlaylist: async (...args) => updated.push(args), setPlaylistCover: async () => {} } },
      '#lib/shared/library.svelte.ts': { library: { getCover: () => null, rename: (...args) => renamed.push(args) } }
    },
    { window: { dispatchEvent: (event) => dispatched.push(event) }, CustomEvent: class { constructor(type, init) { this.type = type; this.detail = init?.detail; } } }
  );
  assert.equal(dialog.state().titleInput, 'First');
  dialog.edit('Renamed Playlist', 'Evening mix');
  // Async tracks hydration must NOT reset the user's in-progress title or description edits.
  dialog.ui.coverDialog = { ...dialog.ui.coverDialog, playlistDescription: 'Old description', tracks: [{ id: 't1', title: 'Song', cover: 'https://img/1' }] };
  flush();
  assert.equal(dialog.state().titleInput, 'Renamed Playlist');
  assert.equal(dialog.state().descriptionInput, 'Evening mix');
  await dialog.save();
  assert.deepEqual(JSON.parse(JSON.stringify(updated)), [['one', { title: 'Renamed Playlist', description: 'Evening mix' }]]);
  assert.deepEqual(JSON.parse(JSON.stringify(renamed)), [['one', 'Renamed Playlist']]);
  assert.equal(dispatched[0].type, 'seaow:playlist-updated');
  assert.deepEqual(JSON.parse(JSON.stringify(dispatched[0].detail)), { id: 'one', title: 'Renamed Playlist', description: 'Evening mix' });
  assert.deepEqual(dialog.messages, ['library.playlistUpdated']);
  assert.equal(dialog.ui.coverDialog.open, false);
  dialog.destroy();
});

test('failed playlist rename keeps the dialog open and preserves edits for retry', async () => {
  const dialog = await load(
    'shared/dialogs/PlaylistCoverDialog.svelte',
    'export { save, close }; export function edit(title) { titleInput = title; } export function state() { return { titleInput, saving, error }; }',
    {
      '#lib/shared/api.ts': { api: { updatePlaylist: async () => { throw new Error('offline'); } } },
      '#lib/shared/library.svelte.ts': { library: { getCover: () => null, rename: () => {} } }
    },
    { console: { warn() {} } }
  );
  dialog.edit('Retry Name');
  await dialog.save();
  assert.equal(dialog.state().titleInput, 'Retry Name');
  assert.equal(dialog.state().error, 'save');
  assert.equal(dialog.state().saving, false);
  assert.equal(dialog.ui.coverDialog.open, true);
  dialog.destroy();
});

test('clearing the CSS editor stays empty until an explicit reset', async () => {
  const customCss = proxy({ text: '', set(value) { this.text = value; }, reset() { this.text = ''; } });
  const dialog = await load('desktop/dialogs/CssDialog.svelte', 'export { reset }; export function edit(value) { draft = value; customCss.set(value); } export function text() { return draft; }', {
    '#lib/desktop/customCss.svelte.ts': { customCss, MAX_CSS: 100000 },
    '#lib/desktop/originalCss.ts': { originalCss: 'body { color: white; }' },
    '#lib/desktop/preview.ts': { openPreview: async () => {} }
  });
  assert.equal(dialog.text(), 'body { color: white; }');
  dialog.edit('');
  flush();
  assert.equal(dialog.text(), '');
  dialog.reset();
  assert.equal(dialog.text(), 'body { color: white; }');
  dialog.destroy();
});

async function segments(value = 'b') {
  const selected = [];
  const focused = [];
  const control = await load('shared/ui/SegmentedButton.svelte', 'export { key }; export function setGroup(value) { group = value; } export function selectedTab() { return activeIndex; }', {}, {
    __props: { value, label: 'Quality', options: [{ id: 'a', label: 'A' }, { id: 'b', label: 'B' }, { id: 'c', label: 'C' }], onchange: (id) => selected.push(id) }
  });
  control.setGroup({ querySelectorAll: () => [0, 1, 2].map((index) => ({ focus: () => focused.push(index) })) });
  return { ...control, selected, focused };
}

const keyEvent = (key, extra = {}) => ({ key, defaultPrevented: false, isComposing: false, altKey: false, ctrlKey: false, metaKey: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this.stopped = true; }, ...extra });

test('segmented radios select and focus the next option, wrapping both directions', async () => {
  const control = await segments();
  const event = keyEvent('ArrowRight');
  control.key(event, 1);
  control.key(keyEvent('ArrowRight'), 2);
  control.key(keyEvent('ArrowLeft'), 0);
  assert.deepEqual(control.selected, ['c', 'a', 'c']);
  assert.deepEqual(control.focused, [2, 0, 2]);
  assert.equal(event.defaultPrevented, true);
  assert.equal(event.stopped, true);
  control.destroy();
});

test('segmented radios support Home/End and leave Tab, Space and modified keys native', async () => {
  const control = await segments();
  assert.equal(control.selectedTab(), 1);
  control.key(keyEvent('Home'), 1);
  control.key(keyEvent('End'), 0);
  for (const event of [keyEvent('Tab'), keyEvent(' '), keyEvent('ArrowRight', { ctrlKey: true }), keyEvent('ArrowLeft', { isComposing: true })]) control.key(event, 1);
  assert.deepEqual(control.selected, ['a', 'c']);
  assert.deepEqual(control.focused, [0, 2]);
  control.destroy();
  const unknown = await segments('unknown');
  assert.equal(unknown.selectedTab(), 0);
  unknown.destroy();
});

async function loadTsModule(relativePath, overrides = {}) {
  const file = new URL(relativePath, import.meta.url);
  const source = await readFile(file, 'utf8');
  const transpiled = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText;
  const code = compileModule(transpiled, { filename: file.pathname, generate: 'client' }).js.code;
  const context = vm.createContext({ console, setTimeout, clearTimeout, setInterval, clearInterval, localStorage: undefined });
  const linker = async (name) => {
    const values = overrides[name] ?? (name.startsWith('svelte/') ? await import(name) : null);
    assert.ok(values, `Mock missing: ${name}`);
    const syn = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context });
    return syn;
  };
  const mod = new vm.SourceTextModule(code, {
    context,
    importModuleDynamically: async (name) => {
      const syn = await linker(name);
      await syn.link(linker);
      await syn.evaluate();
      return syn;
    }
  });
  await mod.link(linker);
  let evaluation;
  const stop = effect_root(() => { evaluation = mod.evaluate(); });
  await evaluation;
  flush();
  return { ...mod.namespace, destroy: stop };
}

test('desktop channel fallback version matches tauri.conf.json and ignores unavailable app metadata', async () => {
  const conf = JSON.parse(await readFile(new URL('../../shell/tauri.conf.json', import.meta.url), 'utf8'));
  const { channel, destroy } = await loadTsModule('../src/lib/desktop/channel.svelte.ts', {
    '#lib/shared/settings.ts': { inTauri: true },
    '@tauri-apps/api/app': { getName: async () => '', getVersion: async () => '' }
  });
  assert.equal(channel.version, conf.version);
  await channel.init();
  assert.equal(channel.version, conf.version);
  destroy();
});

test('desktop updater install is single-flight and permits retry after failure', async () => {
  const firstInstall = deferred();
  const started = deferred();
  let calls = 0;
  const messages = [];
  const { updater, destroy } = await loadTsModule('../src/lib/desktop/updater.svelte.ts', {
    '#lib/shared/settings.ts': { inTauri: true, isAndroid: false },
    '#lib/shared/toast.svelte.ts': { toast: { show: (msg) => messages.push(msg) } },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '@tauri-apps/api/core': {
      invoke: async (cmd) => {
        if (cmd === 'update_install') {
          calls++;
          if (calls === 1) {
            started.resolve();
            return firstInstall.promise;
          }
        }
        return null;
      }
    }
  });
  const first = updater.install();
  const second = updater.install();
  await started.promise;
  assert.equal(updater.status, 'installing');
  assert.equal(calls, 1);
  await second;
  assert.equal(calls, 1);
  firstInstall.reject(new Error('network error'));
  await first;
  assert.equal(updater.status, 'failed');
  assert.deepEqual(messages, ['settings.updateFailed']);
  await updater.install();
  assert.equal(calls, 2);
  destroy();
});

test('playlist page reloads on auth.epoch change and prevents stale ensureAllLoaded cache writes', async () => {
  const fullTracks = deferred();
  const cachedCalls = [];
  const loadCalls = [];
  let capturedSignal = null;
  class MockPageLoader {
    status = 'ready';
    view = { id: 'PL1', title: 'Private', byline: '', hue: 0, cover: null, count: 1, stats: '', description: '', tracks: [{ id: 't1', title: 'One', artist: 'A', album: 'Al', duration: 10, hue: 0 }], shelves: [], continuation: 'CONT' };
    loadingMore = false;
    constructor() {}
    load(kind, id) {
      loadCalls.push(`${kind}:${id}`);
      return () => {};
    }
    applyEdit() {}
    async more() {}
  }
  const pageState = await load(
    '../../routes/playlist/[id]/+page.svelte',
    'export { ensureAllLoaded }; export function loaderState() { return { status: loader.status, view: loader.view }; }',
    {
      '$app/state': { page: { params: { id: 'PL1' } } },
      svelte: { onMount: () => {}, untrack },
      '#lib/shared/api.ts': {
        api: {
          playlistTracks: async (_id, signal) => {
            capturedSignal = signal;
            return fullTracks.promise;
          },
          setCached: (key, value) => cachedCalls.push({ key, value })
        }
      },
      '#lib/shared/membership.svelte.ts': {
        membership: { last: null, reconcile: (_id, tracks) => tracks, seed: () => {} },
        playlistKey: (value) => value
      },
      '#lib/icons/index.ts': { Heart: () => {}, ListMusic: () => {}, MicVocal: () => {} },
      '#lib/shared/library.svelte.ts': { library: { setServerCover: () => {}, normId: (value) => value } },
      '#lib/shared/page.svelte.ts': { PageLoader: MockPageLoader },
      '#lib/shared/player.svelte.ts': {
        player: { current: null, shuffle: false, queue: [], queueVersion: 0, index: 0, setOriginalQueue: () => {}, setQueue: () => {} },
        shuffle: (items) => items
      },
      '#lib/shared/search.svelte.ts': { filterRank: (items) => items, pageSearch: { use: () => () => {}, query: '' } },
      '#lib/shared/settings.ts': { isAndroid: false }
    },
    { AbortController, window: { addEventListener: () => {}, removeEventListener: () => {} } }
  );

  assert.deepEqual(loadCalls, ['playlist:PL1']);
  assert.ok(capturedSignal);
  assert.equal(capturedSignal.aborted, false);

  pageState.auth.epoch++;
  flush();

  assert.equal(capturedSignal.aborted, true);
  assert.deepEqual(loadCalls, ['playlist:PL1', 'playlist:PL1']);
  assert.equal(pageState.loaderState().view, null);
  assert.equal(pageState.loaderState().status, 'loading');

  fullTracks.resolve([{ id: 't1', title: 'One', artist: 'A', album: 'Al', duration: 10, hue: 0 }, { id: 't2', title: 'Two', artist: 'B', album: 'Al', duration: 10, hue: 0 }]);
  await Promise.resolve();
  await Promise.resolve();

  assert.equal(cachedCalls.length, 0);
  assert.equal(pageState.loaderState().view, null);
  pageState.destroy();
});

test('playlist page and CollectionHeader retain duplicate track occurrences during shuffled queue expansion and guard auth.epoch', async () => {
  const tracksInitial = [
    { id: 'dup', title: 'Dup', artist: 'A', album: 'Al', duration: 10, hue: 0 },
    { id: 'other', title: 'Other', artist: 'B', album: 'Al', duration: 10, hue: 0 }
  ];
  const tracksFull = [
    tracksInitial[0],
    tracksInitial[1],
    { id: 'dup', title: 'Dup', artist: 'A', album: 'Al', duration: 10, hue: 0 }
  ];
  const queueCalls = [];
  const originalQueueCalls = [];
  const fullDeferred = deferred();
  let mockLoader;
  class MockPageLoader {
    status = 'ready';
    view = { id: 'PL2', title: 'DupList', byline: '', hue: 0, cover: null, count: 3, stats: '', description: '', tracks: tracksInitial, shelves: [], continuation: 'CONT' };
    loadingMore = false;
    constructor() { mockLoader = this; }
    load() { return () => {}; }
    applyEdit() {}
    async more() {}
  }
  const playerMock = proxy({
    current: tracksInitial[0],
    shuffle: true,
    queue: tracksInitial,
    queueVersion: 7,
    index: 0,
    setOriginalQueue: (items) => originalQueueCalls.push(items),
    setQueue: (items, idx) => queueCalls.push({ items, idx })
  });
  const pageState = await load(
    '../../routes/playlist/[id]/+page.svelte',
    'export { ensureAllLoaded };',
    {
      '$app/state': { page: { params: { id: 'PL2' } } },
      svelte: { onMount: () => {}, untrack },
      '#lib/shared/api.ts': {
        api: {
          playlistTracks: async () => fullDeferred.promise,
          setCached: () => {}
        }
      },
      '#lib/shared/membership.svelte.ts': {
        membership: { last: null, reconcile: (_id, items) => items, seed: () => {} },
        playlistKey: (value) => value
      },
      '#lib/icons/index.ts': { Heart: () => {}, ListMusic: () => {}, MicVocal: () => {} },
      '#lib/shared/library.svelte.ts': { library: { setServerCover: () => {}, normId: (value) => value } },
      '#lib/shared/page.svelte.ts': { PageLoader: MockPageLoader },
      '#lib/shared/player.svelte.ts': { player: playerMock, shuffle: (items) => items },
      '#lib/shared/search.svelte.ts': { filterRank: (items) => items, pageSearch: { use: () => () => {}, query: '' } },
      '#lib/shared/settings.ts': { isAndroid: false }
    },
    { AbortController, window: { addEventListener: () => {}, removeEventListener: () => {} } }
  );
  assert.ok(mockLoader);
  fullDeferred.resolve(tracksFull);
  await new Promise((resolve) => setTimeout(resolve, 0));

  assert.equal(originalQueueCalls.length, 1);
  assert.equal(originalQueueCalls[0].length, 3);
  assert.equal(queueCalls.length, 1);
  assert.equal(queueCalls[0].items.length, 3);
  assert.equal(queueCalls[0].items.filter((item) => item.id === 'dup').length, 2);
  pageState.destroy();

  // Sibling check in CollectionHeader.handleShuffle (duplicate retention + auth.epoch cancellation)
  const headerQueueCalls = [];
  const headerPending = deferred();
  const headerPlayer = {
    current: tracksInitial[0],
    shuffle: true,
    queueVersion: 3,
    index: 0,
    playShuffled: () => {},
    setOriginalQueue: () => {},
    setQueue: (items, idx) => headerQueueCalls.push({ items, idx })
  };
  const header = await load(
    'shared/navigation/CollectionHeader.svelte',
    'export { handleShuffle };',
    {
      '#lib/shared/i18n.svelte.ts': { t: (key, args) => (args ? `${key}:${JSON.stringify(args)}` : key), tn: (key, count) => `${key}:${count}` },
      '#lib/icons/index.ts': { ArrowDown: () => {}, CircleCheck: () => {}, Ellipsis: () => {}, Pencil: () => {}, Play: () => {}, Shuffle: () => {} },
      '#lib/shared/api.ts': { api: { playlistTracks: async () => headerPending.promise } },
      '#lib/shared/library.svelte.ts': { library: { playlists: [], normId: (s) => s, getCover: () => null, hasPendingCover: () => false } },
      '#lib/shared/menu.svelte.ts': { menu: { openAt: () => {} } },
      '#lib/shared/menus.ts': { collectionMenu: () => [], tileMenu: () => [] },
      '#lib/shared/offline.svelte.ts': { offline: { getCollectionProgress: () => ({ registered: false, downloading: false, transferStarted: false, syncing: false, downloaded: false, reusedCount: 0 }), observeCollection: () => {} } },
      '#lib/shared/player.svelte.ts': { player: headerPlayer, shuffle: (items) => items }
    },
    { __props: { id: 'ART1', kind: 'Artist', title: 'Art', byline: 'Artist', hue: 0, tracks: tracksInitial, hasMore: true, playlistId: 'PL_ART' } }
  );
  const runShuffle = header.handleShuffle();
  headerPending.resolve(tracksFull);
  await runShuffle;
  assert.equal(headerQueueCalls.length, 1);
  assert.equal(headerQueueCalls[0].items.length, 3);
  assert.equal(headerQueueCalls[0].items.filter((item) => item.id === 'dup').length, 2);

  // Now verify auth.epoch change invalidates an in-flight CollectionHeader.handleShuffle
  const stalePending = deferred();
  let staleQueueCalls = 0;
  headerPlayer.setQueue = () => { staleQueueCalls++; };
  header.destroy();
  const header2 = await load(
    'shared/navigation/CollectionHeader.svelte',
    'export { handleShuffle };',
    {
      '#lib/shared/i18n.svelte.ts': { t: (key, args) => (args ? `${key}:${JSON.stringify(args)}` : key), tn: (key, count) => `${key}:${count}` },
      '#lib/icons/index.ts': { ArrowDown: () => {}, CircleCheck: () => {}, Ellipsis: () => {}, Pencil: () => {}, Play: () => {}, Shuffle: () => {} },
      '#lib/shared/api.ts': { api: { playlistTracks: async () => stalePending.promise } },
      '#lib/shared/library.svelte.ts': { library: { playlists: [], normId: (s) => s, getCover: () => null, hasPendingCover: () => false } },
      '#lib/shared/menu.svelte.ts': { menu: { openAt: () => {} } },
      '#lib/shared/menus.ts': { collectionMenu: () => [], tileMenu: () => [] },
      '#lib/shared/offline.svelte.ts': { offline: { getCollectionProgress: () => ({ registered: false, downloading: false, transferStarted: false, syncing: false, downloaded: false, reusedCount: 0 }), observeCollection: () => {} } },
      '#lib/shared/player.svelte.ts': { player: headerPlayer, shuffle: (items) => items }
    },
    { __props: { id: 'ART1', kind: 'Artist', title: 'Art', byline: 'Artist', hue: 0, tracks: tracksInitial, hasMore: true, playlistId: 'PL_ART' } }
  );
  const staleShuffle = header2.handleShuffle();
  header2.auth.epoch++;
  flush();
  stalePending.resolve(tracksFull);
  await staleShuffle;
  assert.equal(staleQueueCalls, 0);
  header2.destroy();
});
