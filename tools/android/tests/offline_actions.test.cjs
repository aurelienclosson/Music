const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');
const { test } = require('node:test');

const repo = path.resolve(__dirname, '../../..');
const ts = createRequire(path.join(repo, 'apps/desktop/web/package.json'))('typescript');
const code = ts.transpileModule(fs.readFileSync(path.join(repo, 'apps/desktop/web/src/lib/shared/menus.ts'), 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;

function fixture(state, syncing = false, registered = state !== 'none' || syncing) {
  const icons = Object.fromEntries(['ArrowDown', 'CircleCheck', 'Disc3', 'Eye', 'EyeOff', 'Heart', 'Link', 'ListEnd', 'ListPlus', 'ListStart', 'Pencil', 'Trash2', 'User'].map(name => [name, function Icon() {}]));
  const calls = [];
  const deps = {
    '$app/navigation': { goto() {} },
    '#lib/icons/index.ts': icons,
    '#lib/shared/api.ts': { api: {} },
    '#lib/shared/i18n.svelte.ts': { t: key => key },
    '#lib/shared/library.svelte.ts': { library: { playlists: [], getCover: () => null, normId: id => id } },
    '#lib/shared/links.ts': { YTM_ORIGIN: 'https://music.youtube.com', collectionUrl: id => id, artistHref: () => '', trackUrl: id => id },
    '#lib/shared/membership.svelte.ts': { membership: { reconcile: (_id, tracks) => tracks } },
    '#lib/shared/mock.ts': { albumIdOf: () => undefined },
    '#lib/shared/offline.svelte.ts': { offline: {
      collectionStatus: () => ({ state, registered, syncing }),
      isDownloaded: () => state === 'downloaded', isDownloading: () => state === 'downloading',
      toggleTrack: track => calls.push(['track', track.id]),
      toggleCollection: opts => calls.push(['collection', opts.id]),
      removeCollection: id => calls.push(['remove', id])
    } },
    '#lib/shared/picker.svelte.ts': { playlistPicker: () => ({}), collectionPlaylistPicker: () => ({}) },
    '#lib/shared/player.svelte.ts': { player: {} },
    '#lib/shared/settings.ts': { inTauri: true },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } },
    '#lib/shared/ui.svelte.ts': { ui: { carMode: false, isLiked: () => false } }
  };
  const context = { exports: {}, require: name => { assert.ok(deps[name], name); return deps[name]; } };
  vm.runInNewContext(code, context, { filename: 'menus.ts' });
  const track = { id: 'song', title: 'Song', artist: 'Artist', duration: 180 };
  const menus = {
    track: context.exports.trackMenu(track),
    tile: context.exports.tileMenu({ id: 'PLtracked', kind: 'playlist', title: 'Playlist', subtitle: '', hue: 0 }),
    collection: context.exports.collectionMenu({ id: 'PLtracked', kind: 'playlist', title: 'Playlist', tracks: [track] })
  };
  return { icons, calls, menus };
}

test('completed track, playlist tile and collection menus show a check instead of a download arrow', () => {
  const f = fixture('downloaded');
  for (const [name, menu] of Object.entries(f.menus)) {
    const action = menu.find(item => item.label === 'offline.remove');
    assert.ok(action, name);
    assert.equal(action.icon, f.icons.CircleCheck, name);
    action.onselect();
  }
  assert.deepEqual(f.calls, [['track', 'song'], ['collection', 'PLtracked'], ['collection', 'PLtracked']]);
});

test('available items keep the download action, while in-flight transfers keep cancellation', () => {
  for (const state of ['none', 'downloading']) {
    const f = fixture(state);
    for (const [name, menu] of Object.entries(f.menus)) {
      const action = menu.find(item => item.label === (state === 'none' ? 'offline.download' : 'offline.remove'));
      assert.equal(action?.icon, state === 'none' ? f.icons.ArrowDown : f.icons.Trash2, `${name}/${state}`);
    }
  }
});

test('an automatic playlist reconciliation can be cancelled from both collection menus', () => {
  const f = fixture('none', true);
  for (const name of ['tile', 'collection']) {
    const action = f.menus[name].find(item => item.label === 'offline.remove');
    assert.equal(action?.icon, f.icons.Trash2, name);
    action.onselect();
  }
  assert.deepEqual(f.calls, [['collection', 'PLtracked'], ['collection', 'PLtracked']]);
});

test('a partial pinned playlist can still be removed without restarting its download', () => {
  const f = fixture('none', false, true);
  for (const name of ['tile', 'collection']) {
    assert.ok(f.menus[name].find(item => item.label === 'offline.download'), 'manual resume stays available');
    const remove = f.menus[name].find(item => item.label === 'offline.remove');
    assert.equal(remove?.icon, f.icons.Trash2, name);
    remove.onselect();
  }
  assert.deepEqual(f.calls, [['remove', 'PLtracked'], ['remove', 'PLtracked']]);
});
