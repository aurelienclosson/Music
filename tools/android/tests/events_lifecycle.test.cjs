const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { createRequire } = require('node:module');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');

const root = path.resolve(__dirname, '../../..');
const ts = createRequire(path.join(root, 'apps/desktop/web/package.json'))('typescript');
const compiled = ts.transpileModule(readFileSync(path.join(root, 'apps/desktop/web/src/lib/shared/events.ts'), 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;
const settle = () => new Promise(resolve => setImmediate(resolve));
const deferred = () => { let resolve, reject; const promise = new Promise((yes, no) => { resolve = yes; reject = no; }); return { promise, resolve, reject }; };

function fixture(options = {}) {
  const calls = [], listeners = [], cleanups = [], timers = new Map();
  let timerId = 0;
  const native = {
    listen(event, callback, listenerOptions) {
      const index = listeners.length;
      calls.push({ event, callback, options: listenerOptions }); listeners.push(callback);
      options.onListen?.();
      if (options.registrationError) throw options.registrationError;
      const unlisten = () => {
        cleanups.push(index);
        if (options.cleanupError) return Promise.reject(options.cleanupError);
        return options.cleanupGate?.promise ?? Promise.resolve();
      };
      const promise = options.listenGate ? options.listenGate.promise.then(() => unlisten) : Promise.resolve(unlisten);
      calls[index].promise = promise;
      return promise;
    },
    once: (...args) => native.listen(...args),
    emit() {}, emitTo() {}, TauriEvent: { WINDOW_RESUMED: 'tauri://resumed' }
  };
  const exports = {};
  const context = {
    exports, console,
    require(name) {
      if (name === '@tauri-apps/api/event') return native;
      if (name === '#lib/shared/settings.ts') return { isAndroid: options.android ?? true, inTauri: options.tauri ?? true };
      throw new Error(`Unexpected lifecycle dependency ${name}`);
    },
    setTimeout(callback, duration) {
      if (options.forbidTracking) throw new Error('Desktop started a lifecycle timer');
      const id = ++timerId; timers.set(id, { callback, duration }); return id;
    },
    clearTimeout(id) { timers.delete(id); }
  };
  if (options.forbidTracking) context.Set = class { constructor() { throw new Error('Desktop created a lifecycle registry'); } };
  vm.runInNewContext(compiled, context);
  return { helper: exports, native, calls, listeners, cleanups, timers };
}

test('Desktop and browser forwarding retain native promises, callbacks, options and exports without a registry', async () => {
  for (const platform of [{ android: false, tauri: true }, { android: true, tauri: false }]) {
    const f = fixture({ ...platform, forbidTracking: true });
    const handler = () => {}, options = { target: 'main' };
    const promise = f.helper.listen('seaow://state', handler, options);
    assert.equal(promise, f.calls[0].promise);
    assert.equal(f.calls[0].callback, handler); assert.equal(f.calls[0].options, options);
    assert.equal(f.helper.emit, f.native.emit); assert.equal(f.helper.emitTo, f.native.emitTo);
    assert.equal(f.helper.TauriEvent, f.native.TauriEvent);
    const once = f.helper.once('seaow://once', handler, options);
    assert.equal(once, f.calls[1].promise);
    await f.helper.drainAndroidEventListeners();
    assert.deepEqual(f.cleanups, []); assert.equal(f.timers.size, 0);
  }
});

test('drain makes callbacks inert immediately and waits for the real asynchronous unlisten acknowledgement', async () => {
  const cleanupGate = deferred(), f = fixture({ cleanupGate });
  let callbacks = 0, drained = false;
  const stop = await f.helper.listen('seaow://state', () => callbacks++);
  f.listeners[0]({ payload: 1 }); assert.equal(callbacks, 1);
  const drain = f.helper.drainAndroidEventListeners().then(() => { drained = true; });
  f.listeners[0]({ payload: 2 });
  await settle();
  assert.equal(callbacks, 1); assert.equal(drained, false); assert.deepEqual(f.cleanups, [0]);
  await assert.rejects(f.helper.listen('seaow://new', () => {}), /ui_reload_listener_stopping/);
  assert.equal(f.calls.length, 1, 'stopping cannot register a new native listener');
  cleanupGate.resolve(); await drain;
  await stop(); await stop();
  assert.equal(drained, true); assert.deepEqual(f.cleanups, [0], 'late cleanup is idempotent');
  assert.equal(f.timers.size, 0);
});

test('a registration still pending at drain time must finish and be unregistered before drain resolves', async () => {
  const listenGate = deferred(), cleanupGate = deferred(), f = fixture({ listenGate, cleanupGate });
  let callbacks = 0, drained = false;
  const listening = f.helper.listen('seaow://state', () => callbacks++);
  const drain = f.helper.drainAndroidEventListeners().then(() => { drained = true; });
  f.listeners[0]({ payload: 'late' });
  await settle(); assert.equal(drained, false); assert.deepEqual(f.cleanups, []);
  listenGate.resolve(); await settle();
  assert.deepEqual(f.cleanups, [0]); assert.equal(drained, false); assert.equal(callbacks, 0);
  cleanupGate.resolve(); await drain;
  const stop = await listening; await stop();
  assert.deepEqual(f.cleanups, [0]);
});

test('a previously dropped unlisten promise is still awaited by the central drain', async () => {
  const cleanupGate = deferred(), f = fixture({ cleanupGate });
  const stop = await f.helper.listen('seaow://state', () => {});
  stop(); // Existing APIs declare void; their caller may ignore the promise.
  await settle();
  let drained = false;
  const drain = f.helper.drainAndroidEventListeners().then(() => { drained = true; });
  await settle(); assert.equal(drained, false); assert.deepEqual(f.cleanups, [0]);
  cleanupGate.resolve(); await drain; assert.equal(drained, true);
});

test('cleanup failure is sanitized and prevents successful drain even after ordinary cleanup was attempted', async () => {
  const f = fixture({ cleanupError: new Error('private URL and token should not escape') });
  const stop = await f.helper.listen('seaow://state', () => {});
  await assert.rejects(stop(), error => error.message === 'ui_reload_listener_cleanup');
  const first = f.helper.drainAndroidEventListeners();
  assert.equal(first, f.helper.drainAndroidEventListeners());
  await assert.rejects(first, error => error.message === 'ui_reload_listener_cleanup');
  assert.deepEqual(f.cleanups, [0]);
});

test('a failed native registration is not mistaken for a proved clean document', async () => {
  const f = fixture({ registrationError: new Error('private native detail') });
  let promise;
  assert.doesNotThrow(() => { promise = f.helper.listen('seaow://state', () => {}); });
  await assert.rejects(promise, error => error.message === 'ui_reload_listener_registration');
  await assert.rejects(f.helper.drainAndroidEventListeners(), error => error.message === 'ui_reload_listener_cleanup');
  assert.equal(f.cleanups.length, 0);
});

test('drain waits for every registration instead of returning after the first rejected one', async () => {
  const firstGate = deferred(), secondGate = deferred(), cleanupGate = deferred();
  const f = fixture({ cleanupGate });
  let count = 0;
  const original = f.native.listen;
  f.native.listen = (...args) => {
    const promise = original(...args);
    return (++count === 1 ? firstGate.promise : secondGate.promise).then(() => promise);
  };
  const first = f.helper.listen('seaow://first', () => {}), second = f.helper.listen('seaow://second', () => {});
  let settled = false;
  const drain = f.helper.drainAndroidEventListeners().catch(error => { settled = true; throw error; });
  firstGate.reject(new Error('registration failed')); await assert.rejects(first); await settle();
  assert.equal(settled, false);
  secondGate.resolve(); await settle(); assert.equal(settled, false);
  cleanupGate.resolve(); await second;
  await assert.rejects(drain, /ui_reload_listener_cleanup/); assert.equal(settled, true);
});

test('deadline fails closed, keeps pending cleanup alive and never reopens registration', async () => {
  const listenGate = deferred(), cleanupGate = deferred(), f = fixture({ listenGate, cleanupGate });
  let callbacks = 0;
  const registration = f.helper.listen('seaow://state', () => callbacks++);
  const drain = f.helper.drainAndroidEventListeners();
  const deadline = [...f.timers.values()][0]; assert.equal(deadline.duration, 15000);
  deadline.callback();
  await assert.rejects(drain, /ui_reload_listener_timeout/);
  listenGate.resolve(); await settle(); assert.deepEqual(f.cleanups, [0]);
  f.listeners[0]({ payload: 'late' }); assert.equal(callbacks, 0);
  cleanupGate.resolve(); await registration;
  assert.equal(f.helper.drainAndroidEventListeners(), drain);
  await assert.rejects(f.helper.listen('seaow://new', () => {}), /ui_reload_listener_stopping/);
  assert.equal(f.calls.length, 1);
});

test('a reentrant drain during the native registration call still captures that registration', async () => {
  const listenGate = deferred(), cleanupGate = deferred();
  let drain;
  const options = { listenGate, cleanupGate, onListen: () => { drain = f.helper.drainAndroidEventListeners(); } };
  const f = fixture(options);
  const registration = f.helper.listen('seaow://state', () => { throw new Error('must stay inert'); });
  listenGate.resolve(); await settle(); assert.deepEqual(f.cleanups, [0]);
  cleanupGate.resolve(); await registration; await drain;
});

test('once cleanup is tracked even when its first event arrives before listen resolves', async () => {
  const listenGate = deferred(), cleanupGate = deferred(), f = fixture({ listenGate, cleanupGate });
  let callbacks = 0;
  const registration = f.helper.once('seaow://once', () => callbacks++);
  f.listeners[0]({ payload: 1 }); f.listeners[0]({ payload: 2 }); assert.equal(callbacks, 1);
  listenGate.resolve(); await registration; await settle();
  assert.deepEqual(f.cleanups, [0]);
  const drain = f.helper.drainAndroidEventListeners();
  cleanupGate.resolve(); await drain; assert.deepEqual(f.cleanups, [0]);
});

test('a fresh document can register while callbacks retained from the previous generation remain inert', async () => {
  const old = fixture(); let stale = 0, fresh = 0;
  await old.helper.listen('seaow://state', () => stale++);
  await old.helper.drainAndroidEventListeners();
  const current = fixture(); await current.helper.listen('seaow://state', () => fresh++);
  old.listeners[0]({ payload: 1 }); current.listeners[0]({ payload: 1 });
  assert.equal(stale, 0); assert.equal(fresh, 1);
  await current.helper.drainAndroidEventListeners();
});
