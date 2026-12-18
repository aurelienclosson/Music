// Exercise the actual account store and rendered sign-in page with no native authentication.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import { compile, compileModule } from 'svelte/compiler';
import { render } from 'svelte/server';
import ts from 'typescript';

const root = new URL('../src/lib/', import.meta.url);
const settle = () => new Promise((resolve) => setImmediate(resolve));
const deferred = () => {
  let resolve, reject;
  const promise = new Promise((ok, fail) => { resolve = ok; reject = fail; });
  return { promise, resolve, reject };
};
const signedIn = { signedIn: true, plan: 'premium', name: 'Existing account', avatar: null };
const signedOut = { signedIn: false, plan: 'unknown', name: '', avatar: null };

async function evaluate(code, mocks) {
  const context = vm.createContext({ console, setTimeout, clearTimeout });
  const dependencies = new Map();
  const dependency = async (name) => {
    if (dependencies.has(name)) return dependencies.get(name);
    const values = mocks[name] ?? (name.startsWith('svelte/') ? await import(name) : null);
    assert.ok(values, `Missing service boundary: ${name}`);
    const module = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context, identifier: name });
    dependencies.set(name, module);
    await module.link(() => { throw new Error('Unexpected nested mock import'); });
    await module.evaluate();
    return module;
  };
  const module = new vm.SourceTextModule(code, { context, importModuleDynamically: dependency });
  await module.link(dependency);
  await module.evaluate();
  return module.namespace;
}

async function account(invoke, isAndroid = false, extraMocks = {}) {
  const filename = new URL('shared/auth.svelte.ts', root);
  const source = await readFile(filename, 'utf8');
  const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
  return evaluate(compileModule(plain, { filename: filename.pathname, generate: 'client' }).js.code, {
    '#lib/shared/api.ts': { api: { clearCache() {}, invalidate() {} } },
    '#lib/shared/library.svelte.ts': { library: { clear() {}, async load() {} } },
    '#lib/shared/settings.ts': { hasTauri: true, inPreview: false, inTauri: true, isAndroid },
    '#lib/mobile/webAudioEngine.ts': { initWebAudioEngine: async () => {}, refreshAndroidAuthCookies: async () => null },
    '#lib/shared/events.ts': { listen: async () => () => {} },
    '@tauri-apps/api/core': { invoke },
    ...extraMocks
  });
}

async function page(auth, isAndroid = false) {
  const filename = new URL('components/shared/auth/LoginPage.svelte', root);
  const source = await readFile(filename, 'utf8');
  const module = await evaluate(compile(source, { filename: filename.pathname, generate: 'server' }).js.code, {
    '#lib/icons/index.ts': { LogIn() {} },
    '#lib/components/shared/ui/Logo.svelte': { default() {} },
    '#lib/shared/auth.svelte.ts': { auth },
    '#lib/shared/i18n.svelte.ts': { t: (key) => key },
    '#lib/desktop/window.ts': { appWindow: {} },
    '#lib/shared/settings.ts': { isAndroid }
  });
  return render(module.default).body;
}

test('Desktop sign-in opens one native window until its completion event, including repeated activation', async () => {
  const opening = deferred();
  const calls = [];
  const { auth } = await account((name) => { calls.push(name); return opening.promise; });
  const first = auth.login();
  const duplicate = auth.login();
  await settle();
  assert.equal(auth.busy, true);
  assert.deepEqual(calls, ['auth_login']);
  opening.resolve();
  await Promise.all([first, duplicate]);
  await auth.login();
  assert.deepEqual(calls, ['auth_login']);
  assert.equal(auth.busy, true);
  auth.applyExternal(signedOut);
  assert.equal(auth.busy, false);
  await auth.login();
  assert.deepEqual(calls, ['auth_login', 'auth_login']);
});

test('a refused Desktop sign-in reports its failure and a fresh attempt clears it', async () => {
  const retry = deferred();
  let calls = 0;
  const { auth } = await account(() => ++calls === 1 ? Promise.reject(new Error('simulated opening refusal')) : retry.promise);
  await auth.login();
  assert.equal(auth.busy, false);
  assert.equal(auth.loginError, true);
  const pending = auth.login();
  assert.equal(auth.busy, true);
  assert.equal(auth.loginError, false);
  await settle();
  assert.equal(calls, 2);
  retry.resolve();
  await pending;
  auth.applyExternal(signedIn);
  assert.equal(auth.signedIn, true);
  assert.equal(auth.busy, false);
  assert.equal(auth.loginError, false);
});

test('an obsolete opening refusal cannot unset a newer account session or a replacement attempt', async () => {
  const old = deferred();
  const { auth } = await account(() => old.promise);
  const opening = auth.login();
  await settle();
  auth.applyExternal(signedIn);
  old.reject(new Error('late opening refusal'));
  await opening;
  assert.equal(auth.signedIn, true);
  assert.equal(auth.name, signedIn.name);
  assert.equal(auth.busy, false);
  assert.equal(Boolean(auth.loginError), false);

  const canceled = deferred();
  const current = deferred();
  let calls = 0;
  const replacement = (await account(() => ++calls === 1 ? canceled.promise : current.promise)).auth;
  const previous = replacement.login();
  await settle();
  replacement.cancelBusy();
  const next = replacement.login();
  await settle();
  canceled.reject(new Error('canceled opening refusal'));
  await previous;
  assert.equal(replacement.busy, true);
  assert.equal(replacement.loginError, false);
  current.resolve();
  await next;
  replacement.applyExternal(signedOut);
});

test('the actual Desktop page disables busy sign-in and exposes a retryable opening error', async () => {
  const { auth } = await account(() => Promise.reject(new Error('simulated opening refusal')));
  auth.busy = true;
  const busy = await page(auth);
  assert.match(busy, /<button\b[^>]*\bdisabled\b[^>]*>/);
  assert.match(busy, /aria-busy="true"/);
  assert.match(busy, /login\.connecting/);
  auth.cancelBusy();
  await auth.login();
  const failed = await page(auth);
  assert.match(failed, /role="alert"/);
  assert.match(failed, /login\.openFailed/);
  assert.match(failed, /common\.retry/);
  assert.doesNotMatch(failed.match(/<button\b[^>]*>/)?.[0] ?? '', /\bdisabled\b/);
});

test('Android awaits listener readiness, surfaces loginError + retry on failure, and deduplicates verified sessions', async () => {
  const opening = deferred();
  const listenerInit = deferred();
  const events = [];
  let libraryLoads = 0;
  const { auth } = await account(
    (name) => {
      events.push(`invoke:${name}`);
      return opening.promise;
    },
    true,
    {
      '#lib/mobile/webAudioEngine.ts': {
        initWebAudioEngine: () => {
          events.push('initWebAudioEngine');
          return listenerInit.promise;
        },
        refreshAndroidAuthCookies: async () => null
      },
      '#lib/shared/library.svelte.ts': {
        library: {
          clear() {},
          async load() {
            libraryLoads++;
          }
        }
      }
    }
  );
  const pending = auth.login();
  await settle();
  assert.deepEqual(events, ['initWebAudioEngine'], 'auth.login must await Android listener readiness before auth_login');
  listenerInit.resolve();
  await settle();
  assert.deepEqual(events, ['initWebAudioEngine', 'invoke:auth_login']);

  const busy = await page(auth, true);
  assert.match(busy, /<button\b[^>]*\bdisabled\b[^>]*>/);
  assert.match(busy, /aria-busy="true"/);

  opening.reject(new Error('simulated Android sign-in failure'));
  await pending;
  assert.equal(auth.busy, false);
  assert.equal(auth.loginError, true);

  const failed = await page(auth, true);
  assert.match(failed, /role="alert"/);
  assert.match(failed, /login\.mobileFailed/);
  assert.match(failed, /common\.retry/);

  // failAndroidLogin also surfaces the retry UI, while cancelBusy returns cleanly to idle
  auth.cancelBusy();
  assert.equal(auth.loginError, false);
  const idle = await page(auth, true);
  assert.match(idle, /login\.googleSignIn/);
  assert.doesNotMatch(idle, /role="alert"/);

  auth.failAndroidLogin('mobile_auth_unverified');
  assert.equal(auth.busy, false);
  assert.equal(auth.loginError, true);

  // Deduplication: applying the exact same already-settled session must not reload library twice
  auth.applyExternal(signedIn);
  assert.equal(auth.allowed, true);
  assert.equal(auth.loginError, false);
  assert.equal(libraryLoads, 1);
  auth.applyExternal(signedIn);
  assert.equal(libraryLoads, 1);
});

test('completing or cancelling switchAccount clears its safety timeout so a replacement switch is not disrupted', async () => {
  const timers = new Map();
  let nextTimerId = 1;
  const filename = new URL('shared/auth.svelte.ts', root);
  const source = await readFile(filename, 'utf8');
  const plain = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
  const code = compileModule(plain, { filename: filename.pathname, generate: 'client' }).js.code;
  const context = vm.createContext({
    console,
    setTimeout(fn) { const id = nextTimerId++; timers.set(id, fn); return id; },
    clearTimeout(id) { timers.delete(id); }
  });
  const deps = new Map();
  const mocks = {
    '#lib/shared/api.ts': { api: { clearCache() {}, invalidate() {} } },
    '#lib/shared/library.svelte.ts': { library: { clear() {}, async load() {} } },
    '#lib/shared/settings.ts': { hasTauri: true, inPreview: false, inTauri: true, isAndroid: false },
    '@tauri-apps/api/core': { invoke: async () => {} }
  };
  const dep = async (name) => {
    if (deps.has(name)) return deps.get(name);
    const values = mocks[name] ?? (name.startsWith('svelte/') ? await import(name) : null);
    assert.ok(values, name);
    const mod = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [k, v] of Object.entries(values)) this.setExport(k, v);
    }, { context, identifier: name });
    deps.set(name, mod);
    await mod.link(() => { throw new Error('unexpected'); });
    await mod.evaluate();
    return mod;
  };
  const mod = new vm.SourceTextModule(code, { context, importModuleDynamically: dep });
  await mod.link(dep);
  await mod.evaluate();
  const { auth } = mod.namespace;

  await auth.switchAccount();
  assert.equal(auth.switching, true);
  assert.equal(timers.size, 1);
  auth.applyExternal(signedIn);
  assert.equal(auth.switching, false);
  assert.equal(timers.size, 0, 'completed switchAccount must clear its safety timer');

  await auth.switchAccount();
  assert.equal(auth.switching, true);
  assert.equal(timers.size, 1);
  const [secondTimer] = timers.values();
  secondTimer();
  assert.equal(auth.switching, false);
  assert.equal(auth.busy, false);
});
