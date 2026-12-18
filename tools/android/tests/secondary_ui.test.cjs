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
const script = file => read(file).match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
const loginFile = 'apps/desktop/web/src/lib/components/shared/auth/LoginPage.svelte';
const gateFile = 'apps/desktop/web/src/lib/components/shared/player/PlayGate.svelte';
const togetherFile = 'apps/desktop/web/src/lib/components/shared/ui/TogetherButton.svelte';
const popoverFile = 'apps/desktop/web/src/lib/components/shared/ui/Popover.svelte';

function transpile(source) {
  return ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
  }).outputText;
}
function loadModule(file, globals = {}) {
  const exports = {};
  vm.runInNewContext(transpile(read(file)), { exports, TextEncoder, atob, btoa, ...globals });
  return exports;
}
function selected(file, names, withEffects = false) {
  const source = script(file);
  const ast = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  return ast.statements.filter(node =>
    (node.name && names.includes(node.name.getText(ast))) ||
    (ts.isVariableStatement(node) && node.declarationList.declarations.some(d => names.includes(d.name.getText(ast)))) ||
    (withEffects && ts.isExpressionStatement(node) && ts.isCallExpression(node.expression) && node.expression.expression.getText(ast) === '$effect')
  ).map(node => node.getText(ast)).join('\n');
}
function context(file, names, globals, withEffects = false) {
  const effects = [];
  const ctx = vm.createContext({ $effect: fn => effects.push(fn), ...globals });
  vm.runInContext(transpile(selected(file, names, withEffects)), ctx);
  return { ctx, effects };
}
function deferred() {
  let resolve;
  const promise = new Promise(yes => { resolve = yes; });
  return { promise, resolve };
}

function popupDom() {
  const document = { activeElement: null };
  class Element {
    constructor(tagName) {
      this.tagName = tagName;
      this.attributes = new Map();
      this.children = [];
      this.parentElement = null;
      this.scrollHeight = 560;
      this.scrolls = 0;
    }
    appendChild(child) { child.parentElement = this; this.children.push(child); return child; }
    matches(selector) {
      return selector.split(',').some(part => {
        const value = part.trim();
        const attribute = value.match(/^\[([\w-]+)(?:="([^"]*)")?\]$/);
        if (attribute) return this.attributes.has(attribute[1]) && (attribute[2] === undefined || this.attributes.get(attribute[1]) === attribute[2]);
        return value === this.tagName;
      });
    }
    closest(selector) { return this.matches(selector) ? this : this.parentElement?.closest(selector) ?? null; }
    querySelector(selector) {
      for (const child of this.children) {
        if (child.matches(selector)) return child;
        const nested = child.querySelector(selector);
        if (nested) return nested;
      }
      return null;
    }
    contains(node) { return this === node || this.children.some(child => child.contains(node)); }
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    hasAttribute(name) { return this.attributes.has(name); }
    getBoundingClientRect() { return { left: 12, right: 56, top: 24, bottom: 68 }; }
    focus() { document.activeElement = this; }
    scrollIntoView() { this.scrolls++; }
  }
  const owner = new Element('div');
  owner.setAttribute('data-dialog-id', 'test-dialog');
  const root = owner.appendChild(new Element('div'));
  const trigger = root.appendChild(new Element('button'));
  const panel = new Element('div');
  const input = panel.appendChild(new Element('input'));
  return { Element, document, root, trigger, panel, input };
}

test('Secondary Android UI components compile without warnings', () => {
  for (const file of [loginFile, gateFile, togetherFile, popoverFile,
    'apps/desktop/web/src/lib/components/shared/dialogs/SoundDialog.svelte', 'apps/desktop/web/src/routes/history/+page.svelte']) {
    const result = compile(read(file), { filename: path.join(repo, file), generate: 'client' });
    assert.deepEqual(result.warnings.map(w => ({ code: w.code, message: w.message })), [], file);
  }
});

test('Android overlay registry dismisses LIFO and tolerates delayed or repeated cleanup', () => {
  const back = loadModule('apps/desktop/web/src/lib/mobile/back.ts');
  const calls = [];
  const removeFirst = back.registerMobileOverlay(() => calls.push('first'));
  const removeSecond = back.registerMobileOverlay(() => calls.push('second'));
  assert.equal(back.closeTopMobileOverlay(), true);
  assert.equal(back.closeTopMobileOverlay(), true, 'a second Back must not dismiss the same popup again');
  assert.equal(back.closeTopMobileOverlay(), false);
  removeSecond(); removeFirst(); removeFirst();
  assert.deepEqual(calls, ['second', 'first']);
  const removeStale = back.registerMobileOverlay(() => calls.push('stale'));
  back.registerMobileOverlay(() => calls.push('live'));
  removeStale();
  assert.equal(back.closeTopMobileOverlay(), true);
  assert.equal(back.closeTopMobileOverlay(), false);
  assert.deepEqual(calls, ['second', 'first', 'live']);
});

test('Together and account popovers register only open Android overlays', () => {
  for (const file of [togetherFile, popoverFile]) {
    const back = loadModule('apps/desktop/web/src/lib/mobile/back.ts');
    const scene = popupDom();
    const names = file === popoverFile ? ['close', 'triggerButton'] : ['close'];
    const { ctx, effects } = context(file, names, { open: true, isAndroid: true,
      root: scene.root, panel: scene.panel, triggerButton: scene.trigger, registerMobileOverlay: back.registerMobileOverlay }, true);
    const cleanup = effects[0]();
    assert.equal(back.closeTopMobileOverlay(), true);
    assert.equal(ctx.open, false);
    assert.equal(scene.panel.hasAttribute('inert'), true, 'closing popup is no longer interactive during its transition');
    assert.equal(scene.document.activeElement, scene.trigger);
    cleanup();
    ctx.open = true;
    ctx.isAndroid = false;
    assert.equal(effects[0](), undefined);
    assert.equal(back.closeTopMobileOverlay(), false);
    assert.equal(ctx.open, true, 'Desktop popup is not handled by Android Back');
  }
});

test('Together and account popovers stay inside the visible keyboard viewport', () => {
  const viewport = loadModule('apps/desktop/web/src/lib/mobile/viewport.ts');
  for (const file of [togetherFile, popoverFile]) {
    const scene = popupDom();
    let observed, disconnected = false;
    const listeners = new Map();
    const visual = { offsetLeft: 0, offsetTop: 0, width: 360, height: 260,
      addEventListener(name, callback) { listeners.set('visual:' + name, callback); },
      removeEventListener(name) { listeners.delete('visual:' + name); } };
    const host = { innerWidth: 360, innerHeight: 780, visualViewport: visual,
      addEventListener(name, callback) { listeners.set(name, callback); },
      removeEventListener(name) { listeners.delete(name); } };
    const { ctx, effects } = context(file, [], {
      open: true, isAndroid: true, align: 'left', mobileStyle: undefined, panelStyle: undefined, dialogOwner: undefined,
      root: scene.root, panel: scene.panel,
      window: host, document: scene.document, HTMLElement: scene.Element, Node: scene.Element,
      MutationObserver: class { observe(node) { observed = node; } disconnect() { disconnected = true; } },
      requestAnimationFrame: fn => { fn(); return 1; }, cancelAnimationFrame() {},
      fitMobileMenu: viewport.fitMobileMenu, visibleViewport: () => viewport.visibleViewport(host)
    }, true);
    scene.input.focus();
    const cleanup = effects[1]();
    assert.equal(ctx.dialogOwner, 'test-dialog');
    assert.equal(observed, scene.panel);
    if (file === togetherFile) assert.equal(scene.input.scrolls, 1, 'the focused input remains reachable above the keyboard');
    function checkBounds() {
      const style = file === popoverFile ? ctx.panelStyle : ctx.mobileStyle;
      const css = Object.fromEntries(style.split(';').filter(x => x.includes(':')).map(part => part.trim().split(/:\s*/)));
      const top = Number.parseFloat(css.top), height = Number.parseFloat(css['max-height']);
      const left = Number.parseFloat(css.left), width = Number.parseFloat(css.width);
      assert.ok(top >= visual.offsetTop + 12);
      assert.ok(top + height <= visual.offsetTop + visual.height - 12);
      assert.ok(left >= visual.offsetLeft + 12);
      assert.ok(left + width <= visual.offsetLeft + visual.width - 12);
      assert.equal(css['overflow-y'], 'auto');
    }
    checkBounds();
    visual.offsetTop = 15;
    visual.width = 320;
    visual.height = 180;
    listeners.get('visual:resize')();
    checkBounds();
    cleanup();
    assert.equal(listeners.size, 0);
    assert.equal(disconnected, true);
  }
});

test('Together paste accepts pinned relay invitations and rejects untrusted relays on Android and Desktop', async () => {
  const protocol = loadModule('apps/desktop/web/src/lib/shared/together.ts');
  const invitation = 'seaow-listen://together.seaow.com/BN2G-XFRUK';
  assert.equal(protocol.parseInvite('seaow-listen://evil.example/BN2G-XFRUK'), null);
  for (const isAndroid of [true, false]) {
    const joined = [];
    const { ctx } = context(togetherFile, ['join', 'pasted'], {
      isAndroid, busy: false, code: '', invalid: false, parseInvite: protocol.parseInvite,
      together: { join: async text => { joined.push(protocol.parseInvite(text).server); return true; } }
    });
    ctx.pasted({ clipboardData: { getData: () => invitation }, preventDefault() {} });
    await Promise.resolve();
    assert.equal(joined[0], 'wss://together.seaow.com');
  }
});

test('Together rejects repeat Enter and paste while an Android join is pending', async () => {
  const pending = deferred();
  let joins = 0, prevented = 0;
  const { ctx } = context(togetherFile, ['join', 'pasted'], {
    isAndroid: true, busy: false, code: 'BN2G-XFRUK', invalid: false,
    parseInvite() { assert.fail('must not parse a second invitation while busy'); },
    together: { join: () => { joins++; return pending.promise; } }
  });
  const first = ctx.join();
  await ctx.join();
  ctx.pasted({ preventDefault() { prevented++; } });
  assert.equal(joins, 1);
  assert.equal(prevented, 1);
  assert.equal(ctx.busy, true);
  pending.resolve(true);
  await first;
  assert.equal(ctx.busy, false);
  assert.equal(ctx.code, '');
});

test('Android sign-in blocks a second tap and permits retry after cancellation', async () => {
  let calls = 0;
  const opening = deferred();
  // LoginPage delegates duplicate prevention to the real account store. Exercise that store
  // instead of a counter-only login mock which has no busy guard of its own.
  const accountFile = 'apps/desktop/web/src/lib/shared/auth.svelte.ts';
  const accountSource = read(accountFile);
  const ast = ts.createSourceFile(accountFile, accountSource, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const accountClass = ast.statements.find(node => ts.isClassDeclaration(node) && node.name?.text === 'Account');
  assert.ok(accountClass, 'the actual account store must be present');
  const accountContext = vm.createContext({ $state: value => value, inTauri: true, isAndroid: true,
    require(name) {
      assert.equal(name, '@tauri-apps/api/core');
      return { invoke(command) { assert.equal(command, 'auth_login'); calls++; return opening.promise; } };
    }
  });
  vm.runInContext(transpile(accountClass.getText(ast) + '\nglobalThis.testAuth = new Account();'), accountContext);
  const auth = accountContext.testAuth;
  const { ctx } = context(loginFile, ['signIn'], { isAndroid: true, auth });
  ctx.signIn(); ctx.signIn();
  await new Promise(setImmediate);
  assert.equal(calls, 1);
  assert.equal(auth.busy, true);
  opening.resolve();
  await new Promise(setImmediate);
  auth.cancelBusy();
  ctx.signIn();
  await new Promise(setImmediate);
  assert.equal(calls, 2);
  ctx.isAndroid = false;
  accountContext.isAndroid = false;
  ctx.signIn();
  await new Promise(setImmediate);
  assert.equal(calls, 2, 'Desktop dispatch also uses the account busy guard');
  auth.cancelBusy();
  ctx.signIn();
  await new Promise(setImmediate);
  assert.equal(calls, 3, 'Desktop permits a fresh dispatch after cancellation');
});

function gateContext(isAndroid = true) {
  let switches = 0, retries = 0;
  const auth = { gate: 'premium', busy: false, allowed: false, switchAccount() { switches++; this.busy = true; } };
  const result = context(gateFile, ['close', 'switchAccount'], { isAndroid, auth, player: { retry() { retries++; } } }, true);
  return { ...result, auth, switches: () => switches, retries: () => retries };
}

test('Android Premium account switch keeps the gate until success and retries playback once', () => {
  const fixture = gateContext();
  fixture.ctx.switchAccount(); fixture.ctx.switchAccount();
  assert.equal(fixture.switches(), 1);
  assert.equal(fixture.auth.gate, 'premium');
  fixture.effects[0]();
  assert.equal(fixture.retries(), 0);
  fixture.auth.busy = false;
  fixture.auth.allowed = true;
  fixture.effects[0](); fixture.effects[0]();
  assert.equal(fixture.auth.gate, null);
  assert.equal(fixture.retries(), 1);
});

test('Cancelled Android account switch keeps the explanation closable; Desktop still closes immediately', () => {
  const fixture = gateContext();
  fixture.ctx.switchAccount();
  fixture.auth.busy = false;
  fixture.effects[0]();
  assert.equal(fixture.auth.gate, 'premium');
  assert.equal(fixture.retries(), 0);
  fixture.ctx.close();
  assert.equal(fixture.auth.gate, null);
  const desktop = gateContext(false);
  desktop.ctx.switchAccount();
  assert.equal(desktop.auth.gate, null);
  assert.equal(desktop.switches(), 1);
});
