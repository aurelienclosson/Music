const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');
const { afterEach, test } = require('node:test');
const root = path.resolve(__dirname, '../../..');
const requireUi = createRequire(path.join(root, 'apps/desktop/web/package.json'));
const ts = requireUi('typescript');
const { compile } = requireUi('svelte/compiler');
const { render } = requireUi('svelte/server');
const read = p => fs.readFileSync(path.join(root, p), 'utf8');
const transpile = source => ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS } }).outputText;
const file = 'apps/desktop/web/src/lib/mobile/uiUpdater.svelte.ts';
const source = read(file);
const flush = () => new Promise(resolve => setImmediate(resolve));
const plain = value => JSON.parse(JSON.stringify(value));
const deferred = () => { let resolve, reject; const promise = new Promise((ok, fail) => { resolve = ok; reject = fail; }); return { promise, resolve, reject }; };
const fixtures = new Set();
afterEach(() => { for (const f of fixtures) f.updater.destroy(); fixtures.clear(); });
function clock() {
  let now = 10000, id = 0;
  const timers = new Map();
  return { now: () => now, timers,
    setTimeout(fn, delay) { const key = ++id; timers.set(key, { at: now + delay, fn }); return key; },
    clearTimeout(key) { timers.delete(key); },
    async advance(delay) {
      const end = now + delay;
      for (;;) {
        const next = [...timers].sort((a, b) => a[1].at - b[1].at)[0];
        if (!next || next[1].at > end) break;
        now = next[1].at; timers.delete(next[0]); next[1].fn(); await flush();
      }
      now = end; await flush();
    }
  };
}
function events(values = {}) {
  const handlers = new Map();
  return { ...values,
    addEventListener(name, fn) { if (!handlers.has(name)) handlers.set(name, new Set()); handlers.get(name).add(fn); },
    removeEventListener(name, fn) { handlers.get(name)?.delete(fn); },
    emit(name) { for (const fn of handlers.get(name) ?? []) fn(); },
    count: () => [...handlers.values()].reduce((sum, entries) => sum + entries.size, 0)
  };
}
const release = { version: '2026.10.27', releaseId: 'pack-B', sequence: 2, totalBytes: 2000, totalFiles: 4 };
function state(phase = 'idle', extras = {}) {
  return { supported: true, revision: 1, phase, currentUiVersion: '2026.10.26', currentReleaseId: 'pack-A', nativeVersion: '1.0.16', nativeVersionCode: 1000016,
    available: phase === 'idle' ? null : release, downloadedBytes: 0, totalBytes: 2000, completedFiles: 0, totalFiles: 4, ...extras };
}
async function fixture(options = {}) {
  const time = clock(), calls = [], order = [];
  const window = events({ location: { href: options.href ?? 'http://tauri.localhost/__ui/pack-A/index.html?__ui_document=document-A' } });
  const document = { visibilityState: 'visible' }, navigator = { onLine: true };
  const apk = { status: 'idle', confirmingInstall: false, requestingConfirmation: false, dialogOpen: false, overlayOpen: false };
  const player = { playing: options.playing ?? false, flushSave() { order.push('save'); }, toggle() { order.push('pause'); this.playing = !this.playing; } };
  const auth = { busy: false, switching: false };
  let listener, unlistens = 0, native = options.state ?? state(), revision = native.revision;
  const f = { time, calls, order, window, document, navigator, apk, player, auth,
    setNative(value) { native = value; revision = Math.max(revision, value.revision); },
    event(value, updateNative = true) { if (updateNative) f.setNative(value); listener({ payload: value }); },
    next(phase, extra = {}) { return state(phase, { ...extra, revision: ++revision }); },
    count(name) { return calls.filter(v => v.name === name).length; }, get unlistens() { return unlistens; }
  };
  const dependencies = {
    '@tauri-apps/api/core': { invoke: async (name, args) => {
      calls.push({ name, args }); order.push(name);
      if (options.handlers?.[name]) return options.handlers[name](args, f);
      if (name === 'ui_update_state') return native;
      if (name === 'ui_update_boot_info') return { releaseId: options.claim ?? 'pack-A', bootToken: 'PRIVATE-BOOT-TOKEN' };
      if (name === 'ui_update_confirm_boot') return true;
      return native;
    } },
    '#lib/shared/events.ts': { listen: async (_, fn) => { listener = fn; if (options.listenGate) await options.listenGate; return async () => { unlistens++; if (options.unlistenGate) await options.unlistenGate; }; } },
    '#lib/shared/settings.ts': { inTauri: options.inTauri !== false, isAndroid: options.android !== false },
    '#lib/shared/player.svelte.ts': { player },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/mobile/updater.svelte.ts': { mobileUpdater: apk }
  };
  if (options.realRegistry) {
    const nativeEvents = dependencies['#lib/shared/events.ts'], registry = {};
    vm.runInNewContext(transpile(read('apps/desktop/web/src/lib/shared/events.ts')), { exports: registry,
      setTimeout: time.setTimeout, clearTimeout: time.clearTimeout,
      require: name => name === '@tauri-apps/api/event' ? nativeEvents : dependencies[name]
    }, { filename: 'events.ts' });
    dependencies['#lib/shared/events.ts'] = registry; f.registry = registry;
  }
  const rune = value => value; rune.raw = rune;
  const context = { exports: {}, window, document, navigator, URL, Date: { now: time.now }, $state: rune,
    setTimeout: time.setTimeout, clearTimeout: time.clearTimeout,
    require: name => { assert.ok(dependencies[name], `Unexpected import ${name}`); return dependencies[name]; } };
  const claimed = options.claim ?? 'pack-A';
  vm.runInNewContext(transpile(source.replaceAll('import.meta.env.VITE_SEAOW_ANDROID_UI_RELEASE_ID', JSON.stringify(claimed))
    .replaceAll('import.meta.env.VITE_SEAOW_ANDROID_UI_VERSION', '"2026.10.26"')), context, { filename: file });
  f.exports = context.exports; f.updater = context.exports.mobileUiUpdater;
  if (!options.noPreparation) f.updater.setBeforeActivate(() => { order.push('teardown'); });
  fixtures.add(f); f.stop = options.deferInit ? () => {} : f.updater.init(); await flush(); return f;
}

test('plain browser and Desktop initialization do not call native code or start timers', async () => {
  for (const options of [{ android: false }, { inTauri: false }]) {
    const f = await fixture(options); assert.equal(f.calls.length, 0); assert.equal(f.time.timers.size, 0); assert.equal(f.updater.supported, false);
  }
});
test('older APKs without the optional feature stay unsupported and release their subscription', async () => {
  const f = await fixture({ handlers: { ui_update_state() { throw new Error('Command not found'); } } });
  assert.equal(f.updater.supported, false); assert.equal(f.window.count(), 0); assert.equal(f.time.timers.size, 0);
  f.stop(); assert.equal(f.unlistens, 1);
});
test('progress uses bytes and files, reserves completion for native ready and never activates automatically', async () => {
  const pending = deferred(); const f = await fixture({ state: state('available'), handlers: { ui_update_download: () => pending.promise } });
  const download = f.updater.download();
  f.event(f.next('downloading', { downloadedBytes: 500, completedFiles: 1 }));
  assert.equal(f.updater.percent, 25); assert.equal(f.updater.state.completedFiles, 1);
  f.event(f.next('downloading', { downloadedBytes: 2000, completedFiles: 4 }));
  assert.equal(f.updater.verifying, true); assert.equal(f.updater.percent, 99);
  const ready = f.next('ready', { downloadedBytes: 2000, completedFiles: 4 }); f.event(ready);
  assert.equal(f.updater.percent, 100); assert.equal(f.count('ui_update_activate'), 0); assert.ok(!f.order.includes('pause'));
  pending.resolve(ready); await download; assert.equal(f.updater.phase, 'ready');
});
test('older native revisions cannot overwrite a newer ready state', async () => {
  const f = await fixture(); f.event(state('ready', { revision: 8 })); f.event(state('downloading', { revision: 7, downloadedBytes: 10 }), false);
  assert.equal(f.updater.phase, 'ready'); assert.equal(f.updater.state.revision, 8);
});
test('double checks and double downloads share one command', async () => {
  const check = deferred(), download = deferred();
  const f = await fixture({ handlers: { ui_update_check: () => check.promise, ui_update_download: () => download.promise } });
  const first = f.updater.check(true), second = f.updater.check(true); assert.equal(first, second); assert.equal(f.count('ui_update_check'), 1);
  check.resolve(f.next('available')); await first;
  const a = f.updater.download(), b = f.updater.download(); assert.equal(a, b); assert.equal(f.count('ui_update_download'), 1);
  download.resolve(f.next('ready')); await a;
});
test('joining an automatic check explicitly opens progress without sending another check', async () => {
  const pending = deferred(); const f = await fixture({ handlers: { ui_update_check: () => pending.promise } });
  const automatic = f.updater.check(false); assert.equal(f.updater.dialogOpen, false);
  const manual = f.updater.check(true); assert.equal(manual, automatic); assert.equal(f.updater.dialogOpen, true);
  pending.resolve(f.next('idle')); await manual; assert.equal(f.count('ui_update_check'), 1);
});
test('cancel invalidates an older download response and does not reactivate the prepared pack', async () => {
  const download = deferred(), cancel = deferred();
  const f = await fixture({ state: state('available'), handlers: { ui_update_download: () => download.promise, ui_update_cancel: () => cancel.promise } });
  const old = f.updater.download(); f.event(f.next('downloading'));
  const a = f.updater.cancel(), b = f.updater.cancel(); assert.equal(a, b); assert.equal(f.count('ui_update_cancel'), 1);
  const cancelled = f.next('available'); f.setNative(cancelled); cancel.resolve(cancelled); await a;
  download.resolve(state('ready', { revision: 1 })); await old;
  assert.equal(f.updater.phase, 'available'); assert.equal(f.count('ui_update_activate'), 0);
});
test('closing progress never cancels a download or confirms boot', async () => {
  const f = await fixture({ state: state('downloading') }); f.updater.open(); f.updater.close();
  assert.equal(f.updater.dialogOpen, false); assert.equal(f.count('ui_update_cancel'), 0); assert.equal(f.count('ui_update_confirm_boot'), 0);
});
test('activation saves the queue, pauses through the player and treats applying/unload as a handoff', async () => {
  const f = await fixture({ state: state('ready'), playing: true, handlers: { ui_update_activate: (_, current) => {
    current.event(current.next('applying')); throw new Error('WebView unloaded');
  } } });
  f.order.length = 0; const first = f.updater.activate(); const second = f.updater.activate(); await Promise.all([first, second]);
  assert.deepEqual(f.order, ['save', 'pause', 'teardown', 'ui_update_activate', 'ui_update_state']); assert.equal(f.updater.phase, 'applying'); assert.equal(f.updater.error, null);
});
test('an activation refusal after teardown requires a fresh document and never stores raw exception details', async () => {
  const f = await fixture({ state: state('ready'), handlers: { ui_update_activate: () => { throw new Error('https://secret.example/?token=private'); } } });
  await f.updater.activate(); assert.equal(f.updater.phase, 'error'); assert.equal(f.updater.error, 'ui_restart_required');
  assert.equal(f.updater.restartRequired, true); assert.equal(f.unlistens, 1); assert.equal(f.window.count(), 0); assert.equal(f.time.timers.size, 0);
  await f.updater.retry(); await f.updater.activate(); await f.updater.cancel(); f.updater.close();
  assert.equal(f.updater.dialogOpen, true); assert.equal(f.count('ui_update_activate'), 1); assert.equal(f.count('ui_update_check'), 0);
  assert.ok(!JSON.stringify(f.updater.state).includes('private'));
});

test('activation refuses a document that has not registered its teardown owner', async () => {
  const f = await fixture({ state: state('ready'), playing: true, noPreparation: true });
  assert.equal(await f.updater.activate(), false); assert.equal(f.updater.error, 'ui_activation_unprepared');
  assert.equal(f.count('ui_update_activate'), 0); assert.equal(f.player.playing, true);
});

test('asynchronous teardown and the updater native unsubscribe finish before one activation IPC', async () => {
  const teardown = deferred(), unsubscribe = deferred();
  const f = await fixture({ state: state('ready'), playing: true, unlistenGate: unsubscribe.promise, handlers: {
    ui_update_activate(_, current) {
      assert.equal(current.window.count(), 0); assert.equal(current.unlistens, 1); assert.equal(current.time.timers.size, 0);
      assert.deepEqual(current.order, ['save', 'pause', 'teardown', 'ui_update_activate']);
      return current.next('applying');
    }
  } });
  f.updater.setBeforeActivate(async () => { f.order.push('teardown'); await teardown.promise; });
  f.order.length = 0;
  const first = f.updater.activate(); await flush();
  assert.equal(await f.updater.activate(), false); await f.updater.cancel();
  assert.equal(f.count('ui_update_activate'), 0); teardown.resolve(); await flush();
  assert.equal(f.unlistens, 1); assert.equal(f.count('ui_update_activate'), 0);
  unsubscribe.resolve(); assert.equal(await first, true); assert.equal(f.count('ui_update_activate'), 1);
  f.stop(); assert.equal(f.unlistens, 1); assert.equal(f.count('ui_update_cancel'), 0);
});

test('the real Android event registry drains the updater before activation and repeated local cleanup cannot unsubscribe twice', async () => {
  const ack = deferred(); const f = await fixture({ realRegistry: true, state: state('ready'), unlistenGate: ack.promise,
    handlers: { ui_update_activate: (_, current) => current.next('applying') }
  });
  f.updater.setBeforeActivate(() => f.registry.drainAndroidEventListeners());
  const activation = f.updater.activate(); await flush();
  assert.equal(f.unlistens, 1); assert.equal(f.count('ui_update_activate'), 0);
  const revision = f.updater.state.revision; f.event(f.next('error')); assert.equal(f.updater.state.revision, revision);
  ack.resolve(); assert.equal(await activation, true); assert.equal(f.count('ui_update_activate'), 1); assert.equal(f.unlistens, 1);
  f.stop(); await flush(); assert.equal(f.unlistens, 1); assert.equal(f.time.timers.size, 0);
});

test('a partially failed teardown never activates or reinitializes subscriptions', async () => {
  const f = await fixture({ state: state('ready') });
  f.updater.setBeforeActivate(() => { f.order.push('teardown'); throw new Error('cleanup failed'); });
  assert.equal(await f.updater.activate(), false); assert.equal(f.updater.error, 'ui_restart_required');
  assert.equal(f.count('ui_update_activate'), 0); assert.equal(f.unlistens, 1); assert.equal(f.time.timers.size, 0);
  f.window.emit('focus'); await f.updater.check(true); await f.updater.download();
  assert.equal(f.count('ui_update_check'), 0); assert.equal(f.count('ui_update_download'), 0);
});

test('late startup state cannot reinstall automatic checks after a document handoff', async () => {
  const initial = deferred(); const f = await fixture({ handlers: {
    ui_update_state: () => initial.promise,
    ui_update_activate: (_, current) => current.next('applying')
  } });
  f.event(f.next('ready')); assert.equal(await f.updater.activate(), true);
  initial.resolve(state('idle')); await flush();
  assert.equal(f.updater.phase, 'applying'); assert.equal(f.window.count(), 0); assert.equal(f.time.timers.size, 0);
  assert.equal(f.unlistens, 1); f.window.emit('focus'); await flush(); assert.equal(f.count('ui_update_check'), 0);
});

test('a newer teardown owner survives cleanup of the previous registration', async () => {
  const f = await fixture({ state: state('ready'), handlers: { ui_update_activate: (_, current) => current.next('applying') } });
  const old = f.updater.setBeforeActivate(() => { throw new Error('obsolete owner'); });
  f.updater.setBeforeActivate(() => { f.order.push('current owner'); }); old();
  assert.equal(await f.updater.activate(), true); assert.ok(f.order.includes('current owner'));
});

test('an auth transition started during document cleanup prevents activation and requires a fresh document', async () => {
  const f = await fixture({ state: state('ready') }); f.updater.setBeforeActivate(() => { f.auth.busy = true; });
  assert.equal(await f.updater.activate(), false); assert.equal(f.count('ui_update_activate'), 0);
  assert.equal(f.updater.restartRequired, true); assert.equal(f.unlistens, 1);
});

test('lost activation and state replies remain a pending handoff instead of reporting false success', async () => {
  const f = await fixture({ state: state('ready'), handlers: { ui_update_activate() { throw new Error('unloaded'); } } });
  const original = f.calls.length;
  f.setNative(state('applying', { revision: 2 }));
  assert.equal(await f.updater.activate(), true); assert.equal(f.updater.phase, 'applying'); assert.equal(f.updater.restartRequired, false);
  assert.ok(f.calls.length > original); assert.equal(f.unlistens, 1);
  // The initial state read succeeded; the post-invoke transport is then lost too.
  const vanished = await fixture({ state: state('ready'), handlers: {
    ui_update_activate() { throw new Error('unloaded'); },
    ui_update_state(_, current) { if (current.count('ui_update_state') > 1) throw new Error('unloaded'); return state('ready'); }
  } });
  assert.equal(await vanished.updater.activate(), false); assert.equal(vanished.updater.phase, 'applying');
  assert.equal(vanished.updater.restartRequired, false); assert.equal(vanished.updater.error, null);
});
test('a failed queue save prevents activation and leaves playback untouched', async () => {
  const f = await fixture({ state: state('ready'), playing: true }); f.player.flushSave = () => { throw new Error('local save failed'); };
  await f.updater.activate(); assert.equal(f.count('ui_update_activate'), 0); assert.equal(f.player.playing, true);
  assert.equal(f.updater.error, 'ui_activation_failed');
});
test('void command replies refresh native state instead of inventing readiness', async () => {
  const f = await fixture({ state: state('available'), handlers: { ui_update_download: (_, current) => { current.setNative(current.next('ready')); return undefined; } } });
  await f.updater.download(); assert.equal(f.updater.phase, 'ready'); assert.equal(f.count('ui_update_state'), 2);
});
test('automatic checks respect four-hour cadence, visibility, network and APK work', async () => {
  const f = await fixture(); f.apk.status = 'installing'; await f.time.advance(6000); assert.equal(f.count('ui_update_check'), 0);
  f.apk.status = 'idle'; f.document.visibilityState = 'hidden'; f.window.emit('focus'); await flush(); assert.equal(f.count('ui_update_check'), 0);
  f.document.visibilityState = 'visible'; f.navigator.onLine = false; f.window.emit('online'); await flush(); assert.equal(f.count('ui_update_check'), 0);
  f.navigator.onLine = true; f.window.emit('online'); await flush(); assert.equal(f.count('ui_update_check'), 1);
  f.window.emit('focus'); await flush(); assert.equal(f.count('ui_update_check'), 1);
  await f.time.advance(4 * 3600000); assert.equal(f.count('ui_update_check'), 2);
});
test('APK work also blocks explicit UI downloads and activation without touching playback', async () => {
  const f = await fixture({ state: state('available'), playing: true }); f.apk.status = 'installing';
  await f.updater.download(); f.event(f.next('ready')); await f.updater.activate();
  assert.equal(f.count('ui_update_download'), 0); assert.equal(f.count('ui_update_activate'), 0); assert.equal(f.player.playing, true);
});

test('sign-in and account switching block checks, downloads and activation without pausing playback', async () => {
  for (const key of ['busy', 'switching']) {
    const f = await fixture({ state: state('available'), playing: true }); f.auth[key] = true;
    await f.updater.check(true); await f.updater.download(); f.event(f.next('ready')); await f.updater.activate();
    assert.equal(f.count('ui_update_check'), 0); assert.equal(f.count('ui_update_download'), 0);
    assert.equal(f.count('ui_update_activate'), 0); assert.equal(f.player.playing, true);
    assert.equal(f.updater.accountBusy, true);
  }
});

test('a sign-in started during queue saving prevents the subsequent activation and pause', async () => {
  const pending = deferred(); const f = await fixture({ state: state('ready'), playing: true });
  f.player.flushSave = () => pending.promise;
  const activation = f.updater.activate(); f.auth.busy = true; pending.resolve(); await activation;
  assert.equal(f.count('ui_update_activate'), 0); assert.equal(f.player.playing, true);
});

test('an APK install started during queue saving prevents UI teardown without cancelling the native job', async () => {
  const pending = deferred(); const f = await fixture({ state: state('ready'), playing: true });
  let prepared = 0; f.updater.setBeforeActivate(() => { prepared++; }); f.player.flushSave = () => pending.promise;
  const activation = f.updater.activate(); f.apk.status = 'installing'; pending.resolve();
  assert.equal(await activation, false); assert.equal(prepared, 0); assert.equal(f.count('ui_update_activate'), 0);
  assert.equal(f.player.playing, true); assert.equal(f.apk.status, 'installing'); assert.equal(f.unlistens, 0);
});

test('automatic checks deferred by sign-in retry after the account transition finishes', async () => {
  const f = await fixture(); f.auth.switching = true; await f.time.advance(6000);
  assert.equal(f.count('ui_update_check'), 0);
  f.auth.switching = false; await f.time.advance(30000); assert.equal(f.count('ui_update_check'), 1);
});
test('a startup check deferred by APK work retries shortly after that work finishes', async () => {
  const f = await fixture(); f.apk.status = 'checking'; await f.time.advance(6000); assert.equal(f.count('ui_update_check'), 0);
  f.apk.status = 'none'; await f.time.advance(30000); assert.equal(f.count('ui_update_check'), 1);
});
test('destroy removes listeners/timers and disposes late listener setup without a state read', async () => {
  const f = await fixture(); f.stop(); assert.equal(f.window.count(), 0); assert.equal(f.time.timers.size, 0); assert.equal(f.unlistens, 1);
  const pending = deferred(), late = await fixture({ listenGate: pending.promise }); late.stop(); pending.resolve(); await flush();
  assert.equal(late.count('ui_update_state'), 0); assert.equal(late.unlistens, 1);
});
test('boot is never confirmed from init; the rendered document submits its compiled claim and private challenge', async () => {
  const f = await fixture(); assert.equal(f.count('ui_update_boot_info'), 0); assert.equal(f.count('ui_update_confirm_boot'), 0);
  assert.equal(await f.updater.confirmBootAfterRender(), true);
  assert.deepEqual(plain(f.calls.find(v => v.name === 'ui_update_boot_info').args), { releaseId: 'pack-A', documentToken: 'document-A' });
  assert.deepEqual(plain(f.calls.find(v => v.name === 'ui_update_confirm_boot').args), { releaseId: 'pack-A', bootToken: 'PRIVATE-BOOT-TOKEN' });
  assert.equal(await f.updater.confirmBootAfterRender(), true); assert.equal(f.count('ui_update_confirm_boot'), 1);
  assert.ok(!JSON.stringify(f.updater.state).includes('PRIVATE-BOOT-TOKEN'));
});
test('an older document cannot confirm a release ID reported by native state or boot_info', async () => {
  const f = await fixture({ state: state('idle', { currentReleaseId: 'pack-B' }), handlers: { ui_update_boot_info: () => ({ releaseId: 'pack-B', bootToken: 'TOKEN-B' }) } });
  assert.equal(await f.updater.confirmBootAfterRender(), false); assert.equal(f.count('ui_update_confirm_boot'), 0);
  assert.equal(f.calls.find(v => v.name === 'ui_update_boot_info').args.releaseId, 'pack-A');
});
test('a native refusal to confirm never becomes a successful boot acknowledgement', async () => {
  const f = await fixture({ handlers: { ui_update_confirm_boot: () => false } });
  assert.equal(await f.updater.confirmBootAfterRender(), false);
});
test('embedded and already healthy documents acknowledge rendered health without sending a null challenge', async () => {
  for (const claim of ['embedded', 'pack-A']) {
    const f = await fixture({ claim, handlers: { ui_update_boot_info: () => ({ releaseId: claim, bootToken: null }) } });
    assert.equal(f.updater.bootNavigationLocked, true);
    assert.equal(f.count('ui_update_boot_info'), 0, 'initialization alone cannot acknowledge document health');
    assert.equal(await f.updater.confirmBootAfterRender(), true);
    assert.equal(f.count('ui_update_boot_info'), 1); assert.equal(f.count('ui_update_confirm_boot'), 0);
    assert.equal(f.updater.bootNavigationLocked, false);
    assert.deepEqual(plain(f.calls.find(v => v.name === 'ui_update_boot_info').args), { releaseId: claim, documentToken: 'document-A' });
  }
});

function bootNavigationGuard(updater, { android = true, stopped = false } = {}) {
  const script = read('apps/desktop/web/src/routes/+layout.svelte').match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
  const ast = ts.createSourceFile('layout.ts', script, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const registration = ast.statements.find(node => ts.isExpressionStatement(node) && ts.isCallExpression(node.expression)
    && node.expression.expression.getText(ast) === 'beforeNavigate');
  assert.ok(registration, 'the mounted layout must register the official SPA navigation boundary');
  const context = { mobileUiUpdater: updater, isAndroid: android, documentStopped: stopped };
  vm.runInNewContext(transpile(`globalThis.guard = (${registration.expression.arguments[0].getText(ast)});`), context);
  return navigation => { let cancelled = false; context.guard({ ...navigation, cancel() { cancelled = true; } }); return cancelled; };
}

test('boot captures the initial document nonce before any route can replace the visible URL', async () => {
  const f = await fixture(); f.window.location.href = 'http://tauri.localhost/library';
  await f.updater.confirmBootAfterRender();
  assert.equal(f.calls.find(value => value.name === 'ui_update_boot_info')?.args.documentToken, 'document-A');
});

test('the document nonce and SPA lock are captured before asynchronous layout initialization starts', async () => {
  const f = await fixture({ deferInit: true }); const guard = bootNavigationGuard(f.updater);
  assert.equal(f.calls.length, 0); assert.equal(f.updater.bootNavigationLocked, true);
  assert.equal(guard({ type: 'link', willUnload: false }), true);
  f.stop = f.updater.init(); await flush(); assert.equal(await f.updater.confirmBootAfterRender(), true);
  assert.equal(guard({ type: 'link', willUnload: false }), false);
});

test('delayed Android Finished acknowledgement preserves the nonce against links, goto and popstate until confirmed', async () => {
  let finished = false;
  const f = await fixture({ handlers: { ui_update_boot_info(args, current) {
    if (!finished || new URL(current.window.location.href).searchParams.get('__ui_document') !== args.documentToken) throw 'ui_boot_document_pending';
    return { releaseId: 'pack-A', bootToken: 'PRIVATE-BOOT-TOKEN' };
  } } });
  const guard = bootNavigationGuard(f.updater); assert.equal(f.updater.bootNavigationLocked, true);
  const ack = f.updater.confirmBootAfterRender(); await flush();
  for (const type of ['link', 'goto', 'popstate']) {
    const cancelled = guard({ type, willUnload: false, to: { url: new URL('http://tauri.localhost/library') } });
    if (!cancelled) f.window.location.href = 'http://tauri.localhost/library';
    assert.equal(cancelled, true, `${type} must not strip the document nonce before its acknowledgement`);
  }
  assert.equal(new URL(f.window.location.href).searchParams.get('__ui_document'), 'document-A');
  finished = true; await f.time.advance(500); assert.equal(await ack, true); assert.equal(f.updater.bootNavigationLocked, false);
  assert.equal(guard({ type: 'goto', willUnload: false }), false);
  assert.equal(bootNavigationGuard(f.updater, { stopped: true })({ type: 'goto', willUnload: false }), true,
    'late SPA navigation cannot revive a document being torn down');
});

test('refused boot stays protected while native bootstrap, rollback and external document leaves remain possible', async () => {
  const f = await fixture({ handlers: { ui_update_boot_info: () => ({ releaseId: 'other-pack', bootToken: 'OTHER' }) } });
  assert.equal(await f.updater.confirmBootAfterRender(), false); const guard = bootNavigationGuard(f.updater);
  assert.equal(f.updater.bootNavigationLocked, true); assert.equal(guard({ type: 'link', willUnload: false }), true);
  for (const url of ['http://tauri.localhost/__seaow_bootstrap/token.html', 'http://tauri.localhost/?__ui_document=recovery', 'https://example.invalid/']) {
    assert.equal(guard({ type: 'leave', willUnload: true, to: { url: new URL(url) } }), false);
  }
  assert.equal(guard({ type: 'link', willUnload: true, to: { url: new URL('https://example.invalid/') } }), false);
  assert.equal(f.count('ui_update_confirm_boot'), 0);
});

test('Desktop, plain browsers and unsupported Android shells never keep a boot navigation lock', async () => {
  for (const options of [{ android: false }, { inTauri: false }, { state: { ...state(), supported: false } },
    { handlers: { ui_update_state: () => { throw new Error('Command not found'); } } }]) {
    const f = await fixture(options); assert.equal(f.updater.bootNavigationLocked, false);
    const guard = bootNavigationGuard(f.updater, { android: options.android !== false });
    assert.equal(guard({ type: 'goto', willUnload: false }), false);
  }
});
test('a missing document nonce fails closed without requesting a boot challenge', async () => {
  const f = await fixture({ href: 'http://tauri.localhost/' });
  assert.equal(await f.updater.confirmBootAfterRender(), false); assert.equal(f.count('ui_update_boot_info'), 0);
});
test('an old embedded document cannot obtain or confirm the new candidate challenge', async () => {
  const f = await fixture({ claim: 'embedded', state: state('idle', { currentReleaseId: 'pack-B' }), handlers: {
    ui_update_boot_info: args => { assert.equal(args.releaseId, 'embedded'); throw new Error('ui_boot_document_mismatch'); }
  } });
  assert.equal(await f.updater.confirmBootAfterRender(), false);
  assert.equal(f.count('ui_update_boot_info'), 1); assert.equal(f.count('ui_update_confirm_boot'), 0);
});
test('a document pending completion retries briefly and then confirms only the matching release', async () => {
  let attempts = 0; const f = await fixture({ handlers: { ui_update_boot_info: () => {
    if (++attempts < 3) throw new Error('ui_boot_document_pending'); return { releaseId: 'pack-A', bootToken: 'TOKEN-A' };
  } } });
  const confirm = f.updater.confirmBootAfterRender(); await flush(); await f.time.advance(1000);
  assert.equal(await confirm, true); assert.equal(attempts, 3); assert.equal(f.count('ui_update_confirm_boot'), 1);
});
test('pending boot stops by fifteen seconds and destruction cancels its retry wait', async () => {
  const handler = () => { throw new Error('ui_boot_document_pending'); };
  const f = await fixture({ handlers: { ui_update_boot_info: handler } }); const confirm = f.updater.confirmBootAfterRender();
  await flush(); await f.time.advance(15000); assert.equal(await confirm, false); assert.ok(f.count('ui_update_boot_info') <= 31);
  const guard = bootNavigationGuard(f.updater); assert.equal(f.updater.bootNavigationLocked, true);
  assert.equal(guard({ type: 'popstate', willUnload: false }), true);
  assert.equal(guard({ type: 'leave', willUnload: true }), false, 'a native watchdog rollback must never be cancelled');
  const other = await fixture({ handlers: { ui_update_boot_info: handler } }); const waiting = other.updater.confirmBootAfterRender(); await flush(); other.stop();
  assert.equal(await waiting, false); assert.equal(other.time.timers.size, 0);
  assert.equal(other.updater.bootNavigationLocked, false);
});

function component(text, filename, dependencies = {}) {
  const exports = {}; const compiled = compile(text, { filename, generate: 'server' }).js.code;
  vm.runInNewContext(transpile(compiled), { exports, require: name => dependencies[name] ?? requireUi(name) }); return exports.default;
}
const dialogFile = 'apps/desktop/web/src/lib/components/mobile/dialogs/MobileUiUpdateDialog.svelte';
const dialogSource = read(dialogFile);
const button = component(read('apps/desktop/web/src/lib/components/shared/ui/Button.svelte'), 'Button.svelte');
const ring = component(read('apps/desktop/web/src/lib/components/shared/ui/ProgressRing.svelte'), 'ProgressRing.svelte');
const frame = component('<script>let {open,title,children,actions}=$props();</script>{#if open}<section aria-label={title}>{@render children()}<footer>{@render actions?.()}</footer></section>{/if}', 'Frame.svelte');
function renderDialog(f, locale) {
  const buttons = [];
  const app = component(dialogSource, dialogFile, {
    '#lib/components/shared/ui/Button.svelte': { __esModule: true, default: (renderer, props) => { buttons.push(props); button(renderer, props); } },
    '#lib/components/shared/ui/Dialog.svelte': { __esModule: true, default: frame },
    '#lib/components/shared/ui/ProgressRing.svelte': { __esModule: true, default: ring },
    '#lib/mobile/uiUpdater.svelte.ts': { ...f.exports, mobileUiUpdater: f.updater },
    '#lib/mobile/back.ts': {}, '#lib/shared/i18n.svelte.ts': { i18n: { locale } }, '#lib/shared/settings.ts': { isAndroid: true }
  });
  return { html: render(app).body, buttons };
}
for (const locale of ['fr', 'en']) {
  test(`${locale}: a stopped document explains reopening the app and offers no unsafe retry or close`, async () => {
    const f = await fixture({ state: state('ready') }); f.updater.setBeforeActivate(() => { throw new Error('cleanup failed'); });
    await f.updater.activate(); const result = renderDialog(f, locale);
    assert.ok(result.html.includes(f.exports.getMobileUiUpdateCopy(locale).restart)); assert.equal(result.buttons.length, 0);
    assert.ok(!result.html.includes('ui_restart_required'));
  });
  test(`${locale}: the ready dialog disables its primary action while sign-in is open`, async () => {
    const f = await fixture({ state: state('ready') }); f.updater.open(); f.auth.busy = true;
    const result = renderDialog(f, locale); assert.equal(result.buttons[0].disabled, true);
    assert.ok(result.html.includes(f.exports.getMobileUiUpdateCopy(locale).accountBusy)); assert.equal(f.count('ui_update_activate'), 0);
  });
}
for (const locale of ['fr', 'en']) for (const phase of ['available', 'downloading', 'ready', 'applying', 'error']) {
  test(`${locale}/${phase}: real mobile dialog renders explicit actions with 48px targets and no automatic work`, async () => {
    const f = await fixture({ state: state(phase, { downloadedBytes: 1000, completedFiles: 2, error: phase === 'error' ? 'ui_network_failed' : null }) });
    f.updater.open(); const buttons = [], actions = [];
    for (const name of ['download', 'activate', 'cancel', 'retry', 'close']) f.updater[name] = () => actions.push(name);
    const app = component(dialogSource, dialogFile, {
      '#lib/components/shared/ui/Button.svelte': { __esModule: true, default: (renderer, props) => { buttons.push(props); button(renderer, props); } },
      '#lib/components/shared/ui/Dialog.svelte': { __esModule: true, default: frame },
      '#lib/components/shared/ui/ProgressRing.svelte': { __esModule: true, default: ring },
      '#lib/mobile/uiUpdater.svelte.ts': { ...f.exports, mobileUiUpdater: f.updater },
      '#lib/mobile/back.ts': {}, '#lib/shared/i18n.svelte.ts': { i18n: { locale } }, '#lib/shared/settings.ts': { isAndroid: true }
    });
    const html = render(app).body; assert.ok(html.includes('1.0.16')); assert.deepEqual(actions, []);
    for (const control of buttons) { assert.match(control.class, /min-h-12/); assert.match(control.class, /w-full/); }
    if (phase === 'ready') { buttons[0].onclick(); assert.deepEqual(actions, ['activate']); }
    if (phase === 'applying') assert.ok(buttons.every(control => control.disabled));
    assert.match(dialogSource, /\.mobile-ui-update-flow :global\(\.dialog-scrim\)/);
  });
}
test('embedded UI version displays the native app version rather than stale 1.0.0', async () => {
  const f = await fixture({ state: state('idle', { currentUiVersion: 'embedded', nativeVersion: '1.0.2' }) });
  f.updater.open();
  const result = renderDialog(f, 'fr');
  assert.ok(result.html.includes('Version actuelle : 1.0.2'));
  assert.ok(!result.html.includes('Version actuelle : 1.0.0'));
});
test('new dialog, layout and Settings compile without accessibility warnings', () => {
  for (const filename of [dialogFile, 'apps/desktop/web/src/lib/components/mobile/dialogs/MobileUpdateDialog.svelte', 'apps/desktop/web/src/lib/components/mobile/dialogs/MobileSettingsView.svelte', 'apps/desktop/web/src/routes/+layout.svelte', 'apps/desktop/web/src/lib/components/shared/dialogs/SettingsDialog.svelte'])
    assert.deepEqual(compile(read(filename), { filename, generate: 'client' }).warnings.map(v => ({ code: v.code, message: v.message })), []);
});
test('layout confirms only after readiness/tick/render and preserves offline lifecycle plus unified Android update UI', () => {
  const layout = read('apps/desktop/web/src/routes/+layout.svelte');
  assert.match(layout, /stopSyncs\.push\(offline\.init\(\)\)/);
  assert.match(layout, /await tick\(\);[\s\S]*?if \(disposed \|\| !ready\) return;[\s\S]*?requestAnimationFrame\([\s\S]*?confirmBootAfterRender\(\)/);
  assert.match(layout, /stopSyncs\.push\(\(\) => cancelAnimationFrame\(frame\)\)/);
  assert.match(layout, /<MobileSettingsView\s*\/>/);
  assert.match(layout, /<MobileUpdateDialog\s*\/>/);
  assert.match(layout, /\{#if isAndroid && ready\}<MobileUiUpdateDialog/);
  const mobileSettingsSrc = read('apps/desktop/web/src/lib/components/mobile/dialogs/MobileSettingsView.svelte');
  assert.match(mobileSettingsSrc, /const unifiedVersion = \$derived\([\s\S]*?mobileUiUpdater\.supported[\s\S]*?mobileUiUpdater\.state\.currentUiVersion[\s\S]*?androidVersion[\s\S]*?mobileUiUpdater\.state\.nativeVersion/);
  assert.match(mobileSettingsSrc, /data-mobile-version-row[\s\S]*?\{unifiedVersion\}/);
  assert.match(dialogSource, /\{#if isAndroid && mobileUiUpdater\.supported\}[\s\S]*?mobileUiUpdater\.download\(\)[\s\S]*?mobileUiUpdater\.activate\(\)[\s\S]*?mobileUiUpdater\.retry\(\)/);
});

test('startup automatic update checks, downloads, and activates when idle after boot confirmation', async () => {
  const f = await fixture({
    handlers: {
      ui_update_check: (_, current) => current.next('available'),
      ui_update_download: (_, current) => current.next('ready', { downloadedBytes: 2000, completedFiles: 4 }),
      ui_update_activate: (_, current) => current.next('applying')
    }
  });
  assert.equal(await f.updater.confirmBootAfterRender(), true);
  await f.time.advance(1000);
  await flush();
  await flush();
  assert.equal(f.count('ui_update_check'), 1);
  assert.equal(f.count('ui_update_download'), 1);
  assert.equal(f.count('ui_update_activate'), 1);
  assert.equal(f.updater.phase, 'applying');
});

test('startup auto-update downloads in background but never interrupts active audio playback', async () => {
  const f = await fixture({
    playing: true,
    handlers: {
      ui_update_check: (_, current) => current.next('available'),
      ui_update_download: (_, current) => current.next('ready', { downloadedBytes: 2000, completedFiles: 4 }),
      ui_update_activate: (_, current) => current.next('applying')
    }
  });
  assert.equal(await f.updater.confirmBootAfterRender(), true);
  await f.time.advance(1000);
  await flush();
  await flush();
  assert.equal(f.count('ui_update_check'), 1);
  assert.equal(f.count('ui_update_download'), 1);
  assert.equal(f.count('ui_update_activate'), 0);
  assert.equal(f.updater.phase, 'ready');
  assert.equal(f.player.playing, true);
});

test('startup auto-update never interrupts playback that is loading or buffering/recovering', async () => {
  for (const field of ['loading', 'buffering']) {
    const f = await fixture({
      playing: false,
      handlers: {
        ui_update_check: (_, current) => current.next('available'),
        ui_update_download: (_, current) => current.next('ready', { downloadedBytes: 2000, completedFiles: 4 }),
        ui_update_activate: (_, current) => current.next('applying')
      }
    });
    f.player[field] = true;
    assert.equal(await f.updater.confirmBootAfterRender(), true);
    await f.time.advance(1000);
    await flush();
    await flush();
    assert.equal(f.count('ui_update_check'), 1);
    assert.equal(f.count('ui_update_download'), 1);
    assert.equal(f.count('ui_update_activate'), 0, `must not activate while ${field} is true`);
    assert.equal(f.updater.dialogOpen, false, `must not pop up dialog while ${field} is true`);
    assert.equal(f.updater.phase, 'ready');
  }
});

test('pre-staged ready update on startup auto-activates once boot is confirmed and idle', async () => {
  const f = await fixture({
    state: state('ready', { downloadedBytes: 2000, completedFiles: 4 }),
    handlers: { ui_update_activate: (_, current) => current.next('applying') }
  });
  assert.equal(f.count('ui_update_activate'), 0, 'must wait for boot confirmation before activating');
  assert.equal(await f.updater.confirmBootAfterRender(), true);
  await flush();
  assert.equal(f.count('ui_update_activate'), 1);
  assert.equal(f.updater.phase, 'applying');
});

function layoutTeardown({ failStop = false, android = true, stopGate, drainGate } = {}) {
  const script = read('apps/desktop/web/src/routes/+layout.svelte').match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
  const ast = ts.createSourceFile('layout.ts', script, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  let fn;
  const find = node => { if (ts.isFunctionDeclaration(node) && node.name?.text === 'stopDocument') fn = node.getText(ast); ts.forEachChild(node, find); };
  find(ast); assert.ok(fn, 'layout provides an actual shared document cleanup');
  const order = [], window = events(), handleAndroidBack = () => 'handled'; window.__SEAOW_ON_ANDROID_BACK__ = handleAndroidBack;
  const handlers = Object.fromEntries(['handleContextMenu', 'handleFocus', 'handleKeydown', 'handleSelectStart', 'handleLinkHover'].map(name => [name, () => {}]));
  for (const [name, handler] of Object.entries({ contextmenu: handlers.handleContextMenu, focus: handlers.handleFocus, keydown: handlers.handleKeydown,
    selectstart: handlers.handleSelectStart, pointerenter: handlers.handleLinkHover, focusin: handlers.handleLinkHover })) window.addEventListener(name, handler);
  const context = { window, ...handlers, handleAndroidBack, stoppedAndroidBack: () => 'handled', isAndroid: android, clearTimeout() { order.push('timer'); },
    tick() { order.push('unmount'); return Promise.resolve(); },
    together: { leave() { order.push('leave'); } },
    async drainAndroidEventListeners() { order.push('drain'); if (drainGate) await drainGate; },
    stopSyncs: [async () => { order.push('offline'); if (stopGate) await stopGate; if (failStop) throw new Error('stop failed'); }, () => { order.push('media'); }]
  };
  vm.runInNewContext(transpile(`let teardown, disposed = false, documentStopped = false, scrollTimeout; ${fn}; globalThis.run = stopDocument; globalThis.status = () => ({disposed, documentStopped});`), context);
  return { context, order, window, run: context.run };
}

test('the real layout teardown unmounts, awaits every stop and drains all native listeners once', async () => {
  const stopping = deferred(), draining = deferred(); const f = layoutTeardown({ stopGate: stopping.promise, drainGate: draining.promise });
  const first = f.run(), second = f.run(); assert.equal(first, second); await flush();
  assert.deepEqual(plain(f.context.status()), { disposed: true, documentStopped: true });
  assert.equal(f.window.count(), 0); assert.equal(f.window.__SEAOW_ON_ANDROID_BACK__, undefined);
  assert.deepEqual(f.order, ['timer', 'unmount', 'offline', 'media']);
  stopping.resolve(); await flush(); assert.deepEqual(f.order.slice(-2), ['leave', 'drain']);
  let done = false; first.then(() => { done = true; }); await flush(); assert.equal(done, false);
  draining.resolve(); await first; assert.equal(done, true); assert.equal(f.run(), first);
  assert.equal(f.order.filter(value => value === 'drain').length, 1);
});

test('a failing document stop still drains native listeners and refuses activation instead of restoring old subscriptions', async () => {
  const f = layoutTeardown({ failStop: true }); await assert.rejects(f.run(), /ui_document_cleanup/);
  assert.deepEqual(f.order, ['timer', 'unmount', 'offline', 'media', 'leave', 'drain']);
  const updater = await fixture({ state: state('ready') }); updater.updater.setBeforeActivate(f.run);
  assert.equal(await updater.updater.activate(), false); assert.equal(updater.count('ui_update_activate'), 0);
  assert.equal(updater.updater.restartRequired, true); assert.equal(updater.unlistens, 1);
});

test('ordinary Desktop layout cleanup does not drain the Android registry or leave Together', async () => {
  const f = layoutTeardown({ android: false }); await f.run();
  assert.deepEqual(f.order, ['timer', 'unmount', 'offline', 'media']);
});

test('activation leaves only a resource-free Android Back guard while the old document departs', async () => {
  const f = layoutTeardown(); await f.run(true);
  assert.equal(f.window.__SEAOW_ON_ANDROID_BACK__, f.context.stoppedAndroidBack);
  assert.equal(f.window.__SEAOW_ON_ANDROID_BACK__(), 'handled'); assert.equal(f.window.count(), 0);
  assert.match(read('apps/desktop/web/src/routes/+layout.svelte'), /window\.__SEAOW_ON_ANDROID_BACK__ === stoppedAndroidBack\) delete window\.__SEAOW_ON_ANDROID_BACK__/);
});

test('the actual reload hook suspends APK callbacks and timers before any document cleanup or asynchronous drain', async () => {
  const script = read('apps/desktop/web/src/routes/+layout.svelte').match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
  const ast = ts.createSourceFile('layout.ts', script, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  let fn;
  const find = node => { if (ts.isFunctionDeclaration(node) && node.name?.text === 'prepareDocumentReload') fn = node.getText(ast); ts.forEachChild(node, find); };
  find(ast); assert.ok(fn);
  const drain = deferred(), order = [], context = {
    mobileUpdater: { suspendForDocumentReload() { order.push('suspend APK'); } },
    stopDocument(blockBack) { assert.equal(blockBack, true); order.push('stop document'); return drain.promise; }
  };
  vm.runInNewContext(transpile(`${fn}; globalThis.prepare = prepareDocumentReload;`), context);
  const pending = context.prepare(); assert.deepEqual(order, ['suspend APK', 'stop document']); assert.equal(pending, drain.promise);
  drain.resolve(); await pending;
});
test('the real Android overlay registry closes progress without installing or cancelling', async () => {
  const back = {}; vm.runInNewContext(transpile(read('apps/desktop/web/src/lib/mobile/back.ts')), { exports: back });
  const script = dialogSource.match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
  const ast = ts.createSourceFile('dialog.ts', script, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const effect = ast.statements.find(node => ts.isExpressionStatement(node) && ts.isCallExpression(node.expression) && node.expression.expression.getText(ast) === '$effect');
  const callback = effect.expression.arguments[0].getText(ast);
  const f = await fixture({ state: state('ready') }); f.updater.open();
  const context = { isAndroid: true, mobileUiUpdater: f.updater, registerMobileOverlay: back.registerMobileOverlay };
  vm.runInNewContext(transpile(`globalThis.cleanup = (${callback})();`), context);
  assert.equal(back.closeTopMobileOverlay(), true); assert.equal(f.updater.dialogOpen, false);
  assert.equal(f.count('ui_update_activate'), 0); assert.equal(f.count('ui_update_cancel'), 0);
  context.cleanup(); assert.equal(back.closeTopMobileOverlay(), false);
  assert.match(read('apps/desktop/web/src/routes/+layout.svelte'), /mobileUiUpdater\.supported && mobileUiUpdater\.activating\) return 'handled'/);
});
test('localized error classes explain failures without exposing raw details or making protection promises', async () => {
  const f = await fixture();
  for (const locale of ['fr', 'en']) for (const code of ['ui_network_failed', 'ui_signature_invalid', 'ui_native_version_incompatible', 'ui_storage_full', 'ui_cancelled', 'ui_boot_failed', 'ui_unknown']) {
    const value = f.exports.mobileUiUpdateErrorMessage(code, locale); assert.ok(value); assert.ok(!value.includes('ui_'));
    assert.ok(!/Play Protect|Auto Blocker|Bloqueur/.test(value));
  }
});
