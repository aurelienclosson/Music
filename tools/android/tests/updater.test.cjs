const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const { createRequire } = require('node:module');
const { test } = require('node:test');

const path = require('node:path');
const repo = path.resolve(__dirname, '../../..');
const ts = createRequire(`${repo}/apps/desktop/web/package.json`)('typescript');
const source = fs.readFileSync(`${repo}/apps/desktop/web/src/lib/mobile/updater.svelte.ts`, 'utf8');
const compiled = ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;
const diagnosticModule = { exports: {} };
vm.runInNewContext(ts.transpileModule(fs.readFileSync(`${repo}/apps/desktop/web/src/lib/mobile/updateDiagnostics.ts`, 'utf8'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText, diagnosticModule, { filename: 'updateDiagnostics.ts' });
const buildA = { version: '1.0.9', downloadUrl: 'https://example.org/A.apk', sha256: 'a'.repeat(64) };
const buildB = { version: '1.0.10', downloadUrl: 'https://example.org/B.apk', sha256: 'b'.repeat(64) };
const deferred = () => { let resolve, reject; const promise = new Promise((ok, fail) => { resolve = ok; reject = fail; }); return { promise, resolve, reject }; };

function fixture(responses, options = {}) {
  const downloads = [];
  const commits = [];
  const cancellations = [];
  const confirmations = [];
  const checks = [];
  const storage = new Map();
  const timers = new Map();
  const intervals = new Map();
  const toasts = [];
  let nextTimer = 0;
  let now = 10_000;
  let nativeState = options.nativeState ?? {};
  const listeners = new Map();
  const removeListener = (event, listener) => { if (listeners.get(event) === listener) listeners.delete(event); };
  const document = { visibilityState: 'visible', addEventListener: (event, listener) => listeners.set(event, listener), removeEventListener: removeListener };
  const player = { playing: Boolean(options.playing), pauses: 0, toggle() { this.playing = !this.playing; this.pauses++; } };
  const window = { __SEAOW_ANDROID__: {
    getAppBuildInfo: () => JSON.stringify({ versionName: '1.0.8', apkSha256: 'c'.repeat(64) }),
    downloadAndInstallUpdate: (...args) => downloads.push(args)
  }, addEventListener: (event, listener) => listeners.set(event, listener), removeEventListener: removeListener };
  if (options.modern) Object.assign(window.__SEAOW_ANDROID__, {
    getUpdateState: () => JSON.stringify(nativeState),
    installPreparedUpdate: () => commits.push(true),
    retryUpdateConfirmation: () => confirmations.push(true),
    cancelUpdate: () => {
      cancellations.push(true);
      nativeState = { ...nativeState, type: 'stage', stage: 'cancelled', canCancel: false };
    },
    dismissUpdateResult: () => {
      if (['completed', 'cancelled', 'error'].includes(nativeState.stage)) nativeState = {};
    }
  });
  const invoke = async (command, args) => {
    checks.push({ command, args });
    assert.ok(responses.length, 'unexpected manifest check');
    const response = responses.shift();
    if (response instanceof Error) throw response;
    return response;
  };
  const dependencies = {
    '#lib/shared/settings.ts': { inTauri: true, isAndroid: true },
    '#lib/shared/player.svelte.ts': { player },
    '#lib/shared/toast.svelte.ts': { toast: { show: (message) => toasts.push(message) } },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/mobile/updateDiagnostics.ts': diagnosticModule.exports,
    '@tauri-apps/api/core': { invoke }
  };
  const context = {
    exports: {}, window, document, $state: (value) => value,
    require: (id) => { assert.ok(dependencies[id], id); return dependencies[id]; },
    console: { warn() {}, error() {} },
    Date: { now: () => now },
    localStorage: {
      getItem: (key) => storage.get(key) ?? null,
      setItem: (key, value) => storage.set(key, value),
      removeItem: (key) => storage.delete(key)
    },
    setTimeout: (callback, delay) => { timers.set(++nextTimer, { callback, delay }); return nextTimer; },
    clearTimeout: (id) => timers.delete(id),
    setInterval: (callback, delay) => { intervals.set(++nextTimer, { callback, delay }); return nextTimer; },
    clearInterval: id => intervals.delete(id)
  };
  vm.runInNewContext(compiled, context, { filename: 'updater.svelte.ts' });
  const updater = context.exports.mobileUpdater;
  const flush = () => new Promise((resolve) => setImmediate(resolve));
  return { updater, downloads, commits, cancellations, confirmations, checks, player, storage, timers, intervals, toasts, window, document, listeners, flush,
    emit(payload, updateSnapshot = true) {
      if (options.modern && updateSnapshot) {
        nativeState = { ...nativeState, ...payload, type: 'stage',
          stage: payload.type === 'progress' ? 'downloading' : payload.type === 'error' ? 'error' : payload.stage };
      }
      window.__SEAOW_ON_ANDROID_UPDATE__(payload);
    },
    setSnapshot(payload) { nativeState = payload; },
    async fireTimer(delay) {
      const [id, timer] = [...timers.entries()].find(([, timer]) => delay === undefined || timer.delay === delay);
      timers.delete(id);
      now += timer.delay;
      timer.callback();
      await flush();
    }
  };
}

test('a removed update clears its cached APK and pending automatic reminder', async () => {
  const f = fixture([buildA, null]);
  await f.updater.check();
  f.updater.postpone('1h', true);
  assert.equal(f.timers.size, 1);
  await f.updater.check();
  assert.equal(f.timers.size, 0);
  assert.equal(f.storage.size, 0);
  assert.equal(f.updater.downloadUrl, '');
  assert.equal(f.updater.newVersion, '');
  assert.equal(f.updater.status, 'none');
  assert.equal(f.updater.dialogOpen, false);
});

test('document suspension clears launch, periodic and reminder resources without consuming the persisted reminder', async () => {
  const f = fixture([buildA], { modern: true }); f.updater.init(); await f.updater.check(); f.updater.postpone('1h', true);
  const saved = f.storage.get('seaow:mobile_update_postpone');
  const queued = [...f.timers.values(), ...f.intervals.values()].map(timer => timer.callback);
  const focus = f.listeners.get('focus'), visibility = f.listeners.get('visibilitychange'), callback = f.window.__SEAOW_ON_ANDROID_UPDATE__;
  assert.equal(f.timers.size, 2); assert.equal(f.intervals.size, 1); assert.equal(f.listeners.size, 2);
  f.updater.suspendForDocumentReload(); f.updater.suspendForDocumentReload();
  assert.equal(f.timers.size, 0); assert.equal(f.intervals.size, 0); assert.equal(f.listeners.size, 0);
  assert.equal(f.window.__SEAOW_ON_ANDROID_UPDATE__, undefined); assert.equal(f.storage.get('seaow:mobile_update_postpone'), saved);
  for (const run of queued) run(); focus(); visibility(); callback({ type: 'error', reason: 'late' }); await f.flush();
  assert.equal(f.checks.length, 1); assert.equal(f.downloads.length, 0); assert.equal(f.toasts.length, 0);
  f.updater.init(); assert.equal(f.timers.size, 0); assert.equal(f.intervals.size, 0); assert.equal(f.listeners.size, 0);
  assert.equal(f.storage.get('seaow:mobile_update_postpone'), saved);
});

test('suspended document cannot invoke manual APK actions, change reminders or cancel an already committed native job', async () => {
  const f = await prepareModern(); await f.updater.confirmInstall();
  f.emit({ type: 'stage', stage: 'confirmation', canCancel: false }); f.updater.retryConfirmation();
  const oldTimers = [...f.timers.values()].map(timer => timer.callback);
  const before = { checks: f.checks.length, downloads: f.downloads.length, commits: f.commits.length,
    confirmations: f.confirmations.length, pauses: f.player.pauses };
  f.storage.set('seaow:mobile_update_postpone', 'keep-existing-config'); f.updater.suspendForDocumentReload();
  for (const run of oldTimers) run();
  await f.updater.check(true); await f.updater.install(); await f.updater.confirmInstall(); f.updater.retryConfirmation();
  f.updater.cancelUpdate(); f.updater.dismissResult(); f.updater.cancelInstallOverlay(); f.updater.openProgress();
  f.updater.postpone('never', false); f.updater.syncNativeState(); await f.flush();
  assert.deepEqual({ checks: f.checks.length, downloads: f.downloads.length, commits: f.commits.length,
    confirmations: f.confirmations.length, pauses: f.player.pauses }, before);
  assert.equal(f.cancellations.length, 0); assert.equal(f.updater.status, 'installing');
  assert.equal(f.storage.get('seaow:mobile_update_postpone'), 'keep-existing-config');
  assert.equal(f.timers.size, 0); assert.equal(f.intervals.size, 0); assert.equal(f.updater.requestingConfirmation, false);
});

test('suspension before deferred core import prevents check, download revalidation and commit revalidation calls', async () => {
  const check = fixture([]); const checking = check.updater.check(); check.updater.suspendForDocumentReload(); await checking;
  assert.equal(check.checks.length, 0);
  const download = fixture([buildA]); await download.updater.check();
  const downloading = download.updater.install(); download.updater.suspendForDocumentReload(); await downloading;
  assert.equal(download.checks.length, 1); assert.equal(download.downloads.length, 0);
  const commit = await prepareModern([buildA, buildA]);
  const confirming = commit.updater.confirmInstall(); commit.updater.suspendForDocumentReload(); await confirming;
  assert.equal(commit.checks.length, 2); assert.equal(commit.commits.length, 0); assert.equal(commit.player.pauses, 0);
});

test('a late due-reminder manifest cannot automatically install or mutate storage after suspension', async () => {
  const pending = deferred(); const f = fixture([pending.promise]);
  const saved = JSON.stringify({ buildKey: `${buildA.version}:${buildA.sha256}`, until: 0, autoInstall: true, delay: '1h' });
  f.storage.set('seaow:mobile_update_postpone', saved);
  const checking = f.updater.check(false); await f.flush(); assert.equal(f.checks.length, 1);
  f.updater.suspendForDocumentReload(); pending.resolve(buildA); await checking; await f.flush();
  assert.equal(f.downloads.length, 0); assert.equal(f.checks.length, 1); assert.equal(f.updater.newVersion, '');
  assert.equal(f.updater.dialogOpen, false); assert.equal(f.storage.get('seaow:mobile_update_postpone'), saved); assert.equal(f.timers.size, 0);
});

test('late APK check rejection is inert after terminal document suspension', async () => {
  const pending = deferred(); const f = fixture([pending.promise]); const check = f.updater.check(true); await f.flush();
  f.updater.suspendForDocumentReload(); pending.reject(new Error('late network failure')); assert.equal(await check, false);
  assert.equal(f.toasts.length, 0); assert.equal(f.updater.dialogOpen, false); assert.notEqual(f.updater.status, 'failed');
  assert.equal(f.timers.size, 0); assert.equal(f.downloads.length, 0);
});

test('late APK download and confirmation revalidations cannot enter the bridge after suspension', async () => {
  const downloadReply = deferred(); const download = fixture([buildA, downloadReply.promise], { modern: true });
  await download.updater.check(); const downloading = download.updater.install(); await download.flush();
  download.updater.suspendForDocumentReload(); downloadReply.resolve(buildA); await downloading;
  assert.equal(download.downloads.length, 0); assert.equal(download.commits.length, 0); assert.equal(download.cancellations.length, 0);
  const commitReply = deferred(); const commit = await prepareModern([buildA, buildA, commitReply.promise]);
  const confirming = commit.updater.confirmInstall(); await commit.flush();
  commit.updater.suspendForDocumentReload(); commitReply.resolve(buildB); await confirming;
  assert.equal(commit.commits.length, 0); assert.equal(commit.cancellations.length, 0); assert.equal(commit.player.pauses, 0);
  assert.equal(commit.updater.newVersion, buildA.version); assert.equal(commit.toasts.length, 0);
});

test('late native callbacks remain inert and removing the old document preserves a newer global owner', () => {
  const f = fixture([], { modern: true }); f.updater.init(); const old = f.window.__SEAOW_ON_ANDROID_UPDATE__;
  const replacement = () => {}; f.window.__SEAOW_ON_ANDROID_UPDATE__ = replacement;
  f.updater.suspendForDocumentReload(); old({ type: 'stage', stage: 'error', reason: 'late' });
  assert.equal(f.window.__SEAOW_ON_ANDROID_UPDATE__, replacement); assert.equal(f.updater.stage, 'preparing'); assert.equal(f.toasts.length, 0);
});

test('a fresh document reads the original persisted reminder normally after the old document was suspended', async () => {
  const old = fixture([buildA]); await old.updater.check(); old.updater.postpone('never', false); old.updater.suspendForDocumentReload();
  const saved = old.storage.get('seaow:mobile_update_postpone'), fresh = fixture([buildA, buildA], { modern: true });
  fresh.storage.set('seaow:mobile_update_postpone', saved); fresh.updater.init();
  assert.equal(await fresh.updater.check(false), false); assert.equal(fresh.updater.dialogOpen, false); assert.equal(fresh.downloads.length, 0);
  assert.equal(await fresh.updater.check(true), true); assert.equal(fresh.updater.dialogOpen, true); assert.equal(fresh.storage.get('seaow:mobile_update_postpone'), saved);
});

async function prepareModern(responses = [buildA, buildA, buildA], options = {}) {
  const f = fixture(responses, { modern: true, playing: true, ...options });
  f.updater.init();
  await f.updater.check();
  await f.updater.install();
  f.emit({ type: 'stage', stage: 'ready', got: 15_000_000, total: 15_000_000,
    percent: 100, canCancel: true, versionName: buildA.version, sha256: buildA.sha256 });
  return f;
}

test('download reports real bytes, stays ready, and never commits or pauses audio automatically', async () => {
  const f = fixture([buildA, buildA], { modern: true, playing: true });
  f.updater.init();
  await f.updater.check();
  await f.updater.install();
  f.emit({ type: 'progress', got: 7_500_000, total: 15_000_000, percent: 50 });
  assert.equal(f.updater.downloadBytes, 7_500_000);
  assert.equal(f.updater.downloadTotal, 15_000_000);
  assert.equal(f.updater.downloadPercent, 50);
  assert.equal(f.updater.installationPercent, null);
  f.emit({ type: 'stage', stage: 'ready', got: 15_000_000, total: 15_000_000, percent: 100, canCancel: true });
  assert.equal(f.updater.stage, 'ready');
  assert.equal(f.commits.length, 0);
  assert.equal(f.player.pauses, 0);
  assert.equal(f.updater.canCancel, true);
});

test('explicit commit revalidates once, pauses audio once, and rejects double clicks while waiting', async () => {
  let resolveFresh;
  const pending = new Promise(resolve => { resolveFresh = resolve; });
  const f = await prepareModern([buildA, buildA, pending]);
  const first = f.updater.confirmInstall();
  const second = f.updater.confirmInstall();
  await f.flush();
  assert.equal(f.updater.confirmingInstall, true);
  assert.equal(f.commits.length, 0);
  assert.equal(f.player.pauses, 0);
  resolveFresh(buildA);
  await Promise.all([first, second]);
  assert.equal(f.commits.length, 1);
  assert.equal(f.player.pauses, 1);
  assert.equal(f.updater.stage, 'installing');
  f.emit({ type: 'stage', stage: 'installing', percent: 42, canCancel: false });
  assert.equal(f.updater.installationPercent, 42);
  assert.equal(f.updater.downloadPercent, 100);
  assert.equal(f.updater.downloadBytes, 15_000_000);
  f.player.playing = true;
  f.emit({ type: 'stage', stage: 'installing', percent: 80, canCancel: false });
  assert.equal(f.player.pauses, 1, 'session progress must not repeatedly pause playback');
});

test('withdrawn ready APK is cancelled without commit and cannot be revived by stale native callbacks', async () => {
  const f = await prepareModern([buildA, buildA, null]);
  await f.updater.confirmInstall();
  assert.equal(f.commits.length, 0);
  assert.equal(f.cancellations.length, 1);
  assert.equal(f.updater.status, 'none');
  assert.equal(f.updater.newVersion, '');
  f.emit({ type: 'stage', stage: 'ready', versionName: buildA.version, sha256: buildA.sha256 });
  assert.equal(f.updater.status, 'none');
  assert.equal(f.updater.overlayOpen, false);
});

test('replacement ready APK requires a fresh offer and download', async () => {
  const f = await prepareModern([buildA, buildA, buildB]);
  await f.updater.confirmInstall();
  assert.equal(f.commits.length, 0);
  assert.equal(f.cancellations.length, 1);
  assert.equal(f.updater.status, 'available');
  assert.equal(f.updater.newVersion, buildB.version);
  assert.equal(f.updater.dialogOpen, true);
  assert.equal(f.updater.overlayOpen, false);
});

test('network failure at ready preserves a retryable confirmation without committing stale bytes', async () => {
  const f = await prepareModern([buildA, buildA, new Error('offline'), buildA]);
  await f.updater.confirmInstall();
  assert.equal(f.commits.length, 0);
  assert.equal(f.updater.stage, 'ready');
  assert.equal(f.updater.confirmingInstall, false);
  assert.equal(f.updater.errorReason, 'revalidation_failed');
  assert.equal(f.player.pauses, 0);
  await f.updater.confirmInstall();
  assert.equal(f.commits.length, 1);
});

test('permission return can confirm again while a committed system confirmation remains dismissible', async () => {
  const f = await prepareModern([buildA, buildA, buildA, buildA]);
  await f.updater.confirmInstall();
  f.emit({ type: 'stage', stage: 'permission', canCancel: true });
  f.updater.retryConfirmation();
  assert.equal(f.confirmations.length, 1);
  f.emit({ type: 'stage', stage: 'ready', canCancel: true });
  await f.updater.confirmInstall();
  assert.equal(f.commits.length, 2);
  f.emit({ type: 'stage', stage: 'confirmation', canCancel: false, percent: 95 });
  f.updater.cancelInstallOverlay();
  assert.equal(f.updater.overlayOpen, false);
  assert.equal(f.updater.status, 'installing');
  assert.equal(f.updater.stage, 'confirmation');
  f.listeners.get('focus')();
  assert.equal(f.updater.overlayOpen, false, 'focus must not force a dismissed confirmation screen back open');
  f.updater.openProgress();
  assert.equal(f.updater.overlayOpen, true);
  f.updater.retryConfirmation();
  assert.equal(f.confirmations.length, 2);
  assert.equal(f.commits.length, 2, 'retry confirmation must not create another install session');
});

test('native recovery restores ready identity and pending progress without downloading or committing', async () => {
  const f = fixture([buildA], { modern: true, nativeState: {
    type: 'stage', stage: 'ready', versionName: buildA.version, sha256: buildA.sha256,
    got: 15_000_000, total: 15_000_000, percent: 100, canCancel: true
  }});
  f.updater.init();
  assert.equal(f.updater.newVersion, buildA.version);
  assert.equal(f.updater.expectedSha256, buildA.sha256);
  assert.equal(f.updater.stage, 'ready');
  assert.equal(f.updater.overlayOpen, true);
  assert.equal(f.downloads.length, 0);
  assert.equal(f.commits.length, 0);
  await f.updater.confirmInstall();
  assert.equal(f.commits.length, 1);
  f.setSnapshot({ type: 'stage', stage: 'confirmation', percent: 95, canCancel: false });
  f.listeners.get('visibilitychange')();
  assert.equal(f.updater.stage, 'confirmation');
});

test('only a completed native snapshot reports success; installer progress does not', async () => {
  const f = await prepareModern();
  await f.updater.confirmInstall();
  f.emit({ type: 'stage', stage: 'installing', percent: 100, canCancel: false });
  assert.equal(f.updater.installationPercent, 99);
  assert.equal(f.updater.status, 'installing');
  f.emit({ type: 'stage', stage: 'completed', percent: 100, canCancel: false });
  assert.equal(f.updater.stage, 'completed');
  assert.equal(f.updater.installationPercent, 100);
  assert.equal(f.updater.status, 'none');
  assert.equal(f.updater.overlayOpen, true);
  f.updater.dismissResult();
  f.emit({ type: 'error', reason: 'stale old failure' }, false);
  assert.equal(f.updater.overlayOpen, false);
  assert.equal(f.updater.stage, 'completed');
  assert.equal(f.toasts.length, 0);
});

test('the authoritative snapshot prevents late download events from regressing ready or installation', async () => {
  const f = await prepareModern();
  f.emit({ type: 'progress', got: 2, total: 10, percent: 20 }, false);
  assert.equal(f.updater.stage, 'ready');
  assert.equal(f.updater.downloadBytes, 15_000_000);
  await f.updater.confirmInstall();
  f.emit({ type: 'stage', stage: 'installing', percent: 45, canCancel: false });
  f.emit({ type: 'error', reason: 'stale error' }, false);
  assert.equal(f.updater.stage, 'installing');
  assert.equal(f.updater.installationPercent, 45);
  assert.equal(f.toasts.length, 0);
});

test('cancelling before manifest revalidation finishes prevents a delayed download', async () => {
  let resolveFresh;
  const pending = new Promise(resolve => { resolveFresh = resolve; });
  const f = fixture([buildA, pending], { modern: true });
  f.updater.init();
  await f.updater.check();
  const installing = f.updater.install();
  f.updater.cancelUpdate();
  resolveFresh(buildA);
  await installing;
  assert.equal(f.downloads.length, 0);
  assert.equal(f.updater.stage, 'cancelled');
  assert.equal(f.updater.canCancel, false);
});

test('native error recovery is shown once and acknowledged without a blocked screen', () => {
  const f = fixture([], { modern: true, nativeState: { type: 'stage', stage: 'error', reason: 'session_failed', canCancel: false } });
  f.updater.init();
  assert.equal(f.updater.stage, 'error');
  assert.equal(f.updater.status, 'failed');
  assert.equal(f.updater.overlayOpen, true);
  f.listeners.get('focus')();
  assert.equal(f.toasts.length, 1);
  f.updater.dismissResult();
  f.listeners.get('focus')();
  assert.equal(f.updater.overlayOpen, false);
});

test('legacy Android bridge still downloads and never treats closing the installer as success', async () => {
  const f = fixture([buildA, buildA], { playing: true });
  f.updater.init();
  await f.updater.check();
  await f.updater.install();
  f.emit({ type: 'progress', got: 2, total: 4, percent: 50 });
  assert.equal(f.player.pauses, 0);
  f.emit({ type: 'stage', stage: 'installing' });
  assert.equal(f.player.pauses, 1);
  assert.equal(f.downloads.length, 1);
  f.emit({ type: 'installer_closed' });
  assert.equal(f.updater.status, 'available');
  assert.equal(f.updater.overlayOpen, false);
  assert.notEqual(f.updater.stage, 'completed');
});

test('installation does not use the stale APK when revalidation says no update', async () => {
  const f = fixture([buildA, null]);
  await f.updater.check();
  await f.updater.install();
  assert.equal(f.downloads.length, 0);
  assert.equal(f.updater.status, 'none');
  assert.equal(f.updater.downloadUrl, '');
});

test('network failure during revalidation does not start a stale APK installation', async () => {
  const f = fixture([buildA, new Error('offline')]);
  await f.updater.check();
  await f.updater.install();
  assert.equal(f.downloads.length, 0);
  assert.equal(f.updater.status, 'failed');
  assert.equal(f.toasts.length, 1);
});

test('an automatic reminder cannot install a replacement build', async () => {
  const f = fixture([buildA, buildB]);
  await f.updater.check();
  f.updater.postpone('1h', true);
  await f.fireTimer();
  assert.equal(f.downloads.length, 0);
  assert.equal(f.updater.newVersion, buildB.version);
  assert.equal(f.updater.dialogOpen, true);
  assert.equal(f.storage.size, 0);
});

test('manual reminder revalidates the build before reopening the dialog', async () => {
  const f = fixture([buildA, buildA]);
  await f.updater.check();
  f.updater.postpone('1h', false);
  await f.fireTimer();
  assert.equal(f.updater.dialogOpen, true);
  assert.equal(f.downloads.length, 0);
});

test('automatic reminder installs the same current build and consumes the reminder', async () => {
  const f = fixture([buildA, buildA, buildA]);
  await f.updater.check();
  f.updater.postpone('1h', true);
  await f.fireTimer();
  assert.equal(f.downloads.length, 1);
  assert.equal(f.downloads[0][0], buildA.downloadUrl);
  assert.equal(f.storage.size, 0);
  assert.equal(f.timers.size, 0);
  assert.equal(f.updater.status, 'installing');
});

test('a build replaced between the reminder check and installation needs review', async () => {
  const f = fixture([buildA, buildA, buildB]);
  await f.updater.check();
  f.updater.postpone('1h', true);
  await f.fireTimer();
  assert.equal(f.downloads.length, 0);
  assert.equal(f.updater.newVersion, buildB.version);
  assert.equal(f.updater.status, 'available');
  assert.equal(f.updater.dialogOpen, true);
});

test('installing manually consumes an existing reminder', async () => {
  const f = fixture([buildA, buildA]);
  await f.updater.check();
  f.updater.postpone('1h', true);
  await f.updater.install();
  assert.equal(f.downloads.length, 1);
  assert.equal(f.timers.size, 0);
  assert.equal(f.storage.size, 0);
});

test('malformed persisted reminder cannot enable automatic installation', async () => {
  const f = fixture([buildA]);
  f.storage.set('seaow:mobile_update_postpone', JSON.stringify({
    buildKey: `${buildA.version}:${buildA.sha256}`, until: 0, autoInstall: 'false', delay: '1h'
  }));
  await f.updater.check();
  assert.equal(f.downloads.length, 0);
  assert.equal(f.updater.dialogOpen, true);
  assert.equal(f.updater.status, 'available');
});

test('confirmation retry coalesces double taps and becomes available again without creating another session', async () => {
  const f = await prepareModern();
  await f.updater.confirmInstall();
  f.emit({ type: 'stage', stage: 'confirmation', canCancel: false, percent: 95 });
  f.updater.retryConfirmation();
  f.updater.retryConfirmation();
  assert.equal(f.confirmations.length, 1);
  assert.equal(f.updater.requestingConfirmation, true);
  await f.fireTimer(1000);
  assert.equal(f.updater.requestingConfirmation, false);
  f.updater.retryConfirmation();
  assert.equal(f.confirmations.length, 2);
  assert.equal(f.commits.length, 1);
  f.emit({ type: 'stage', stage: 'error', reason: 'installation_aborted', installerStatus: 3, canCancel: false });
  assert.equal(f.updater.requestingConfirmation, false);
  assert.equal([...f.timers.values()].some(timer => timer.delay === 1000), false);
});

test('native installation failure keeps its sanitized diagnostic and never presents an abort as success', () => {
  const f = fixture([], { modern: true, nativeState: {
    type: 'stage', stage: 'error', reason: 'installation_aborted',
    message: 'INSTALL_FAILED_ABORTED\u0000 https://example.org/apk?token=secret token=hidden 123e4567-e89b-12d3-a456-426614174000',
    installerStatus: 3, installerLegacyStatus: -115, installerSessionId: 42, canCancel: false
  }});
  f.updater.init();
  assert.equal(f.updater.status, 'failed');
  assert.equal(f.updater.stage, 'error');
  assert.equal(f.updater.errorReason, 'installation_aborted');
  assert.match(f.updater.errorMessage, /INSTALL_FAILED_ABORTED/);
  assert.doesNotMatch(f.updater.errorMessage, /https:|secret|hidden|123e4567|\u0000/);
  assert.equal(f.updater.installerStatus, 3);
  assert.equal(f.updater.installerLegacyStatus, -115);
  f.listeners.get('focus')();
  assert.equal(f.toasts.length, 1);
  f.updater.dismissResult();
  f.listeners.get('focus')();
  assert.equal(f.updater.overlayOpen, false);
});

test('a new download clears diagnostics belonging to an earlier native failure', async () => {
  const f = fixture([buildA], { modern: true, nativeState: {
    type: 'stage', stage: 'error', reason: 'installation_failed', message: 'Old failure',
    installerStatus: 1, installerLegacyStatus: -1, canCancel: false
  }});
  f.updater.init();
  await f.updater.install();
  assert.equal(f.updater.errorReason, null);
  assert.equal(f.updater.errorMessage, null);
  assert.equal(f.updater.installerStatus, null);
  assert.equal(f.updater.installerLegacyStatus, null);
});

test('update checks read the current native build identity again after returning from installation', async () => {
  const f = fixture([buildA, null], { modern: true });
  await f.updater.check();
  f.window.__SEAOW_ANDROID__.getAppBuildInfo = () => JSON.stringify({ versionName: buildA.version, apkSha256: buildA.sha256 });
  await f.updater.check(true);
  assert.equal(f.checks[0].args.currentVersion, '1.0.8');
  assert.equal(f.checks[1].args.currentVersion, buildA.version);
  assert.equal(f.checks[1].args.installedSha256, buildA.sha256);
  assert.equal(f.updater.status, 'none');
});

test('malformed native diagnostic fields are ignored and detailed messages stay bounded', () => {
  const f = fixture([], { modern: true, nativeState: {
    type: 'stage', stage: 'error', reason: 'https://example.org/private?token=secret', message: { token: 'hidden' },
    installerStatus: '3', installerLegacyStatus: 3.5, canCancel: false
  }});
  f.updater.init();
  assert.equal(f.updater.errorReason, null);
  assert.equal(f.updater.errorMessage, null);
  assert.equal(f.updater.installerStatus, null);
  assert.equal(f.updater.installerLegacyStatus, null);
  f.emit({ type: 'stage', stage: 'error', reason: 'installation_failed', message: 'x'.repeat(1000), installerStatus: 0 });
  assert.equal(f.updater.errorMessage.length, 600);
  assert.equal(f.updater.installerStatus, 0);
});

test('returning from Samsung confirmation displays the native failure after the progress screen was closed', async () => {
  const f = await prepareModern();
  await f.updater.confirmInstall();
  f.emit({ type: 'stage', stage: 'confirmation', canCancel: false, percent: 95 });
  f.updater.cancelInstallOverlay();
  assert.equal(f.updater.overlayOpen, false);
  f.setSnapshot({ type: 'stage', stage: 'error', reason: 'installation_aborted', message: 'INSTALL_FAILED_ABORTED', installerStatus: 3, canCancel: false });
  f.listeners.get('visibilitychange')();
  assert.equal(f.updater.overlayOpen, true);
  assert.equal(f.updater.stage, 'error');
  assert.equal(f.updater.status, 'failed');
  assert.equal(f.updater.errorMessage, 'INSTALL_FAILED_ABORTED');
  assert.equal(f.updater.newVersion, buildA.version);
  assert.equal(f.commits.length, 1);
  assert.equal(f.updater.installationPercent, 0, 'a native failure must not fabricate completed progress');
});

test('a persisted completed snapshot from the prior release never blocks checking for a newer update', async () => {
  const f = fixture([buildA], {
    modern: true,
    nativeState: { type: 'stage', stage: 'completed', percent: 100, canCancel: false }
  });
  f.updater.init();
  assert.equal(f.updater.stage, 'completed');
  assert.equal(f.updater.overlayOpen, true);
  // Launch timer fires: must auto-dismiss `completed` and discover buildA instead of deadlocking
  await f.fireTimer(3000);
  assert.equal(f.checks.length, 1);
  assert.equal(f.updater.status, 'available');
  assert.equal(f.updater.newVersion, buildA.version);
  assert.equal(f.updater.stage, 'preparing');
  assert.equal(f.updater.dialogOpen, true);
  assert.equal(f.updater.overlayOpen, false);
});
