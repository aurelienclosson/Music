// Render the real Svelte rows/ring with service boundaries; no media, downloads or DOM emulator.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import { compile } from 'svelte/compiler';
import { render } from 'svelte/server';

const root = new URL('../src/lib/', import.meta.url);
const track = id => ({ id: String(id), title: `Song ${id}`, artist: `Artist ${id}`, duration: 120, hue: 0 });
const translate = (key, args) => ({
  'offline.downloaded': 'Downloaded', 'offline.queued': 'Waiting to download',
  'offline.download': 'Download', 'offline.remove': 'Remove download'
}[key] ?? (key === 'offline.trackProgress' ? `Downloading: ${args.percent}%` : key));

async function harness({ states = new Map(), density = 'comfortable', android = false, desktop = true } = {}) {
  const lookedUp = [], downloads = [];
  const context = vm.createContext({ console, setTimeout, clearTimeout,
    window: { matchMedia: () => ({ matches: desktop }) }
  });
  const modules = new Map();
  const noop = () => {};
  const player = { current: null, playing: false, prefetch: noop };
  const mocks = {
    svelte: { onMount: noop, onDestroy: noop, tick: () => Promise.resolve(), untrack: fn => fn() },
    '#lib/shared/i18n.svelte.ts': { i18n: { locale: 'en' }, t: translate },
    '#lib/shared/offline.svelte.ts': { offline: {
      trackDownloadState(id) { lookedUp.push(id); return states.get(id) ?? { state: 'none', percent: 0 }; },
      getTrack: () => null, toggleTrack: value => downloads.push(value.id)
    } },
    '#lib/shared/player.svelte.ts': { player },
    '#lib/shared/ui.svelte.ts': { ui: { displayDensity: density, isLiked: () => false } },
    '#lib/shared/settings.ts': { isAndroid: android, inTauri: true },
    '#lib/shared/mock.ts': { fmt: () => '2:00' },
    '#lib/shared/menu.svelte.ts': { menu: {} },
    '#lib/shared/menus.ts': { trackMenu: noop, playlistMenu: noop },
    '#lib/shared/picker.svelte.ts': { isTrackInAnyPlaylist: () => false },
    '#lib/shared/search.svelte.ts': { pageSearch: { suggestionsBottom: 0, query: '' } },
    '#lib/shared/links.ts': { artistHref: () => '/artist/test' }
  };

  async function component(name) {
    if (modules.has(name)) return modules.get(name);
    const filename = new URL(name, root);
    const code = compile(await readFile(filename, 'utf8'), { filename: filename.pathname, generate: 'server' }).js.code;
    const module = new vm.SourceTextModule(code, { context, identifier: filename.href });
    modules.set(name, module);
    await module.link(dependency);
    await module.evaluate();
    return module;
  }

  async function dependency(name) {
    if (name === '#lib/components/shared/ui/ProgressRing.svelte') return component('components/shared/ui/ProgressRing.svelte');
    if (name === '#lib/components/shared/ui/ArtistLinks.svelte') return component('components/shared/ui/ArtistLinks.svelte');
    if (name === './Icon.svelte') return component('icons/Icon.svelte');
    if (modules.has(name)) return modules.get(name);
    let values = mocks[name];
    if (name === '#lib/icons/index.ts') {
      const check = (await component('icons/CircleCheck.svelte')).namespace.default;
      values = Object.fromEntries(['ArrowDown', 'ArrowUp', 'Ellipsis', 'Heart', 'Pause', 'Play'].map(key => [key, noop]));
      values.CircleCheck = check;
    }
    values ??= name.startsWith('svelte/') ? await import(name) : name.endsWith('.svelte') ? { default: noop } : null;
    assert.ok(values, `Missing service boundary: ${name}`);
    const module = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context, identifier: name });
    modules.set(name, module);
    await module.link(() => { throw new Error('Unexpected nested service import'); });
    await module.evaluate();
    return module;
  }

  return { lookedUp, downloads, async markup(name, props) {
    const module = await component(name);
    return render(module.namespace.default, { props }).body;
  } };
}

const table = 'components/shared/tracks/TrackList.svelte';
const row = 'components/shared/tracks/TrackRow.svelte';
const ring = 'components/shared/ui/ProgressRing.svelte';
const checks = markup => (markup.match(/d="m421-389-/g) ?? []).length;

test('1,478 queued titles render only the virtual window, with fixed waiting indicators and no fake percentages', async () => {
  const states = new Map(Array.from({ length: 1478 }, (_, i) => [String(i), { state: 'queued', percent: 0 }]));
  const h = await harness({ states });
  const markup = await h.markup(table, { tracks: Array.from({ length: 1478 }, (_, i) => track(i)) });
  assert.equal((markup.match(/data-track-index=/g) ?? []).length, 30);
  assert.equal(h.lookedUp.length, 30, 'status is looked up only for mounted rows');
  assert.match(markup, /aria-rowcount="1479"/);
  assert.equal((markup.match(/aria-label="Waiting to download"/g) ?? []).length, 30);
  assert.doesNotMatch(markup, /aria-valuenow|stroke-dasharray|class="indeterminate/);
  assert.equal(checks(markup), 0);
  assert.deepEqual(h.downloads, []);
});

test('sparse download states preserve covers/artist credits and distinguish active 100% from confirmed completion', async () => {
  const states = new Map([
    ['0', { state: 'queued', percent: 0 }], ['1', { state: 'downloading', percent: 46 }],
    ['2', { state: 'downloaded', percent: 100 }], ['3', { state: 'downloading', percent: 100 }],
    ['100', { state: 'downloaded', percent: 100 }]
  ]);
  const h = await harness({ states });
  const markup = await h.markup(table, { tracks: Array.from({ length: 1478 }, (_, i) => track(i)) });
  assert.equal((markup.match(/role="progressbar"/g) ?? []).length, 2);
  assert.match(markup, /aria-valuenow="46"/);
  assert.match(markup, /stroke-dasharray="46 100"/);
  assert.match(markup, /aria-valuenow="100"/);
  assert.equal(checks(markup), 1, 'only a confirmed file receives the completed icon');
  assert.match(markup, /Artist 1/);
  assert.match(markup, /Song 2/);
  assert.doesNotMatch(markup, /Artist 100/);
  assert.equal(h.lookedUp.length, 30);
});

test('track-table geometry remains 56px compact, 72px comfortable and 72px on Android', async () => {
  for (const [options, expected] of [[{ density: 'compact' }, 56], [{ density: 'comfortable' }, 72], [{ density: 'compact', android: true }, 72], [{ density: 'compact', desktop: false }, 72]]) {
    const h = await harness({ ...options, states: new Map([['one', { state: 'downloading', percent: 28 }]]) });
    const markup = await h.markup(table, { tracks: [track('one')] });
    assert.match(markup, new RegExp(`height: ${expected}px`));
    assert.match(markup, /aria-valuenow="28"/);
  }
});

test('shelf actions retain their remove action and expose actual progress instead of a spinner', async () => {
  for (const state of [{ state: 'queued', percent: 0 }, { state: 'downloading', percent: 63 }, { state: 'downloading', percent: 100 }]) {
    const h = await harness({ states: new Map([['one', state]]) });
    const markup = await h.markup(row, { track: track('one'), onplay() {} });
    assert.match(markup, new RegExp(`aria-label="Remove download, ${state.state === 'queued' ? 'Waiting to download' : `Downloading: ${state.percent}%`}"`));
    assert.equal(checks(markup), 0);
    assert.doesNotMatch(markup, /animate-spin/);
    assert.match(markup, /Artist one/);
    assert.deepEqual(h.downloads, []);
  }
});

test('completed shelves keep a visible action state while ordinary titles have no download status', async () => {
  const completed = await harness({ states: new Map([['one', { state: 'downloaded', percent: 100 }]]) });
  const markup = await completed.markup(row, { track: track('one'), onplay() {} });
  assert.match(markup, /aria-label="Remove download, Downloaded"/);
  assert.match(markup, /aria-pressed="true"/);
  const action = markup.match(/<button[^>]*aria-label="Remove download, Downloaded"[^>]*>/)?.[0];
  assert.ok(action);
  assert.doesNotMatch(action, /opacity-0|group-hover/);
  assert.ok(checks(markup) > 0);
  const ordinary = await harness();
  const plain = await ordinary.markup(table, { tracks: [track('none')] });
  assert.doesNotMatch(plain, /role="progressbar"|aria-valuenow|stroke-dasharray|aria-label="Downloaded"/);
});

test('ring clamps malformed values and waiting takes priority over an indeterminate animation', async () => {
  const h = await harness();
  for (const [percent, expected] of [[-40, 0], [150, 100], [NaN, 0], [Infinity, 0], [37.5, 37.5]]) {
    const markup = await h.markup(ring, { percent });
    assert.match(markup, new RegExp(`stroke-dasharray="${expected} 100"`));
    assert.match(markup, /aria-hidden="true"/);
  }
  const waiting = await h.markup(ring, { queued: true, indeterminate: true, percent: 80 });
  assert.match(waiting, /d="M12 7v5l3 2"/);
  assert.doesNotMatch(waiting, /stroke-dasharray|class="indeterminate/);
});
