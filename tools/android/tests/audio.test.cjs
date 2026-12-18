const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { createRequire } = require('node:module');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');

const root = path.resolve(__dirname, '../../..');
const uiRequire = createRequire(path.join(root, 'apps/desktop/web/package.json'));
const ts = uiRequire('typescript');
const mobileDir = path.join(root, 'apps/desktop/web/src/lib/mobile');
const compileMobile = (filename) => ts.transpileModule(readFileSync(path.join(mobileDir, filename), 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;
const mobileModules = Object.fromEntries(
  ['webAudioEngine.ts', 'webAudioBridge.ts', 'webAudioDeck.ts', 'webAudioDsp.ts', 'webAudioTypes.ts', 'webAudioVideo.ts']
    .map((name) => [`./${name}`, compileMobile(name)])
);

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

function engine(options = {}) {
  const audios = [];
  const callbacks = new Map();
  const intervals = new Map();
  const timeouts = new Map();
  const reports = [];
  const native = [];
  const audioContexts = [];
  let intervalId = 0;
  let timeoutId = 0;
  let now = 0;
  class FakeAudioContext {
    constructor() {
      this.state = options.initialAudioCtxState ?? 'running';
      this.currentTime = 0;
      this.destination = {};
      this.onstatechange = null;
      this.resumeCalls = 0;
      this.failResumes = 0;
      this.nextResume = null;
      audioContexts.push(this);
    }
    resume() {
      this.resumeCalls++;
      if (this.failResumes > 0) {
        this.failResumes--;
        return Promise.reject(new Error('still suspended'));
      }
      if (this.nextResume) {
        const res = this.nextResume;
        this.nextResume = null;
        return res;
      }
      this.state = 'running';
      this.onstatechange?.();
      return Promise.resolve();
    }
    createBiquadFilter() {
      return { type: 'peaking', frequency: { value: 0 }, Q: { value: 0 }, gain: { value: 0, setTargetAtTime() {} }, connect() {} };
    }
    createDynamicsCompressor() {
      return {
        threshold: { setTargetAtTime() {} },
        knee: { setTargetAtTime() {} },
        ratio: { setTargetAtTime() {} },
        attack: { setTargetAtTime() {} },
        release: { setTargetAtTime() {} },
        connect() {}
      };
    }
    createGain() {
      return { gain: { value: 1, setTargetAtTime() {} }, connect() {} };
    }
    createMediaElementSource() {
      return { connect() {} };
    }
  }
  class Media {
    constructor() {
      this.events = new Map();
      this.currentTime = 0;
      this.duration = 180;
      this.readyState = 0;
      this.volume = 1;
      this.paused = true;
      this.ended = false;
      this.style = {};
      this.src = '';
      this.nextPlay = null;
      this.nextPlayError = null;
      this.keepPausedOnReject = false;
      audios.push(this);
    }
    addEventListener(name, callback, options) {
      const listeners = this.events.get(name) ?? [];
      listeners.push({ callback, once: options?.once });
      this.events.set(name, listeners);
    }
    emit(name) {
      const listeners = this.events.get(name) ?? [];
      this.events.set(name, listeners.filter((listener) => !listener.once));
      for (const { callback } of listeners) callback();
    }
    load() {
      // HTMLMediaElement.load resets the timeline and aborts the old load.
      this.currentTime = 0;
      this.readyState = 0;
      this.paused = true;
    }
    play() {
      if (this.nextPlayError) {
        if (!this.keepPausedOnReject) this.paused = false;
        const err = this.nextPlayError;
        this.nextPlayError = null;
        return Promise.reject(err);
      }
      this.paused = false;
      const result = this.nextPlay;
      this.nextPlay = null;
      return result ?? Promise.resolve();
    }
    pause() { this.paused = true; }
    removeAttribute(name) { if (name === 'src') this.src = ''; }
  }
  const exports = {};
  const window = {
    __SEAOW_ANDROID__: { setPlaybackActive: (active) => native.push(active) },
    addEventListener: (name, callback) => callbacks.set(`window:${name}`, callback),
    ...(options.withAudioContext ? { AudioContext: FakeAudioContext } : {})
  };
  const loaded = new Map();
  const context = vm.createContext({
    exports, window, Audio: Media,
    document: { createElement: () => new Media() },
    performance: { now: () => now },
    setInterval: (callback) => { intervals.set(++intervalId, callback); return intervalId; },
    clearInterval: (id) => intervals.delete(id),
    setTimeout: (callback, delay = 0) => {
      const id = ++timeoutId;
      timeouts.set(id, { callback, due: now + delay });
      return id;
    },
    clearTimeout: (id) => timeouts.delete(id),
    require: (id) => {
      if (Object.prototype.hasOwnProperty.call(mobileModules, id)) {
        if (!loaded.has(id)) {
          const modExports = {};
          loaded.set(id, modExports);
          vm.runInContext(`(function(exports, require){${mobileModules[id]}\n})`, context)(modExports, context.require);
        }
        return loaded.get(id);
      }
      if (id === '@tauri-apps/api/core') return {
        invoke: async (command, payload) => {
          reports.push({ command, ...payload });
          if (options.onInvoke) return await options.onInvoke(command, payload);
        }
      };
      if (id === '#lib/shared/events.ts') return {
        listen: async (name, callback) => { callbacks.set(name, callback); return () => {}; }
      };
      if (id.includes('auth.svelte')) return { auth: {} };
      if (id === './solverWorker.ts') return { MobileSolverWorker: class {
        reset() {}
        run() { throw new Error('Solver execution belongs to solver_worker.test.cjs'); }
      } };
      throw new Error(`Unexpected import: ${id}`);
    }
  });
  vm.runInContext(`(function(exports, require){${mobileModules['./webAudioEngine.ts']}\n})`, context)(exports, context.require);
  exports.initWebAudioEngine();
  return {
    audios, intervals, timeouts, reports, native, audioContexts,
    command: (payload) => callbacks.get('seaow://web-engine')({ payload }),
    tick: (milliseconds = 40) => {
      now += milliseconds;
      for (const callback of [...intervals.values()]) callback();
      for (const [id, entry] of [...timeouts.entries()]) {
        if (entry.due <= now) {
          timeouts.delete(id);
          entry.callback();
        }
      }
    },
    errors: () => reports.filter((report) => report.kind === 'error')
  };
}

const flush = () => new Promise((resolve) => setImmediate(resolve));
const load = (id, extra = {}) => ({ op: 'load', id, url: `https://example.test/${id}`, ...extra });

test('initial position survives load() and a newer seek wins before metadata', async () => {
  const app = engine();
  app.command(load('track', { start: 42, paused: true }));
  assert.equal(app.audios[0].currentTime, 0);
  app.audios[0].readyState = 1;
  app.audios[0].emit('loadedmetadata');
  assert.equal(app.audios[0].currentTime, 42);
  app.command(load('next', { start: 23, paused: true }));
  app.command({ op: 'seek', seconds: 60 });
  app.audios[0].readyState = 1;
  app.audios[0].emit('loadedmetadata');
  assert.equal(app.audios[0].currentTime, 60);
  await flush();
});

test('reloading the same track suppresses an obsolete rejected play()', async () => {
  const app = engine();
  const pending = deferred();
  app.audios[0].nextPlay = pending.promise;
  app.command(load('track'));
  app.command(load('track', { paused: true }));
  pending.reject(new Error('The play request was interrupted by a new load request'));
  await flush();
  assert.equal(app.errors().length, 0);
  assert.equal(app.audios[0].paused, true);
});

test('pausing a pending play is not reported as a playback failure', async () => {
  const app = engine();
  const pending = deferred();
  app.audios[0].nextPlay = pending.promise;
  app.command(load('track'));
  app.command({ op: 'pause', paused: true });
  pending.reject(new Error('The play request was interrupted by pause'));
  await flush();
  assert.equal(app.errors().length, 0);
});

test('stopping a pending crossfade leaves no interval or native restart', async () => {
  const app = engine();
  app.command(load('old'));
  await flush();
  const pending = deferred();
  app.audios[1].nextPlay = pending.promise;
  app.command({ op: 'crossfade', id: 'next', url: 'https://example.test/next' });
  app.command({ op: 'stop' });
  pending.resolve();
  await flush();
  assert.equal(app.intervals.size, 0);
  assert.deepEqual(app.native, [true, true, false]);
  assert.ok(app.audios.every((audio) => audio.src === '' && audio.paused));
});

test('crossfade follows media time and cancellation restores fallback volume', async () => {
  const app = engine();
  app.command(load('old', { volume: 80, muted: false }));
  await flush();
  app.command({ op: 'crossfade', id: 'next', url: 'https://example.test/next', seconds: 4 });
  await flush();
  app.audios[1].currentTime = 1;
  app.tick();
  const volume = app.audios[1].volume;
  assert.ok(volume > 0 && volume < 0.64);
  // Buffering may leave paused=false while the media clock stops.
  app.tick(30000);
  assert.equal(app.audios[1].volume, volume);
  app.command({ op: 'seek', seconds: 10 });
  assert.ok(Math.abs(app.audios[1].volume - 0.64) < 1e-10);
  assert.equal(app.audios[0].src, '');
  assert.equal(app.intervals.size, 0);
});

test('pause during crossfade startup still permits the fade to finish after resume', async () => {
  const app = engine();
  app.command(load('old'));
  await flush();
  const pending = deferred();
  app.audios[1].nextPlay = pending.promise;
  app.command({ op: 'crossfade', id: 'next', url: 'https://example.test/next', seconds: 4 });
  app.command({ op: 'pause', paused: true });
  pending.reject(new Error('Interrupted by pause'));
  await flush();
  assert.equal(app.errors().length, 0);
  app.command({ op: 'pause', paused: false });
  await flush();
  app.audios[1].currentTime = 4;
  app.tick();
  assert.equal(app.intervals.size, 0);
  assert.equal(app.audios[0].src, '');
  assert.ok(app.audios[0].paused);
});

test('failed crossfade stops both decks consistently with the backend error', async () => {
  const app = engine();
  app.command(load('old'));
  await flush();
  const pending = deferred();
  app.audios[1].nextPlay = pending.promise;
  app.command({ op: 'crossfade', id: 'next', url: 'https://example.test/next' });
  pending.reject(new Error('Unsupported media'));
  await flush();
  assert.equal(app.errors().length, 1);
  assert.equal(app.errors()[0].id, 'next');
  assert.equal(app.intervals.size, 0);
  assert.ok(app.audios.every((audio) => audio.src === '' && audio.paused));
});

test('queued pause events from a replaced load do not pause the new track in the backend', async () => {
  const app = engine();
  app.command(load('old'));
  await flush();
  app.command(load('next'));
  app.audios[0].emit('pause');
  await flush();
  assert.equal(app.reports.filter((report) => report.kind === 'paused').length, 0);
});

test('a media error after crossfade startup releases both decks and its timer', async () => {
  const app = engine();
  app.command(load('old'));
  await flush();
  app.command({ op: 'crossfade', id: 'next', url: 'https://example.test/next' });
  await flush();
  assert.equal(app.intervals.size, 1);
  app.audios[1].error = { code: 3 };
  app.audios[1].emit('error');
  assert.equal(app.errors().length, 1);
  assert.equal(app.errors()[0].id, 'next');
  assert.equal(app.intervals.size, 0);
  assert.ok(app.audios.every((audio) => audio.src === '' && audio.paused));
});

test('stalled playback past 5s reports stalled, re-resolves at currentTime, and continues seamlessly', async () => {
  const reloaded = [];
  const app = engine({
    onInvoke: async (command, payload) => {
      if (command === 'player_load') {
        reloaded.push(payload);
        app.command({
          op: 'load',
          id: payload.id,
          url: `https://example.test/${payload.id}?recovered=1`,
          start: payload.start,
          title: payload.title
        });
      }
    }
  });

  app.command(load('track5s', { title: 'Five Second Track' }));
  await flush();
  app.audios[0].readyState = 4;
  app.audios[0].emit('playing');
  app.audios[0].currentTime = 5.2;
  app.audios[0].emit('timeupdate');

  // Stream stalls at 5.2s; buffering watchdog fires after 4.5s and triggers recovery at 5.2s.
  app.audios[0].readyState = 2;
  app.audios[0].emit('stalled');
  app.tick(4600);
  await flush();
  await flush();

  const stalledReports = app.reports.filter((r) => r.command === 'player_web_report' && r.kind === 'stalled');
  assert.equal(stalledReports.length, 1);
  assert.equal(stalledReports[0].id, 'track5s');
  assert.equal(stalledReports[0].position, 5.2);
  assert.equal(reloaded.length, 1);
  assert.deepEqual(JSON.parse(JSON.stringify(reloaded[0])), { id: 'track5s', title: 'Five Second Track', start: 5.2 });
  assert.equal(app.errors().length, 0);

  // Recovered stream resumes at 5.2s and continues playing well past 5s (to 12s+).
  app.audios[0].readyState = 4;
  app.audios[0].emit('loadedmetadata');
  assert.equal(app.audios[0].currentTime, 5.2);
  app.audios[0].emit('playing');
  app.audios[0].currentTime = 12.4;
  app.audios[0].emit('timeupdate');
  assert.equal(app.audios[0].paused, false);
  assert.equal(app.errors().length, 0);
});

test('stall recovery is bounded after repeated unrecoverable stalls and pause cancels watchdog', async () => {
  let app;
  app = engine({
    onInvoke: async (command, payload) => {
      if (command === 'player_load') {
        app.command({ op: 'load', id: payload.id, url: 'https://example.test/retry', start: payload.start });
      }
    }
  });

  app.command(load('flaky'));
  await flush();
  app.audios[0].readyState = 2;
  app.audios[0].emit('waiting');

  // Pausing clears the stall watchdog so paused tracks never trigger spurious reloads.
  app.audios[0].paused = true;
  app.audios[0].emit('pause');
  app.tick(10000);
  await flush();
  assert.equal(app.reports.filter((r) => r.kind === 'stalled').length, 0);

  // Resume playback and simulate 3 consecutive stalls exceeding MAX_STALL_RECOVERIES (2).
  app.command({ op: 'pause', paused: false });
  await flush();
  for (let i = 0; i < 3; i++) {
    app.audios[0].readyState = 2;
    app.audios[0].emit('stalled');
    app.tick(4600);
    await flush();
    await flush();
  }
  assert.equal(app.reports.filter((r) => r.kind === 'stalled').length, 2);
  assert.equal(app.errors().length, 1);
  assert.equal(app.errors()[0].id, 'flaky');
});

test('suspended AudioContext retries resume without wedging deck playback', async () => {
  const pendingResume = deferred();
  const app = engine({ withAudioContext: true, initialAudioCtxState: 'suspended' });
  app.command({ op: 'audio', bands: [3, 0, 0, 0, 0, 0, 0, 0, 0, 0], normalize: false });
  const ctx = app.audioContexts[0];
  assert.ok(ctx);
  ctx.nextResume = pendingResume.promise;

  app.command(load('dspTrack'));
  // Even if AudioContext.resume() hangs past 250ms, playDeck proceeds to call audio.play().
  app.tick(300);
  await flush();
  assert.equal(app.audios[0].paused, false);
  assert.ok(ctx.resumeCalls >= 1);

  // When WebView later suspends AudioContext mid-track, onstatechange schedules recovery resume.
  pendingResume.resolve();
  ctx.state = 'suspended';
  ctx.onstatechange?.();
  app.tick(200);
  await flush();
  assert.equal(ctx.state, 'running');
});

test('stalled recovery that unblocks via AudioContext.resume resets buffering=false without reloading', async () => {
  const app = engine({ withAudioContext: true, initialAudioCtxState: 'running' });
  app.command({ op: 'audio', bands: [2, 0, 0, 0, 0, 0, 0, 0, 0, 0], normalize: false });
  const ctx = app.audioContexts[0];
  assert.ok(ctx);

  app.command(load('ctxRecoverTrack'));
  await flush();
  app.audios[0].readyState = 4;
  app.audios[0].emit('playing');

  // Simulate AudioContext suspension right as <audio> emits stalled while readyState >= 3.
  ctx.state = 'suspended';
  app.audios[0].emit('stalled');
  assert.equal(app.reports.filter((r) => r.kind === 'buffering' && r.buffering === true).length, 1);

  // Watchdog triggers at 4.5s -> resumes AudioContext -> sees readyState >= 3 -> clears buffering=false.
  app.tick(4600);
  await flush();
  await flush();

  assert.equal(ctx.state, 'running');
  assert.equal(app.reports.filter((r) => r.command === 'player_load').length, 0);
  assert.equal(app.reports.filter((r) => r.kind === 'stalled').length, 0);
  const bufferingEvents = app.reports.filter((r) => r.kind === 'buffering');
  assert.equal(bufferingEvents.at(-1).buffering, false);
});

test('long pause resets AudioContext retry cap and recovers dropped stream at preserved currentTime', async () => {
  const reloaded = [];
  const app = engine({
    withAudioContext: true,
    initialAudioCtxState: 'suspended',
    onInvoke: async (command, payload) => {
      if (command === 'player_load') {
        reloaded.push(payload);
        app.command({
          op: 'load',
          id: payload.id,
          url: `https://example.test/${payload.id}?recovered=1`,
          start: payload.start
        });
      }
    }
  });
  app.command({ op: 'audio', bands: [2, 0, 0, 0, 0, 0, 0, 0, 0, 0], normalize: false });
  const ctx = app.audioContexts[0];
  assert.ok(ctx);

  // Exhaust all 4 AudioContext resume retries during initial playback.
  ctx.failResumes = 20;
  ctx.state = 'suspended';
  app.command(load('longPauseTrack'));
  await flush();
  app.audios[0].emit('playing');
  for (const delay of [200, 400, 900, 1600]) {
    app.tick(delay);
    await flush();
  }
  const callsAfterExhaustion = ctx.resumeCalls;
  // Cap of 4 retries is exhausted: further ticks do not retry until reset.
  app.tick(5000);
  await flush();
  assert.equal(ctx.resumeCalls, callsAfterExhaustion);

  // Pause at 45.2s, then resume when stream dropped (first play() rejects NotAllowedError, retry also rejects).
  app.audios[0].currentTime = 45.2;
  app.command({ op: 'pause', paused: true });
  await flush();
  ctx.failResumes = 0;

  const notAllowed = Object.assign(new Error('NotAllowedError'), { name: 'NotAllowedError' });
  app.audios[0].nextPlayError = notAllowed;
  app.command({ op: 'pause', paused: false });
  await flush();
  // Wait past 150ms retry; second play() also fails because stream socket dropped during pause.
  app.audios[0].nextPlayError = new Error('Stream socket dropped');
  app.tick(200);
  await flush();
  await flush();

  // AudioContext retry counter was reset on resume, and recoverStalledDeck reloaded at preserved 45.2s.
  assert.ok(ctx.resumeCalls > callsAfterExhaustion);
  assert.equal(ctx.state, 'running');
  assert.equal(reloaded.length, 1);
  assert.equal(reloaded[0].id, 'longPauseTrack');
  assert.equal(reloaded[0].start, 45.2);
  app.audios[0].readyState = 1;
  app.audios[0].emit('loadedmetadata');
  assert.equal(app.audios[0].currentTime, 45.2);
  assert.equal(app.audios[0].paused, false);
  assert.equal(app.errors().length, 0);
});

test('op loading holds Android playback lock past 3500ms across slow track resolution and clears on exit', async () => {
  const app = engine();
  app.command(load('track1'));
  await flush();
  app.audios[0].readyState = 4;
  app.audios[0].emit('playing');

  // Track 1 ends -> arms 3500ms idle grace timer -> Rust immediately emits op: 'loading' for track 2.
  app.audios[0].ended = true;
  app.audios[0].paused = true;
  app.audios[0].emit('ended');
  app.command({ op: 'loading', id: 'track2' });
  assert.equal(app.native.at(-1), true);

  // Cold stream resolution takes 5000ms (> 3500ms grace); lock must stay active.
  app.tick(5000);
  assert.equal(app.native.at(-1), true);

  // Track 2 loads and starts playing (clears transitionPending), then explicit pause releases lock after 3500ms.
  app.command(load('track2'));
  await flush();
  app.audios[0].readyState = 4;
  app.audios[0].emit('playing');
  app.command({ op: 'pause', paused: true });
  app.tick(3600);
  assert.equal(app.native.at(-1), false);

  // Stop also clears transitionPending immediately.
  app.command({ op: 'loading', id: 'track3' });
  assert.equal(app.native.at(-1), true);
  app.command({ op: 'stop' });
  assert.equal(app.native.at(-1), false);
});

test('missing loadedmetadata/canplay still reports loaded on playing, timeupdate, and before ended', async () => {
  const app = engine();

  // Case 1: playing emits loaded if missed earlier.
  app.command(load('pTrack'));
  await flush();
  app.audios[0].emit('playing');
  assert.deepEqual(
    app.reports.filter((r) => r.kind === 'loaded').map((r) => r.id),
    ['pTrack']
  );

  // Case 2: timeupdate emits loaded if playing/canplay/loadedmetadata were all missed.
  app.command(load('tTrack'));
  await flush();
  app.audios[0].currentTime = 1.2;
  app.audios[0].emit('timeupdate');
  assert.deepEqual(
    app.reports.filter((r) => r.kind === 'loaded').map((r) => r.id),
    ['pTrack', 'tTrack']
  );

  // Case 3: ended guarantees loaded is emitted before ended.
  app.command(load('eTrack'));
  await flush();
  app.audios[0].emit('ended');
  const kinds = app.reports.filter((r) => r.id === 'eTrack').map((r) => r.kind);
  assert.deepEqual(kinds, ['loaded', 'ended']);
});

test('near-EOF media error or stall exhaustion emits ended instead of failing playback', async () => {
  const app = engine({
    onInvoke: async (command, payload) => {
      if (command === 'player_load') {
        app.command({ op: 'load', id: payload.id, url: 'https://example.test/retry', start: payload.start });
      }
    }
  });

  // Case 1: <audio> error within 2.5s of duration (>10s) emits ended instead of error.
  app.command(load('eofErrorTrack'));
  await flush();
  app.audios[0].duration = 180;
  app.audios[0].currentTime = 178.2;
  app.audios[0].error = { code: 2, message: 'truncated tail' };
  app.audios[0].emit('error');
  assert.equal(app.errors().length, 0);
  assert.deepEqual(
    app.reports.filter((r) => r.kind === 'ended').map((r) => r.id),
    ['eofErrorTrack']
  );
  // Uses grace timer (false only after 3500ms), not immediate drop.
  assert.notEqual(app.native.at(-1), false);

  // Case 2: stall exhaustion within 2.5s of duration emits ended instead of error.
  app.command(load('eofStallTrack'));
  await flush();
  app.audios[0].duration = 180;
  app.audios[0].currentTime = 178.0;
  app.audios[0].readyState = 2;
  for (let i = 0; i < 3; i++) {
    app.audios[0].currentTime = 178.0;
    app.audios[0].emit('stalled');
    app.tick(4600);
    await flush();
    await flush();
  }
  assert.equal(app.errors().length, 0);
  assert.deepEqual(
    app.reports.filter((r) => r.kind === 'ended').map((r) => r.id),
    ['eofErrorTrack', 'eofStallTrack']
  );
});

test('transient play() AbortError retries AudioContext.resume and audio.play once after 150ms and succeeds', async () => {
  const app = engine({ withAudioContext: true, initialAudioCtxState: 'suspended' });
  app.command({ op: 'audio', bands: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0], normalize: false });
  const ctx = app.audioContexts[0];
  assert.ok(ctx);

  const abortErr = Object.assign(new Error('AbortError'), { name: 'AbortError' });
  app.audios[0].nextPlayError = abortErr;
  app.command(load('transientTrack'));
  await flush();
  ctx.state = 'suspended';
  app.tick(160);
  await flush();
  await flush();

  assert.equal(app.errors().length, 0);
  assert.equal(ctx.state, 'running');
  assert.equal(app.audios[0].paused, false);
});

test('resume_error recovery still reloads paused deck even when readyState >= 3 and AudioContext resumes inside recoverStalledDeck', async () => {
  const reloaded = [];
  const app = engine({
    withAudioContext: true,
    initialAudioCtxState: 'running',
    onInvoke: async (command, payload) => {
      if (command === 'player_load') {
        reloaded.push(payload);
        app.command({
          op: 'load',
          id: payload.id,
          url: `https://example.test/${payload.id}?recovered=1`,
          start: payload.start
        });
      }
    }
  });
  app.command({ op: 'audio', bands: [2, 0, 0, 0, 0, 0, 0, 0, 0, 0], normalize: false });
  const ctx = app.audioContexts[0];
  assert.ok(ctx);

  app.command(load('resumeCtxTrack'));
  await flush();
  app.audios[0].readyState = 4;
  app.audios[0].emit('playing');
  app.audios[0].currentTime = 33.5;
  app.command({ op: 'pause', paused: true });
  await flush();

  // Keep AudioContext suspended during playDeck's initial & 150ms retry attempts,
  // then let it resume to 'running' inside recoverStalledDeck while audio stays paused with readyState >= 3.
  app.audios[0].keepPausedOnReject = true;
  app.audios[0].readyState = 4;
  ctx.state = 'suspended';
  ctx.failResumes = 4;

  app.audios[0].nextPlayError = Object.assign(new Error('NotAllowedError'), { name: 'NotAllowedError' });
  app.command({ op: 'pause', paused: false });
  await flush();

  app.audios[0].nextPlayError = new Error('Stream interrupted');
  app.tick(200);
  await flush();
  await flush();

  assert.equal(ctx.state, 'running');
  assert.equal(reloaded.length, 1);
  assert.equal(reloaded[0].id, 'resumeCtxTrack');
  assert.equal(reloaded[0].start, 33.5);
  app.audios[0].readyState = 4;
  app.audios[0].emit('loadedmetadata');
  assert.equal(app.audios[0].currentTime, 33.5);
  assert.equal(app.audios[0].paused, false);
  assert.equal(app.errors().length, 0);
});
