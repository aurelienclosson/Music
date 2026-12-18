// Real player + real WebAudio command handler across a fresh document boundary.
// IPC, the media element and audio graph are controlled; no network is requested.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';

const read = path => readFile(new URL(`../src/lib/${path}`, import.meta.url), 'utf8');
const plain = source => ts.transpileModule(source, { compilerOptions: {
  target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext
} }).outputText;
const playerCode = compileModule(plain(await read('shared/player.svelte.ts')), {
  filename: 'player.svelte.ts', generate: 'client'
}).js.code;
const engineCode = plain(await read('mobile/webAudioEngine.ts'));
const settle = () => new Promise(resolve => setImmediate(resolve));
const deferred = () => { let resolve, reject; const promise = new Promise((yes, no) => { resolve = yes; reject = no; }); return { promise, resolve, reject }; };
const track = id => ({ id, title: id, artist: 'Artist', duration: 180 });
const snap = () => ({ active: true, id: 'one', position: 43, duration: 180, paused: true });

async function fixture({ android = true, delayed = false, existing = false, snapshotValues = {}, loadGate, crossfadeGate, listenPlayback = false, audioConfig = { crossfade: false, quality: 'high' } } = {}) {
  const calls = [], reports = [], elements = [], listeners = new Map(), snapshot = deferred();
  const nativeSnapshot = { ...snap(), ...snapshotValues };
  const timers = new Map(); let timerId = 0;
  const auth = { allowed: true, ready: true, signedIn: true, epoch: 0, switching: false, busy: false, gate: null };
  const storage = { getItem(key) { return key === 'seaow:player' ? JSON.stringify({ tracks: [track('one'), track('two')], index: 0 }) : null; }, setItem() {} };
  class Media {
    constructor() { this.events = new Map(); this.currentTime = 0; this.duration = 180; this.readyState = 0; this.paused = true; this.volume = 1; this.src = ''; this.style = {}; this.plays = 0; elements.push(this); }
    addEventListener(name, callback) { const list = this.events.get(name) ?? []; list.push(callback); this.events.set(name, list); }
    emit(name) { if (name === 'loadedmetadata') this.readyState = 1; for (const callback of this.events.get(name) ?? []) callback(); }
    load() { this.currentTime = 0; this.readyState = 0; this.paused = true; }
    play() { this.paused = false; this.plays++; return Promise.resolve(); }
    pause() { this.paused = true; }
    removeAttribute(name) { if (name === 'src') this.src = ''; }
  }
  const emit = (name, payload) => { for (const callback of listeners.get(name) ?? []) callback({ payload }); };
  const invoke = async (command, args) => {
    calls.push({ command, args });
    if (command === 'player_snapshot') return delayed ? snapshot.promise : nativeSnapshot;
    if (command === 'player_has_clip') return false;
    if (command === 'player_load') {
      if (loadGate) await loadGate.promise;
      emit('seaow://web-engine', { op: nativeSnapshot.video ? 'load_clip' : 'load', id: args.id,
        url: 'http://127.0.0.1:12345/known-audio', videoUrl: nativeSnapshot.video ? 'http://127.0.0.1:12345/known-video' : undefined,
        start: args.start, paused: nativeSnapshot.video && nativeSnapshot.paused, volume: 70, muted: false });
    }
    if (command === 'player_crossfade' && crossfadeGate) {
      await crossfadeGate.promise;
    }
    if (command === 'player_pause') emit('seaow://web-engine', { op: 'pause', paused: args.paused });
    if (command === 'player_web_report') reports.push(args);
  };
  const context = vm.createContext({ console, Audio: Media, localStorage: storage, sessionStorage: storage,
    window: { addEventListener() {}, __SEAOW_ANDROID__: { setPlaybackActive() {} } },
    document: { createElement: () => new Media() }, performance: { now: () => 0 },
    setTimeout(callback) { const id = ++timerId; timers.set(id, callback); return id; }, clearTimeout(id) { timers.delete(id); },
    setInterval(callback) { const id = ++timerId; timers.set(id, callback); return id; }, clearInterval(id) { timers.delete(id); } });
  const mocks = {
    '#lib/shared/audio.svelte.ts': { audio: audioConfig },
    '#lib/shared/auth.svelte.ts': { auth }, '#lib/shared/mock.ts': { demoQueue: [] },
    '#lib/shared/i18n.svelte.ts': { t: key => key }, '#lib/shared/catalog.ts': { preloadTrackArtwork() {} },
    '#lib/shared/settings.ts': { inTauri: true, inMini: true, inVideo: false, isAndroid: android },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } }, '#lib/shared/ui.svelte.ts': { ui: {} },
    '#lib/shared/events.ts': { listen: async (name, callback) => { const list = listeners.get(name) ?? []; list.push(callback); listeners.set(name, list); return () => {}; } },
    '@tauri-apps/api/core': { invoke },
    './solverWorker.ts': { MobileSolverWorker: class { reset() {} run() { throw new Error('No solver or network belongs in this reload test'); } } }
  };
  const playerUrl = new URL('../src/lib/shared/player.svelte.ts', import.meta.url);
  const engineUrl = new URL('../src/lib/mobile/webAudioEngine.ts', import.meta.url);
  const modules = new Map();
  const dynamicDependency = async (name, referencing) => {
    const dependencyModule = await dependency(name, referencing);
    if (dependencyModule.status === 'linked') await dependencyModule.evaluate();
    return dependencyModule;
  };
  const dependency = (name, referencing) => {
    const key = name.startsWith('./') && referencing?.identifier?.startsWith('file:') ? new URL(name, referencing.identifier).href : name;
    if (modules.has(key)) return modules.get(key);
    const pending = (async () => {
      if (name === '#lib/mobile/webAudioEngine.ts') {
        const module = new vm.SourceTextModule(engineCode, { context, identifier: engineUrl.href, importModuleDynamically: dynamicDependency });
        await module.link(dependency); return module;
      }
      if (!mocks[name] && name.startsWith('./') && name.endsWith('.ts') && referencing?.identifier?.startsWith('file:')) {
        const targetUrl = new URL(name, referencing.identifier);
        const src = await readFile(targetUrl, 'utf8');
        const module = new vm.SourceTextModule(plain(src), { context, identifier: targetUrl.href, importModuleDynamically: dynamicDependency });
        await module.link(dependency); return module;
      }
      const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : undefined);
      assert.ok(values, `Unexpected reload boundary ${name}`);
      const module = new vm.SyntheticModule(Object.keys(values), function () {
        for (const [k, value] of Object.entries(values)) this.setExport(k, value);
      }, { context, identifier: name });
      await module.link(() => { throw new Error('Unexpected nested fixture boundary'); }); return module;
    })();
    modules.set(key, pending);
    return pending;
  };
  const module = new vm.SourceTextModule(playerCode, { context, identifier: playerUrl.href, importModuleDynamically: dynamicDependency });
  await module.link(dependency); await module.evaluate();
  const engine = (await modules.get('#lib/mobile/webAudioEngine.ts')).namespace;
  engine.initWebAudioEngine(); await settle();
  if (existing) { emit('seaow://web-engine', { op: 'load', id: 'one', url: 'http://127.0.0.1:12345/existing', paused: true }); await settle(); }
  const player = module.namespace.player;
  if (listenPlayback) { await player.listen(); await settle(); }
  player.restore(); await settle();
  return { player, auth, calls, elements, emit, reports, snapshot,
    async ready() { snapshot.resolve(nativeSnapshot); await settle(); await settle(); } };
}

test('after Android document reload, Play reloads a fresh WebAudio deck and seeks to the native snapshot position', async () => {
  const f = await fixture();
  assert.equal(f.elements[0].src, '', 'the new document has no surviving media source');
  assert.equal(f.player.playing, false, 'restoration must not start audio on its own');
  f.player.toggle(); await settle(); await settle();
  const load = f.calls.find(call => call.command === 'player_load');
  assert.ok(load, 'Play must request a real load, not pause(false) on an empty deck');
  assert.equal(load.args.id, 'one'); assert.equal(load.args.start, 43);
  f.elements[0].emit('loadedmetadata'); await settle();
  assert.equal(f.elements[0].currentTime, 43); assert.equal(f.elements[0].paused, false);
  assert.equal(f.calls.filter(call => call.command.startsWith('offline_download')).length, 0);
});

test('a loaded Android deck keeps ordinary pause/resume behavior without reloading', async () => {
  const f = await fixture({ existing: true });
  f.player.toggle(); await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_load').length, 0);
  assert.ok(f.calls.some(call => call.command === 'player_pause' && call.args.paused === false));
});

test('Desktop restoration continues to resume its native engine without an Android reload', async () => {
  const f = await fixture({ android: false }); f.player.toggle(); await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_load').length, 0);
  assert.ok(f.calls.some(call => call.command === 'player_pause'));
});

test('account or queue changes after the snapshot discard its one-shot Android resume position', async () => {
  for (const change of [f => f.auth.epoch++, f => f.player.queueVersion++]) {
    const f = await fixture(); change(f); f.player.toggle(); await settle();
    const load = f.calls.find(call => call.command === 'player_load');
    assert.ok(load); assert.equal(load.args.start, undefined);
  }
});

test('a late snapshot cannot overwrite a newly chosen queue, account or same-track play request', async () => {
  for (const change of [f => f.auth.epoch++, f => f.player.move(0, 1), f => f.player.play([track('one')])]) {
    const f = await fixture({ delayed: true }); change(f); await f.ready();
    assert.notEqual(f.player.elapsed, 43);
  }
});

test('the one-shot reload hint is consumed, so later pause/resume never reloads again', async () => {
  const f = await fixture(); f.player.toggle(); await settle();
  f.player.toggle(); await settle(); f.player.toggle(); await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_load').length, 1);
  assert.equal(f.calls.filter(call => call.command === 'player_pause').length, 2);
});

test('a formerly playing native snapshot does not autoplay into a fresh Android document', async () => {
  const f = await fixture({ snapshotValues: { paused: false } });
  assert.equal(f.player.playing, false);
  assert.equal(f.player.elapsed, 43);
  assert.equal(f.calls.filter(call => call.command === 'player_load' || call.command === 'player_pause').length, 0);
  assert.equal(f.elements.reduce((plays, element) => plays + element.plays, 0), 0);
  assert.deepEqual(Array.from(f.player.queue, item => item.id), ['one', 'two']);
});

test('seeking a fresh paused document changes its next Play position without autoplay', async () => {
  for (const position of [0, 78]) {
    const f = await fixture(); f.player.seek(position); await settle();
    assert.equal(f.player.elapsed, position); assert.equal(f.player.playing, false);
    assert.equal(f.calls.filter(call => call.command === 'player_load' || call.command === 'player_seek').length, 0);
    f.player.toggle(); await settle();
    assert.equal(f.calls.find(call => call.command === 'player_load').args.start, position);
  }
});

test('choosing a different track discards the restored position', async () => {
  const f = await fixture(); f.player.jump(1); await settle();
  const load = f.calls.find(call => call.command === 'player_load');
  assert.equal(load.args.id, 'two'); assert.equal(load.args.start, undefined);
  assert.equal(f.player.elapsed, 0);
});

test('an explicitly resumed clip waits for its new load before unpausing', async () => {
  const loadGate = deferred();
  const f = await fixture({ snapshotValues: { video: true, videoUrl: 'http://127.0.0.1:12345/known-video' }, loadGate });
  f.player.toggle(); await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_pause').length, 0);
  loadGate.resolve(); await settle(); await settle();
  assert.equal(f.calls.find(call => call.command === 'player_load').args.start, 43);
  assert.ok(f.calls.some(call => call.command === 'player_pause' && call.args.paused === false));
  assert.equal(f.elements[0].paused, false);
});

test('an old clip load cannot unpause a new queue, account or Play request', async () => {
  for (const change of [f => f.auth.epoch++, f => f.player.move(0, 1), f => f.player.play([track('two')])]) {
    const loadGate = deferred();
    const f = await fixture({ snapshotValues: { video: true }, loadGate });
    f.player.toggle(); await settle(); change(f); loadGate.resolve(); await settle(); await settle();
    assert.equal(f.calls.filter(call => call.command === 'player_pause').length, 0);
  }
});

test('Android mid-track error retries once at current elapsed position and fails deterministically on second error', async () => {
  const f = await fixture({ listenPlayback: true });
  f.player.play([track('one'), track('two')]);
  await settle();
  assert.equal(f.player.loading, true);
  f.emit('seaow://playback', { type: 'buffering', buffering: true });
  f.emit('seaow://playback', { type: 'loaded' });
  await settle();
  assert.equal(f.player.loading, false);
  assert.equal(f.player.buffering, false);
  f.emit('seaow://playback', { type: 'position', position: 5.2, duration: 180 });
  await settle();
  f.emit('seaow://playback', { type: 'error', message: 'stream_stalled' });
  await settle();
  const loads = f.calls.filter(call => call.command === 'player_load');
  assert.equal(loads.length, 2);
  assert.equal(loads[1].args.id, 'one');
  assert.equal(loads[1].args.start, 5.2);
  assert.equal(f.player.playing, true);
  assert.equal(f.player.index, 0);
  f.emit('seaow://playback', { type: 'loaded' });
  await settle();
  f.emit('seaow://playback', { type: 'error', message: 'fatal' });
  await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_load').length, 2);
  assert.equal(f.player.playing, false);
  assert.equal(f.player.loading, false);
  assert.equal(f.player.buffering, false);
});

test('stale ended, loading, buffering, and paused events cannot skip tracks or wedge idle state', async () => {
  const f = await fixture({ listenPlayback: true });
  f.player.play([track('one'), track('two')]);
  await settle();
  assert.equal(f.player.loading, true);
  f.emit('seaow://playback', { type: 'ended' });
  await settle();
  assert.equal(f.player.index, 0, 'ended while loading must not skip newly requested track');
  f.emit('seaow://playback', { type: 'loaded' });
  f.emit('seaow://playback', { type: 'halted' });
  await settle();
  assert.equal(f.player.playing, false);
  f.emit('seaow://playback', { type: 'loading' });
  f.emit('seaow://playback', { type: 'buffering', buffering: true });
  f.emit('seaow://playback', { type: 'paused', paused: false });
  await settle();
  assert.equal(f.player.loading, false);
  assert.equal(f.player.buffering, false);
  assert.equal(f.player.playing, false);
});

test('Desktop late snapshot cannot overwrite a newer same-track play or account epoch', async () => {
  for (const change of [f => f.auth.epoch++, f => f.player.play([track('one')])]) {
    const f = await fixture({ android: false, delayed: true });
    change(f);
    await f.ready();
    assert.notEqual(f.player.elapsed, 43);
  }
});

test('crossfade ignores non-finite crossfadeSeconds and seek cancels active crossfade cleanly', async () => {
  const f = await fixture({ android: false, listenPlayback: true, audioConfig: { crossfade: true, crossfadeSeconds: NaN, quality: 'high' } });
  f.player.play([track('one'), track('two')]);
  await settle();
  f.emit('seaow://playback', { type: 'loaded' });
  f.emit('seaow://playback', { type: 'position', position: 0, duration: 180 });
  await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_crossfade').length, 0, 'NaN crossfadeSeconds must not trigger crossfade at 0s');
  f.emit('seaow://playback', { type: 'position', position: 176, duration: 180 });
  await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_crossfade').length, 1);
  assert.equal(f.player.index, 1);
  f.player.seek(10);
  await settle();
  f.emit('seaow://playback', { type: 'position', position: 12, duration: 180 });
  await settle();
  assert.equal(f.player.elapsed, 12, 'seek during crossfade must re-enable position updates');
});

test('disabling video while idle on Android reload clears restored clip state before Play', async () => {
  const f = await fixture({ snapshotValues: { video: true, videoUrl: 'http://127.0.0.1:12345/known-video' } });
  assert.equal(f.player.videoShown, true);
  f.player.setVideo(false);
  await settle();
  assert.equal(f.player.video, false);
  assert.equal(f.player.videoShown, false);
  assert.equal(f.player.videoUrl, null);
});

test('oldDeck error during in-flight player_crossfade stops engine and prevents stale crossfade fallback', async () => {
  const crossfadeGate = deferred();
  const f = await fixture({
    android: true,
    listenPlayback: true,
    crossfadeGate,
    audioConfig: { crossfade: true, crossfadeSeconds: 5, quality: 'high' }
  });
  f.player.play([track('c1'), track('c2')]);
  await settle();
  f.emit('seaow://playback', { type: 'loaded' });
  await settle();
  f.emit('seaow://playback', { type: 'position', position: 176, duration: 180 });
  await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_crossfade').length, 1);
  assert.equal(f.calls.filter(call => call.command === 'player_stop').length, 0);

  // While player_crossfade is still resolving in Rust, oldDeck (c1) fails.
  f.emit('seaow://playback', { type: 'error', message: 'old_deck_failed' });
  await settle();
  assert.equal(f.player.playing, false);
  assert.equal(f.player.loading, false);
  assert.equal(f.calls.filter(call => call.command === 'player_stop').length, 1, 'fail() must call player_stop to cancel in-flight crossfade');

  // Even if the cancelled player_crossfade later rejects, loadVersion bump prevents restarting playback.
  const loadsBefore = f.calls.filter(call => call.command === 'player_load').length;
  crossfadeGate.reject(new Error('cancelled'));
  await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_load').length, loadsBefore);
  assert.equal(f.player.playing, false);
});

test('Android startup playback error retries once from start and fails cleanly on second error', async () => {
  const f = await fixture({ android: true, listenPlayback: true });
  f.player.play([track('s1')]);
  await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_load').length, 1);

  // First resolved stream fails immediately at startup (elapsed = 0, loading = true)
  f.emit('seaow://playback', { type: 'error', id: 's1', message: 'media_error_4' });
  await settle();
  const loads = f.calls.filter(call => call.command === 'player_load');
  assert.equal(loads.length, 2, 'startup error on Android must retry once with alternate client');
  assert.equal(loads[1].args.start, undefined, 'startup retry must start from beginning');
  assert.equal(f.player.playing, true);

  // Second consecutive failure stops deterministically without looping
  f.emit('seaow://playback', { type: 'error', id: 's1', message: 'media_error_4' });
  await settle();
  assert.equal(f.calls.filter(call => call.command === 'player_load').length, 2);
  assert.equal(f.player.playing, false);
  assert.equal(f.player.idle, true);
});
