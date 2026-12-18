// Real settings persistence and Svelte UI store; only browser/native service boundaries are replaced.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import vm from 'node:vm';
import { compileModule } from 'svelte/compiler';
import ts from 'typescript';

const settle = () => new Promise(resolve => setImmediate(resolve));
const deferred = () => { let resolve; const promise = new Promise(ok => { resolve = ok; }); return { promise, resolve }; };
const key = 'seaow:settings';
const preferences = { legacyImported: true, displayName: 'Seaow', theme: 'light', locale: 'en', sidebarWidth: 400, hiddenPlaylists: ['pl-hidden'] };
const filenames = {
  '#lib/shared/settings.ts': new URL('../src/lib/shared/settings.ts', import.meta.url),
  '#lib/shared/ui.svelte.ts': new URL('../src/lib/shared/ui.svelte.ts', import.meta.url),
  '#lib/shared/audio.ts': new URL('../src/lib/shared/audio.ts', import.meta.url)
};

async function harness({ storage = new Map(), invoke } = {}) {
  const writes = [], published = [];
  const localStorage = {
    getItem: name => storage.get(name) ?? null,
    setItem(name, value) { storage.set(name, value); writes.push({ name, value: JSON.parse(value) }); },
    removeItem: name => storage.delete(name)
  };
  const window = { innerWidth: 1440, ...(invoke ? { __TAURI_INTERNALS__: {} } : {}) };
  const context = vm.createContext({ console, setTimeout, clearTimeout, window, navigator: { userAgent: 'Desktop test' }, localStorage });
  const mocks = {
    '#lib/shared/api.ts': { api: {} },
    '#lib/shared/i18n.svelte.ts': { t: name => name },
    '#lib/shared/membership.svelte.ts': { membership: {} },
    '#lib/shared/toast.svelte.ts': { toast: {} },
    '#lib/desktop/preview.ts': { publish: change => { published.push({ ...change }); return Promise.resolve(); } },
    '@tauri-apps/api/core': { invoke }
  };
  const modules = new Map();
  async function dependency(name) {
    if (modules.has(name)) return modules.get(name);
    const filename = filenames[name];
    let module;
    if (filename) {
      const source = await readFile(filename, 'utf8');
      const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
      const code = name.endsWith('.svelte.ts') ? compileModule(plain, { filename: filename.pathname, generate: 'client' }).js.code : plain;
      module = new vm.SourceTextModule(code, { context, identifier: filename.href, importModuleDynamically: dependency });
    } else {
      const values = mocks[name] ?? (name.startsWith('svelte/') ? await import(name) : null);
      assert.ok(values, `Unexpected service boundary: ${name}`);
      module = new vm.SyntheticModule(Object.keys(values), function () {
        for (const [name, value] of Object.entries(values)) this.setExport(name, value);
      }, { context, identifier: name });
    }
    modules.set(name, module);
    await module.link(dependency);
    await module.evaluate();
    return module;
  }
  const settings = (await dependency('#lib/shared/settings.ts')).namespace.settings;
  const ui = (await dependency('#lib/shared/ui.svelte.ts')).namespace.ui;
  return { settings, ui, writes, published, storage };
}

test('old or invalid saved density initializes comfortable without changing the saved display name', async () => {
  for (const density of [undefined, 'spacious', null, 0, 'COMPACT']) {
    const fixture = { ...preferences, ...(density === undefined ? {} : { displayDensity: density }) };
    const h = await harness({ storage: new Map([[key, JSON.stringify(fixture)]]) });
    h.ui.init(await h.settings.load());
    assert.equal(h.ui.displayDensity, 'comfortable');
    assert.equal(h.ui.displayName, 'Seaow');
    assert.equal(h.ui.closeToTray, false);
    assert.equal(h.writes.length, 0, 'initializing existing preferences does not rewrite them');
    assert.equal(h.published.length, 0, 'initialization does not publish a user change');
  }
});

test('density setter updates immediately and saves compact then comfortable in order during a slow native write', async () => {
  const first = deferred(), second = deferred(), calls = [];
  let persisted = { ...preferences, displayDensity: 'comfortable' };
  const h = await harness({ invoke: async (command, args) => {
    if (command === 'settings_get') return { ...persisted };
    assert.equal(command, 'settings_update');
    calls.push({ ...args.patch });
    await (calls.length === 1 ? first.promise : second.promise);
    persisted = { ...persisted, ...args.patch };
    return { ...persisted };
  } });
  h.ui.init(await h.settings.load());
  h.ui.setDisplayDensity('compact');
  assert.equal(h.ui.displayDensity, 'compact', 'UI does not wait for IPC or disk');
  h.ui.setDisplayDensity('comfortable');
  assert.equal(h.ui.displayDensity, 'comfortable');
  assert.deepEqual(h.published, [{ displayDensity: 'compact' }, { displayDensity: 'comfortable' }]);
  await settle();
  assert.deepEqual(calls, [{ displayDensity: 'compact' }], 'second save must wait for the first response');
  assert.equal(persisted.displayDensity, 'comfortable');
  first.resolve();
  await settle();
  assert.deepEqual(calls, [{ displayDensity: 'compact' }, { displayDensity: 'comfortable' }]);
  assert.equal(persisted.displayDensity, 'compact');
  second.resolve();
  await settle();
  assert.equal((await h.settings.load()).displayDensity, 'comfortable');
  assert.equal(h.ui.displayName, 'Seaow');
});

test('browser save and module reload retain density and unrelated preferences in both directions', async () => {
  const storage = new Map([[key, JSON.stringify(preferences)]]);
  const first = await harness({ storage });
  first.ui.init(await first.settings.load());
  assert.equal(first.ui.displayDensity, 'comfortable');
  await first.settings.save({ displayDensity: 'compact' });

  const reloaded = await harness({ storage });
  const compact = await reloaded.settings.load();
  reloaded.ui.init(compact);
  assert.equal(reloaded.ui.displayDensity, 'compact');
  assert.equal(reloaded.ui.displayName, 'Seaow');
  await reloaded.settings.save({ displayDensity: 'comfortable' });

  const again = await harness({ storage });
  const comfortable = await again.settings.load();
  again.ui.init(comfortable);
  assert.equal(again.ui.displayDensity, 'comfortable');
  assert.equal(again.ui.displayName, 'Seaow');
  for (const [name, value] of Object.entries(preferences)) {
    assert.deepEqual(JSON.parse(JSON.stringify(comfortable[name])), value, `${name} survives both density changes`);
  }
  const serialized = JSON.parse(storage.get(key));
  assert.equal(serialized.displayDensity, 'comfortable');
  assert.equal(serialized.display_density, undefined, 'browser and Rust agree on camelCase');
});
