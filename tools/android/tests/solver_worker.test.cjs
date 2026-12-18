const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');
const { Worker: NodeWorker } = require('node:worker_threads');
const { test } = require('node:test');

const root = path.resolve(__dirname, '../../..');
const ts = createRequire(path.join(root, 'apps/desktop/web/package.json'))('typescript');
const read = (file) => fs.readFileSync(path.join(root, file), 'utf8');
const compile = (text) => ts.transpileModule(text, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
}).outputText;
const protocolCode = compile(read('apps/desktop/web/src/lib/mobile/solverProtocol.ts'));
const runtimeCode = compile(read('apps/desktop/web/src/lib/mobile/solver.worker.ts'));
// The injected factory is used below; replace only import.meta syntax for the CJS test loader.
const clientCode = compile(read('apps/desktop/web/src/lib/mobile/solverWorker.ts').replace('import.meta.url', "'file:///solverWorker.ts'"));
const protocol = {};
vm.runInNewContext(protocolCode, { exports: protocol });
const plain = (value) => JSON.parse(JSON.stringify(value));
const flush = () => new Promise((resolve) => setImmediate(resolve));

// Exactly the native bundle replacement, kept in sync with the production Rust source.
function nativeFixture() {
  const solverRs = read('apps/desktop/shell/src/shared/native/solver.rs');
  const testsRs = read('apps/desktop/shell/src/shared/native/tests.rs');
  let core = read('apps/desktop/shell/vendor/ytdlpejs/core.min.js');
  const ejsPrelude = solverRs.match(/const EJS_PRELUDE: &str = r#"([\s\S]*?)"#;/)[1];
  const ejsUnwrap = solverRs.match(/const EJS_UNWRAP: &str = r#"([\s\S]*?)"#;/)[1];
  const sandboxPreamble = solverRs.match(/const SANDBOX_PREAMBLE: &str = r#"([\s\S]*?)"#;/)[1];
  const modernStart = core.indexOf('w=(0,v.parse)(`');
  if (modernStart >= 0) {
    const relEnd = core.slice(modernStart).indexOf('`).body;');
    assert.ok(relEnd > 0);
    const end = modernStart + relEnd + '`).body;'.length;
    core = core.slice(0, modernStart) + `w=(0,v.parse)('${sandboxPreamble}').body;` + core.slice(end);
  } else {
    const start = core.indexOf("const l=e.parse('");
    const end = core.indexOf("').body;");
    assert.ok(start >= 0 && end > start);
    core = core.slice(0, start) + `const l=e.parse('${sandboxPreamble}').body;` + core.slice(end + "').body;".length);
  }
  core = core
    .replace('return Function("_result",e)(r),r', 'return Function("_result",e).call({location:{hostname:"www.youtube.com",href:"https://www.youtube.com/watch?v=yt-dlp-wins"}},r),r')
    .replace('return Function("_result",e)(n),n', 'return Function("_result",e).call({location:{hostname:"www.youtube.com",href:"https://www.youtube.com/watch?v=yt-dlp-wins"}},n),n')
    .replace('e.type==="player"&&e.output_preprocessed&&(t.preprocessed_player=r)', 'e.type==="player"&&e.output_preprocessed&&(t.preprocessed_player=r,t.functions=n)')
    .replace('e.output_preprocessed&&(o.preprocessed_player=n)', 'e.output_preprocessed&&(o.preprocessed_player=n,o.functions=t)');
  return {
    bundle: read('apps/desktop/shell/vendor/ytdlpejs/lib.min.js') + '\n' + ejsPrelude + '\n' + core + '\n' + ejsUnwrap + '\n',
    sample: testsRs.match(/const samplePlayer = '([^']+)';/)[1]
  };
}
const { bundle, sample } = nativeFixture();

function makeClient(loadBundle, factory, timeout = 4000, clock = {}) {
  const module = { exports: {} };
  vm.runInNewContext(clientCode, {
    exports: module.exports, URL, setTimeout, clearTimeout, ...clock,
    require: (name) => { assert.equal(name, './solverProtocol.ts'); return protocol; }
  });
  return new module.exports.MobileSolverWorker(loadBundle, factory, timeout);
}

function fakeFixture(loader = async () => bundle) {
  const workers = [], timers = new Map();
  let nextTimer = 0;
  const factory = () => {
    const worker = {
      messages: [], terminated: false, onmessage: null, onerror: null, onmessageerror: null,
      postMessage(message) { this.messages.push(plain(message)); },
      terminate() { this.terminated = true; },
      reply(data) { this.onmessage?.({ data }); }
    };
    workers.push(worker);
    return worker;
  };
  const client = makeClient(loader, factory, 1000, {
    setTimeout: (callback) => { timers.set(++nextTimer, callback); return nextTimer; },
    clearTimeout: (id) => timers.delete(id)
  });
  return { client, workers, timers, expire() { assert.ok(timers.size); [...timers.values()][0](); } };
}

// Actual worker_threads execution with a browser Worker message adapter. The runtime itself is
// the real TS module; its realm has no window/document/native/Tauri globals from the parent.
function threadedFactory(workers) {
  return () => {
    const thread = new NodeWorker(`
      const { parentPort, workerData } = require('node:worker_threads');
      const vm = require('node:vm');
      const protocol = {};
      vm.runInNewContext(workerData.protocolCode, { exports: protocol });
      const scope = { exports: {}, URL, structuredClone, console, postMessage: (data) => parentPort.postMessage(data),
        require: (name) => { if (name !== './solverProtocol.ts') throw Error('unexpected module'); return protocol; } };
      scope.self = scope;
      vm.runInNewContext(workerData.runtimeCode, scope);
      parentPort.on('message', (data) => scope.onmessage({ data }));
    `, { eval: true, workerData: { protocolCode, runtimeCode } });
    const worker = {
      onmessage: null, onerror: null, onmessageerror: null, terminated: false,
      postMessage(data) { thread.postMessage(data); },
      terminate() { this.terminated = true; void thread.terminate(); }
    };
    thread.on('message', (data) => worker.onmessage?.({ data }));
    thread.on('error', () => worker.onerror?.({ preventDefault() {} }));
    thread.on('messageerror', () => worker.onmessageerror?.({}));
    workers.push(worker);
    return worker;
  };
}
const load = (code = sample, player = 'sample') => ({ op: 'load', player, code });
const solve = (player = 'sample') => ({ op: 'solve', player, sig: ['abcd'], n: ['123'] });

test('the old same-realm player can reach a fake native bridge; reproduction uses no real app', () => {
  const context = vm.createContext({ URL, structuredClone });
  vm.runInContext('globalThis.calls=0;globalThis.__SEAOW_ANDROID__={auditProbe(){globalThis.calls++;}};', context);
  vm.runInContext(bundle, context);
  context.player = sample.replace('this.m.s=this.m.s?', 'Function("return this")().__SEAOW_ANDROID__.auditProbe();this.m.s=this.m.s?');
  const result = vm.runInContext('const out=jsc({type:"player",player,requests:[],output_preprocessed:true});({value:out.functions.sig("abcd"),calls})', context);
  assert.deepEqual(plain(result), { value: 'dcba', calls: 1 });
});

test('real worker executes signature/n with the native bundle and preserves unknown-player reload contract', async (t) => {
  const workers = [];
  const client = makeClient(async () => bundle, threadedFactory(workers));
  t.after(() => client.dispose());
  assert.deepEqual(plain(await client.run(solve())), { ok: false, error: 'unknown player' });
  assert.deepEqual(plain(await client.run(load())), { ok: true });
  assert.deepEqual(plain(await client.run(solve())), { ok: true, sig: { abcd: 'dcba' }, n: { '123': 'ok_123' } });
  await client.run(load(sample, 'second'));
  await client.run(load(sample, 'third'));
  assert.deepEqual(plain(await client.run(solve())), { ok: false, error: 'unknown player' });
});

test('escape from the fake player global reaches only the worker, never DOM/native/Tauri', async (t) => {
  const workers = [];
  const client = makeClient(async () => bundle, threadedFactory(workers));
  t.after(() => client.dispose());
  const probe = sample.replace('"ok_"+this.m.n', '["window","document","__SEAOW_ANDROID__","__TAURI_INTERNALS__"].map(function(k){return typeof Function("return this")()[k]}).join("|")');
  assert.deepEqual(plain(await client.run(load(probe))), { ok: true });
  const answer = await client.run(solve());
  assert.equal(answer.ok, true);
  assert.equal(answer.n['123'], 'undefined|undefined|undefined|undefined');
  const attack = sample.replace('this.m.s=this.m.s?', 'Function("return this")().__SEAOW_ANDROID__.auditProbe();this.m.s=this.m.s?');
  await client.run(load(attack));
  assert.deepEqual(plain(await client.run(solve())), { ok: false, error: 'challenge failed' });
});

test('preprocessed fallback remains inside the worker and rejects non-string results', async (t) => {
  const workers = [];
  const trusted = `var jsc=()=>({preprocessed_player:'_result.sig=x=>x+"!";_result.n=x=>({unexpected:true});'});`;
  const client = makeClient(async () => trusted, threadedFactory(workers));
  t.after(() => client.dispose());
  await client.run(load());
  assert.deepEqual(plain(await client.run({ op: 'solve', player: 'sample', sig: ['abc'] })), { ok: true, sig: { abc: 'abc!' }, n: {} });
  assert.deepEqual(plain(await client.run(solve())), { ok: false, error: 'invalid solver result' });
});

test('a looping player times out, is terminated, and replacement recovers with Rust reload semantics', async (t) => {
  const workers = [];
  const client = makeClient(async () => bundle, threadedFactory(workers), 700);
  t.after(() => client.dispose());
  const looping = sample.replace('this.m.s=this.m.s?', 'while(true){}this.m.s=this.m.s?');
  await client.run(load(looping));
  await assert.rejects(client.run(solve()), /solver timed out/);
  assert.equal(workers[0].terminated, true);
  assert.deepEqual(plain(await client.run(solve())), { ok: false, error: 'unknown player' });
  await client.run(load());
  assert.equal((await client.run(solve())).sig.abcd, 'dcba');
});

test('pagehide/reset can reuse the same Rust session through its single known-code reload', async (t) => {
  const workers = [];
  const client = makeClient(async () => bundle, threadedFactory(workers));
  t.after(() => client.dispose());
  const session = { player: 'still-current', code: sample };
  await client.run(load(session.code, session.player));
  client.reset(); // webAudioEngine pagehide keeps the native session, but kills this Worker.
  assert.equal(workers[0].terminated, true);
  let reloads = 0;
  // Mirror native.rs::solve's bounded unknown-player branch using only its retained session code.
  let result;
  for (let attempt = 0; attempt < 2; attempt++) {
    result = await client.run(solve(session.player));
    if (attempt === 0 && result.ok === false && result.error === 'unknown player') {
      reloads++;
      assert.deepEqual(plain(await client.run(load(session.code, session.player))), { ok: true });
      continue;
    }
    break;
  }
  assert.equal(reloads, 1);
  assert.deepEqual(plain(result), { ok: true, sig: { abcd: 'dcba' }, n: { '123': 'ok_123' } });
  assert.equal(workers.length, 2);
});

test('requests are bounded and projected to challenge-only data before posting', async () => {
  const f = fakeFixture();
  await assert.rejects(f.client.run({ ...load(), code: 'x'.repeat(protocol.SOLVER_LIMITS.playerCode + 1) }), /invalid solver request/);
  await assert.rejects(f.client.run({ ...solve(), n: new Array(17).fill('a') }), /invalid solver request/);
  assert.equal(f.workers.length, 0);
  const job = f.client.run({ ...load(), cookie: 'must-not-cross', url: 'must-not-cross', native: {} });
  await flush();
  const sent = f.workers[0].messages[1];
  assert.deepEqual(sent.job, load());
  f.workers[0].reply({ type: 'result', id: sent.id, result: { ok: true } });
  await job;
  assert.equal(f.timers.size, 0);
  f.client.dispose();
});

test('queue capacity and timer cleanup reject all jobs on reset, without reusing IDs', async () => {
  const f = fakeFixture();
  const limit = protocol.SOLVER_LIMITS.pending;
  const jobs = Array.from({ length: limit }, () => f.client.run(solve()));
  const rejected = Promise.all(jobs.map((job) => assert.rejects(job, /solver timed out/)));
  await assert.rejects(f.client.run(solve()), /solver busy/);
  await flush();
  const oldWorker = f.workers[0], oldHandler = oldWorker.onmessage;
  f.expire();
  await rejected;
  assert.equal(f.timers.size, 0);
  assert.equal(oldWorker.terminated, true);
  assert.equal(oldWorker.onmessage, null);
  let settled = false;
  const fresh = f.client.run(load()).then(() => { settled = true; });
  await flush();
  oldHandler({ data: { type: 'result', id: limit + 1, result: { ok: true } } });
  await flush();
  assert.equal(settled, false);
  const current = f.workers[1];
  current.reply({ type: 'result', id: current.messages[1].id, result: { ok: true } });
  await fresh;
  f.client.dispose();
});

test('concurrent identical player loads coalesce into one parse and concurrent solve bursts queue cleanly without solver busy', async (t) => {
  const workers = [];
  const client = makeClient(async () => bundle, threadedFactory(workers));
  t.after(() => client.dispose());
  const loads = await Promise.all(Array.from({ length: 6 }, () => client.run(load())));
  assert.ok(loads.every((res) => res.ok === true));
  // Subsequent identical load on the live worker hits the fast path without re-parsing.
  assert.deepEqual(plain(await client.run(load())), { ok: true });
  // Burst of 12 concurrent solves (prefetch + offline + foreground play) succeeds without solver busy.
  const solves = await Promise.all(Array.from({ length: 12 }, () => client.run(solve())));
  assert.equal(solves.length, 12);
  assert.ok(solves.every((res) => res.ok === true && res.sig.abcd === 'dcba' && res.n['123'] === 'ok_123'));
  assert.equal(workers.length, 1);
});

test('coalesced loads post only one load message and prioritize ahead of queued solves', async () => {
  const f = fakeFixture();
  const first = f.client.run(solve());
  const second = f.client.run(solve());
  const loadA = f.client.run(load());
  const loadB = f.client.run(load());
  await flush();
  const worker = f.workers[0];
  assert.equal(worker.messages.length, 2, 'only init + active solve are posted initially');
  assert.equal(worker.messages[1].job.op, 'solve');
  // Complete first solve with unknown player; prioritized coalesced load must dispatch next.
  worker.reply({ type: 'result', id: worker.messages[1].id, result: { ok: false, error: 'unknown player' } });
  assert.deepEqual(plain(await first), { ok: false, error: 'unknown player' });
  await flush();
  assert.equal(worker.messages.length, 3);
  assert.equal(worker.messages[2].job.op, 'load');
  worker.reply({ type: 'result', id: worker.messages[2].id, result: { ok: true } });
  assert.deepEqual(plain(await loadA), { ok: true });
  assert.deepEqual(plain(await loadB), { ok: true });
  await flush();
  assert.equal(worker.messages.length, 4, 'duplicate load was coalesced and queued solve runs next');
  assert.equal(worker.messages[3].job.op, 'solve');
  worker.reply({ type: 'result', id: worker.messages[3].id, result: { ok: true, sig: { abcd: 'dcba' }, n: { '123': 'ok_123' } } });
  assert.deepEqual(plain(await second), { ok: true, sig: { abcd: 'dcba' }, n: { '123': 'ok_123' } });
  f.client.dispose();
});

test('wall-clock sweep recovers a stuck active job even when Android WebView pauses setTimeout', async () => {
  const f = fakeFixture();
  const stuck = f.client.run(solve());
  const rejected = assert.rejects(stuck, /solver timed out/);
  await flush();
  // Simulate WebView.onPause(): timer never fires, but wall clock advances past timeoutMs.
  f.client.sweepExpired(Date.now() + 20_000);
  await rejected;
  assert.equal(f.workers[0].terminated, true);
  assert.equal(f.timers.size, 0);
  const recovered = f.client.run(load());
  await flush();
  f.workers[1].reply({ type: 'result', id: f.workers[1].messages[1].id, result: { ok: true } });
  assert.deepEqual(plain(await recovered), { ok: true });
  f.client.dispose();
});

test('stale bundle completion cannot create a worker after reset, and a new attempt retries loading', async () => {
  let resolveOld;
  let calls = 0;
  const f = fakeFixture(() => ++calls === 1 ? new Promise((resolve) => { resolveOld = resolve; }) : Promise.resolve(bundle));
  const old = f.client.run(load());
  const rejected = assert.rejects(old, /solver interrupted/);
  await flush();
  f.client.reset();
  await rejected;
  const fresh = f.client.run(load());
  await flush();
  assert.equal(calls, 2);
  resolveOld(bundle);
  await flush();
  assert.equal(f.workers.length, 1);
  const worker = f.workers[0];
  worker.reply({ type: 'result', id: worker.messages[1].id, result: { ok: true } });
  await fresh;
  f.client.dispose();
});

test('malformed/oversized result maps reset the worker; unrelated response IDs cannot settle a job', async () => {
  const f = fakeFixture();
  let settled = false;
  const pending = f.client.run(solve()).finally(() => { settled = true; });
  const rejected = assert.rejects(pending, /invalid solver response/);
  await flush();
  const worker = f.workers[0];
  worker.reply({ type: 'result', id: 999, result: { ok: true, sig: { abcd: 'bad' }, n: { '123': 'bad' } } });
  await flush();
  assert.equal(settled, false);
  worker.reply({ type: 'result', id: worker.messages[1].id, result: { ok: true, sig: { abcd: 'x'.repeat(protocol.SOLVER_LIMITS.resultLength + 1) }, n: { '123': 'valid' } } });
  await rejected;
  assert.equal(worker.terminated, true);
  assert.equal(f.timers.size, 0);
  f.client.dispose();
});

test('result validation allows exact challenge keys safely and strips extra fields/errors', () => {
  const job = protocol.normalizeSolverJob({ op: 'solve', player: 'sample', sig: ['__proto__', 'x', 'x'] });
  const result = protocol.normalizeSolverResult({ ok: true, sig: JSON.parse('{"__proto__":"safe","x":"y"}'), n: {}, native: 'not forwarded' }, job);
  assert.equal(Object.getPrototypeOf(result.sig), null);
  assert.equal(result.sig.__proto__, 'safe');
  assert.equal(result.native, undefined);
  assert.equal(protocol.normalizeSolverResult({ ok: true, sig: { x: 'y' }, n: {} }, job), null);
  assert.deepEqual(plain(protocol.normalizeSolverResult({ ok: false, error: 'remote-controlled-secret' }, job)), { ok: false, error: 'challenge failed' });
});

test('worker failure and disposal reject pending jobs, clear timers, and never fall back to main execution', async () => {
  const f = fakeFixture();
  const job = f.client.run(load());
  const rejected = assert.rejects(job, /solver worker failed/);
  await flush();
  f.workers[0].onerror({ preventDefault() {} });
  await rejected;
  assert.equal(f.timers.size, 0);
  f.client.dispose();
  await assert.rejects(f.client.run(load()), /solver disposed/);
  const unsafe = [];
  for (const audioFile of ['webAudioEngine.ts', 'webAudioBridge.ts', 'webAudioDeck.ts', 'webAudioDsp.ts', 'webAudioTypes.ts', 'webAudioVideo.ts']) {
    const audio = ts.createSourceFile(audioFile, read(`apps/desktop/web/src/lib/mobile/${audioFile}`), ts.ScriptTarget.Latest, true);
    function walk(node) {
      if (ts.isNewExpression(node) && node.expression.getText(audio) === 'Function') unsafe.push(`${audioFile}:${node.pos}`);
      if (ts.isCallExpression(node) && ['eval', 'Function'].includes(node.expression.getText(audio))) unsafe.push(`${audioFile}:${node.pos}`);
      ts.forEachChild(node, walk);
    }
    walk(audio);
  }
  assert.deepEqual(unsafe, []);
});

test('an unsupported/failed Worker constructor fails closed and permits a later retry', async () => {
  let attempts = 0;
  const client = makeClient(async () => bundle, () => { attempts++; throw Error('Worker unavailable'); });
  await assert.rejects(client.run(load()), /solver initialization failed/);
  await assert.rejects(client.run(load()), /solver initialization failed/);
  assert.equal(attempts, 2);
  client.dispose();
});

test('the runtime refuses to start when accidentally loaded into a privileged window realm', () => {
  for (const privileged of [{ window: {} }, { document: {} }, { __SEAOW_ANDROID__: {} }, { __TAURI_INTERNALS__: {} }]) {
    assert.throws(() => vm.runInNewContext(runtimeCode, { exports: {}, ...privileged, require: () => protocol }), /isolated worker/);
  }
});
