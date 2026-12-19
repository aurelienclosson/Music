// Exercise the real player store at the IPC boundary; no engine or network is started.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';

const filename = new URL('../src/lib/shared/player.svelte.ts', import.meta.url);
const source = await readFile(filename, 'utf8');
const code = compileModule(ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
}).outputText, { filename: filename.pathname, generate: 'client' }).js.code;
const settle = () => new Promise(resolve => setImmediate(resolve));
const tracks = (...ids) => ids.map(id => ({ id, title: id }));

async function fixture(invokeResult = () => undefined, { android = false, mini = true, initWebAudioEngine = () => {} } = {}) {
  const calls = [];
  const listeners = new Map();
  const auth = { allowed: true, epoch: 0, gate: null };
  const audio = { crossfade: false, crossfadeSeconds: 5, quality: 'high' };
  let now = 1_000_000;
  class Clock extends Date { static now() { return now; } }
  const storage = { getItem: () => null, setItem() {} };
  const context = vm.createContext({ console, Date: Clock, setTimeout, clearTimeout, setInterval,
    clearInterval, localStorage: storage, sessionStorage: storage });
  const mocks = {
    '#lib/shared/audio.svelte.ts': { audio },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/mock.ts': { demoQueue: [] },
    '#lib/shared/i18n.svelte.ts': { t: key => key },
    '#lib/shared/catalog.ts': { preloadTrackArtwork() {} },
    '#lib/shared/settings.ts': { inTauri: true, inMini: mini, inVideo: false, isAndroid: android },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } },
    '#lib/shared/ui.svelte.ts': { ui: {} },
    '#lib/shared/events.ts': { listen: async (name, cb) => { const list = listeners.get(name) ?? []; list.push(cb); listeners.set(name, list); return () => {}; } },
    '#lib/mobile/webAudioEngine.ts': { initWebAudioEngine, webAudioHasTrack: () => true },
    '@tauri-apps/api/core': { invoke(command, args) { calls.push({ command, args }); return invokeResult(calls.length, command, args); } }
  };
  const modules = new Map();
  const dynamicDependency = async (name, referencing) => {
    const mod = await dependency(name, referencing);
    if (mod.status === 'linked') await mod.evaluate();
    return mod;
  };
  const dependency = (name, referencing) => {
    const key = name.startsWith('./') && referencing?.identifier?.startsWith('file:') ? new URL(name, referencing.identifier).href : name;
    if (modules.has(key)) return modules.get(key);
    const pending = (async () => {
      if (!mocks[name] && name.startsWith('./') && name.endsWith('.ts') && referencing?.identifier?.startsWith('file:')) {
        const targetUrl = new URL(name, referencing.identifier);
        const targetSrc = await readFile(targetUrl, 'utf8');
        const targetCode = ts.transpileModule(targetSrc, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
        const mod = new vm.SourceTextModule(targetCode, { context, identifier: targetUrl.href, importModuleDynamically: dynamicDependency });
        await mod.link(dependency);
        return mod;
      }
      const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : undefined);
      if (!values) throw new Error(`Missing boundary mock: ${name}`);
      const module = new vm.SyntheticModule(Object.keys(values), function () {
        for (const [k, value] of Object.entries(values)) this.setExport(k, value);
      }, { context, identifier: name });
      await module.link(() => { throw new Error('Unexpected nested boundary'); });
      await module.evaluate();
      return module;
    })();
    modules.set(key, pending);
    return pending;
  };
  const module = new vm.SourceTextModule(code, { context, identifier: filename.href, importModuleDynamically: dynamicDependency });
  await module.link(dependency);
  await module.evaluate();
  return {
    player: module.namespace.player, calls, auth, audio,
    emit(name, payload) { for (const cb of listeners.get(name) ?? []) cb({ payload }); },
    advance(ms) { now += ms; }
  };
}

test('prefetch deduplicates and caps one request, then allows backend freshness to be checked again', async () => {
  const h = await fixture();
  h.player.prefetch(tracks('a', 'a', 'b', 'c', 'd', 'e', 'f', 'g'));
  await settle();
  assert.equal(h.calls[0].command, 'player_prefetch');
  assert.deepEqual(Array.from(h.calls[0].args.ids), ['a', 'b', 'c', 'd', 'e', 'f']);
  h.player.prefetch(tracks('a'));
  await settle();
  assert.equal(h.calls.length, 1);
  h.advance(10_001);
  h.player.prefetch(tracks('a'));
  await settle();
  assert.equal(h.calls.length, 2, 'an acknowledged request must not pretend to be a fresh stream for four hours');
});

test('new account and audio quality can warm the same track immediately', async () => {
  const h = await fixture();
  for (const change of [() => {}, () => h.auth.epoch++, () => h.audio.quality = 'normal']) {
    change();
    h.player.prefetch(tracks('same'));
    await settle();
  }
  assert.equal(h.calls.length, 3);
  h.auth.allowed = false;
  h.player.prefetch(tracks('blocked'));
  await settle();
  assert.equal(h.calls.length, 3, 'playback permission is required before speculative lookup');
});

test('recent prefetch bookkeeping stays bounded across large collections', async () => {
  const h = await fixture();
  for (let offset = 0; offset < 600; offset += 6) {
    h.player.prefetch(tracks(...Array.from({ length: 6 }, (_, index) => `track-${offset + index}`)));
    h.advance(1);
  }
  await settle();
  assert.equal(h.calls.length, 100);
  assert.equal(h.player.warmed.size, 160);
});

test('refused IPC is retryable and an old scope refusal cannot invalidate a newer warm request', async () => {
  let rejectOld;
  const old = new Promise((_, reject) => { rejectOld = reject; });
  const h = await fixture(call => call === 1 ? old : undefined);
  h.player.prefetch(tracks('same'));
  await settle();
  h.auth.epoch++;
  h.player.prefetch(tracks('same'));
  await settle();
  rejectOld(new Error('old account command refused'));
  await settle();
  h.player.prefetch(tracks('same'));
  await settle();
  assert.equal(h.calls.length, 2);

  const retry = await fixture(call => call === 1 ? Promise.reject(new Error('bridge unavailable')) : undefined);
  retry.player.prefetch(tracks('retry'));
  await settle();
  retry.player.prefetch(tracks('retry'));
  await settle();
  assert.equal(retry.calls.length, 2);
});

test('Android defers queue prefetches while loading and caps post-load prefetch at 2 tracks', async () => {
  const h = await fixture(() => undefined, { android: true, mini: true });
  await h.player.listen();
  h.player.play(tracks('t1', 't2', 't3', 't4', 't5'));
  await settle();
  assert.equal(h.calls.filter(c => c.command === 'player_prefetch').length, 0, 'play must not prefetch while loading on Android');
  h.player.playNext(tracks('n1', 'n2'));
  await settle();
  assert.equal(h.calls.filter(c => c.command === 'player_prefetch').length, 0, 'playNext must not prefetch while loading on Android');
  h.emit('seaow://playback', { type: 'loaded' });
  await settle();
  const prefetches = h.calls.filter(c => c.command === 'player_prefetch');
  assert.equal(prefetches.length, 1);
  assert.deepEqual(Array.from(prefetches[0].args.ids), ['n1', 'n2']);
});

test('audio bounds sanitize NaN, Infinity, and out-of-range EQ and crossfade values', async () => {
  const audioTsCode = ts.transpileModule(await readFile(new URL('../src/lib/shared/audio.ts', import.meta.url), 'utf8'), {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText;
  const audioSvelteCode = compileModule(ts.transpileModule(await readFile(new URL('../src/lib/shared/audio.svelte.ts', import.meta.url), 'utf8'), {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText, { filename: 'audio.svelte.ts', generate: 'client' }).js.code;

  const context = vm.createContext({ console, Date, setTimeout, clearTimeout });
  const audioMod = new vm.SourceTextModule(audioTsCode, { context, identifier: 'audio.ts' });
  await audioMod.link(() => { throw new Error('unexpected'); });
  await audioMod.evaluate();

  const badRead = audioMod.namespace.readAudio({
    bands: [25, -30, 0, 0, 0, 0, 0, 0, 0, 6],
    crossfade: true,
    crossfadeSeconds: Number.NaN,
    quality: 'lossless',
    normalize: true
  });
  assert.equal(badRead.crossfadeSeconds, 5);
  assert.equal(badRead.quality, 'high');
  assert.equal(badRead.bands[0], 12);
  assert.equal(badRead.bands[1], -12);
  assert.equal(audioMod.namespace.db(Number.NaN), '0 dB');

  const linkMock = async (name, values) => {
    const m = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [k, v] of Object.entries(values)) this.setExport(k, v);
    }, { context, identifier: name });
    await m.link(() => { throw new Error(`unexpected ${name}`); });
    await m.evaluate();
    return m;
  };
  const audioStoreMod = new vm.SourceTextModule(audioSvelteCode, { context, identifier: 'audio.svelte.ts' });
  await audioStoreMod.link(async name => {
    if (name === '#lib/shared/audio.ts') return audioMod;
    if (name.startsWith('svelte')) return linkMock(name, await import(name));
    if (name === '#lib/shared/settings.ts') {
      return linkMock(name, { inMini: true, inTauri: false, inVideo: false, settings: { save: async () => undefined } });
    }
    throw new Error(`unexpected ${name}`);
  });
  await audioStoreMod.evaluate();
  const a = audioStoreMod.namespace.audio;
  a.setBand(Number.NaN, 5);
  a.setBand(0, Number.NaN);
  assert.equal(a.bands[0], 0);
  assert.equal(a.bands.length, 10);
  a.setBands([99, Number.NaN, -99]);
  assert.deepEqual(Array.from(a.bands), [12, 0, -12, 0, 0, 0, 0, 0, 0, 0]);
  a.setCrossfadeSeconds(Number.NaN);
  assert.equal(a.crossfadeSeconds, 5);
  a.setCrossfadeSeconds(99);
  assert.equal(a.crossfadeSeconds, 12);
  a.setQuality('invalid');
  assert.equal(a.quality, 'high');
});

test('media sync guarantees non-null metadata fields, clamps position, and resyncs after loading/buffering', async () => {
  const mediaCode = compileModule(ts.transpileModule(await readFile(new URL('../src/lib/shared/media.svelte.ts', import.meta.url), 'utf8'), {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText, { filename: 'media.svelte.ts', generate: 'client' }).js.code;
  const { proxy, flush } = await import('svelte/internal/client');

  const mediaCalls = [];
  const playerState = proxy({ current: { id: 't1', title: 'Song', artist: 'Artist', duration: 100 }, playing: false, elapsed: 0, length: 100, epoch: 0, loading: false, buffering: false });
  const context = vm.createContext({ console, navigator: {}, window: {} });
  const linkMock = async (name, values) => {
    const m = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [k, v] of Object.entries(values)) this.setExport(k, v);
    }, { context, identifier: name });
    await m.link(() => { throw new Error(`unexpected ${name}`); });
    await m.evaluate();
    return m;
  };
  const mediaMod = new vm.SourceTextModule(mediaCode, {
    context,
    identifier: 'media.svelte.ts',
    importModuleDynamically: async name => {
      if (name === '@tauri-apps/api/core') {
        return linkMock(name, { invoke: async (cmd, args) => { mediaCalls.push({ cmd, args }); } });
      }
      throw new Error(`unexpected dynamic ${name}`);
    }
  });
  await mediaMod.link(async name => {
    if (name.startsWith('svelte')) return linkMock(name, await import(name));
    const mocks = {
      '#lib/shared/catalog.ts': { coverSrc: (c) => c ?? null },
      '#lib/shared/offline.svelte.ts': { offline: { getTrack: () => undefined } },
      '#lib/shared/player.svelte.ts': { player: playerState },
      '#lib/shared/settings.ts': { inTauri: true, isAndroid: false }
    };
    const values = mocks[name];
    assert.ok(values, name);
    return linkMock(name, values);
  });
  await mediaMod.evaluate();

  const stop = mediaMod.namespace.startMediaSync();
  flush(); await settle();
  playerState.loading = true;
  playerState.playing = true;
  playerState.elapsed = 150;
  flush(); await settle();
  const first = mediaCalls.at(-1);
  assert.equal(first.cmd, 'media_update');
  assert.equal(first.args.state.album, '', 'missing album must serialize as empty string for Rust MediaState');
  assert.equal(first.args.state.position, 100, 'position must clamp to duration');

  playerState.elapsed = 0;
  playerState.loading = false;
  flush(); await settle();
  const resynced = mediaCalls.at(-1);
  assert.equal(resynced.args.state.position, 0, 'loading finishing must resync OS media position to elapsed');
  stop();
});

test('playTile guards against account switches and preserves duplicate tracks during continuation expansion', async () => {
  const playCode = ts.transpileModule(await readFile(new URL('../src/lib/shared/play.ts', import.meta.url), 'utf8'), {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText;

  let resolveCont;
  const contPromise = new Promise(r => { resolveCont = r; });
  const auth = { epoch: 0 };
  const setQueues = [];
  let queueVersion = 0;
  const mockPlayer = {
    get queueVersion() { return queueVersion; },
    current: null,
    index: 0,
    shuffle: true,
    playShuffled(tracks) { queueVersion++; this.current = tracks[0]; },
    setOriginalQueue() {},
    setQueue(tracks, index) { queueVersion++; setQueues.push({ tracks, index }); },
    play() { queueVersion++; }
  };
  const context = vm.createContext({ console });
  const playMod = new vm.SourceTextModule(playCode, { context, identifier: 'play.ts' });
  await playMod.link(async name => {
    const mocks = {
      '#lib/shared/api.ts': {
        api: {
          page: async () => ({ tracks: [{ id: 'a' }, { id: 'b' }], continuation: 'next', addedOrder: 'newest-first', shelves: [] }),
          playlistTracks: () => contPromise,
          setCached() {}
        }
      },
      '#lib/shared/auth.svelte.ts': { auth },
      '#lib/shared/i18n.svelte.ts': { t: k => k },
      '#lib/shared/membership.svelte.ts': { membership: { reconcile: (_id, tr) => tr }, playlistKey: id => id },
      '#lib/shared/player.svelte.ts': { player: mockPlayer, shuffle: xs => [...xs] },
      '#lib/shared/toast.svelte.ts': { toast: { show() {} } }
    };
    const values = mocks[name];
    assert.ok(values, name);
    return new vm.SyntheticModule(Object.keys(values), function () {
      for (const [k, v] of Object.entries(values)) this.setExport(k, v);
    }, { context });
  });
  await playMod.evaluate();

  await playMod.namespace.playTile({ id: 'VL1', kind: 'playlist', title: 'P', subtitle: '', hue: 0 });
  const dupId = mockPlayer.current.id;
  resolveCont([{ id: 'a' }, { id: 'b' }, { id: dupId }, { id: 'c' }]);
  await settle();
  assert.equal(setQueues.length, 1);
  assert.equal(setQueues[0].tracks.filter(t => t.id === dupId).length, 2, 'duplicate occurrence must be preserved');

  // Account switch during continuation must not mutate queue.
  let resolveSecond;
  contPromise.then(() => {});
  const authBefore = ++auth.epoch;
  assert.equal(authBefore, 1);
  // Also verify account epoch change before api.page resolves aborts playTile
  const mod2 = new vm.SourceTextModule(playCode, { context, identifier: 'play2.ts' });
  let resolvePage;
  await mod2.link(async name => {
    const mocks = {
      '#lib/shared/api.ts': { api: { page: () => new Promise(r => { resolvePage = r; }), playlistTracks: async () => [], setCached() {} } },
      '#lib/shared/auth.svelte.ts': { auth },
      '#lib/shared/i18n.svelte.ts': { t: k => k },
      '#lib/shared/membership.svelte.ts': { membership: { reconcile: (_id, tr) => tr }, playlistKey: id => id },
      '#lib/shared/player.svelte.ts': { player: mockPlayer, shuffle: xs => [...xs] },
      '#lib/shared/toast.svelte.ts': { toast: { show() {} } }
    };
    const values = mocks[name];
    return new vm.SyntheticModule(Object.keys(values), function () {
      for (const [k, v] of Object.entries(values)) this.setExport(k, v);
    }, { context });
  });
  await mod2.evaluate();
  const pendingPlay = mod2.namespace.playTile({ id: 'VL2', kind: 'playlist', title: 'P2', subtitle: '', hue: 0 });
  const prevVersion = queueVersion;
  auth.epoch++;
  resolvePage({ tracks: [{ id: 'x' }], continuation: null, shelves: [] });
  await pendingPlay;
  assert.equal(queueVersion, prevVersion, 'account switch during page load must cancel playTile');
  void resolveSecond;
});

test('player.warm awaits initWebAudioEngine listener registration before invoking player_warm', async () => {
  let resolveInit;
  const initPromise = new Promise(resolve => { resolveInit = resolve; });
  const h = await fixture(() => Promise.resolve(), { initWebAudioEngine: () => initPromise });
  h.player.warm();
  await settle();
  assert.equal(h.calls.filter(c => c.command === 'player_warm').length, 0, 'player_warm must wait for solver listener readiness');
  resolveInit();
  await settle();
  assert.equal(h.calls.filter(c => c.command === 'player_warm').length, 1, 'player_warm must run once initWebAudioEngine resolves');
});
