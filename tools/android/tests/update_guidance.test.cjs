const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');

const root = path.resolve(__dirname, '../../..');
const ts = createRequire(path.join(root, 'apps/desktop/web/package.json'))('typescript');
const source = fs.readFileSync(path.join(root, 'apps/desktop/web/src/lib/mobile/updateGuidance.ts'), 'utf8');
const compiled = ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;
const context = { exports: {} };
vm.runInNewContext(compiled, context, { filename: 'updateGuidance.ts' });
const { getUpdateGuidance, getMobileUpdateCopy, SAMSUNG_UPDATE_HELP_URL } = context.exports;
const actual = payload => JSON.parse(JSON.stringify(getUpdateGuidance(payload)));
const error = (extra = {}) => ({ stage: 'error', errorReason: 'installation_failed', ...extra });

test('Android blocked status is recognized without assuming which protection caused it', () => {
  assert.deepEqual(actual(error({ installerStatus: 2 })), { kind: 'blocked', retry: 'review' });
  assert.deepEqual(actual(error({ installerStatus: 2, errorReason: 'installation_aborted' })), { kind: 'blocked', retry: 'review' });
});

test('Phone brand, free text and legacy status cannot manufacture an Auto Blocker diagnosis', () => {
  const payload = error({ installerLegacyStatus: 2, manufacturer: 'samsung', message: 'Auto Blocker blocked installation' });
  Object.defineProperty(payload, 'errorMessage', { get() { throw Error('Do not inspect free text'); } });
  assert.deepEqual(actual(payload), { kind: 'unknown', retry: 'manual' });
});

test('An aborted session remains neutral and supports a deliberate manual retry', () => {
  assert.deepEqual(actual(error({ installerStatus: 3 })), { kind: 'aborted', retry: 'manual' });
  assert.deepEqual(actual(error({ errorReason: 'installation_aborted' })), { kind: 'aborted', retry: 'manual' });
});

test('Permission guidance comes from the current state, not stale installation diagnostics', () => {
  assert.deepEqual(actual({ stage: 'permission', installerStatus: 2, errorReason: 'signature_mismatch' }), { kind: 'permission', retry: 'none' });
  assert.deepEqual(actual(error({ errorReason: 'permission_unavailable' })), { kind: 'permission', retry: 'manual' });
});

test('Old failures never replace progress, ready, cancellation or confirmed success guidance', () => {
  for (const stage of ['preparing', 'downloading', 'ready', 'confirmation', 'installing', 'cancelled', 'completed']) {
    assert.deepEqual(actual({ stage, installerStatus: 2, errorReason: 'checksum_mismatch' }), { kind: null, retry: 'none' }, stage);
  }
});

test('Checksum mismatch offers redownload while signature and package checks require review', () => {
  assert.deepEqual(actual(error({ errorReason: 'checksum_mismatch' })), { kind: 'integrity', retry: 'redownload' });
  for (const reason of ['signature_mismatch', 'package_mismatch', 'invalid_apk', 'invalid_checksum', 'invalid_url', 'invalid_redirect', 'too_many_redirects', 'invalid_size']) {
    assert.deepEqual(actual(error({ errorReason: reason })), { kind: 'integrity', retry: 'review' }, reason);
  }
});

test('A precise local verification error is not reinterpreted as a system restriction', () => {
  assert.deepEqual(actual(error({ errorReason: 'signature_mismatch', installerStatus: 2 })), { kind: 'integrity', retry: 'review' });
});

test('Android invalid APK status requires review rather than weakening installation checks', () => {
  assert.deepEqual(actual(error({ installerStatus: 4 })), { kind: 'integrity', retry: 'review' });
});

test('Version rollback, package conflict and device incompatibility retain the current app', () => {
  assert.deepEqual(actual(error({ errorReason: 'version_downgrade' })), { kind: 'incompatible', retry: 'review' });
  for (const installerStatus of [5, 7]) assert.deepEqual(actual(error({ installerStatus })), { kind: 'incompatible', retry: 'review' });
});

test('Storage failures are separated from protection and download problems', () => {
  assert.deepEqual(actual(error({ installerStatus: 6 })), { kind: 'storage', retry: 'manual' });
  assert.deepEqual(actual(error({ errorReason: 'storage_unavailable' })), { kind: 'storage', retry: 'manual' });
});

test('Download failures remain eligible only for an explicit retry', () => {
  for (const reason of ['download_failed', 'http_error', 'incomplete_download']) {
    assert.deepEqual(actual(error({ errorReason: reason })), { kind: 'download', retry: 'manual' }, reason);
  }
});

test('Unknown results and interrupted recovery do not claim installation or blame protection', () => {
  for (const reason of ['installation_result_unknown', 'update_interrupted', 'installer_failed', 'download_start_failed']) {
    assert.deepEqual(actual(error({ errorReason: reason })), { kind: 'unknown', retry: 'manual' }, reason);
  }
  assert.deepEqual(actual(error({ errorReason: 'installation_result_unknown', installerStatus: 2 })), { kind: 'unknown', retry: 'manual' });
});

test('Malformed status values are not accepted as Android status codes', () => {
  for (const installerStatus of ['2', 2.1, NaN, Infinity, -1, null, undefined, 234]) {
    assert.deepEqual(actual(error({ installerStatus })), { kind: 'unknown', retry: 'manual' }, String(installerStatus));
  }
});

test('French and English mobile copy have matching complete guidance, with locale fallback', () => {
  const fr = getMobileUpdateCopy('fr');
  const en = getMobileUpdateCopy('en');
  assert.deepEqual(Object.keys(fr).sort(), Object.keys(en).sort());
  assert.deepEqual(Object.keys(fr.guidance).sort(), Object.keys(en.guidance).sort());
  for (const language of [fr, en]) {
    for (const value of Object.values(language.guidance)) {
      assert.ok(value.title.length > 0);
      assert.ok(value.hint.length > 0);
    }
  }
  assert.equal(getMobileUpdateCopy('fr-FR'), fr);
  assert.equal(getMobileUpdateCopy('FR-ca'), fr);
  assert.equal(getMobileUpdateCopy('de'), en);
});

test('Samsung help stays an explicit official link and copy makes no active-state assertion', () => {
  const url = new URL(SAMSUNG_UPDATE_HELP_URL);
  assert.equal(url.protocol, 'https:');
  assert.equal(url.hostname, 'www.samsung.com');
  const fr = getMobileUpdateCopy('fr');
  assert.match(fr.samsungBody, /ne peut ni confirmer son activation ni lever cette restriction/);
  assert.doesNotMatch(fr.guidance.blocked.title + fr.guidance.blocked.hint, /Samsung|Bloqueur automatique/i);
  assert.doesNotMatch(fr.guidance.aborted.title + fr.guidance.aborted.hint, /Samsung|Bloqueur automatique/i);
  const en = getMobileUpdateCopy('en');
  for (const kind of ['blocked', 'aborted']) {
    assert.doesNotMatch(en.guidance[kind].title + en.guidance[kind].hint, /Samsung|Auto Blocker/i);
  }
});
