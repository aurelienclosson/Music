// Actual player save/flush code, with WebStorage failures at its real boundary.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';

const filename = new URL('../src/lib/shared/player.svelte.ts', import.meta.url);
const source = await readFile(filename, 'utf8');
const code = compileModule(ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
}).outputText, { filename: filename.pathname, generate: 'client' }).js.code;
const settle = () => new Promise(resolve => setImmediate(resolve));
const track = id => ({ id, title: id, artist: 'Artist', duration: 180 });

async function fixture() {
  const calls = [], timers = new Map(); let timerId = 0;
  function storage(name) {
    const values = new Map([['seaow:player', '{"tracks":[{"id":"old"}]}']]);
    return { values, fail: false,
      getItem(key) { return values.get(key) ?? null; },
      setItem(key, value) {
        calls.push({ name, key });
        if (this.fail) { const error = new Error('private storage payload must not escape'); error.name = 'QuotaExceededError'; throw error; }
        values.set(key, value);
      }
    };
  }
  const local = storage('local'), session = storage('session');
  const context = vm.createContext({ console, localStorage: local, sessionStorage: session,
    setTimeout(callback) { const id = ++timerId; timers.set(id, callback); return id; },
    clearTimeout(id) { timers.delete(id); }, setInterval() { return 1; }, clearInterval() {} });
  const mocks = {
    '#lib/shared/audio.svelte.ts': { audio: { crossfade: false, quality: 'high' } },
    '#lib/shared/auth.svelte.ts': { auth: { allowed: true, epoch: 0, gate: null } },
    '#lib/shared/mock.ts': { demoQueue: [] },
    '#lib/shared/i18n.svelte.ts': { t: key => key },
    '#lib/shared/catalog.ts': { preloadTrackArtwork() {} },
    '#lib/shared/settings.ts': { inTauri: true, inMini: true, inVideo: false, isAndroid: true },
    '#lib/shared/toast.svelte.ts': { toast: { show() {} } }, '#lib/shared/ui.svelte.ts': { ui: {} },
    '#lib/mobile/webAudioEngine.ts': { initWebAudioEngine() {}, webAudioHasTrack: () => true },
    '#lib/shared/events.ts': { listen: async () => () => {} },
    '@tauri-apps/api/core': { invoke: async () => undefined }
  };
  const modules = new Map();
  const dynamicDependency = async (name, referencing) => {
    const mod = await dependency(name, referencing);
    if (mod.status === 'linked') await mod.evaluate();
    return mod;
  };
  const dependency = (name, referencing) => {
    const key = name.startsWith('./') && referencing?.identifier?.startsWith('file:') ? new URL(name, referencing.identifier).href : name;
    if (modules.has(key)) return modules.get(key);
    const pending = (async () => {
      if (!mocks[name] && name.startsWith('./') && name.endsWith('.ts') && referencing?.identifier?.startsWith('file:')) {
        const targetUrl = new URL(name, referencing.identifier);
        const targetSrc = await readFile(targetUrl, 'utf8');
        const targetCode = ts.transpileModule(targetSrc, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
        const mod = new vm.SourceTextModule(targetCode, { context, identifier: targetUrl.href, importModuleDynamically: dynamicDependency });
        await mod.link(dependency);
        return mod;
      }
      const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : undefined);
      assert.ok(values, `Missing player save boundary ${name}`);
      const module = new vm.SyntheticModule(Object.keys(values), function () {
        for (const [k, value] of Object.entries(values)) this.setExport(k, value);
      }, { context, identifier: name });
      await module.link(() => { throw new Error('Unexpected nested boundary'); });
      await module.evaluate(); return module;
    })();
    modules.set(key, pending);
    return pending;
  };
  const module = new vm.SourceTextModule(code, { context, identifier: filename.href, importModuleDynamically: dynamicDependency });
  await module.link(dependency); await module.evaluate();
  return { player: module.namespace.player, local, session, calls, timers };
}

test('flushSave returns a real promise after writing the current bounded queue and preferences', async () => {
  const f = await fixture(); f.player.queue = [track('new')]; f.player.volume = 42;
  const saved = f.player.flushSave();
  assert.equal(typeof saved.then, 'function'); await saved;
  assert.equal(JSON.parse(f.session.values.get('seaow:player')).tracks[0].id, 'new');
  assert.equal(JSON.parse(f.local.values.get('seaow:player')).tracks[0].id, 'new');
  assert.equal(f.local.values.get('seaow:volume'), '42');
  assert.equal(JSON.parse(f.local.values.get('seaow:player:prefs')).volume, 42);
});

test('quota failure rejects awaited reload preparation without erasing the previous saved queue', async () => {
  const f = await fixture(); f.player.queue = [track('new')]; f.session.fail = true;
  const sessionBefore = f.session.values.get('seaow:player'), localBefore = f.local.values.get('seaow:player');
  await assert.rejects(f.player.flushSave(), error => error.message === 'ui_reload_player_storage');
  assert.equal(f.session.values.get('seaow:player'), sessionBefore);
  assert.equal(f.local.values.get('seaow:player'), localBefore);
  assert.equal(f.player.queue[0].id, 'new', 'the running queue stays available after failed reload preparation');
});

test('a later local-storage failure remains a strict error even if session storage accepted its copy', async () => {
  const f = await fixture(); f.player.queue = [track('new')]; f.local.fail = true;
  const before = f.local.values.get('seaow:player');
  await assert.rejects(f.player.flushSave(), /ui_reload_player_storage/);
  assert.equal(f.local.values.get('seaow:player'), before);
  assert.equal(JSON.parse(f.session.values.get('seaow:player')).tracks[0].id, 'new');
});

test('flush cancels its debounce and a subsequent save request is preserved', async () => {
  const f = await fixture(); f.player.queue = [track('first')]; f.player.scheduleSave();
  assert.equal(f.timers.size, 1);
  await f.player.flushSave(); assert.equal(f.timers.size, 0);
  f.player.queue = [track('second')]; f.player.scheduleSave(); assert.equal(f.timers.size, 1);
  const [id, callback] = [...f.timers][0]; f.timers.delete(id); callback(); await settle();
  assert.equal(JSON.parse(f.local.values.get('seaow:player')).tracks[0].id, 'second');
});

test('legacy ignored flush and debounce failures do not create unhandled rejections', async () => {
  const f = await fixture(); f.session.fail = true; f.player.queue = [track('new')];
  f.player.flushSave(); // QueueList's existing fire-and-forget call remains compatible.
  f.player.scheduleSave();
  const [id, callback] = [...f.timers][0]; f.timers.delete(id); callback();
  await settle(); await settle();
  assert.equal(JSON.parse(f.local.values.get('seaow:player')).tracks[0].id, 'old');
});

test('a queue that cannot be serialized rejects instead of falsely approving a reload', async () => {
  const f = await fixture(); const entry = track('new'); entry.circular = entry; f.player.queue = [entry];
  await assert.rejects(f.player.flushSave(), /ui_reload_player_storage/);
  assert.equal(JSON.parse(f.local.values.get('seaow:player')).tracks[0].id, 'old');
});
