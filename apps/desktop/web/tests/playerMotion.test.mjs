import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import vm from 'node:vm';
import { cubicOut } from 'svelte/easing';
import { fly } from 'svelte/transition';
import ts from 'typescript';

// Exercise the real transition, including Svelte's opacity/transform interpolation.
const source = await readFile(new URL('../src/lib/desktop/playerMotion.ts', import.meta.url), 'utf8');
const code = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
const node = { computedStyle: { transform: 'matrix(1, 0, 0, 1, 0, 0)', opacity: '0.8' } };

async function harness({ reducedMotion = false, mediaAvailable = true } = {}) {
  let reads = 0;
  const context = vm.createContext(mediaAvailable ? { matchMedia: query => {
    assert.equal(query, '(prefers-reduced-motion: reduce)');
    return { matches: reducedMotion };
  } } : {});
  const boundaries = {
    'svelte/easing': { cubicOut },
    'svelte/transition': { fly: (...args) => {
      const previous = globalThis.getComputedStyle;
      globalThis.getComputedStyle = element => { reads++; return element.computedStyle; };
      try { return fly(...args); }
      finally {
        if (previous) globalThis.getComputedStyle = previous;
        else delete globalThis.getComputedStyle;
      }
    } }
  };
  const module = new vm.SourceTextModule(code, { context });
  await module.link(async name => {
    const values = boundaries[name];
    if (!values) throw new Error(`Unexpected dependency ${name}`);
    return new vm.SyntheticModule(Object.keys(values), function () {
      for (const [key, value] of Object.entries(values)) this.setExport(key, value);
    }, { context });
  });
  await module.evaluate();
  return { reveal: options => module.namespace.playerReveal(node, options), reads: () => reads };
}

function frame(transition, progress) {
  const css = transition.css(progress, 1 - progress);
  return {
    opacity: Number(css.match(/opacity:\s*([\d.]+)/)[1]),
    y: Number(css.match(/translate\(0px,\s*([\d.]+)px\)/)[1]),
    css
  };
}

test('expanded desktop surface moves a short distance and preserves existing visual styles', async () => {
  const h = await harness();
  const motion = h.reveal({ mobile: false, surface: 'expanded' });
  assert.equal(motion.duration, 180);
  assert.equal(motion.delay, 0, 'opening and closing do not delay interaction');
  assert.equal(h.reads(), 1, 'one computed-style read per transition, never per frame');
  assert.equal(frame(motion, 0).y, 12);
  assert.equal(frame(motion, 0).opacity, 0);
  assert.equal(frame(motion, 1).y, 0);
  assert.equal(frame(motion, 1).opacity, 0.8);
  assert.match(frame(motion, 0.5).css, /matrix\(1, 0, 0, 1, 0, 0\)/);
  assert.doesNotMatch(frame(motion, 0.5).css, /\b(width|height|margin|padding|top|left):/, 'frames animate composited properties only');
});

test('lyrics reveal is shorter and settles without overshoot', async () => {
  const h = await harness();
  const motion = h.reveal({ mobile: false, surface: 'lyrics' });
  assert.equal(motion.duration, 140);
  assert.equal(frame(motion, 0).y, 6);
  const progress = [0, 0.2, 0.4, 0.6, 0.8, 1].map(value => motion.easing(value));
  assert.deepEqual([...progress].sort((a, b) => a - b), progress);
  assert.ok(progress.every(value => value >= 0 && value <= 1));
  const frames = progress.map(value => frame(motion, value));
  assert.ok(frames.slice(1).every((value, index) => value.y <= frames[index].y && value.opacity >= frames[index].opacity));
  assert.equal(frames.at(-1).y, 0);
  assert.equal(frames.at(-1).opacity, 0.8);
});

test('reduced motion disables desktop animation without style measurements', async () => {
  const h = await harness({ reducedMotion: true });
  for (const surface of ['expanded', 'lyrics']) {
    const motion = h.reveal({ mobile: false, surface });
    assert.equal(motion.duration, 0);
    assert.equal(motion.css, undefined);
  }
  assert.equal(h.reads(), 0);
});

test('mobile keeps its sheet transition and lyrics remain immediate; missing media-query API is safe', async () => {
  const h = await harness({ mediaAvailable: false });
  const sheet = h.reveal({ mobile: true, surface: 'expanded' });
  assert.equal(sheet.duration, 350);
  assert.equal(frame(sheet, 0).y, 40);
  assert.equal(h.reveal({ mobile: true, surface: 'lyrics' }).duration, 0);
  assert.equal(h.reveal({ mobile: false, surface: 'expanded' }).duration, 180);
});
