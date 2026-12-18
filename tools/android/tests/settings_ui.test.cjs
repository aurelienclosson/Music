const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const { test } = require('node:test');
const { createRequire } = require('node:module');
const repo = path.resolve(__dirname, '../../..');
const requireUi = createRequire(path.join(repo, 'apps/desktop/web/package.json'));
const ts = requireUi('typescript');
const { compile } = requireUi('svelte/compiler');
const read = file => fs.readFileSync(path.join(repo, file), 'utf8');
const script = file => read(file).match(/<script lang="ts"[^>]*>([\s\S]*?)<\/script>/)[1];
const shared = 'apps/desktop/web/src/lib/components/shared/';

function functions(source, names) {
  const ast = ts.createSourceFile('test.ts', source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  return ast.statements.filter(node => node.name && names.includes(node.name.getText(ast))).map(node => node.getText(ast)).join('\n');
}
function evaluate(source, globals = {}) {
  const ctx = vm.createContext({ ...globals });
  const js = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None } }).outputText;
  vm.runInContext(js, ctx);
  return ctx;
}
const viewport = evaluate(functions(read('apps/desktop/web/src/lib/mobile/viewport.ts'), ['visibleViewport', 'fitMobileMenu']).replace(/export /g, ''));

for (const relative of ['ui/Dialog.svelte', 'ui/Select.svelte', 'ui/Switch.svelte', 'ui/SearchField.svelte', 'ui/ContextMenu.svelte', 'dialogs/SettingsDialog.svelte']) {
  test('Svelte validates ' + relative, () => {
    const file = shared + relative;
    const result = compile(read(file), { filename: path.join(repo, file), generate: 'client' });
    assert.deepEqual(result.warnings.map(w => ({ code: w.code, message: w.message })), []);
  });
}

test('visible viewport follows the keyboard and its offset rather than the full layout height', () => {
  const bounds = viewport.visibleViewport({ innerWidth: 400, innerHeight: 900, visualViewport: { offsetLeft: 12, offsetTop: 30, width: 360, height: 260 } });
  assert.deepEqual(JSON.parse(JSON.stringify(bounds)), { left: 12, top: 30, width: 360, height: 260, right: 372, bottom: 290 });
  const fallback = viewport.visibleViewport({ innerWidth: 360, innerHeight: 800, visualViewport: null });
  assert.equal(fallback.bottom, 800);
});

test('mobile popups stay visible with keyboard, landscape, zoom and offscreen anchors', () => {
  for (const [width, height, offset, anchor] of [
    [360, 260, 0, { left: 170, right: 340, top: 180, bottom: 224 }],
    [700, 170, 0, { left: 600, right: 680, top: 70, bottom: 114 }],
    [280, 220, 40, { left: 270, right: 330, top: 160, bottom: 204 }],
    [180, 96, 0, { left: -20, right: 210, top: 500, bottom: 544 }],
    [10, 10, 0, { left: 0, right: 10, top: 0, bottom: 10 }]
  ]) {
    const bounds = viewport.visibleViewport({ innerWidth: width, innerHeight: 900, visualViewport: { offsetLeft: offset, offsetTop: offset, width, height } });
    const fit = viewport.fitMobileMenu(anchor, 320, 360, bounds);
    assert.ok(fit.left >= bounds.left && fit.top >= bounds.top);
    assert.ok(fit.width >= 0 && fit.maxHeight >= 0);
    assert.ok(fit.left + fit.width <= bounds.right);
    assert.ok(fit.top + fit.maxHeight <= bounds.bottom);
  }
});

test('opening Android settings focuses the dialog without opening the name-field keyboard', () => {
  let dialogFocus = 0, fieldFocus = 0;
  const ctx = evaluate(functions(script(shared + 'ui/Dialog.svelte'), ['focusFirstInteractive']), {
    dialogEl: { querySelector: () => null, focus: () => dialogFocus++ }, contentEl: {}, footerEl: null,
    isAndroid: true, window: { innerWidth: 400 }, isFocusable: () => true,
    getFocusableElements: () => [{ focus: () => fieldFocus++ }]
  });
  ctx.focusFirstInteractive();
  assert.equal(dialogFocus, 1);
  assert.equal(fieldFocus, 0);
  ctx.isAndroid = false;
  ctx.window.innerWidth = 1280;
  ctx.focusFirstInteractive();
  assert.equal(fieldFocus, 1, 'Desktop keeps its existing first-field focus');
  ctx.isAndroid = true;
  ctx.dialogEl.querySelector = () => ({ focus: () => fieldFocus++ });
  ctx.focusFirstInteractive();
  assert.equal(fieldFocus, 2, 'An explicit autofocus request is still honored');
});

test('Select uses available keyboard space instead of its old 120px minimum', () => {
  const bounds = viewport.visibleViewport({ innerWidth: 360, innerHeight: 800, visualViewport: { offsetLeft: 0, offsetTop: 0, width: 360, height: 140 } });
  const ctx = evaluate(functions(script(shared + 'ui/Select.svelte'), ['updatePosition']), {
    root: { getBoundingClientRect: () => ({ left: 200, right: 345, top: 60, bottom: 104, width: 145 }), closest: () => null },
    mobile: () => true, menuEl: null, options: Array(20).fill({}), visibleViewport: () => bounds,
    fitMobileMenu: viewport.fitMobileMenu, leftPx: null, topPx: null, rightPx: null, bottomPx: null,
    mobileWidth: null, maxHeightPx: 320, openUp: false, dialogOwner: undefined
  });
  ctx.updatePosition();
  assert.ok(ctx.maxHeightPx < 120);
  assert.ok(ctx.topPx + ctx.maxHeightPx <= 140);
  assert.ok(ctx.leftPx + ctx.mobileWidth <= 360);
});

test('Android and Desktop suggestions clear once per account/language while preserving typing cache', () => {
  let clears = 0;
  const ctx = evaluate(functions(script(shared + 'ui/SearchField.svelte'), ['refreshSuggestionScope']), {
    isAndroid: true, suggestionScope: null, auth: { epoch: 1 }, i18n: { locale: 'fr' }, suggestionCache: { clear: () => clears++ }
  });
  assert.equal(ctx.refreshSuggestionScope(), '1:fr');
  ctx.refreshSuggestionScope();
  ctx.refreshSuggestionScope();
  assert.equal(clears, 1);
  ctx.i18n.locale = 'en';
  ctx.refreshSuggestionScope();
  ctx.auth.epoch = 2;
  ctx.refreshSuggestionScope();
  assert.equal(clears, 3);
  ctx.isAndroid = false;
  ctx.auth.epoch = 3;
  ctx.refreshSuggestionScope();
  assert.equal(clears, 4, 'Desktop account changes also invalidate stale suggestions');
  ctx.refreshSuggestionScope();
  assert.equal(clears, 4, 'repeated Desktop typing keeps the same scoped cache');
  ctx.i18n.locale = 'fr';
  ctx.refreshSuggestionScope();
  assert.equal(clears, 5, 'Desktop language changes have the same isolation as Android');
});

test('suggestions from a previous query, account, language or aborted request cannot reappear', () => {
  const ctx = evaluate(functions(script(shared + 'ui/SearchField.svelte'), ['suggestionsCurrent']), {
    isAndroid: true, q: ' queen ', auth: { epoch: 2 }, i18n: { locale: 'fr' }
  });
  assert.equal(ctx.suggestionsCurrent('2:fr', 'queen', { aborted: false }), true);
  assert.equal(ctx.suggestionsCurrent('1:fr', 'queen', { aborted: false }), false);
  assert.equal(ctx.suggestionsCurrent('2:en', 'queen', { aborted: false }), false);
  assert.equal(ctx.suggestionsCurrent('2:fr', 'que', { aborted: false }), false);
  assert.equal(ctx.suggestionsCurrent('2:fr', 'queen', { aborted: true }), false);
});

test('touch focus on a suggestion keeps its popup alive until selection', () => {
  class Node {}
  const suggestion = new Node();
  const outside = new Node();
  const ctx = evaluate(functions(script(shared + 'ui/SearchField.svelte'), ['blurInput']), {
    Node, isAndroid: true, window: { innerWidth: 360 }, focused: true, dropdownEl: { contains: node => node === suggestion }
  });
  ctx.blurInput({ relatedTarget: suggestion });
  assert.equal(ctx.focused, true);
  ctx.blurInput({ relatedTarget: outside });
  assert.equal(ctx.focused, false);
});

test('confirmed offline cleanup cannot submit twice and clears its busy state', async () => {
  let calls = 0, finish;
  const pending = new Promise(resolve => { finish = resolve; });
  const ctx = evaluate(functions(script(shared + 'dialogs/SettingsDialog.svelte'), ['clearOfflineDownloads']), {
    clearingOffline: false, confirmOfflineClear: true, offline: { clearAll: () => { calls++; return pending; } }
  });
  const first = ctx.clearOfflineDownloads();
  await ctx.clearOfflineDownloads();
  assert.equal(calls, 1);
  assert.equal(ctx.clearingOffline, true);
  finish();
  await first;
  assert.equal(ctx.clearingOffline, false);
  assert.equal(ctx.confirmOfflineClear, false);
});
