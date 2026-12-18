import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import ts from 'typescript';

const source = await readFile(new URL('../src/lib/desktop/sidebarResize.ts', import.meta.url), 'utf8');
const compiled = ts.transpileModule(source, { compilerOptions: {
  target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext
} }).outputText;
const { createSidebarResize } = await import(`data:text/javascript;base64,${Buffer.from(compiled).toString('base64')}`);

function harness() {
  const frames = new Map();
  const previews = [];
  const committed = [];
  let next = 0;
  let width = 340;
  const resize = createSidebarResize({
    preview: value => { width = value; previews.push(value); },
    commit: () => committed.push(width),
    requestFrame: callback => { const id = next++; frames.set(id, callback); return id; },
    cancelFrame: id => frames.delete(id)
  });
  return { resize, frames, previews, committed, tick() {
    const pending = [...frames.values()];
    frames.clear();
    pending.forEach(callback => callback(0));
  } };
}

test('pointer samples coalesce into the most recent width per frame, including RAF id zero', () => {
  const h = harness();
  h.resize.start();
  h.resize.move(350); h.resize.move(380); h.resize.move(420);
  assert.equal(h.frames.size, 1);
  assert.deepEqual(h.previews, []);
  h.tick();
  assert.deepEqual(h.previews, [420]);
  assert.deepEqual(h.committed, []);
  h.resize.move(440); h.tick();
  assert.deepEqual(h.previews, [420, 440]);
});

test('pointer up flushes its final position before persisting once and cancels the queued frame', () => {
  const h = harness();
  h.resize.start();
  h.resize.move(380);
  h.resize.finish(400);
  assert.deepEqual(h.previews, [400]);
  assert.deepEqual(h.committed, [400]);
  assert.equal(h.frames.size, 0);
  h.tick(); h.resize.finish(450); h.resize.move(460);
  assert.deepEqual(h.previews, [400]);
  assert.deepEqual(h.committed, [400]);
});

test('cancel or lost capture keeps the last pending sample without jumping to an event coordinate', () => {
  const h = harness();
  h.resize.start();
  h.resize.move(300); h.tick();
  h.resize.move(280);
  h.resize.finish();
  assert.deepEqual(h.previews, [300, 280]);
  assert.deepEqual(h.committed, [280]);
  h.tick();
  assert.equal(h.frames.size, 0);
});

test('destroy cancels pending work without updating or persisting an unmounted panel', () => {
  const h = harness();
  h.resize.start(); h.resize.move(390);
  h.resize.dispose(); h.tick(); h.resize.finish(410); h.resize.move(430);
  assert.equal(h.frames.size, 0);
  assert.deepEqual(h.previews, []);
  assert.deepEqual(h.committed, []);
});

test('inactive and non-finite samples are ignored while a valid pending width survives an invalid finish', () => {
  const h = harness();
  h.resize.move(440); h.resize.finish(450);
  h.resize.start();
  h.resize.move(NaN); h.resize.move(Infinity);
  assert.equal(h.frames.size, 0);
  h.resize.move(360); h.resize.finish(NaN);
  assert.deepEqual(h.previews, [360]);
  assert.deepEqual(h.committed, [360]);
});

test('a fresh drag discards samples from the previous gesture', () => {
  const h = harness();
  h.resize.start(); h.resize.move(480);
  h.resize.start(); h.tick();
  assert.deepEqual(h.previews, []);
  h.resize.move(260); h.resize.finish();
  assert.deepEqual(h.previews, [260]);
  assert.deepEqual(h.committed, [260]);
});
