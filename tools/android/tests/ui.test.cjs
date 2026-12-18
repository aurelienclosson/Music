const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const { createRequire } = require('node:module');
const repo = path.resolve(__dirname, '../../..');
const requireUi = createRequire(path.join(repo, 'apps/desktop/web/package.json'));
const ts = requireUi('typescript');
const { compile } = requireUi('svelte/compiler');
const read = (file) => fs.readFileSync(path.join(repo, file), 'utf8');
const script = (file) => read(file).match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
function select(source, names) {
  const ast = ts.createSourceFile('test.ts', source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  return ast.statements.filter((node) => {
    if (node.name && names.includes(node.name.getText(ast))) return true;
    return ts.isVariableStatement(node) && node.declarationList.declarations.some(d => names.includes(d.name.getText(ast)));
  }).map(node => node.getText(ast)).join('\n');
}
function context(source, globals = {}) {
  const ctx = vm.createContext({ $state: Object.assign(x => x, { raw: x => x }), ...globals });
  const js = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None } }).outputText;
  vm.runInContext(js, ctx);
  return ctx;
}
const miniFile = 'apps/desktop/web/src/lib/components/mobile/player/MobilePlayerBar.svelte';
const nowFile = 'apps/desktop/web/src/lib/components/shared/player/NowPlaying.svelte';
const libraryFile = 'apps/desktop/web/src/routes/library/+page.svelte';
const layoutFile = 'apps/desktop/web/src/routes/+layout.svelte';
let passed = 0;
function test(name, fn) { fn(); passed++; console.log('PASS ' + name); }
const touch = (x, y, id = 1) => ({ clientX: x, clientY: y, identifier: id });
const start = (...touches) => ({ touches, target: null });
const end = (changed, touches = []) => ({ changedTouches: [changed], touches, cancelable: true, preventDefault() {} });

for (const file of [miniFile, nowFile, libraryFile, layoutFile]) {
  test('Svelte compile: ' + file, () => {
    const result = compile(read(file), { filename: path.join(repo, file), generate: 'client' });
    assert.deepEqual(result.warnings.map(w => ({ code: w.code, message: w.message })), []);
  });
}

const miniNames = ['miniTouch', 'suppressSwipeClick', 'dragX', 'dragY', 'snapping', 'snapTimer', 'resetMiniDrag', 'onMiniTouchStart', 'onMiniTouchEnd', 'onMiniClickCapture'];
function miniContext() {
  const ui = { expanded: false };
  const player = { nextCount: 0, prevCount: 0, next() { this.nextCount++; }, prev() { this.prevCount++; } };
  return context(select(script(miniFile), miniNames), { ui, player });
}
test('Mini-player swipe opens player and suppresses follow-up click', () => {
  const ctx = miniContext();
  ctx.onMiniTouchStart(start(touch(40, 100)));
  ctx.onMiniTouchEnd(end(touch(40, 40)));
  assert.equal(ctx.ui.expanded, true);
  let prevented = false, stopped = false;
  ctx.onMiniClickCapture({ detail: 1, preventDefault() { prevented = true; }, stopPropagation() { stopped = true; } });
  assert.ok(prevented && stopped);
  ctx.onMiniTouchStart(start(touch(40, 100)));
  ctx.onMiniTouchEnd(end(touch(40, 100)));
  ctx.onMiniClickCapture({ detail: 1, preventDefault() { assert.fail('ordinary tap blocked'); } });
});
test('Mini-player ignores multitouch and mismatched identifiers', () => {
  const ctx = miniContext();
  ctx.onMiniTouchStart(start(touch(100, 100)));
  ctx.onMiniTouchStart(start(touch(100, 100), touch(200, 100, 2)));
  ctx.onMiniTouchEnd(end(touch(0, 100)));
  ctx.onMiniTouchStart(start(touch(100, 100)));
  ctx.onMiniTouchEnd(end(touch(0, 100, 2)));
  assert.equal(ctx.player.nextCount, 0);
});
test('Mini-player single-finger swipe skips exactly once', () => {
  const ctx = miniContext();
  ctx.onMiniTouchStart(start(touch(100, 100)));
  ctx.onMiniTouchEnd(end(touch(0, 100)));
  ctx.onMiniTouchEnd(end(touch(0, 100)));
  assert.equal(ctx.player.nextCount, 1);
});

const nowNames = [
  'touchStartX', 'touchStartY', 'touchStartId', 'touchLastY', 'touchLastTime', 'touchVelY', 'npDragY', 'npDragging', 'npSnapping', 'npSnapTimer', 'resetNpDrag', 'cancelTouch', 'handleTouchStart', 'handleTouchEnd',
  'coverTouchX', 'coverTouchY', 'coverTouchId', 'coverLastX', 'coverLastY', 'coverLastTime', 'coverVelX', 'coverVelY', 'coverAxis', 'coverDragX', 'coverSnapping', 'coverSnapTimer', 'resetCoverDrag', 'cancelCoverTouch', 'onCoverTouchStart', 'onCoverTouchEnd'
];
function nowContext() {
  return context(select(script(nowFile), nowNames), { isAndroid: true, ui: { expanded: true, carMode: false }, player: { nextCount: 0, next() { this.nextCount++; }, prev() {} } });
}
test('Expanded player cancels interrupted gestures and keeps ordinary swipe-down', () => {
  const ctx = nowContext();
  ctx.handleTouchStart(start(touch(50, 0)));
  ctx.cancelTouch();
  ctx.handleTouchEnd(end(touch(50, 150)));
  assert.equal(ctx.ui.expanded, true);
  ctx.handleTouchStart(start(touch(50, 0)));
  ctx.handleTouchStart(start(touch(50, 0), touch(80, 0, 2)));
  ctx.handleTouchEnd(end(touch(50, 150)));
  assert.equal(ctx.ui.expanded, true);
  ctx.handleTouchStart(start(touch(50, 0)));
  ctx.handleTouchEnd(end(touch(50, 150)));
  assert.equal(ctx.ui.expanded, false);
});
test('Cover ignores canceled/multitouch gestures and preserves Car Mode', () => {
  const ctx = nowContext();
  ctx.onCoverTouchStart(start(touch(100, 100)));
  ctx.cancelCoverTouch();
  ctx.onCoverTouchEnd(end(touch(0, 100)));
  ctx.onCoverTouchStart(start(touch(100, 100)));
  ctx.onCoverTouchStart(start(touch(100, 100), touch(150, 100, 2)));
  ctx.onCoverTouchEnd(end(touch(0, 100)));
  assert.equal(ctx.player.nextCount, 0);
  ctx.ui.carMode = true;
  ctx.onCoverTouchStart(start(touch(100, 100)));
  ctx.onCoverTouchEnd(end(touch(100, 250)));
  assert.equal(ctx.ui.expanded, true);
  ctx.onCoverTouchStart(start(touch(100, 100)));
  ctx.onCoverTouchEnd(end(touch(0, 100)));
  assert.equal(ctx.player.nextCount, 1);
});

// The real handler is an onMount-local declaration. Select its AST node instead
// of depending on its former inline assignment or incidental indentation.
const backAst = ts.createSourceFile('layout.ts', script(layoutFile), ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
const backDeclarations = [];
function findBackHandler(node) {
  if (ts.isVariableStatement(node) && node.declarationList.declarations.some(d => d.name.getText(backAst) === 'handleAndroidBack')) {
    backDeclarations.push(node.getText(backAst));
  }
  ts.forEachChild(node, findBackHandler);
}
findBackHandler(backAst);
assert.equal(backDeclarations.length, 1, 'the layout must expose one Android Back handler');
const backSource = backDeclarations[0] + '\nwindow.__SEAOW_ON_ANDROID_BACK__ = handleAndroidBack;';
function backContext(overrides = {}) {
  return context(backSource, { window: {}, mobileUiUpdater: { supported: false, activating: false }, menu: { items: null }, closeTopMobileOverlay: () => false, auth: { gate: null }, duplicatePrompt: { pending: null, answer(value) { this.answerValue = value; this.pending = null; } }, ui: { expanded: true }, player: { videoFullscreen: true, fullscreenVideo() { assert.fail('changed player behind modal'); } }, ...overrides });
}

test('Android Back stays handled while the UI update is activating', () => {
  const ctx = backContext({ mobileUiUpdater: { supported: true, activating: true },
    closeTopMobileOverlay: () => assert.fail('changed the old document during activation') });
  ctx.auth.gate = 'premium';
  assert.equal(ctx.window.__SEAOW_ON_ANDROID_BACK__(), 'handled');
  assert.equal(ctx.auth.gate, 'premium'); assert.equal(ctx.ui.expanded, true);
});

test('Android Back closes the active popup before its parent dialog or player', () => {
  let dismissed = 0;
  const ctx = backContext({ closeTopMobileOverlay: () => { dismissed++; return true; } });
  ctx.auth.gate = 'premium';
  assert.equal(ctx.window.__SEAOW_ON_ANDROID_BACK__(), 'handled');
  assert.equal(dismissed, 1);
  assert.equal(ctx.auth.gate, 'premium');
  assert.equal(ctx.ui.expanded, true);
});
test('Android Back closes PlayGate before changing the player', () => {
  const ctx = backContext(); ctx.auth.gate = 'premium';
  assert.equal(ctx.window.__SEAOW_ON_ANDROID_BACK__(), 'handled');
  assert.equal(ctx.auth.gate, null); assert.equal(ctx.ui.expanded, true);
});
test('Android Back resolves duplicate confirmation as cancel', () => {
  const ctx = backContext(); ctx.duplicatePrompt.pending = {};
  assert.equal(ctx.window.__SEAOW_ON_ANDROID_BACK__(), 'handled');
  assert.equal(ctx.duplicatePrompt.answerValue, false); assert.equal(ctx.ui.expanded, true);
});

test('Android Back hides update progress without cancelling the session or trapping navigation', () => {
  const mobileUpdater = {
    status: 'installing', overlayOpen: true, dialogOpen: false,
    cancelInstallOverlay() { this.overlayOpen = false; }
  };
  const ctx = context(backSource, {
    window: { location: { pathname: '/' } }, menu: { items: null }, closeTopMobileOverlay: () => false, auth: { gate: null },
    duplicatePrompt: { pending: null }, mobileUpdater, mobileUiUpdater: { supported: false, activating: false }, player: { videoFullscreen: false },
    ui: { expanded: true, coverDialog: { open: false }, deleteDialog: { open: false } }
  });
  assert.equal(ctx.window.__SEAOW_ON_ANDROID_BACK__(), 'handled');
  assert.equal(mobileUpdater.overlayOpen, false);
  assert.equal(mobileUpdater.status, 'installing');
  assert.equal(ctx.ui.expanded, true);
  assert.equal(ctx.window.__SEAOW_ON_ANDROID_BACK__(), 'handled');
  assert.equal(ctx.ui.expanded, false);
  assert.equal(mobileUpdater.status, 'installing');
});

const dragSource = select(script(libraryFile), ['findScrollParent', 'startPlaylistHold']);
function dragContext() {
  const listeners = new Map(), timers = new Map(); let serial = 0;
  const globals = {
    isAndroid: true, ui: { mobile: false }, cleanupPointerDrag: null, playlistGridEl: null, drag: null, sort: 'recent', sortedPlaylists: [],
    ghostOffsetX: 0, ghostOffsetY: 0, ghostPointerX: 0, ghostPointerY: 0, ghostEl: null, suppressClick: false, HOLD_MS: 180,
    navigator: {}, menu: { opens: 0, openAt() { this.opens++; } }, collectionMenu: p => p,
    library: { saves: 0, save() { this.saves++; }, shown: [], playlists: [] },
    window: { addEventListener(type, fn) { listeners.set(type, fn); }, removeEventListener(type) { listeners.delete(type); } },
    setTimeout(fn) { timers.set(++serial, fn); return serial; }, clearTimeout(id) { timers.delete(id); },
    requestAnimationFrame() { return 1; }, cancelAnimationFrame() {},
  };
  const ctx = context(dragSource, globals);
  const card = { parentElement: null, getBoundingClientRect() { return { left: 0, top: 0, width: 100, height: 100 }; } };
  const event = { pointerType: 'touch', pointerId: 1, isPrimary: true, clientX: 10, clientY: 10, target: null, currentTarget: card };
  ctx.startPlaylistHold(event, { id: 'one' });
  timers.get(1)();
  return { ctx, event, listeners };
}
test('Android playlist cancellation does not open a context menu', () => {
  const { ctx, listeners } = dragContext();
  listeners.get('pointercancel')({ pointerId: 1, type: 'pointercancel' });
  assert.equal(ctx.menu.opens, 0); assert.equal(ctx.drag, null); assert.equal(listeners.size, 0);
});
test('Android playlist ignores the second finger and retains long-press menu', () => {
  const { ctx, event, listeners } = dragContext();
  ctx.startPlaylistHold({ ...event, pointerId: 2, isPrimary: false }, { id: 'two' });
  listeners.get('pointermove')({ pointerId: 2, clientX: 400, clientY: 400 });
  assert.equal(ctx.ghostPointerX, 10);
  listeners.get('pointerup')({ pointerId: 2, type: 'pointerup' });
  assert.equal(ctx.drag.id, 'one');
  listeners.get('pointerup')({ pointerId: 1, type: 'pointerup' });
  assert.equal(ctx.menu.opens, 1); assert.equal(ctx.drag, null);
});

const uiSource = read('apps/desktop/web/src/lib/shared/ui.svelte.ts').replace(/^import .*;\r?$/gm, '').replace(/^export /gm, '') + '\nglobalThis.ui = ui;';
function wakeContext() {
  const requests = [];
  const ctx = context(uiSource, { isAndroid: true, inTauri: true, window: { __SEAOW_ANDROID__: { setCarMode() {} } }, document: { addEventListener() {} }, navigator: { wakeLock: { request() { return new Promise(resolve => requests.push(resolve)); } } } });
  return { ctx, requests };
}
const flush = () => new Promise(resolve => setImmediate(resolve));
async function asyncTest(name, fn) { await fn(); passed++; console.log('PASS ' + name); }
(async () => {
  await asyncTest('Car Mode exits before the lock request starts', async () => {
    const { ctx, requests } = wakeContext();
    ctx.ui.setCarMode(true); ctx.ui.setCarMode(false); await flush();
    assert.equal(requests.length, 0);
  });
  await asyncTest('Late Android wake lock is released after Car Mode exits', async () => {
    const { ctx, requests } = wakeContext();
    ctx.ui.setCarMode(true); await flush(); assert.equal(requests.length, 1);
    ctx.ui.setCarMode(false);
    let released = 0; requests[0]({ async release() { released++; } }); await flush();
    assert.equal(released, 1); assert.equal(ctx.ui.wakeLockSentinel, null);
  });
  await asyncTest('Concurrent Android wake locks retain only the newest acquisition', async () => {
    const { ctx, requests } = wakeContext();
    ctx.ui.setCarMode(true); await flush(); ctx.ui.setCarMode(true); await flush();
    let oldReleased = 0, newReleased = 0;
    const newest = { async release() { newReleased++; } };
    requests[1](newest); await flush();
    requests[0]({ async release() { oldReleased++; } }); await flush();
    assert.equal(ctx.ui.wakeLockSentinel, newest); assert.equal(oldReleased, 1); assert.equal(newReleased, 0);
    ctx.ui.setCarMode(false); await flush(); assert.equal(newReleased, 1);
  });
  console.log(`${passed} mobile UI regression checks passed.`);
})().catch(error => { console.error(error); process.exitCode = 1; });
