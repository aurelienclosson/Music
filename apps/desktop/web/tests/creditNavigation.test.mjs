// Exercise the actual menu logic and rendered artist credits with platform boundaries mocked.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import { compile, compileModule } from 'svelte/compiler';
import { render } from 'svelte/server';
import ts from 'typescript';

const root = new URL('../src/lib/', import.meta.url);
async function evaluate(code, mocks, globals = {}) {
  const context = vm.createContext({ console, ...globals });
  const module = new vm.SourceTextModule(code, { context });
  await module.link(async (name) => {
    const exports = mocks[name] ?? (name.startsWith('svelte/') ? await import(name) : null);
    assert.ok(exports, `Missing boundary: ${name}`);
    return new vm.SyntheticModule(Object.keys(exports), function () {
      for (const [key, value] of Object.entries(exports)) this.setExport(key, value);
    }, { context });
  });
  await module.evaluate();
  return module.namespace;
}

const track = (changes = {}) => ({ id: 'video', title: 'Bad News', artist: 'Stellar, black gryph0n et baasik', album: 'Bad News', duration: 180, hue: 0, ...changes });
const href = (name, id) => `/artist/${encodeURIComponent(id || name.toLowerCase().replaceAll(' ', '-'))}`;
async function menus(inTauri) {
  const source = await readFile(new URL('shared/menus.ts', root), 'utf8');
  const ast = ts.createSourceFile('menus.ts', source, ts.ScriptTarget.ESNext, true);
  const iconImport = ast.statements.find((node) => ts.isImportDeclaration(node) && node.moduleSpecifier.text.endsWith('/icons/index.ts'));
  const icons = Object.fromEntries(iconImport.importClause.namedBindings.elements.map((node) => [node.name.text, () => {}]));
  const navigated = [];
  const module = await evaluate(ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText, {
    '$app/navigation': { goto: (url) => navigated.push(url) },
    '#lib/icons/index.ts': icons,
    '#lib/shared/api.ts': { api: {} },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/shared/library.svelte.ts': { library: {} },
    '#lib/shared/links.ts': { artistHref: href, YTM_ORIGIN: 'https://music.youtube.com', collectionUrl: () => '', trackUrl: () => '' },
    '#lib/shared/membership.svelte.ts': { membership: {} },
    '#lib/shared/mock.ts': { albumIdOf: () => 'demo-album' },
    '#lib/shared/offline.svelte.ts': { offline: { isDownloaded: () => false, isDownloading: () => false } },
    '#lib/shared/picker.svelte.ts': { playlistPicker: () => ({}), collectionPlaylistPicker: () => ({}) },
    '#lib/shared/player.svelte.ts': { player: {} },
    '#lib/shared/settings.ts': { inTauri },
    '#lib/shared/toast.svelte.ts': { toast: {} },
    '#lib/shared/ui.svelte.ts': { ui: { isLiked: () => false, carMode: false } }
  });
  return { ...module, navigated };
}

test('native track menus do not invent artist or album destinations from a name', async () => {
  const { trackMenu } = await menus(true);
  for (const changes of [{}, { artistId: ' ', albumId: ' ' }]) {
    const labels = Array.from(trackMenu(track(changes)), (item) => item.label);
    assert.ok(!labels.includes('menu.goToArtist'));
    assert.ok(!labels.includes('menu.goToAlbum'));
  }
});

test('native menus use structured artist ids and preserve podcast show destinations', async () => {
  const { trackMenu, navigated } = await menus(true);
  const items = trackMenu(track({ artistId: '', artists: [{ name: 'No destination', id: '' }, { name: 'Real credit', id: 'UC_artist' }], albumId: 'VLMPSP_show' }));
  items.find((item) => item.label === 'menu.goToArtist').onselect();
  items.find((item) => item.label === 'menu.goToAlbum').onselect();
  assert.deepEqual(navigated, ['/artist/UC_artist', '/playlist/MPSP_show']);
});

test('demo menus keep their named artist and album routes', async () => {
  const { trackMenu, navigated } = await menus(false);
  const items = trackMenu(track({ artist: 'Aster' }));
  items.find((item) => item.label === 'menu.goToArtist').onselect();
  items.find((item) => item.label === 'menu.goToAlbum').onselect();
  assert.deepEqual(navigated, ['/artist/aster', '/album/demo-album']);
});

async function artistMarkup(inTauri, value) {
  const source = await readFile(new URL('components/shared/ui/ArtistLinks.svelte', root), 'utf8');
  const code = compile(source, { generate: 'server', filename: 'ArtistLinks.svelte' }).js.code;
  const module = await evaluate(code, {
    '#lib/shared/links.ts': { artistHref: href },
    '#lib/shared/settings.ts': { inTauri }
  });
  return render(module.default, { props: { track: value, class: 'credits' } }).body;
}

test('native artist credits render text when the service provided no destination', async () => {
  const markup = await artistMarkup(true, track());
  assert.match(markup, /Stellar, black gryph0n et baasik/);
  assert.doesNotMatch(markup, /<a\b/);
});

test('a single structured artist credit retains its real link', async () => {
  const markup = await artistMarkup(true, track({ artists: [{ name: 'Stellar', id: 'UC_stellar' }] }));
  assert.match(markup, /href="\/artist\/UC_stellar"/);
  assert.match(markup, />Stellar<\//);
});

test('mixed credits link only the artists with actual ids', async () => {
  const markup = await artistMarkup(true, track({ artists: [{ name: 'Stellar', id: 'UC_stellar' }, { name: 'black gryph0n', id: '' }] }));
  assert.equal((markup.match(/<a\b/g) || []).length, 1);
  assert.match(markup, /black gryph0n/);
  assert.doesNotMatch(markup, /href="[^"]*black/);
});

test('demo artist names retain their links', async () => {
  assert.match(await artistMarkup(false, track({ artist: 'Aster' })), /href="\/artist\/aster"/);
});

test('long notifications have enough reading time and explicit durations remain supported', async () => {
  const source = await readFile(new URL('shared/toast.svelte.ts', root), 'utf8');
  const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
  const code = compileModule(plain, { generate: 'client', filename: 'toast.svelte.ts' }).js.code;
  const timers = [];
  const { toast } = await evaluate(code, {}, {
    setTimeout: (run, ms) => { const timer = { run, ms, cancelled: false }; timers.push(timer); return timer; },
    clearTimeout: (timer) => { if (timer) timer.cancelled = true; }
  });
  toast.show('Copied');
  assert.equal(timers[0].ms, 2600);
  toast.show('a'.repeat(120));
  assert.equal(timers[1].ms, 6000);
  assert.equal(timers[0].cancelled, true);
  toast.show('a'.repeat(1000));
  assert.equal(timers[2].ms, 10000);
  toast.show('Long notice', 4500);
  assert.equal(timers[3].ms, 4500);
  timers[3].run();
  assert.equal(toast.message, null);
});
