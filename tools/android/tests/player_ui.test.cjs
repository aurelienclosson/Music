const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');
const root = path.resolve(__dirname, '../../..');
const requireUi = createRequire(path.join(root, 'apps/desktop/web/package.json'));
const ts = requireUi('typescript');
const { compile } = requireUi('svelte/compiler');
const sliderFile = 'apps/desktop/web/src/lib/components/mobile/ui/MobileSlider.svelte';
const queueFile = 'apps/desktop/web/src/lib/components/shared/tracks/QueueList.svelte';
const lyricsFile = 'apps/desktop/web/src/lib/components/shared/player/LyricsView.svelte';
const read = file => fs.readFileSync(path.join(root, file), 'utf8');
function selected(file, names) {
  const source = read(file).match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
  const ast = ts.createSourceFile('component.ts', source, ts.ScriptTarget.Latest, true);
  return ast.statements.filter(node => node.name && names.includes(node.name.getText(ast)) ||
    ts.isVariableStatement(node) && node.declarationList.declarations.some(d => names.includes(d.name.getText(ast))))
    .map(node => node.getText(ast)).join('\n');
}
function evaluate(source, globals) {
  const context = vm.createContext({ $state: x => x, $derived: x => x, ...globals });
  vm.runInContext(ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None } }).outputText, context);
  return context;
}

test('Mobile player components compile without accessibility or Svelte warnings', () => {
  for (const file of [sliderFile, queueFile, lyricsFile,
    'apps/desktop/web/src/lib/components/mobile/player/MobilePlayerBar.svelte',
    ...['NowPlaying', 'PlayerProgress', 'VideoProgress', 'VideoPlayerOverlay'].map(name => `apps/desktop/web/src/lib/components/shared/player/${name}.svelte`)]) {
    const result = compile(read(file), { filename: path.join(root, file), generate: 'client' });
    assert.deepEqual(result.warnings.map(w => w.code + ': ' + w.message), [], file);
  }
});

function renderVideoOverlay(isAndroid, props = {}) {
  const selects = [];
  const sliderCalls = [];
  const noop = () => {};
  const stubs = {
    '#lib/shared/settings.ts': { isAndroid },
    '#lib/shared/player.svelte.ts': { player: { current: { id: 'fixture' } } },
    '#lib/shared/i18n.svelte.ts': { t: key => key },
    '#lib/shared/mock.ts': { fmt: value => `${Math.floor(value / 60)}:${String(value % 60).padStart(2, '0')}` },
    '#lib/components/mobile/ui/MobileSlider.svelte': { __esModule: true, default: (_renderer, props) => sliderCalls.push(props) },
    '#lib/components/shared/ui/Slider.svelte': { __esModule: true, default: noop },
    '#lib/components/shared/ui/Select.svelte': { __esModule: true, default: (_renderer, props) => selects.push(props) }
  };
  const output = { exports: {} };
  const compiled = compile(read('apps/desktop/web/src/lib/components/shared/player/VideoPlayerOverlay.svelte'), { generate: 'server' }).js.code;
  const js = ts.transpileModule(compiled, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS } }).outputText;
  const context = vm.createContext({ exports: output.exports, require: name =>
    name === '#lib/icons/index.ts' ? new Proxy({}, { get: () => noop }) : stubs[name] ?? requireUi(name) });
  vm.runInContext(js, context);
  const result = requireUi('svelte/server').render(output.exports.default, { props: {
    elapsed: 30, length: 180, playing: true, onnext: noop, onfullscreen: noop, ...props
  } });
  return { html: result.body, selects, sliderCalls };
}

test('Android video uses the portaled quality selector and keeps timestamps out of its transport row', () => {
  const qualities = [];
  const android = renderVideoOverlay(true, { qualityOpen: true, onquality: quality => qualities.push(quality) });
  assert.equal(android.selects.length, 1);
  assert.equal(android.selects[0].open, true);
  android.selects[0].onchange('720');
  assert.deepEqual(qualities, ['720']);
  assert.equal(android.sliderCalls[0].max, 180);
  assert.ok(!android.html.includes('0:30 / 3:00'));
  assert.ok(!/^<div inert/.test(android.html.replace(/^<!--.*?-->/, '')));
  const desktop = renderVideoOverlay(false, { qualityOpen: true });
  assert.equal(desktop.selects.length, 1);
  assert.equal(desktop.selects[0].options[0].label, 'video.qualityAuto');
  assert.ok(desktop.html.includes('0:30 / 3:00'));
});

test('Android video disables seeking and quality changes when unavailable', () => {
  const enabled = renderVideoOverlay(true, { onseek() {}, onquality() {} });
  assert.equal(enabled.sliderCalls[0].disabled, false);
  assert.equal(enabled.selects[0].disabled, false);
  for (const props of [{}, { disabled: true, onseek() {}, onquality() {} }]) {
    const disabled = renderVideoOverlay(true, props);
    assert.equal(disabled.sliderCalls[0].disabled, true);
    assert.equal(disabled.selects[0].disabled, true);
  }
});

test('Auto-hidden Android video controls are inert while the quality menu holds them open', () => {
  assert.match(renderVideoOverlay(true, { visible: false }).html, /<div inert/);
  assert.doesNotMatch(renderVideoOverlay(true, { visible: false, qualityOpen: true }).html, /<div inert/);
});

const sliderNames = ['track', 'pointerId', 'lower', 'upper', 'increment', 'keyboardIncrement', 'unavailable', 'clamp', 'valueAt', 'cancel', 'down', 'move', 'up', 'interrupted', 'key'];
function slider(overrides = {}) {
  const changes = [], previews = [], captures = new Set();
  const context = evaluate(selected(sliderFile, sliderNames), {
    value: 20, min: 0, max: 100, step: 1, keyboardStep: undefined, disabled: false, dragging: false, preview: null,
    onchange: value => changes.push(value), oninput: value => previews.push(value), ...overrides
  });
  context.element = {
    getBoundingClientRect: () => ({ left: 10, width: 100 }),
    setPointerCapture: id => captures.add(id), hasPointerCapture: id => captures.has(id),
    releasePointerCapture: id => captures.delete(id)
  };
  vm.runInContext('track = element', context);
  return { context, changes, previews };
}
const pointer = (x, id = 1, extra = {}) => ({ clientX: x, pointerId: id, button: 0, isPrimary: true, ...extra });

test('Cancelled/lost seek capture restores the preview without seeking', () => {
  for (const interrupted of ['interrupted', 'cancel']) {
    const { context, changes } = slider();
    context.down(pointer(40)); context.move(pointer(80));
    context[interrupted](pointer(80)); context.up(pointer(90));
    assert.deepEqual(changes, []); assert.equal(context.preview, null); assert.equal(context.dragging, false);
  }
});

test('Only the active finger can move or release a seek, including its final position', () => {
  const { context, changes } = slider();
  context.down(pointer(30)); context.move(pointer(90, 2)); context.up(pointer(90, 2));
  assert.equal(context.preview, 20); assert.deepEqual(changes, []);
  context.up(pointer(85)); context.up(pointer(100));
  assert.deepEqual(changes, [75]);
});

test('Unknown duration, disabled slider and non-primary input cannot start a seek', () => {
  for (const overrides of [{ max: 0 }, { max: NaN }, { max: Infinity }, { disabled: true }]) {
    const { context, changes } = slider(overrides);
    context.down(pointer(80)); context.up(pointer(80));
    context.key({ key: 'End', preventDefault() {} });
    assert.deepEqual(changes, []);
  }
  const { context, changes } = slider();
  context.down(pointer(80, 1, { button: 2 })); context.up(pointer(80));
  context.down(pointer(80, 1, { isPrimary: false })); context.up(pointer(80));
  assert.deepEqual(changes, []);
});

test('Seek values respect range and fractional steps; zero-width layout stays finite', () => {
  const { context, changes } = slider({ min: -12, max: 12, step: 0.5, value: 0 });
  context.down(pointer(-500)); context.up(pointer(-500));
  context.down(pointer(500)); context.up(pointer(500));
  context.element.getBoundingClientRect = () => ({ left: 10, width: 0 });
  context.down(pointer(40)); context.up(pointer(50));
  assert.deepEqual(changes, [-12, 12, 0]);
});

test('Keyboard seeking stays in range and supports beginning/end navigation', () => {
  const { context, changes } = slider({ value: 98 });
  let prevented = 0;
  for (const key of ['ArrowRight', 'Home', 'End', 'PageDown']) context.key({ key, preventDefault() { prevented++; } });
  assert.deepEqual(changes, [99, 0, 100, 88]);
  assert.equal(prevented, 4);
});

test('Playback keyboard seeks can use five seconds without changing the settings step', () => {
  const playback = slider({ value: 20, step: 0.25, keyboardStep: 5 });
  playback.context.key({ key: 'ArrowRight', preventDefault() {} });
  assert.deepEqual(playback.changes, [25]);
  const settings = slider({ min: 1, max: 12, value: 5 });
  settings.context.key({ key: 'ArrowRight', preventDefault() {} });
  assert.deepEqual(settings.changes, [6]);
});

test('Two immediate Android queue removals remove the requested titles, not a shifted neighbour', async () => {
  const player = { queue: ['current', 'first', 'second', 'keep'], remove(index) { this.queue.splice(index, 1); } };
  const context = evaluate(selected(queueFile, ['removeItem']), {
    isAndroid: true, player, toast: { show() {} }, t: x => x,
    list: { contains() { assert.fail('Android removal must not use Desktop focus restoration'); } },
    tick() { assert.fail('Android removal must commit without a deferred Desktop focus tick'); },
    setTimeout() { assert.fail('Android removal retained a stale queue index'); }
  });
  await Promise.all([
    context.removeItem({ stopPropagation() {} }, 1),
    context.removeItem({ stopPropagation() {} }, 1)
  ]);
  assert.deepEqual(player.queue, ['current', 'keep']);
});

test('Android queue drag ignores a second finger ending or moving the first gesture', () => {
  const player = { index: 0, announceQueue() {}, flushSave() {} };
  const context = evaluate(selected(queueFile, ['press', 'dragFrom', 'pointer', 'swallow', 'down', 'move', 'end']), {
    isAndroid: true, player, THRESHOLD: 6, sc: null, list: null, scrollParent: () => null,
    updateDragTarget() {}, stopAutoScroll() {}, setTimeout() {}
  });
  context.down({ ...pointer(20), clientY: 20, pointerType: 'touch' }, 1, true);
  context.move({ ...pointer(40), clientY: 40 });
  context.end(pointer(40, 2));
  assert.equal(vm.runInContext('dragFrom', context), 1);
  context.end(pointer(40));
  assert.equal(vm.runInContext('dragFrom', context), null);
});

function lyrics(api) {
  const cache = new Map();
  return evaluate(selected(lyricsFile, ['data', 'loading', 'failed', 'loadLyrics']), {
    api, isAndroid: true, id: 'track', dataFor: null,
    isAbort: error => error.name === 'AbortError', cache, NONE: { lines: [] },
    rememberLyrics: (id, value) => { cache.delete(id); cache.set(id, value); }
  });
}

test('Late lyrics responses cannot replace the new track after cancellation', async () => {
  let resolve;
  const context = lyrics({ lyrics: () => new Promise(done => resolve = done) });
  context.id = 'old-track';
  const ctl = new AbortController();
  const pending = context.loadLyrics('old-track', ctl);
  ctl.abort(); resolve({ lines: [{ text: 'old lyrics' }], synced: false });
  await pending;
  assert.equal(vm.runInContext('data', context), null);
  assert.equal(context.cache.size, 0);
});

test('Lyrics network errors remain retryable and distinct from genuinely absent lyrics', async () => {
  let calls = 0;
  const context = lyrics({ lyrics: async () => { if (calls++ === 0) throw new Error('offline'); return { lines: [{ text: 'recovered' }] }; } });
  await context.loadLyrics('track', new AbortController());
  assert.equal(vm.runInContext('failed', context), true); assert.equal(context.cache.size, 0);
  vm.runInContext('failed = false', context);
  await context.loadLyrics('track', new AbortController());
  assert.equal(vm.runInContext('data.lines[0].text', context), 'recovered');
  assert.equal(context.cache.size, 1);
});
