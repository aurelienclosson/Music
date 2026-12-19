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

test('PixelWaveProgress glides monotonically across 120 Hz frames without resetting its anchor every frame', async () => {
  const waveSrc = await readFile(new URL('../mobile/ui/PixelWaveProgress.svelte', root), 'utf8');
  const script = waveSrc
    .match(/<script[^>]*>([\s\S]*?)<\/script>/)[1]
    .replace(/\$props\(\)/g, 'testProps')
    .replace(/\$props\.id\(\)/g, '"clip-test"');
  const plain = ts.transpileModule(
    script + '\nexport function readCurrent() { return current; }',
    { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }
  ).outputText;
  const code = compileModule(plain, { filename: 'PixelWaveProgress.svelte.ts', generate: 'client' }).js.code;

  let perfMs = 1000;
  const rafQueue = [];
  const propsState = proxy({ value: 11, max: 151, playing: true });
  const context = vm.createContext({
    console,
    testProps: propsState,
    performance: { now: () => perfMs },
    requestAnimationFrame: (cb) => { rafQueue.push(cb); return rafQueue.length; },
    cancelAnimationFrame: () => {}
  });
  const mod = new vm.SourceTextModule(code, { context });
  await mod.link(async (spec) => {
    const exportsMap =
      spec === 'svelte'
        ? { onDestroy: () => {}, untrack: (fn) => fn() }
        : spec.startsWith('svelte/')
          ? await import(spec)
          : spec === '#lib/shared/mock.ts'
            ? { fmt: (n) => `${Math.floor(n)}` }
            : null;
    assert.ok(exportsMap, `Unexpected import: ${spec}`);
    return new vm.SyntheticModule(Object.keys(exportsMap), function () {
      for (const [k, v] of Object.entries(exportsMap)) this.setExport(k, v);
    }, { context });
  });

  let evaluated;
  const stop = effect_root(() => { evaluated = mod.evaluate(); });
  await evaluated;
  flush();

  const samples = [mod.namespace.readCurrent()];
  for (let frame = 1; frame <= 30; frame++) {
    perfMs += 16.6667; // 60 fps across 0.5s with NO new prop tick yet
    const nextCb = rafQueue.shift();
    assert.ok(nextCb, `Expected rAF callback on frame ${frame}`);
    nextCb(perfMs);
    flush();
    samples.push(mod.namespace.readCurrent());
  }

  for (let i = 1; i < samples.length; i++) {
    assert.ok(
      samples[i] > samples[i - 1] + 0.01,
      `Frame ${i} froze or stepped backwards: ${samples[i - 1]} -> ${samples[i]}`
    );
  }
  assert.ok(
    Math.abs(samples[samples.length - 1] - 11.5) < 0.08,
    `Expected ~11.5s after 30 frames (500ms), got ${samples[samples.length - 1]}`
  );
  stop();
});

test('PlayerBar separates static inline volume from narrow-window popover and prevents descender clipping on immersive views', async () => {
  const playerBarSrc = await readFile(new URL('../desktop/player/PlayerBar.svelte', root), 'utf8');
  assert.match(playerBarSrc, /data-dock-volume-inline/);
  assert.match(playerBarSrc, /data-dock-volume-popover/);
  assert.match(playerBarSrc, /minmax\(auto,1fr\)/);
  assert.doesNotMatch(playerBarSrc, /dock-volume-panel/);

  for (const rel of [
    'navigation/CollectionHeader.svelte',
    'navigation/Hero.svelte',
    'player/NowPlayingDesktopSplit.svelte',
    'player/NowPlayingMobilePortrait.svelte',
    '../mobile/views/MobileCollectionView.svelte',
    '../mobile/views/MobileArtistView.svelte',
    '../mobile/views/MobileHomeView.svelte'
  ]) {
    const src = await readFile(new URL(rel, root), 'utf8');
    assert.match(src, /ImmersiveCoverStage/, `${rel} must mount ImmersiveCoverStage`);
    assert.doesNotMatch(src, /leading-\[1\.0[0-9]\]/, `${rel} must not use descender-clipping leading-[1.0x]`);
  }
});

async function loadCoverPaletteModule(browserGlobals = null) {
  const paletteSrc = await readFile(new URL('../../shared/coverPalette.ts', root), 'utf8');
  const catalogSrc = await readFile(new URL('../../shared/catalog.ts', root), 'utf8');
  const context = vm.createContext({
    console,
    Uint8ClampedArray,
    Float32Array,
    queueMicrotask,
    ...(browserGlobals ?? {})
  });
  const catalogCode = ts.transpileModule(catalogSrc, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText;
  const paletteCode = ts.transpileModule(paletteSrc, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText;
  const catalogMod = new vm.SourceTextModule(catalogCode, { context, identifier: 'catalog.ts' });
  await catalogMod.link(() => {
    throw new Error('Unexpected dependency in catalog.ts');
  });
  await catalogMod.evaluate();
  const paletteMod = new vm.SourceTextModule(paletteCode, { context, identifier: 'coverPalette.ts' });
  await paletteMod.link((spec) => {
    if (spec === '#lib/shared/catalog.ts') return catalogMod;
    throw new Error(`Unexpected dependency in coverPalette.ts: ${spec}`);
  });
  await paletteMod.evaluate();
  return paletteMod.namespace;
}

function makePixelBuffer(width, height, painter) {
  const buf = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const [r, g, b, a = 255] = painter(x, y);
      const idx = (y * width + x) * 4;
      buf[idx] = r;
      buf[idx + 1] = g;
      buf[idx + 2] = b;
      buf[idx + 3] = a;
    }
  }
  return buf;
}

test('coverPalette measures WCAG 2.1 zone luminance accurately on bright silver, misty-top, and dark covers and generates 64x64 pre-blurred aura', async () => {
  const createdCanvases = [];
  let pendingImage = null;
  class MockImage {
    constructor() {
      pendingImage = this;
    }
    set src(val) {
      this._src = val;
      queueMicrotask(() => this.onload?.());
    }
  }
  const mockDocument = {
    createElement(tag) {
      assert.equal(tag, 'canvas');
      const c = {
        width: 0,
        height: 0,
        _pixels: null,
        getContext() {
          return {
            imageSmoothingEnabled: false,
            imageSmoothingQuality: 'low',
            drawImage() {},
            getImageData: (_x, _y, w, h) => ({
              data: makePixelBuffer(w, h, () => [205, 208, 212])
            }),
            createImageData: (w, h) => ({ data: new Uint8ClampedArray(w * h * 4) }),
            putImageData(imgData) {
              c._pixels = imgData.data;
            }
          };
        },
        toDataURL(mime) {
          return `data:${mime};base64,cHJlYmx1cnJlZDY0`;
        }
      };
      createdCanvases.push(c);
      return c;
    }
  };

  const cp = await loadCoverPaletteModule({ window: {}, document: mockDocument, Image: MockImage });

  // 1. Bright silver studio cover [205, 208, 212] (e.g. Ariana Grande - My Everything)
  const silverPixels = makePixelBuffer(32, 32, () => [205, 208, 212]);
  const silver = cp.analyzeCoverPixels(silverPixels, 32, 32, 235);
  assert.ok(silver.topLuminance > 0.58 && silver.topLuminance < 0.7, `Unexpected silver topLuminance: ${silver.topLuminance}`);
  assert.ok(silver.rightLuminance > 0.58, `Unexpected silver rightLuminance: ${silver.rightLuminance}`);
  assert.ok(silver.bottomLuminance > 0.58, `Unexpected silver bottomLuminance: ${silver.bottomLuminance}`);
  assert.ok(silver.overallLuminance > 0.58, `Unexpected silver overallLuminance: ${silver.overallLuminance}`);
  assert.equal(silver.isLightTop, true);
  assert.equal(silver.isLightRight, true);
  assert.equal(silver.isLightBottom, true);

  // 2. Dark Nocturne cover [12, 14, 20]
  const darkPixels = makePixelBuffer(32, 32, () => [12, 14, 20]);
  const dark = cp.analyzeCoverPixels(darkPixels, 32, 32, 235);
  assert.ok(dark.topLuminance < 0.01, `Unexpected dark topLuminance: ${dark.topLuminance}`);
  assert.ok(dark.rightLuminance < 0.01, `Unexpected dark rightLuminance: ${dark.rightLuminance}`);
  assert.ok(dark.bottomLuminance < 0.01, `Unexpected dark bottomLuminance: ${dark.bottomLuminance}`);
  assert.equal(dark.isLightTop, false);
  assert.equal(dark.isLightRight, false);
  assert.equal(dark.isLightBottom, false);

  // 3. Misty pale top sky [214, 222, 230] + dark lower subject [14, 18, 26] (e.g. Jakarta)
  const mistyTopPixels = makePixelBuffer(32, 32, (_x, y) => (y < 8 ? [214, 222, 230] : [14, 18, 26]));
  const misty = cp.analyzeCoverPixels(mistyTopPixels, 32, 32, 210);
  assert.equal(misty.isLightTop, true, 'Misty top 25% band must trigger isLightTop');
  assert.equal(misty.isLightBottom, false, 'Dark bottom 65..100% band must keep isLightBottom false');

  // 4. 3-pass separable Gaussian-approx pre-blur diffuses sharp high-contrast step smoothly
  const stepPixels = makePixelBuffer(16, 16, (x) => (x < 8 ? [10, 10, 14] : [240, 240, 245]));
  const blurred = cp.blurRgbaGrid(stepPixels, 16, 16, 3, 1.0);
  const midLeft = blurred[(8 * 16 + 7) * 4];
  const midRight = blurred[(8 * 16 + 8) * 4];
  assert.ok(midLeft > 60 && midRight < 195 && Math.abs(midRight - midLeft) < 45, 'blurRgbaGrid must smoothly diffuse hard edges');

  // 5. extractCoverPalette produces a 64x64 pre-blurred auraDataUrl and caches it
  const extracted = await cp.extractCoverPalette('https://lh3.googleusercontent.com/cover-test=w544-h544', 220);
  assert.ok(pendingImage);
  assert.equal(extracted.auraDataUrl, 'data:image/jpeg;base64,cHJlYmx1cnJlZDY0');
  assert.equal(createdCanvases[1].width, 64);
  assert.equal(createdCanvases[1].height, 64);
  assert.equal(extracted.isLightRight, true);

  // 6. WCAG AA contrast verification (>= 4.5:1) for active playing queue row & bright-silver right column
  const nocturnePillBgLum = cp.relativeLuminance([24, 17, 22]); // #181116 frosted active row
  const nocturneActiveTitleLum = cp.relativeLuminance([255, 133, 150]); // #ff8596
  const daylightPillBgLum = cp.relativeLuminance([242, 242, 246]); // white/88 over silver
  const daylightActiveTitleLum = cp.relativeLuminance([184, 0, 40]); // #b80028
  assert.ok(cp.contrastRatio(nocturneActiveTitleLum, nocturnePillBgLum) >= 7.0, 'Nocturne active queue title must exceed WCAG AA/AAA');
  assert.ok(cp.contrastRatio(daylightPillBgLum, daylightActiveTitleLum) >= 4.5, 'Daylight active queue title must exceed WCAG AA 4.5:1');
});

test('Skia GPU FBO elimination, zero parallax/swipe seams, and adaptive bright-cover WCAG AA hooks remain intact', async () => {
  const [stageSrc, backdropSrc, npSrc, splitSrc, portraitSrc, landscapeSrc, queueSrc, headerSrc] = await Promise.all([
    readFile(new URL('ui/ImmersiveCoverStage.svelte', root), 'utf8'),
    readFile(new URL('player/NowPlayingBackdrop.svelte', root), 'utf8'),
    readFile(new URL('player/NowPlaying.svelte', root), 'utf8'),
    readFile(new URL('player/NowPlayingDesktopSplit.svelte', root), 'utf8'),
    readFile(new URL('player/NowPlayingMobilePortrait.svelte', root), 'utf8'),
    readFile(new URL('player/NowPlayingMobileLandscape.svelte', root), 'utf8'),
    readFile(new URL('tracks/QueueList.svelte', root), 'utf8'),
    readFile(new URL('navigation/CollectionHeader.svelte', root), 'utf8')
  ]);

  // 1. Zero real-time CSS blur filters on 1200x1200 img layers, zero mix-blend-mode, zero outer multi-layer mask FBO
  const stripComments = (s) => s.replace(/<!--[\s\S]*?-->/g, '').replace(/\/\*[\s\S]*?\*\//g, '');
  const stageCode = stripComments(stageSrc);
  const backdropCode = stripComments(backdropSrc);
  assert.doesNotMatch(stageCode, /filter:\s*blur\(|blur-\[/, 'ImmersiveCoverStage must use zero runtime CSS blur filters');
  assert.doesNotMatch(backdropCode, /filter:\s*blur\(|blur-\[/, 'NowPlayingBackdrop must use zero runtime CSS blur filters');
  assert.doesNotMatch(stageCode, /mix-blend-mode/, 'ImmersiveCoverStage must avoid full-bleed mix-blend-mode FBO readbacks');
  assert.doesNotMatch(stageCode, /ics-outer-bottom-melt/, 'Outer .ics-root container must not carry a multi-layer mask FBO');
  assert.doesNotMatch(backdropCode, /np-wash|np-orb-img/, 'NowPlayingBackdrop must not mount 3 blurred 1200x1200 img layers');
  assert.match(backdropCode, /stageOwnsArtwork/, 'NowPlayingBackdrop must suppress redundant aura img when stage owns artwork');
  assert.match(npSrc, /style:contain="layout paint"/, 'NowPlaying root overlay must set contain: layout paint to prevent Android WebView zombie textures');

  // 2. Zero motion / parallax seams ("cassure")
  assert.match(stageCode, /ics-aura-field\s+absolute\s+-inset-8/, 'Plane 1 .ics-aura-field must overscan by -inset-8 (-32px)');
  assert.doesNotMatch(stageCode, /ics-aura-field\s+absolute\s+inset-0/, 'Plane 1 .ics-aura-field must not use inset-0');
  assert.match(stageCode, /ics-caustic-sheen[\s\S]{0,60}-inset-\[12%\]/, '.ics-caustic-sheen must overscan by -inset-[12%]');
  assert.match(stageCode, /\.ics-living-cover\s*\{[\s\S]*?transform-origin:\s*50%\s+50%/, '.ics-living-cover must center transform-origin at 50% 50%');
  const coverScales = [...stageCode.match(/keyframes\s+icsCoverLife\s*\{[\s\S]*?\n\t\}/)[0].matchAll(/scale3d\(([0-9.]+)/g)].map((m) => Number(m[1]));
  assert.ok(coverScales.length >= 3 && coverScales.every((s) => s >= 1.065), `All icsCoverLife scales must be >= 1.065, got ${coverScales}`);
  assert.doesNotMatch(stageCode, /h-\[18%\]\s+overflow-hidden/, 'Mobile player unmasked h-[18%] top mirror band must remain removed');
  assert.doesNotMatch(stageCode, /mt-\[max\(6px,env\(safe-area-inset-top/, 'Mobile player sharp cover must start flush at top: 0');
  assert.match(stageCode, /ics-mask-mobile-swipe/, 'Mobile player must feather horizontal edges during swipe dragX !== 0');
  assert.match(stageCode, /ics-mask-desktop-player-top-feather/, 'Desktop player must feather/overscan top edge during downward parallaxY > 0');

  // 3. Required data-* hooks & adaptive bright-cover WCAG AA contrast wiring
  assert.match(stageCode, /data-immersive-cover-stage/);
  assert.match(stageCode, /data-immersive-sharp-cover/);
  assert.match(splitSrc, /data-desktop-focal-artwork="full-bleed"/);
  assert.match(portraitSrc, /data-mobile-np-uncropped-stage="full-bleed"/);
  for (const s of [stageCode, backdropCode, splitSrc, portraitSrc, landscapeSrc, headerSrc]) {
    assert.match(s, /data-light-top=/);
  }
  assert.match(queueSrc, /dark:bg-\[#181116\]\/84/);
  assert.match(queueSrc, /dark:text-\[#ff8596\]/);
});

