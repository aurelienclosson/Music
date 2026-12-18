// Exercise actual queue actions and lyrics effects with controlled services, without media/network access.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';
import { effect_root, flush, proxy } from 'svelte/internal/client';

const root = new URL('../src/lib/components/shared/', import.meta.url);
const queueSource = await readFile(new URL('tracks/QueueList.svelte', root), 'utf8');
const queueAction = ts.transpileModule(queueSource.match(/(?:async )?function removeItem[\s\S]*?(?=\n<\/script>)/)[0], { compilerOptions: { target: ts.ScriptTarget.ESNext } }).outputText;
const track = (id, title = id) => ({ id, title });
const pointer = () => ({ stopPropagation() {} });

function queue(tracks) {
  const timers = [];
  const player = { queue: tracks, remove(index) { this.queue.splice(index, 1); } };
  const context = vm.createContext({ player, list: undefined, isAndroid: false, removingKeys: new Set(), toast: { show() {} }, t: (key) => key, setTimeout: (callback) => timers.push(callback) });
  vm.runInContext(queueAction, context);
  return { player, remove: (index) => context.removeItem(pointer(), index, `row-${index}`), settle: () => timers.splice(0).forEach((callback) => callback()) };
}

function focusedQueue(tracks) {
  const document = { body: { name: 'body' }, activeElement: null };
  const ticks = [];
  const ids = new WeakMap();
  let uid = 0;
  let rows = new Map();
  const list = {
    name: 'queue', isConnected: true,
    contains: (node) => [...rows.values()].some((row) => row.play === node || row.remove === node),
    querySelector: (selector) => rows.get(Number(selector.match(/data-queue-row="(-?\d+)"/)?.[1]))?.play ?? null,
    focus() { document.activeElement = this; }
  };
  const player = {
    queue: tracks, index: 0, queueVersion: 0,
    remove(index) { this.queue = this.queue.filter((_track, i) => i !== index); this.queueVersion++; }
  };
  function render() {
    const prior = new Map([...rows.values()].map((row) => [row.key, row]));
    const next = new Map();
    const occurrences = new Map();
    player.queue.forEach((item, index) => {
      if (!ids.has(item)) ids.set(item, ++uid);
      const id = ids.get(item);
      const occurrence = occurrences.get(id) ?? 0;
      const key = index === player.index ? `current_${id}` : `${id}_${occurrence}`;
      if (index !== player.index) occurrences.set(id, occurrence + 1);
      const row = prior.get(key) ?? { key, play: { name: `play ${item.title}` }, remove: { name: `remove ${item.title}` } };
      for (const button of [row.play, row.remove]) {
        button.isConnected = true;
        button.rowIndex = index;
        button.focus = () => { document.activeElement = button; };
      }
      next.set(index, row);
      prior.delete(key);
    });
    for (const row of prior.values()) {
      row.play.isConnected = row.remove.isConnected = false;
      if (document.activeElement === row.play || document.activeElement === row.remove) document.activeElement = document.body;
    }
    rows = next;
  }
  render();
  const context = vm.createContext({ player, list, document, isAndroid: false, toast: { show() {} }, t: (key) => key, tick: () => new Promise((resolve) => ticks.push(resolve)) });
  vm.runInContext(queueAction, context);
  return {
    player, list, document, rows: () => rows,
    remove(index) {
      const source = rows.get(index).remove;
      source.focus();
      return context.removeItem({ currentTarget: source, stopPropagation() {} }, index);
    },
    async flush() { render(); ticks.splice(0).forEach((resolve) => resolve()); await Promise.resolve(); }
  };
}

test('removing the focused upcoming row continues on the next row', async () => {
  const control = focusedQueue([track('current'), track('a'), track('b')]);
  const removed = control.remove(1);
  await control.flush();
  await removed;
  assert.equal(control.document.activeElement.name, 'play b');
});

test('removing the final upcoming row returns focus to the current track', async () => {
  const control = focusedQueue([track('current'), track('last')]);
  const removed = control.remove(1);
  await control.flush();
  await removed;
  assert.equal(control.document.activeElement.name, 'play current');
});

test('removing the only remaining row focuses the empty queue container', async () => {
  const control = focusedQueue([track('only')]);
  const removed = control.remove(0);
  await control.flush();
  await removed;
  assert.equal(control.document.activeElement, control.list);
});

test('removing the final upcoming row falls back to the previous upcoming row', async () => {
  const control = focusedQueue([track('current'), track('a'), track('last')]);
  const removed = control.remove(2);
  await control.flush();
  await removed;
  assert.equal(control.document.activeElement.name, 'play a');
});

test('a focus deliberately moved before rendering is not stolen back', async () => {
  const control = focusedQueue([track('current'), track('a'), track('b')]);
  const removed = control.remove(1);
  const chosen = control.rows().get(0).play;
  chosen.focus();
  await control.flush();
  await removed;
  assert.equal(control.document.activeElement, chosen);
});

test('a queue replacement before rendering receives no stale focus restoration', async () => {
  const control = focusedQueue([track('current'), track('a'), track('b')]);
  const removed = control.remove(1);
  control.player.queue = [track('new current'), track('new next')];
  control.player.queueVersion++;
  await control.flush();
  await removed;
  assert.equal(control.document.activeElement, control.document.body);
  assert.deepEqual(control.player.queue.map((item) => item.id), ['new current', 'new next']);
});

test('a reorder or track change before rendering cancels pending focus restoration', async () => {
  for (const change of [
    (player) => { player.queue.reverse(); player.queueVersion++; },
    (player) => { player.index = 1; }
  ]) {
    const control = focusedQueue([track('current'), track('a'), track('b')]);
    const removed = control.remove(1);
    change(control.player);
    await control.flush();
    await removed;
    assert.equal(control.document.activeElement, control.document.body);
  }
});

test('unmounting the queue cancels pending focus restoration', async () => {
  const control = focusedQueue([track('current'), track('a'), track('b')]);
  const removed = control.remove(1);
  control.list.isConnected = false;
  await control.flush();
  await removed;
  assert.equal(control.document.activeElement, control.document.body);
});

test('duplicate occurrences retain coherent focus when the same keyed button survives', async () => {
  const repeated = track('same');
  const control = focusedQueue([track('current'), repeated, repeated, track('last')]);
  const removed = control.remove(1);
  const source = control.document.activeElement;
  await control.flush();
  await removed;
  assert.equal(control.document.activeElement, source);
  assert.equal(control.document.activeElement.rowIndex, 1);
  assert.deepEqual(control.player.queue.map((item) => item.id), ['current', 'same', 'last']);
});

test('rapidly removing two upcoming rows removes the intended tracks', () => {
  const a = track('a'); const b = track('b'); const c = track('c');
  const control = queue([track('current'), a, b, c]);
  control.remove(control.player.queue.indexOf(a));
  control.remove(control.player.queue.indexOf(b));
  control.settle();
  assert.deepEqual(control.player.queue.map((item) => item.id), ['current', 'c']);
});

test('removal affects one duplicate occurrence while retaining the other occurrence', () => {
  const repeated = track('same');
  const control = queue([track('current'), repeated, repeated, track('last')]);
  control.remove(1);
  assert.deepEqual(control.player.queue.map((item) => item.id), ['current', 'same', 'last']);
  control.remove(1);
  control.settle();
  assert.deepEqual(control.player.queue.map((item) => item.id), ['current', 'last']);
});

test('a queue replacement or reorder after removal receives no stale delayed action', () => {
  const control = queue([track('current'), track('a'), track('b')]);
  control.remove(1);
  const replacement = [track('new-current'), track('new-next'), track('new-last')];
  control.player.queue = replacement;
  control.settle();
  assert.deepEqual(control.player.queue.map((item) => item.id), ['new-current', 'new-next', 'new-last']);
  control.remove(1);
  control.player.queue.reverse();
  control.settle();
  assert.deepEqual(control.player.queue.map((item) => item.id), ['new-last', 'new-current']);
});

const deferred = () => {
  let resolve, reject;
  const promise = new Promise((ok, fail) => { resolve = ok; reject = fail; });
  return { promise, resolve, reject };
};
const settle = async () => { await new Promise(setImmediate); flush(); };
const lyrics = (text) => ({ lines: [{ text, startMs: 0 }], synced: true, source: null });

async function lyricsControl(fetcher) {
  const markup = await readFile(new URL('player/LyricsView.svelte', root), 'utf8');
  const source = [...markup.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/g)].map((item) => item[1]).join('\n').replace(/\$props\(\)/g, '({ large: false })')
    + '\n export { retryLyrics }; export function state() { return { data, loading, failed, id }; }';
  const code = compileModule(ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText, { filename: 'LyricsView.svelte.ts', generate: 'client' }).js.code;
  const player = proxy({ current: track('a'), elapsed: 0, playing: false, loading: false, buffering: false });
  const invalidated = [];
  const cleanup = [];
  const context = vm.createContext({ console, AbortController, DOMException, setTimeout, clearTimeout });
  const module = new vm.SourceTextModule(code, { context });
  await module.link(async (name) => {
    const values = name === 'svelte' ? { onDestroy: (callback) => cleanup.push(callback) }
      : name.startsWith('svelte/') ? await import(name)
      : name.endsWith('api.ts') ? { api: { lyrics: fetcher, invalidate: (key) => invalidated.push(key) }, isAbort: (error) => error?.name === 'AbortError' }
      : name.endsWith('auth.svelte.ts') ? { auth: { epoch: 0 } }
      : name.endsWith('player.svelte.ts') ? { player }
      : name.endsWith('settings.ts') ? { isAndroid: false }
      : name.endsWith('i18n.svelte.ts') ? { t: (key) => key } : null;
    assert.ok(values, name);
    return new vm.SyntheticModule(Object.keys(values), function () { for (const [key, value] of Object.entries(values)) this.setExport(key, value); }, { context });
  });
  let evaluated;
  const stop = effect_root(() => { evaluated = module.evaluate(); });
  await evaluated;
  flush();
  await settle();
  return { ...module.namespace, player, invalidated, destroy: () => { cleanup.forEach((callback) => callback()); stop(); } };
}

test('Desktop lyrics expose an initial failure then recover through the real retry action', async () => {
  let requests = 0;
  const control = await lyricsControl(async () => { if (++requests === 1) throw new Error('offline'); return lyrics('Recovered'); });
  assert.equal(control.state().failed, true);
  assert.equal(control.state().loading, false);
  assert.equal(control.state().data, null);
  control.retryLyrics();
  flush();
  await settle();
  assert.equal(requests, 2);
  assert.deepEqual(control.invalidated, ['lyrics:a']);
  assert.equal(control.state().failed, false);
  assert.equal(control.state().data.lines[0].text, 'Recovered');
  control.destroy();
});

test('Desktop lyrics keep valid content while a retry loads and fails', async () => {
  const wait = deferred();
  let requests = 0;
  const control = await lyricsControl(async () => ++requests === 1 ? lyrics('Keep this verse') : wait.promise);
  control.retryLyrics();
  flush();
  assert.equal(control.state().loading, true);
  assert.equal(control.state().data.lines[0].text, 'Keep this verse');
  wait.reject(new Error('offline'));
  await settle();
  assert.equal(control.state().failed, true);
  assert.equal(control.state().data.lines[0].text, 'Keep this verse');
  control.destroy();
});

test('a late lyrics response cannot replace another track or its error state', async () => {
  const old = deferred();
  const control = await lyricsControl((id) => id === 'a' ? old.promise : Promise.resolve(lyrics('Track B')));
  control.player.current = track('b');
  flush();
  await settle();
  old.resolve(lyrics('Stale A'));
  await settle();
  assert.equal(control.state().id, 'b');
  assert.equal(control.state().data.lines[0].text, 'Track B');
  assert.equal(control.state().failed, false);
  control.destroy();
});
