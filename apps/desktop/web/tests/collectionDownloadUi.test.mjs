// Exercise actual collection controls and preparation handlers with service boundaries mocked.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import { compile, compileModule } from 'svelte/compiler';
import { effect_root, flush, proxy, untrack } from 'svelte/internal/client';
import { render } from 'svelte/server';
import ts from 'typescript';

const headerPath = 'src/lib/components/shared/navigation/CollectionHeader.svelte';
const libraryPath = 'src/routes/library/+page.svelte';
const read = (path) => readFile(new URL(`../${path}`, import.meta.url), 'utf8');
const headerMarkup = await read(headerPath);
const serverCode = compile(headerMarkup, { filename: headerPath, generate: 'server' }).js.code;
const track = (id) => ({ id, title: id, artist: '', duration: 120, hue: 0 });
const props = { id: 'PLcollection', title: 'Collection', kind: 'kind.playlist', byline: '', hue: 0, tracks: [track('one')] };
const progress = (values = {}) => ({
  state: 'none', registered: false, downloaded: false, downloading: false, syncing: false, transferStarted: false,
  percent: 0, downloadedCount: 0, totalCount: 80, reusedCount: 0,
  transferDownloadedCount: 0, transferTotalCount: 80, ...values
});
const deferred = () => {
  let resolve;
  const promise = new Promise((done) => { resolve = done; });
  return { promise, resolve };
};
const t = (key, values) => values ? `${key}:${values.n}/${values.total}` : key;
const tn = (key, n) => `${key}:${n}`;

function boundaries(status, api = {}, toggleCollection = async () => {}) {
  return {
    '#lib/shared/api.ts': { api: {
      getCached: () => ({ tracks: [track('one')], continuation: 'more' }),
      setCached() {}, ...api
    }, isAbort: () => false },
    '#lib/shared/auth.svelte.ts': { auth: { epoch: 0 } },
    '#lib/shared/i18n.svelte.ts': { t, tn, i18n: { locale: 'fr' } },
    '#lib/shared/library.svelte.ts': { library: { playlists: [], shown: [], normId: (id) => id, getCover: () => null, hasPendingCover: () => false } },
    '#lib/shared/membership.svelte.ts': { membership: { last: null, reconcile: (_id, tracks) => tracks }, playlistKey: (id) => id },
    '#lib/shared/menu.svelte.ts': { menu: {} },
    '#lib/shared/menus.ts': { collectionMenu: () => [], tileMenu: () => [] },
    '#lib/shared/offline.svelte.ts': { offline: { tracks: [], collections: [], queueIds: [], getCollectionProgress: () => status, toggleCollection, observeCollection() {} } },
    '#lib/shared/player.svelte.ts': { player: {}, shuffle: (tracks) => tracks },
    '#lib/shared/settings.ts': { inTauri: true, isAndroid: false },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } },
    '#lib/shared/ui.svelte.ts': { ui: {} },
    '#lib/mobile/darkMode.svelte.ts': { mobileDark: { dark: true } },
    '#lib/components/shared/ui/ImmersiveCoverStage.svelte': { default: () => {} },
    '#lib/components/shared/ui/ProgressRing.svelte': { default: () => {} },
    '#lib/components/shared/ui/Button.svelte': { default: () => {} },
    '#lib/components/shared/cards/Cover.svelte': { default: () => {} },
    '#lib/icons/index.ts': Object.fromEntries(['ArrowDown', 'CircleCheck', 'Ellipsis', 'Pencil', 'Play', 'Shuffle', 'Heart', 'ListMusic', 'MicVocal', 'Search', 'X', 'Plus'].map((name) => [name, () => {}]))
  };
}

async function evaluate(code, mocks, globals = {}) {
  const context = vm.createContext({ console, AbortController, ...globals });
  const cache = new Map();
  const linkBoundary = (name) => {
    if (cache.has(name)) return cache.get(name);
    const pending = (async () => {
      if (
        !mocks[name] &&
        (name === '#lib/shared/libraryData.ts' ||
          name === '#lib/shared/libraryDrag.ts' ||
          name === '#lib/shared/catalog.ts' ||
          name === '#lib/shared/coverPalette.ts' ||
          name === '#lib/components/desktop/views/immersiveArtwork.ts')
      ) {
        const depUrl = new URL(`../src/lib/${name.slice(5)}`, import.meta.url);
        const depSrc = await readFile(depUrl, 'utf8');
        const depCode = ts.transpileModule(depSrc, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
        const mod = new vm.SourceTextModule(depCode, { context, identifier: depUrl.href });
        await mod.link(linkBoundary);
        return mod;
      }
      const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : null);
      assert.ok(values, `Missing boundary: ${name}`);
      return new vm.SyntheticModule(Object.keys(values), function () {
        for (const [key, value] of Object.entries(values)) this.setExport(key, value);
      }, { context });
    })();
    cache.set(name, pending);
    return pending;
  };
  const module = new vm.SourceTextModule(code, { context });
  await module.link(linkBoundary);
  let evaluated;
  const destroy = effect_root(() => { evaluated = module.evaluate(); });
  await evaluated;
  flush();
  return { exports: module.namespace, destroy };
}

async function renderedHeader(status, overrides = {}) {
  const icons = [], rings = [];
  const mocks = boundaries(status);
  mocks['#lib/icons/index.ts'] = Object.fromEntries(['ArrowDown', 'CircleCheck', 'Ellipsis', 'Pencil', 'Play', 'Shuffle'].map((name) => [name, () => icons.push(name)]));
  for (const component of ['Button', 'Cover', 'ImmersiveCoverStage', 'ProgressRing']) {
    const folder = component === 'Cover' ? 'cards' : 'ui';
    mocks[`#lib/components/shared/${folder}/${component}.svelte`] = {
      default: (_renderer, value) => { if (component === 'ProgressRing') rings.push(value); }
    };
  }
  const component = await evaluate(serverCode, mocks);
  try {
    return { html: render(component.exports.default, { props: { ...props, ...overrides } }).body, icons, rings };
  } finally { component.destroy(); }
}

async function downloadControl(path, { status = progress(), api, toggleCollection, overrides = {} } = {}) {
  const header = path === headerPath;
  const script = (await read(path)).match(/<script[^>]*>([\s\S]*?)<\/script>/)[1].replace(/\$props\(\)/g, 'testProps');
  const exports = header
    ? 'export const controller = { download: handleDownload, get state() { return { busy: loadingDownload, preparing: preparingDownload, active: downloadingCollection, action: downloadAction }; } };'
    : 'export const controller = { download: handleLikedDownload, get state() { return { busy: loadingLikedDownload, preparing: preparingLikedDownload, active: downloadingLikedCollection, action: likedDownloadAction }; } };';
  const plain = ts.transpileModule(script + '\n' + exports, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
  const code = compileModule(plain, { filename: path + '.ts', generate: 'client' }).js.code;
  const reactiveStatus = proxy(status);
  const mocks = boundaries(reactiveStatus, api, toggleCollection);
  mocks.svelte = { untrack };
  const component = await evaluate(code, mocks, { testProps: { ...props, ...overrides }, navigator: { onLine: true } });
  return { ...component, controller: component.exports.controller, status: reactiveStatus };
}

test('idle collections keep a download arrow and expose no progress counter', async () => {
  const result = await renderedHeader(progress({ reusedCount: 30, transferTotalCount: 50 }));
  assert.ok(result.icons.includes('ArrowDown'));
  assert.ok(!result.icons.includes('CircleCheck'));
  assert.equal(result.rings.length, 0);
  assert.match(result.html, /aria-label="offline.download"/);
  assert.doesNotMatch(result.html, /aria-live="polite"/);
  assert.match(result.html, /aria-describedby="collection-download-hint-PLcollection"/);
  assert.match(result.html, /offline.reusedTracks:30/);
});

test('playlist, album, podcast and liked collections display job counts excluding reused tracks', async () => {
  for (const overrides of [props, { id: 'MPREalbum', kind: 'kind.album' }, { id: 'MPSPpodcast', kind: 'kind.podcast' }, { id: 'LM' }]) {
    const result = await renderedHeader(progress({
      state: 'downloading', registered: true, downloading: true, transferStarted: true,
      percent: 41, downloadedCount: 50, reusedCount: 30, transferDownloadedCount: 20, transferTotalCount: 50
    }), overrides);
    assert.equal(result.rings.length, 1);
    assert.equal(result.rings[0].percent, 41);
    assert.equal(result.rings[0].indeterminate, false);
    assert.match(result.html, /20\s*\/\s*50/);
    assert.doesNotMatch(result.html, /50\s*\/\s*80/);
    assert.match(result.html, /aria-label="offline.cancelDownload"/);
    assert.match(result.html, /role="status" aria-live="polite" aria-atomic="true"/);
    assert.ok(!result.icons.includes('CircleCheck'));
  }
});

test('a 100 percent byte event still shows the ring until offline storage confirms completion', async () => {
  const pending = await renderedHeader(progress({ state: 'downloading', downloading: true, transferStarted: true, percent: 100, transferDownloadedCount: 49, transferTotalCount: 50 }));
  assert.equal(pending.rings.length, 1);
  assert.ok(!pending.icons.includes('CircleCheck'));
  const complete = await renderedHeader(progress({ state: 'downloaded', registered: true, downloaded: true, percent: 100, downloadedCount: 80 }));
  assert.ok(complete.icons.includes('CircleCheck'));
  assert.equal(complete.rings.length, 0);
  assert.match(complete.html, /aria-label="offline.remove"/);
  assert.doesNotMatch(complete.html, /aria-live="polite"/);
});

test('a queue belonging to another collection never creates a counter or a cancel action here', async () => {
  const result = await renderedHeader(progress({ downloading: true, transferStarted: false, percent: 60 }));
  assert.ok(result.icons.includes('ArrowDown'));
  assert.equal(result.rings.length, 0);
  assert.match(result.html, /aria-label="offline.download"/);
  assert.doesNotMatch(result.html, /aria-live="polite"/);
});

test('an automatic membership refresh exposes an indeterminate control without an old transfer counter', async () => {
  const result = await renderedHeader(progress({
    registered: true, syncing: true, transferTotalCount: 2, transferDownloadedCount: 2
  }));
  assert.equal(result.rings.length, 1);
  assert.equal(result.rings[0].indeterminate, true);
  assert.ok(!result.icons.includes('CircleCheck'));
  assert.match(result.html, /aria-label="offline.cancelDownload"/);
  assert.match(result.html, /aria-pressed="true"/);
  assert.doesNotMatch(result.html, /aria-live="polite"/);
});

test('a fully saved pin keeps its check during routine refresh and an empty pin remains removable', async () => {
  for (const overrides of [{}, { tracks: [] }]) {
    const result = await renderedHeader(progress({ registered: true, downloaded: true, syncing: true }), overrides);
    assert.ok(result.icons.includes('CircleCheck'));
    assert.equal(result.rings.length, 0);
    assert.match(result.html, /aria-label="offline.remove"/);
    assert.match(result.html, /aria-pressed="true"/);
  }
});

test('unknown job totals stay indeterminate and percentage changes do not update live counter content', async () => {
  const unknown = await renderedHeader(progress({ downloading: true, transferStarted: true, transferTotalCount: 0 }));
  assert.equal(unknown.rings[0].indeterminate, true);
  assert.doesNotMatch(unknown.html, /aria-live="polite"/);
  const active = progress({ downloading: true, transferStarted: true, percent: 20, transferDownloadedCount: 9, transferTotalCount: 50 });
  const first = await renderedHeader(active);
  const second = await renderedHeader({ ...active, percent: 21 });
  assert.equal(first.html, second.html);
  assert.notEqual(first.rings[0].percent, second.rings[0].percent);
});

test('a paginated collection stays indeterminate while its complete list loads and then starts one download', async () => {
  const full = deferred(), calls = [];
  const control = await downloadControl(headerPath, {
    overrides: { hasMore: true }, api: { playlistTracks: () => full.promise },
    toggleCollection: async (request) => calls.push(request)
  });
  try {
    const request = control.controller.download();
    assert.equal(control.controller.state.preparing, true);
    assert.equal(control.controller.state.active, false);
    assert.equal(control.controller.state.action, 'offline.preparingDownload');
    await control.controller.download();
    assert.equal(calls.length, 0);
    full.resolve([track('one'), track('two')]);
    await request;
    assert.equal(calls.length, 1);
    assert.equal(calls[0].tracks.length, 2);
    assert.equal(control.controller.state.busy, false);
  } finally { control.destroy(); }
});

test('liked-song native preparation exposes no partial-page job until the actual transfer starts', async () => {
  const preparing = deferred(), calls = [];
  const control = await downloadControl(libraryPath, { toggleCollection: (request) => { calls.push(request); return preparing.promise; } });
  try {
    const request = control.controller.download();
    assert.equal(control.controller.state.preparing, true);
    assert.equal(control.controller.state.active, false);
    assert.equal(control.controller.state.action, 'offline.preparingDownload');
    assert.equal(calls[0].tracks, undefined);
    Object.assign(control.status, { downloading: true, transferStarted: true, reusedCount: 30, transferDownloadedCount: 0, transferTotalCount: 50 });
    flush();
    assert.equal(control.controller.state.preparing, false);
    assert.equal(control.controller.state.active, true);
    assert.equal(control.controller.state.action, 'offline.cancelDownload');
    preparing.resolve();
    await request;
    assert.equal(control.controller.state.busy, false);
  } finally { control.destroy(); }
});

test('clicking the confirmed collection check uses the existing complete-collection removal toggle', async () => {
  const calls = [];
  const control = await downloadControl(headerPath, {
    status: progress({ registered: true, downloaded: true, percent: 100 }),
    toggleCollection: async (request) => calls.push(request)
  });
  try {
    assert.equal(control.controller.state.action, 'offline.remove');
    await control.controller.download();
    assert.equal(calls.length, 1);
    assert.equal(calls[0].id, props.id);
    assert.equal(calls[0].kind, 'playlist');
    assert.equal(control.controller.state.busy, false);
  } finally { control.destroy(); }
});
