// Account actions and profile data exercise real modules; service responses are synthetic fixtures.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import { compile, compileModule } from 'svelte/compiler';
import { effect_root, flush, proxy } from 'svelte/internal/client';
import { render } from 'svelte/server';
import ts from 'typescript';

const channel = 'UCabcdefghijklmnopqrstuv';
const otherChannel = 'UCabcdefghijklmnopqrstuw';
const menuPath = 'src/lib/components/shared/auth/AccountMenu.svelte';
const profilePath = 'src/routes/profile/[id]/+page.svelte';
const read = (path) => readFile(new URL(`../${path}`, import.meta.url), 'utf8');
const plain = (source) => ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
const settle = async () => { await new Promise(setImmediate); flush(); };
const deferred = () => { let resolve; const promise = new Promise((done) => { resolve = done; }); return { promise, resolve }; };
const signedIn = { signedIn: true, switching: false, busy: false, name: 'Signed-in name', avatar: 'https://example.test/own-avatar', channelId: channel, plan: 'premium' };

async function evaluate(code, mocks, globals = {}, baseUrl = new URL('../src/lib/shared/api.ts', import.meta.url)) {
  const context = vm.createContext({ console, URL, DOMException, AbortController, setTimeout, clearTimeout, navigator: {}, ...globals });
  const dependencies = new Map();
  function linkDependency(name, referencing) {
    const key = name.startsWith('./') && referencing?.identifier?.startsWith('file:') ? new URL(name, referencing.identifier).href : name;
    if (dependencies.has(key)) return dependencies.get(key);
    const pending = (async () => {
      if (!mocks[name] && name.startsWith('./') && name.endsWith('.ts') && referencing?.identifier?.startsWith('file:')) {
        const targetUrl = new URL(name, referencing.identifier);
        const src = await readFile(targetUrl, 'utf8');
        const mod = new vm.SourceTextModule(plain(src), { context, identifier: targetUrl.href, importModuleDynamically: dynamicDependency });
        await mod.link(linkDependency);
        return mod;
      }
      const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : null);
      assert.ok(values, `Missing boundary: ${name}`);
      const boundary = new vm.SyntheticModule(Object.keys(values), function () {
        for (const [k, value] of Object.entries(values)) this.setExport(k, value);
      }, { context, identifier: name });
      await boundary.link(() => {});
      await boundary.evaluate();
      return boundary;
    })();
    dependencies.set(key, pending);
    return pending;
  }
  async function dynamicDependency(name, referencing) {
    const mod = await linkDependency(name, referencing);
    if (mod.status === 'linked') await mod.evaluate();
    return mod;
  }
  const module = new vm.SourceTextModule(code, { context, identifier: baseUrl.href, importModuleDynamically: dynamicDependency });
  await module.link(linkDependency);
  let evaluated;
  const destroy = effect_root(() => { evaluated = module.evaluate(); });
  await evaluated;
  flush();
  return { exports: module.namespace, destroy };
}

async function apiControl(response, inTauri = true) {
  const calls = [];
  const component = await evaluate(plain(await read('src/lib/shared/api.ts')), {
    '#lib/shared/links.ts': { artistHref: () => '/artist/unexpected' },
    '#lib/shared/catalog.ts': { hueOf: () => 0, preloadCovers() {}, tilesOf: (items) => items, toTile: (item) => item, toTrack: (item) => item },
    '#lib/shared/i18n.svelte.ts': { i18n: { locale: 'fr' }, t: (key) => key },
    '#lib/shared/mock.ts': { artist() { throw new Error('Unexpected demo artist'); }, collection() { throw new Error('Unexpected demo playlist'); }, lyricsDemo: [], quickPicks: [], remixes: [], shelves: [] },
    '#lib/shared/settings.ts': { inTauri },
    '#lib/shared/suggest.ts': { suggest: () => [] },
    '#lib/shared/offlineSync.ts': { notifyOfflineCollectionChanged() {} },
    '@tauri-apps/api/core': { invoke: async (command, args) => { calls.push({ command, args }); return response; } }
  });
  return { ...component, api: component.exports.api, calls };
}

function menuBoundaries(auth, service, android = false) {
  const ui = { expanded: true, libraryOpen: true };
  const mocks = {
    '#lib/icons/index.ts': Object.fromEntries(['History', 'ListMusic', 'LogIn', 'LogOut', 'Upload', 'UserRound'].map((name) => [name, () => {}])),
    './Avatar.svelte': { default() {} },
    '#lib/components/shared/ui/Popover.svelte': { default(renderer, props) { props.trigger(renderer, { toggle() {}, controls: 'account-menu' }); props.children(renderer, { close() {} }); } },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/desktop/accountServices.ts': { openAccountService: service },
    '#lib/shared/settings.ts': { isAndroid: android },
    '#lib/shared/ui.svelte.ts': { ui }
  };
  return { mocks, ui };
}

async function renderedMenu(auth = signedIn, android = false) {
  const source = await read(menuPath);
  const boundaries = menuBoundaries(auth, async () => {}, android);
  const component = await evaluate(compile(source, { filename: menuPath, generate: 'server' }).js.code, boundaries.mocks);
  try { return render(component.exports.default).body; } finally { component.destroy(); }
}

async function menuControl(service, auth = signedIn) {
  const source = (await read(menuPath)).match(/<script[^>]*>([\s\S]*?)<\/script>/)[1].replace(/\$props\(\)/g, '({})')
    + '\nexport const controller = { openService, get busy() { return serviceBusy; }, get error() { return serviceError; }, get open() { return open; }, get profileHref() { return profileHref; } };';
  const boundaries = menuBoundaries(auth, service);
  const component = await evaluate(compileModule(plain(source), { filename: 'AccountMenu.svelte.ts', generate: 'client' }).js.code, boundaries.mocks);
  return { ...component, ...boundaries, controller: component.exports.controller };
}

function profileBoundaries(id, auth, view, status = 'ready') {
  const instances = [], avatars = [], content = [], pages = [], opened = [];
  class PageLoader {
    constructor(kind, id) {
      this.kind = kind; this.id = id;
      this.state = proxy({ view, status, loadingMore: false });
      this.loads = []; instances.push(this);
    }
    get view() { return this.state.view; }
    get status() { return this.state.status; }
    get loadingMore() { return this.state.loadingMore; }
    load(kind, id) { this.loads.push({ kind, id }); return () => {}; }
    async more() { await this.next?.(); }
  }
  const page = proxy({ params: { id } });
  const mocks = {
    '$app/navigation': { goto: async () => {} },
    '$app/state': { page },
    '#lib/icons/index.ts': { ExternalLink() {}, UserRound() {} },
    '#lib/components/shared/auth/Avatar.svelte': { default(_renderer, value) { avatars.push(value); } },
    '#lib/components/shared/cards/Cover.svelte': { default() {} },
    '#lib/components/shared/cards/Shelves.svelte': { default(_renderer, value) { content.push(value); } },
    '#lib/components/shared/layout/EmptyState.svelte': { default(_renderer, value) { pages.push({ empty: value.title }); } },
    '#lib/components/shared/layout/PageState.svelte': { default(_renderer, value) { pages.push(value); } },
    '#lib/components/shared/tracks/TrackList.svelte': { default(_renderer, value) { content.push(value); } },
    '#lib/components/shared/ui/Button.svelte': { default() {} },
    '#lib/components/shared/ui/InfiniteScroll.svelte': { default() {} },
    '#lib/components/mobile/ui/MobileQuickPlayCover.svelte': { default() {} },
    '#lib/components/mobile/ui/MobileTrackRow.svelte': { default() {} },
    '#lib/components/mobile/ui/PhosphorIcon.svelte': { default() {} },
    '#lib/mobile/tileActions.ts': { openMobileTileActions() {} },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/shared/links.ts': { YTM_ORIGIN: 'https://music.youtube.com', tileHref: () => undefined },
    '#lib/shared/offline.svelte.ts': { offline: { collectionStatus: () => ({ state: 'none' }) } },
    '#lib/shared/open.ts': { openExternal: async (url) => opened.push(url) },
    '#lib/shared/page.svelte.ts': { PageLoader },
    '#lib/shared/play.ts': { playTile: async () => {} },
    '#lib/shared/player.svelte.ts': { player: { play() {} } },
    '#lib/shared/ui.svelte.ts': { ui: { mobile: false } }
  };
  return { mocks, instances, avatars, content, pages, opened, page };
}
const emptyView = { id: channel, kind: 'profile', title: '', cover: null, description: '', stats: '', tracks: [], shelves: [], continuation: null };

async function renderedProfile({ id = channel, auth = signedIn, view = emptyView, status = 'ready' } = {}) {
  const boundaries = profileBoundaries(id, auth, view, status);
  const component = await evaluate(compile(await read(profilePath), { filename: profilePath, generate: 'server' }).js.code, boundaries.mocks);
  try { return { ...boundaries, html: render(component.exports.default).body }; } finally { component.destroy(); }
}

test('native profile requests preserve server identity and playlists without artist enrichment', async () => {
  const response = { header: { title: 'Actual profile', cover: 'https://example.test/profile', artist: 'Not an artist credit', artistId: 'UCtrap' }, tracks: [], shelves: [{ title: 'Published playlists', entries: [{ kind: 'playlist', id: 'PLpublic', title: 'Public list' }] }], songsPlaylistId: 'PLartistTrap', continuation: null };
  const control = await apiControl(response);
  try {
    const view = await control.api.page('profile', channel);
    assert.equal(control.calls.length, 1);
    assert.equal(control.calls[0].command, 'ytm_page');
    assert.equal(control.calls[0].args.kind, 'profile');
    assert.equal(control.calls[0].args.id, channel);
    assert.equal(view.title, 'Actual profile');
    assert.equal(view.byline, '');
    assert.equal(view.bylineHref, undefined);
    assert.equal(view.songsPlaylistId, undefined);
    assert.equal(view.shelves[0].tiles[0].id, 'PLpublic');
  } finally { control.destroy(); }
});

test('profile route prewarming rejects malformed channels and browser demo never substitutes a private playlist', async () => {
  const control = await apiControl({ tracks: [], shelves: [] });
  try {
    control.api.prefetchRoute('/profile/UCshort');
    await settle();
    assert.equal(control.calls.length, 0);
    control.api.prefetchRoute(`/profile/${channel}`);
    await settle();
    assert.equal(control.calls.length, 1);
    assert.equal(control.calls[0].args.kind, 'profile');
  } finally { control.destroy(); }
  const demo = await apiControl(null, false);
  try {
    const view = await demo.api.page('profile', channel);
    assert.equal(view.kind, 'profile');
    assert.equal(view.tracks.length, 0);
    assert.equal(view.shelves.length, 0);
    assert.equal(view.title, '');
  } finally { demo.destroy(); }
});

test('account menu links a valid profile and transfer, with no upload entry or Premium badge', async () => {
  const html = await renderedMenu();
  assert.match(html, new RegExp(`href="/profile/${channel}"`));
  assert.doesNotMatch(html, /account.uploadMusic/);
  assert.match(html, /account.transferPlaylists/);
  assert.doesNotMatch(html, /Premium|premium/);
  const android = await renderedMenu(signedIn, true);
  assert.doesNotMatch(android, /account.uploadMusic/);
  assert.match(android, /account.transferPlaylists/);
  const unknown = await renderedMenu({ ...signedIn, channelId: null });
  assert.match(unknown, /account.viewProfile/);
  assert.doesNotMatch(unknown, /href="\/profile\//);
  const guest = await renderedMenu({ ...signedIn, signedIn: false, channelId: null });
  assert.doesNotMatch(guest, /account.viewProfile|account.uploadMusic|account.transferPlaylists/);
});

test('official account actions close overlays, ignore repeated activation and restore availability after failure', async () => {
  const pending = deferred(), calls = [];
  const control = await menuControl((action) => { calls.push(action); return pending.promise; });
  let closed = 0;
  try {
    const request = control.controller.openService('transfer', () => closed++);
    await control.controller.openService('profile', () => closed++);
    assert.equal(closed, 0);
    assert.deepEqual(calls, ['transfer']);
    assert.equal(control.ui.expanded, true);
    assert.equal(control.ui.libraryOpen, true);
    assert.equal(control.controller.busy, true);
    pending.resolve(); await request;
    assert.equal(closed, 1);
    assert.equal(control.ui.expanded, false);
    assert.equal(control.ui.libraryOpen, false);
    assert.equal(control.controller.busy, false);
  } finally { control.destroy(); }
  const failed = await menuControl(async () => { throw new Error('window unavailable'); });
  try {
    await failed.controller.openService('profile', () => {});
    assert.equal(failed.controller.error, true);
    assert.equal(failed.controller.open, true);
    assert.equal(failed.ui.expanded, true);
    assert.equal(failed.controller.busy, false);
  } finally { failed.destroy(); }
});

test('own profile falls back to the account identity without leaking it into another channel', async () => {
  const own = await renderedProfile();
  assert.equal(own.instances[0].kind, 'profile');
  assert.match(own.html, /Signed-in name/);
  assert.equal(own.avatars[0].src, signedIn.avatar);
  assert.equal(own.pages[0].empty, 'profile.emptyTitle');
  const other = await renderedProfile({ id: otherChannel });
  assert.doesNotMatch(other.html, /Signed-in name/);
  assert.equal(other.avatars[0].src, null);
  const actual = await renderedProfile({ view: { ...emptyView, title: 'Server name', cover: 'https://example.test/server-avatar', shelves: [{ title: 'Actual lists', tiles: [{ id: 'PLpublic' }], tracks: null }] } });
  assert.match(actual.html, /Server name/);
  assert.doesNotMatch(actual.html, /Signed-in name/);
  assert.equal(actual.avatars[0].src, 'https://example.test/server-avatar');
  assert.equal(actual.content[0].shelves[0].tiles[0].id, 'PLpublic');
});

test('profile loading and error remain distinct from an empty successful page', async () => {
  for (const status of ['loading', 'error']) {
    const result = await renderedProfile({ view: null, status });
    assert.equal(result.pages[0].status, status);
    assert.equal(result.pages[0].empty, undefined);
    assert.equal(result.avatars.length, 0);
    assert.equal(typeof result.pages[0].onretry, 'function');
  }
});

test('profile retry reloads the profile kind and continuation failures can be explicitly retried', async () => {
  const boundaries = profileBoundaries(channel, signedIn, { ...emptyView, continuation: 'next' });
  const script = (await read(profilePath)).match(/<script[^>]*>([\s\S]*?)<\/script>/)[1]
    + '\nexport const controller = { retry, loadMore, openOfficialProfile, get error() { return moreError; } };';
  const component = await evaluate(compileModule(plain(script), { filename: 'ProfilePage.svelte.ts', generate: 'client' }).js.code, boundaries.mocks);
  try {
    const loader = boundaries.instances[0];
    const control = component.exports.controller;
    assert.equal(loader.loads[0].kind, 'profile');
    control.retry(); flush();
    assert.equal(loader.loads.length, 2);
    await control.loadMore();
    assert.equal(control.error, true);
    loader.next = async () => { loader.state.view.continuation = null; };
    await control.loadMore();
    assert.equal(control.error, false);
    control.openOfficialProfile();
    assert.deepEqual(boundaries.opened, [`https://music.youtube.com/channel/${channel}`]);
  } finally { component.destroy(); }
});
