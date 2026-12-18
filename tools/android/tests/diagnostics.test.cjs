const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');

const root = path.resolve(__dirname, '../../..');
const ts = createRequire(path.join(root, 'apps/desktop/web/package.json'))('typescript');
function compile(relative) {
  return ts.transpileModule(fs.readFileSync(path.join(root, relative), 'utf8'), {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
  }).outputText;
}
const sanitizerCode = compile('apps/desktop/web/src/lib/mobile/updateDiagnostics.ts');
const diagnosticsCode = compile('apps/desktop/web/src/lib/shared/diagnostics.ts');
const sanitizerContext = { exports: {} };
vm.runInNewContext(sanitizerCode, sanitizerContext, { filename: 'updateDiagnostics.ts' });
const { sanitizeUpdateMessage } = sanitizerContext.exports;
const baseReport = 'Seaow Music diagnostics\nversion: 1.0.0\n--- Rust log ---\n2026-10-21 old audio failure\n';

function fixture({ isAndroid = true, bridge, window: suppliedWindow, noWindow = false, base = baseReport } = {}) {
  const commands = [];
  const dependencies = {
    '#lib/shared/settings.ts': { inTauri: true, isAndroid },
    '#lib/mobile/updateDiagnostics.ts': sanitizerContext.exports,
    '@tauri-apps/api/core': { invoke: async (command, args) => {
      commands.push({ command, args });
      assert.equal(command, 'diag_report', 'diagnostics must only read the existing Rust report');
      return base;
    } }
  };
  const context = {
    exports: {},
    require: id => {
      assert.ok(Object.hasOwn(dependencies, id), `Unexpected dependency: ${id}`);
      return dependencies[id];
    }
  };
  if (!noWindow) context.window = suppliedWindow ?? { __SEAOW_ANDROID__: bridge };
  vm.runInNewContext(diagnosticsCode, context, { filename: 'diagnostics.ts' });
  return { report: context.exports.diagnosticReport, commands };
}

test('Desktop preserves the exact Rust report and never reads the Android bridge', async () => {
  let bridgeReads = 0;
  const window = Object.defineProperty({}, '__SEAOW_ANDROID__', { get() {
    bridgeReads++;
    throw new Error('Desktop must not inspect the Java bridge');
  } });
  const f = fixture({ isAndroid: false, window });
  assert.equal(await f.report(), baseReport);
  assert.equal(bridgeReads, 0);
  assert.deepEqual(f.commands, [{ command: 'diag_report', args: undefined }]);
});

test('Android appends current installation status and codes even when Rust logs belong to an older build', async () => {
  const f = fixture({ bridge: {
    getAppBuildInfo: () => JSON.stringify({
      versionName: '1.0.11', versionCode: 1000011, androidSdk: 36,
      androidRelease: '16', deviceManufacturer: 'samsung', deviceModel: 'SM-S938B',
      installingPackageName: 'com.android.shell'
    }),
    getUpdateState: () => JSON.stringify({
      stage: 'error', reason: 'installation_aborted', message: 'INSTALL_FAILED_ABORTED: session abandoned',
      versionName: '1.0.12', percent: 98, installerStatus: 3, installerLegacyStatus: -115,
      installerSessionId: 42, developerVerificationReason: 0
    })
  } });
  const report = await f.report();
  assert.ok(report.startsWith(`${baseReport}\n\n--- Android installation ---\n`));
  for (const line of [
    'versionName: 1.0.11', 'versionCode: 1000011', 'androidSdk: 36', 'androidRelease: 16',
    'deviceManufacturer: samsung', 'deviceModel: SM-S938B', 'installingPackageName: com.android.shell',
    'update.stage: error', 'update.reason: installation_aborted',
    'update.message: INSTALL_FAILED_ABORTED: session abandoned', 'update.versionName: 1.0.12',
    'update.percent: 98', 'update.installerStatus: 3', 'update.installerLegacyStatus: -115',
    'update.installerSessionId: 42', 'update.developerVerificationReason: 0'
  ]) assert.ok(report.split('\n').includes(line), `Missing diagnostic line: ${line}`);
  assert.equal(f.commands.length, 1);
});

test('Android invokes native methods with their Java bridge receiver and reads each one once', async () => {
  const calls = [];
  const bridge = {
    getAppBuildInfo() {
      assert.strictEqual(this, bridge, 'getAppBuildInfo lost its Java bridge receiver');
      calls.push('build');
      return '{"versionName":"1.0.11"}';
    },
    getUpdateState() {
      assert.strictEqual(this, bridge, 'getUpdateState lost its Java bridge receiver');
      calls.push('update');
      return '{"stage":"confirmation"}';
    }
  };
  const report = await fixture({ bridge }).report();
  assert.deepEqual(calls, ['build', 'update']);
  assert.match(report, /versionName: 1\.0\.11/);
  assert.match(report, /update\.stage: confirmation/);
});

test('Retained installation diagnostics survive a dismissed workflow and keep the Java bridge receiver', async () => {
  let diagnosticsReads = 0;
  let workflowReads = 0;
  const bridge = {
    getUpdateState() { workflowReads++; return '{}'; },
    getUpdateDiagnostics() {
      assert.strictEqual(this, bridge, 'getUpdateDiagnostics lost its Java bridge receiver');
      diagnosticsReads++;
      return JSON.stringify({ stage: 'error', reason: 'installation_aborted',
        message: 'INSTALL_FAILED_ABORTED: session abandoned', installerStatus: 3,
        installerLegacyStatus: -115, installerSessionId: 42 });
    }
  };
  const report = await fixture({ bridge }).report();
  assert.equal(diagnosticsReads, 1);
  assert.equal(workflowReads, 0, 'the cleared workflow must not replace retained diagnostics');
  assert.ok(report.startsWith(baseReport));
  assert.match(report, /update\.message: INSTALL_FAILED_ABORTED: session abandoned/);
  assert.match(report, /update\.installerStatus: 3/);
  assert.match(report, /update\.installerLegacyStatus: -115/);
  assert.match(report, /update\.installerSessionId: 42/);
});

test('Older Android bridges without retained diagnostics still report their live update snapshot', async () => {
  const bridge = {
    getUpdateDiagnostics: undefined,
    getUpdateState() {
      assert.strictEqual(this, bridge, 'fallback getUpdateState lost its Java bridge receiver');
      return '{"stage":"error","message":"INSTALL_FAILED_INVALID","installerStatus":4}';
    }
  };
  const report = await fixture({ bridge }).report();
  assert.ok(report.startsWith(baseReport));
  assert.match(report, /update\.stage: error/);
  assert.match(report, /update\.message: INSTALL_FAILED_INVALID/);
  assert.match(report, /update\.installerStatus: 4/);
});

test('Android report uses a whitelist and omits URLs, operation IDs, accounts and cookies', async () => {
  const privateFields = {
    url: 'URL_SECRET', downloadUrl: 'DOWNLOAD_SECRET', operation: 'OPERATION_SECRET',
    operationId: 'OPERATION_ID_SECRET', account: 'ACCOUNT_SECRET', cookies: 'COOKIES_SECRET',
    apkPath: 'APK_PATH_SECRET', apkSha256: 'APK_SHA_SECRET', authorization: 'AUTH_SECRET',
    nested: { account: 'NESTED_SECRET' }
  };
  const report = await fixture({ bridge: {
    getAppBuildInfo: () => JSON.stringify({ versionName: '1.0.11', ...privateFields }),
    getUpdateState: () => JSON.stringify({ stage: 'error', installerStatus: 5, ...privateFields })
  } }).report();
  assert.equal(report, `${baseReport}\n\n--- Android installation ---\nversionName: 1.0.11\nupdate.stage: error\nupdate.installerStatus: 5`);
  assert.doesNotMatch(report, /SECRET|operation|cookies|account|downloadUrl/);
});

test('Android sanitizes all selected text fields without changing the pre-existing Rust report', async () => {
  const message = 'INSTALL_FAILED_INVALID\u0000 https://updates.test/build.apk?token=secret /data/user/0/com.app/cache/private.apk 123e4567-e89b-12d3-a456-426614174000';
  const f = fixture({ bridge: {
    getAppBuildInfo: () => JSON.stringify({ deviceModel: 'Model\nhttps://device.test/private?id=secret' }),
    getUpdateState: () => JSON.stringify({ stage: 'error', message })
  } });
  const report = await f.report();
  assert.ok(report.startsWith(baseReport));
  const android = report.slice(baseReport.length);
  assert.match(android, /deviceModel: Model \[url\]/);
  assert.match(android, /update\.message: INSTALL_FAILED_INVALID \[url\] \[path\] \[id\]/);
  assert.doesNotMatch(android, /secret|private|123e4567|\u0000/);
});

test('No Android bridge or no window returns the unmodified base report', async () => {
  for (const options of [{}, { bridge: null }, { bridge: {} }, { noWindow: true }]) {
    assert.equal(await fixture(options).report(), baseReport);
  }
});

test('Malformed JSON and non-object native snapshots preserve the base report', async () => {
  for (const raw of ['', 'not JSON', '{', 'null', '[]', '[{"stage":"error"}]', 'true', '42', '"error"']) {
    const f = fixture({ bridge: { getAppBuildInfo: () => raw, getUpdateState: () => raw } });
    assert.equal(await f.report(), baseReport, `Rejected snapshot: ${raw}`);
  }
});

test('Thrown native methods preserve the base report, and one broken method cannot hide the other snapshot', async () => {
  const fail = () => { throw new Error('Java bridge unavailable'); };
  assert.equal(await fixture({ bridge: { getAppBuildInfo: fail, getUpdateState: fail } }).report(), baseReport);
  const failedBuild = await fixture({ bridge: { getAppBuildInfo: fail, getUpdateState: () => '{"stage":"error","installerStatus":4}' } }).report();
  assert.ok(failedBuild.startsWith(baseReport));
  assert.match(failedBuild, /update\.installerStatus: 4/);
  const failedUpdate = await fixture({ bridge: { getAppBuildInfo: () => '{"versionName":"1.0.11"}', getUpdateState: fail } }).report();
  assert.ok(failedUpdate.startsWith(baseReport));
  assert.match(failedUpdate, /versionName: 1\.0\.11/);
});

test('Native snapshot objects and booleans are not serialized as diagnostic messages', async () => {
  const f = fixture({ bridge: {
    getAppBuildInfo: () => JSON.stringify({ versionName: { secret: 'OBJECT_SECRET' }, versionCode: null }),
    getUpdateState: () => JSON.stringify({ stage: 'error', reason: ['ARRAY_SECRET'], message: { account: 'ACCOUNT_SECRET' }, installerStatus: true })
  } });
  assert.equal(await f.report(), `${baseReport}\n\n--- Android installation ---\nupdate.stage: error`);
});

test('Sanitizer removes full HTTP URLs, UUIDs and private Android paths while retaining the useful failure', () => {
  const input = 'INSTALL_FAILED_ABORTED HTTPS://updates.test/a.apk?auth=secret#fragment '
    + 'http://updates.test/b.apk?auth=private /data/user/0/com.app/cache/update.apk '
    + '/storage/emulated/0/Download/update.apk /sdcard/Music/private.apk '
    + '123E4567-E89B-12D3-A456-426614174000';
  const clean = sanitizeUpdateMessage(input);
  assert.equal(clean, 'INSTALL_FAILED_ABORTED [url] [url] [path] [path] [path] [id]');
  assert.doesNotMatch(clean, /secret|private|update\.apk|123E4567/i);
});

test('Sanitizer removes control characters, folds whitespace and caps long native messages at 600 characters', () => {
  assert.equal(sanitizeUpdateMessage(' \u0000 INSTALL_FAILED_INVALID\n\r\tpackage\u001f\u007f invalid  '), 'INSTALL_FAILED_INVALID package invalid');
  const clean = sanitizeUpdateMessage('INSTALL_FAILED_INVALID ' + 'x'.repeat(5000));
  assert.equal(clean.length, 600);
  assert.ok(clean.startsWith('INSTALL_FAILED_INVALID '));
  assert.doesNotMatch(clean, /[\u0000-\u001f\u007f]/);
});

test('Sanitizer ignores non-text input without invoking arbitrary object conversion', () => {
  for (const value of [undefined, null, 42, Infinity, NaN, false, {}, [], Symbol('private'), { toString() { throw new Error('must not convert'); } }]) {
    assert.equal(sanitizeUpdateMessage(value), '');
  }
});

test('Sanitizer redacts a request token even when the installer message puts it outside its URL', () => {
  const clean = sanitizeUpdateMessage('INSTALL_FAILED_ABORTED https://example.org/apk?token=url-secret token=standalone-secret');
  assert.match(clean, /INSTALL_FAILED_ABORTED/);
  assert.doesNotMatch(clean, /url-secret|standalone-secret/);
});

test('Sanitizer removes credential headers, bearer values and quoted secrets while keeping a separate error line', () => {
  const clean = sanitizeUpdateMessage('Authorization: Basic auth-private\nCookie: session=cookie-private; account=account-private\n'
    + 'Bearer bearer-private.token\nINSTALL_FAILED_CONFLICT token="token private" password=pass-private api_key=key-private');
  assert.match(clean, /INSTALL_FAILED_CONFLICT/);
  assert.doesNotMatch(clean, /auth-private|cookie-private|account-private|bearer-private|token private|pass-private|key-private/);
});
