// Exercise the real helper with native and browser boundaries controlled; no account action is performed.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import ts from 'typescript';

const source = await readFile(new URL('../src/lib/desktop/accountServices.ts', import.meta.url), 'utf8');
const code = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
const transferUrl = 'https://www.tunemymusic.com/transfer?mode=youtubemusic';

async function control({ inTauri = true, isAndroid = false, failExternal = false } = {}) {
  const calls = [], imported = [], i18n = { locale: 'fr' };
  const mocks = {
    '#lib/shared/i18n.svelte.ts': { i18n },
    '#lib/shared/open.ts': { openExternal: async (url) => {
      calls.push(['external', url]);
      if (failExternal) throw new Error('browser unavailable');
    } },
    '#lib/shared/settings.ts': { inTauri, isAndroid },
    '@tauri-apps/api/core': { invoke: async (command, args) => calls.push(['invoke', command, args.action, args.lang]) }
  };
  const context = vm.createContext({ console });
  const dependencies = new Map();
  async function dependency(name) {
    if (dependencies.has(name)) return dependencies.get(name);
    imported.push(name);
    const values = mocks[name];
    assert.ok(values, `Unexpected boundary: ${name}`);
    const dependencyModule = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context, identifier: name });
    dependencies.set(name, dependencyModule);
    await dependencyModule.link(() => {}); await dependencyModule.evaluate();
    return dependencyModule;
  }
  const module = new vm.SourceTextModule(code, { context, importModuleDynamically: dependency });
  await module.link(dependency); await module.evaluate();
  return { ...module.namespace, calls, imported, i18n };
}

test('transfer opens the exact YouTube Music provider URL directly on Desktop, Android and browser', async () => {
  for (const options of [{}, { isAndroid: true }, { inTauri: false }]) {
    for (const locale of ['fr', 'en']) {
      const helper = await control(options);
      helper.i18n.locale = locale;
      await helper.openAccountService('transfer');
      assert.deepEqual(helper.calls, [['external', transferUrl]]);
      assert.ok(!helper.imported.includes('@tauri-apps/api/core'));
    }
  }
});

test('Desktop profile preserves the native account selection and current interface language', async () => {
  const helper = await control();
  await helper.openAccountService('profile');
  helper.i18n.locale = 'en';
  await helper.openAccountService('profile');
  assert.deepEqual(helper.calls, [
    ['invoke', 'account_service_open', 'profile', 'fr'],
    ['invoke', 'account_service_open', 'profile', 'en']
  ]);
});

test('Android and browser profile fallbacks open the localized official page without a native account window', async () => {
  for (const options of [{ isAndroid: true }, { inTauri: false }]) {
    const helper = await control(options);
    helper.i18n.locale = 'en';
    await helper.openAccountService('profile');
    assert.deepEqual(helper.calls, [['external', 'https://music.youtube.com/?hl=en']]);
    assert.ok(!helper.imported.includes('@tauri-apps/api/core'));
  }
});

test('removed upload and unknown actions never open a page, native window or file chooser', async () => {
  for (const options of [{}, { isAndroid: true }, { inTauri: false }]) {
    const helper = await control(options);
    for (const action of ['upload', 'import', 'unknown', null]) {
      await assert.rejects(helper.openAccountService(action), /account_service_unknown_action/);
    }
    assert.deepEqual(helper.calls, []);
    assert.ok(!helper.imported.includes('@tauri-apps/api/core'));
  }
});

test('a failed transfer launch does not fall back to the removed YouTube Music automation', async () => {
  const helper = await control({ failExternal: true });
  await assert.rejects(helper.openAccountService('transfer'), /browser unavailable/);
  assert.deepEqual(helper.calls, [['external', transferUrl]]);
  assert.ok(!helper.imported.includes('@tauri-apps/api/core'));
});
