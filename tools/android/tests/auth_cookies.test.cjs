const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { createRequire } = require('node:module');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');

const root = path.resolve(__dirname, '../../..');
const ts = createRequire(path.join(root, 'apps/desktop/web/package.json'))('typescript');
const compile = file => ts.transpileModule(readFileSync(path.join(root, file), 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;
const audioCode = compile('apps/desktop/web/src/lib/mobile/webAudioEngine.ts');
const mobileAudioHelpers = Object.fromEntries(
  ['webAudioBridge.ts', 'webAudioDeck.ts', 'webAudioDsp.ts', 'webAudioTypes.ts', 'webAudioVideo.ts']
    .map(name => [`./${name}`, compile(`apps/desktop/web/src/lib/mobile/${name}`)])
);
const authCode = compile('apps/desktop/web/src/lib/shared/auth.svelte.ts');
const flush = () => new Promise(resolve => setImmediate(resolve));
const info = { signedIn: true, plan: 'premium', name: 'Seaow', avatar: null, channelId: null };
const deferred = () => { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; };

function bridgeFixture(native = () => {}, { listenOverride, invokeOverride, authState = {} } = {}) {
  const timers = new Map(), ids = [], calls = [], exports = {};
  const authEvents = [];
  const authMock = {
    ready: false,
    busy: false,
    switching: false,
    signedIn: false,
    plan: 'unknown',
    name: '',
    avatar: null,
    channelId: null,
    ...authState,
    applyExternal(v) { authEvents.push({ type: 'applyExternal', info: v }); },
    cancelBusy() { authEvents.push({ type: 'cancelBusy' }); },
    failAndroidLogin(reason) { authEvents.push({ type: 'failAndroidLogin', reason }); }
  };
  const window = { __SEAOW_ANDROID__: { refreshYoutubeCookies(id) { ids.push(id); native(id); } }, addEventListener() {} };
  let nextTimer = 0;
  class Media { addEventListener() {} }
  const loadedHelpers = new Map();
  const context = vm.createContext({ exports, window, Audio: Media, console,
    setTimeout(callback, delay) { const id = ++nextTimer; timers.set(id, { callback, delay }); return id; },
    clearTimeout(id) { timers.delete(id); },
    require(id) {
      if (Object.prototype.hasOwnProperty.call(mobileAudioHelpers, id)) {
        if (!loadedHelpers.has(id)) {
          const modExports = {};
          loadedHelpers.set(id, modExports);
          vm.runInContext(`(function(exports, require){${mobileAudioHelpers[id]}\n})`, context)(modExports, context.require);
        }
        return loadedHelpers.get(id);
      }
      if (id === '@tauri-apps/api/core') return { invoke: async (command, args) => {
        calls.push({ command, args });
        if (invokeOverride) return invokeOverride(command, args);
        return info;
      } };
      if (id === '#lib/shared/events.ts') return { listen: listenOverride ?? (async () => () => {}) };
      if (id.includes('auth.svelte')) return { auth: authMock };
      if (id === './solverWorker.ts') return { MobileSolverWorker: class { reset() {} } };
      throw new Error(id);
    }
  });
  vm.runInContext(`(function(exports, require){${audioCode}\n})`, context)(exports, context.require);
  return { window, exports, timers, ids, calls, authMock, authEvents, respond(id, header, version = 1) { window.__SEAOW_ON_ANDROID_COOKIE_REFRESH__(id, header, version); } };
}

function accountFixture({ android = true, cookies = Promise.resolve('SAPISID=youtube'), listenReady = Promise.resolve(), initWebAudio = Promise.resolve(), invokeOverride } = {}) {
  const calls = [], exports = {}, timers = [];
  let nativeReads = 0, webAudioInits = 0, libraryLoads = 0;
  vm.runInNewContext(authCode, { exports, $state: value => value, console,
    setTimeout(callback) { timers.push(callback); return timers.length; },
    require(id) {
      if (id.includes('api.ts')) return { api: { clearCache() {}, invalidate() {} } };
      if (id.includes('library.svelte')) return { library: { clear() {}, load: async () => { libraryLoads++; } } };
      if (id.includes('settings.ts')) return { inTauri: true, inPreview: false, hasTauri: true, isAndroid: android };
      if (id === '#lib/shared/events.ts') return { listen: async () => { await listenReady; return () => {}; } };
      if (id === '@tauri-apps/api/core') return { invoke: async (command, args) => {
        calls.push({ command, args });
        if (invokeOverride) return invokeOverride(command, args);
        return command === 'auth_logout' ? { ...info, signedIn: false } : info;
      } };
      if (id.includes('webAudioEngine.ts')) return {
        initWebAudioEngine() { webAudioInits++; return initWebAudio; },
        refreshAndroidAuthCookies() { nativeReads++; return cookies; }
      };
      throw new Error(id);
    }
  });
  return { auth: exports.auth, calls, get nativeReads() { return nativeReads; }, get webAudioInits() { return webAudioInits; }, get libraryLoads() { return libraryLoads; } };
}

test('scoped-cookie refresh coalesces and accepts only its correlated native response', async () => {
  const f = bridgeFixture();
  const first = f.exports.refreshAndroidAuthCookies();
  assert.equal(first, f.exports.refreshAndroidAuthCookies());
  assert.equal(f.ids.length, 1);
  f.respond('unrelated', 'SAPISID=other');
  assert.equal(f.timers.size, 1);
  f.respond(f.ids[0], 'SAPISID=youtube; SID=music');
  assert.equal(await first, 'SAPISID=youtube; SID=music');
  assert.equal(f.timers.size, 0);
});

test('unknown scope, empty cookies, malformed headers and oversized data cannot migrate', async () => {
  for (const [header, version] of [['SAPISID=google', 0], ['SAPISID=google', 2], ['', 1], ['NOT_SAPISID=x', 1], ['SAPISID=x\r\nOther: value', 1], ['SAPISID=x\0', 1], [`SAPISID=${'x'.repeat(65_536)}`, 1]]) {
    const f = bridgeFixture(), result = f.exports.refreshAndroidAuthCookies();
    f.respond(f.ids[0], header, version);
    assert.equal(await result, null);
  }
});

test('native refresh is bounded and a timed-out response cannot settle the next request', async () => {
  const f = bridgeFixture(), first = f.exports.refreshAndroidAuthCookies();
  const [timer] = f.timers.values();
  assert.equal(timer.delay, 4_000);
  timer.callback();
  assert.equal(await first, null);
  const second = f.exports.refreshAndroidAuthCookies();
  f.respond(f.ids[0], 'SAPISID=stale');
  assert.equal(f.timers.size, 1);
  f.respond(f.ids[1], 'SAPISID=current');
  assert.equal(await second, 'SAPISID=current');
});

test('missing or throwing native bridge leaves a recoverable empty result', async () => {
  const missing = bridgeFixture();
  delete missing.window.__SEAOW_ANDROID__.refreshYoutubeCookies;
  assert.equal(await missing.exports.refreshAndroidAuthCookies(), null);
  const throwing = bridgeFixture(() => { throw new Error('unavailable'); });
  assert.equal(await throwing.exports.refreshAndroidAuthCookies(), null);
  assert.equal(throwing.timers.size, 0);
});

test('login callback rejects the old merged-cookie contract and sends the scope for new callbacks', async () => {
  const f = bridgeFixture();
  f.exports.initWebAudioEngine();
  f.window.__SEAOW_ON_ANDROID_COOKIES__('SAPISID=old', '0', '');
  await flush();
  assert.equal(f.calls.length, 0);
  f.window.__SEAOW_ON_ANDROID_COOKIES__('SAPISID=youtube', '2', 'brand', 1);
  await flush();
  assert.equal(f.calls.length, 1);
  assert.equal(f.calls[0].command, 'auth_mobile_cookies');
  assert.equal(f.calls[0].args.cookieScopeVersion, 1);
  assert.equal(f.calls[0].args.authuser, '2');
  assert.equal(f.calls[0].args.pageId, 'brand');
});

test('Android startup restores browser-scoped cookies without defaulting the saved account', async () => {
  const f = accountFixture();
  await f.auth.init();
  assert.equal(f.nativeReads, 1);
  assert.equal(f.calls.length, 1);
  assert.equal(f.calls[0].command, 'auth_mobile_cookies');
  assert.equal(f.calls[0].args.refreshOnly, true);
  assert.equal(f.calls[0].args.cookieScopeVersion, 1);
  assert.equal(f.calls[0].args.authuser, undefined);
  assert.equal(f.calls[0].args.pageId, undefined);
  assert.equal(f.auth.signedIn, true);
});

test('Desktop startup keeps its existing refresh path without reading Android cookies', async () => {
  const f = accountFixture({ android: false });
  await f.auth.init();
  assert.equal(f.nativeReads, 0);
  assert.deepEqual(f.calls.map(call => call.command), ['auth_refresh']);
});

test('missing jar or failed migration falls back to sanitized native state', async () => {
  const missing = accountFixture({ cookies: Promise.resolve(null) });
  await missing.auth.init();
  assert.deepEqual(missing.calls.map(call => call.command), ['auth_refresh']);
  const failed = accountFixture({ invokeOverride(command) {
    if (command === 'auth_mobile_cookies') throw new Error('no prior identity');
    return { ...info, signedIn: false };
  } });
  await failed.auth.init();
  assert.deepEqual(failed.calls.map(call => call.command), ['auth_mobile_cookies', 'auth_refresh']);
  assert.equal(failed.auth.signedIn, false);
  assert.equal(failed.auth.ready, true);
});

for (const operation of ['logout', 'login', 'switchAccount']) {
  test(`startup cookie refresh cannot resurrect a session after ${operation}`, async () => {
    const pending = deferred(), f = accountFixture({ cookies: pending.promise });
    const startup = f.auth.init();
    await flush();
    await f.auth[operation]();
    pending.resolve('SAPISID=late');
    await startup;
    assert.equal(f.calls.some(call => call.command === 'auth_mobile_cookies'), false);
    assert.equal(f.calls.some(call => call.command === 'auth_refresh'), false);
  });
}

test('late startup state is not applied after an explicit session change', async () => {
  const pending = deferred(), f = accountFixture({ android: false, invokeOverride(command) {
    if (command === 'auth_refresh') return pending.promise;
    return { ...info, signedIn: false };
  } });
  const startup = f.auth.init();
  await flush();
  await f.auth.logout();
  pending.resolve(info);
  await startup;
  assert.equal(f.auth.signedIn, false);
});

test('logout before native listeners are ready also cancels startup restoration', async () => {
  const pending = deferred(), f = accountFixture({ listenReady: pending.promise });
  const startup = f.auth.init();
  await flush();
  await f.auth.logout();
  pending.resolve();
  await startup;
  assert.equal(f.nativeReads, 0);
  assert.equal(f.calls.some(call => call.command === 'auth_mobile_cookies' || call.command === 'auth_refresh'), false);
});

test('initWebAudioEngine returns a singleton promise awaiting mobile-auth listener readiness and retries on error', async () => {
  const authListener = deferred();
  let failOnce = true;
  const f = bridgeFixture(() => {}, {
    listenOverride: async (event) => {
      if (event === 'seaow://mobile-auth') {
        if (failOnce) {
          failOnce = false;
          throw new Error('transient listener error');
        }
        await authListener.promise;
      }
      return () => {};
    }
  });
  await assert.rejects(() => f.exports.initWebAudioEngine(), /transient listener error/);
  const p1 = f.exports.initWebAudioEngine();
  const p2 = f.exports.initWebAudioEngine();
  assert.equal(p1, p2);
  let settled = false;
  void p1.then(() => { settled = true; });
  await flush();
  assert.equal(settled, false);
  authListener.resolve();
  await p1;
  assert.equal(settled, true);
});

test('Android login awaits initWebAudioEngine readiness before invoking auth_login', async () => {
  const ready = deferred();
  const f = accountFixture({ initWebAudio: ready.promise });
  const pending = f.auth.login();
  await flush();
  assert.equal(f.webAudioInits, 1);
  assert.equal(f.calls.length, 0);
  ready.resolve();
  await pending;
  assert.deepEqual(f.calls.map(c => c.command), ['auth_login']);
});

test('unverified cookie verification triggers failAndroidLogin and deduplicates already-applied session', async () => {
  const failed = bridgeFixture(() => {}, {
    invokeOverride: async () => { throw 'mobile_auth_unverified'; }
  });
  failed.exports.initWebAudioEngine();
  failed.window.__SEAOW_ON_ANDROID_COOKIES__('SAPISID=immature', '0', '', 1);
  await flush();
  assert.deepEqual(failed.authEvents, [{ type: 'failAndroidLogin', reason: 'mobile_auth_unverified' }]);

  const invalid = bridgeFixture();
  invalid.exports.initWebAudioEngine();
  invalid.window.__SEAOW_ON_ANDROID_COOKIES__('', '0', '', 1);
  await flush();
  assert.deepEqual(invalid.authEvents, [{ type: 'failAndroidLogin', reason: 'invalid_mobile_cookies' }]);

  // When Rust seaow://auth already updated auth state before invoke resolves, applyExternal is deduplicated
  const deduped = bridgeFixture(() => {}, {
    authState: { ready: true, busy: false, switching: false, signedIn: true, plan: 'premium', name: 'Seaow', avatar: null, channelId: null }
  });
  deduped.exports.initWebAudioEngine();
  deduped.window.__SEAOW_ON_ANDROID_COOKIES__('SAPISID=youtube', '0', '', 1);
  await flush();
  assert.equal(deduped.authEvents.some(e => e.type === 'applyExternal'), false);

  // __SEAOW_ON_ANDROID_AUTH_FAILED__ distinguishes cancellation vs failure
  deduped.window.__SEAOW_ON_ANDROID_AUTH_FAILED__('cancelled');
  deduped.window.__SEAOW_ON_ANDROID_AUTH_FAILED__({ cancelled: true });
  deduped.window.__SEAOW_ON_ANDROID_AUTH_FAILED__({ reason: 'webview_ssl_error' });
  assert.deepEqual(deduped.authEvents, [
    { type: 'cancelBusy' },
    { type: 'cancelBusy' },
    { type: 'failAndroidLogin', reason: 'webview_ssl_error' }
  ]);
});
