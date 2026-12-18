const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const { test } = require('node:test');
const { createRequire } = require('node:module');

const repo = path.resolve(__dirname, '../../..');
const requireUi = createRequire(path.join(repo, 'apps/desktop/web/package.json'));
const ts = requireUi('typescript');
const { compile, parse } = requireUi('svelte/compiler');
const file = path.join(repo, 'apps/desktop/web/src/lib/components/mobile/layout/MobileNav.svelte');
const source = fs.readFileSync(file, 'utf8');
const script = source.match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
const ast = ts.createSourceFile(file, script, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
const names = new Set([
  'NavDrag', 'track', 'drag', 'dragPosition', 'settlingIndex', 'suppressClickUntil',
  'pendingHref', 'navigationAttempt', 'lastLocation', 'destroyed', 'closeOverlays',
  'plainActivation', 'positionAt', 'cancelGesture', 'onPointerDown', 'onPointerMove',
  'onPointerUp', 'onPointerCancel', 'onLostPointerCapture', 'onPointerLeave', 'onWindowPointerDown',
  'onVisibilityChange', 'onClickCapture', 'onLinkClick', 'navigateTo'
]);
const declarations = ast.statements.filter(node =>
  (node.name && names.has(node.name.getText(ast))) ||
  (ts.isVariableStatement(node) && node.declarationList.declarations.some(d => names.has(d.name.getText(ast)))) ||
  (ts.isExpressionStatement(node) && ts.isCallExpression(node.expression) &&
    ['beforeNavigate', '$effect', 'onDestroy'].includes(node.expression.expression.getText(ast)))
).map(node => node.getText(ast)).join('\n');
const js = ts.transpileModule(declarations, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None }
}).outputText;
const drain = () => new Promise(resolve => setImmediate(resolve));
function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

// Execute production handlers with explicit browser state. Releasing capture emits
// lostpointercapture synchronously, exposing reset-order bugs instead of hiding them.
function harness({ href = '/', gotoImpl = () => Promise.resolve(), width = 300 } = {}) {
  let now = 1000, measured = 0;
  const effects = [], before = [], destructors = [], navigations = [];
  const ui = { expanded: false, libraryOpen: false, panel: null };
  const page = { url: new URL(href, 'http://tauri.localhost') };
  const bounds = { left: 100, right: 100 + width, top: 600, bottom: 650, width, height: 50 };
  const captures = new Set();
  const owner = {
    captures: 0, releases: 0, failCapture: false,
    setPointerCapture(id) {
      if (this.failCapture) throw Error('pointer detached');
      captures.add(id); this.captures++;
      // Touch implicitly captures the initial SVG/link. Moving capture to nav
      // produces a bubbling lost event from that child, not from nav itself.
      ctx.onLostPointerCapture({ pointerId: id, target: { tagName: 'path' }, currentTarget: owner });
    },
    hasPointerCapture(id) { return captures.has(id); },
    releasePointerCapture(id) {
      captures.delete(id); this.releases++;
      ctx.onLostPointerCapture({ pointerId: id, target: owner, currentTarget: owner, type: 'lostpointercapture' });
    }
  };
  const ctx = vm.createContext({
    $state: value => value, $effect: fn => effects.push(fn), untrack: fn => fn(),
    beforeNavigate: fn => before.push(fn), onDestroy: fn => destructors.push(fn),
    URL, Promise, Date: { now: () => now }, page, ui, drawerOpen: false,
    links: ['/', '/search', '/library'].map(value => ({ href: value })),
    goto(value) { navigations.push(value); return gotoImpl(value); },
    trackElement: { getBoundingClientRect() { measured++; return { ...bounds }; } }
  });
  vm.runInContext(js, ctx);
  vm.runInContext('track = trackElement', ctx);
  const flushEffects = () => {
    ctx.drawerOpen = (ui.libraryOpen || !!ui.panel) && !ui.expanded;
    for (const effect of effects) effect();
  };
  flushEffects();
  const event = (extra = {}) => ({
    pointerId: 1, pointerType: 'touch', isPrimary: true, button: 0, buttons: 1,
    ctrlKey: false, metaKey: false, shiftKey: false, altKey: false,
    clientX: 160, clientY: 625, detail: 1, cancelable: true,
    currentTarget: owner, target: owner, defaultPrevented: false, propagationStopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.propagationStopped = true; }, ...extra
  });
  return {
    ctx, ui, page, owner, bounds, navigations, event, flushEffects,
    state: () => vm.runInContext('({drag, dragPosition, settlingIndex, suppressClickUntil, pendingHref, navigationAttempt, destroyed})', ctx),
    measured: () => measured,
    tick: ms => { now += ms; },
    begin: (extra = {}) => ctx.onPointerDown(event(extra)),
    move: (clientX, extra = {}) => { const e = event({ clientX, ...extra }); ctx.onPointerMove(e); return e; },
    up: (clientX, extra = {}) => ctx.onPointerUp(event({ clientX, ...extra })),
    before: href => before.forEach(fn => fn({ to: href ? { url: new URL(href, page.url) } : null })),
    destroy: () => destructors.forEach(fn => fn())
  };
}

test('Mobile navigation compiles and binds real links and gesture cleanup', () => {
  assert.deepEqual(compile(source, { filename: file, generate: 'client' }).warnings, []);
  const nodes = [];
  function visit(value) {
    if (!value || typeof value !== 'object') return;
    if (value.attributes) nodes.push(value);
    for (const child of Object.values(value)) {
      if (Array.isArray(child)) child.forEach(visit);
      else if (child && typeof child === 'object') visit(child);
    }
  }
  visit(parse(source, { modern: true }).fragment);
  const attr = (node, name) => node.attributes.find(a => a.name === name);
  const handler = (node, name) => {
    const value = attr(node, name)?.value;
    return (Array.isArray(value) ? value[0] : value)?.expression?.name;
  };
  const nav = nodes.find(n => n.name === 'nav');
  assert.equal(handler(nav, 'onpointerup'), 'onPointerUp');
  assert.equal(handler(nav, 'onlostpointercapture'), 'onLostPointerCapture');
  assert.equal(handler(nav, 'onclickcapture'), 'onClickCapture');
  const link = nodes.find(n => n.name === 'a');
  assert.ok(attr(link, 'href'));
  assert.ok(attr(link, 'aria-current'));
  assert.equal(handler(link, 'onclick'), 'onLinkClick');
  const win = nodes.find(n => n.type === 'SvelteWindow');
  assert.equal(handler(win, 'onresize'), 'cancelGesture');
  assert.equal(handler(win, 'onblur'), 'cancelGesture');
});

test('A short tap keeps native link activation and closes overlays only on click', async () => {
  const h = harness();
  h.ui.libraryOpen = true; h.ui.panel = 'queue';
  h.begin();
  const moved = h.move(164);
  h.up(164);
  assert.equal(h.owner.captures, 0);
  assert.equal(moved.defaultPrevented, false);
  assert.equal(h.ui.libraryOpen, true);
  const click = h.event();
  h.ctx.onClickCapture(click); h.ctx.onLinkClick(click);
  assert.equal(click.defaultPrevented, false);
  assert.equal(h.ui.libraryOpen, false);
  assert.equal(h.ui.panel, null);
  await drain();
  assert.deepEqual(h.navigations, []);
});

test('Drag preserves grip offset, tracks continuously and navigates once on release', async () => {
  const pending = deferred();
  const h = harness({ gotoImpl: () => pending.promise });
  h.begin(); // The finger is 10 px to the right of slot zero's center.
  assert.equal(h.move(201).defaultPrevented, true);
  assert.ok(Math.abs(h.state().dragPosition - 0.41) < 1e-9);
  h.move(285);
  assert.equal(h.state().dragPosition, 1.25);
  assert.equal(h.owner.captures, 1);
  assert.equal(h.measured(), 1);
  assert.deepEqual(h.navigations, []);
  h.up(360); h.up(360);
  assert.equal(h.state().drag, null);
  assert.equal(h.state().settlingIndex, 2);
  assert.equal(h.owner.releases, 1);
  await drain();
  assert.deepEqual(h.navigations, ['/library']);
  pending.resolve(); await drain();
  assert.equal(h.state().settlingIndex, null);
});

test('Selection is bounded to the first and last link', () => {
  const h = harness();
  h.begin(); h.move(-1000);
  assert.equal(h.state().dragPosition, 0);
  h.move(3000);
  assert.equal(h.state().dragPosition, 2);
  h.ctx.cancelGesture();
});

test('Cancel, lost capture, backgrounding and resize cleanup never navigate', async () => {
  const cancellations = [
    h => h.ctx.onPointerCancel(h.event({ type: 'pointercancel' })),
    h => h.ctx.onLostPointerCapture(h.event({ type: 'lostpointercapture' })),
    h => h.ctx.onVisibilityChange({ currentTarget: { visibilityState: 'hidden' } }),
    h => h.ctx.cancelGesture()
  ];
  for (const cancel of cancellations) {
    const h = harness();
    h.begin(); h.move(330); cancel(h); h.up(330);
    await drain();
    assert.equal(h.state().drag, null);
    assert.equal(h.state().dragPosition, null);
    assert.equal(h.owner.hasPointerCapture(1), false);
    assert.deepEqual(h.navigations, []);
  }
});

test('Bubbling loss of implicit child capture keeps drag; actual nav capture loss cancels it', async () => {
  const h = harness(); h.begin(); h.move(260);
  const child = { tagName: 'path' };
  h.ctx.onLostPointerCapture(h.event({ target: child }));
  assert.equal(h.state().drag.dragging, true);
  assert.equal(h.owner.hasPointerCapture(1), true);
  h.move(360);
  assert.equal(h.state().dragPosition, 2);
  h.ctx.onLostPointerCapture(h.event({ target: h.owner }));
  h.up(460); await drain();
  assert.equal(h.state().drag, null);
  assert.equal(h.owner.hasPointerCapture(1), false);
  assert.deepEqual(h.navigations, []);
  h.begin(); h.move(260);
  h.ctx.onPointerCancel(h.event({ target: child }));
  assert.equal(h.state().drag, null, 'pointercancel from a child still cancels the gesture');
});

test('Interrupted pending gestures suppress a possible native click without closing overlays', () => {
  for (const cancel of [
    h => h.move(162, { clientY: 650 }),
    h => h.ctx.onPointerCancel(h.event()),
    h => h.ctx.onPointerLeave(),
    h => h.ctx.onPointerDown(h.event({ pointerId: 2, isPrimary: false })),
    h => h.ctx.onWindowPointerDown(h.event({ pointerId: 2, isPrimary: false }))
  ]) {
    const h = harness(); h.ui.libraryOpen = true; h.ui.panel = 'queue';
    h.begin(); cancel(h); h.up(160);
    const click = h.event({ pointerType: 'mouse' });
    h.ctx.onClickCapture(click); h.ctx.onLinkClick(click);
    assert.equal(click.defaultPrevented, true);
    assert.equal(h.ui.libraryOpen, true);
    assert.equal(h.ui.panel, 'queue');
  }
});

test('Vertical intent, mismatched pointer and failed capture cannot commit', async () => {
  const vertical = harness();
  vertical.begin();
  assert.equal(vertical.move(162, { clientY: 650 }).defaultPrevented, false);
  vertical.up(460); assert.equal(vertical.state().drag, null);
  const mismatch = harness();
  mismatch.begin(); mismatch.move(460, { pointerId: 8 }); mismatch.up(460, { pointerId: 8 });
  assert.equal(mismatch.state().drag.dragging, false);
  mismatch.ctx.cancelGesture();
  const detached = harness();
  detached.owner.failCapture = true;
  detached.begin(); detached.move(460); detached.up(460);
  await drain();
  for (const h of [vertical, mismatch, detached]) assert.deepEqual(h.navigations, []);
});

test('A second finger cancels a drag inside or outside the navigation', async () => {
  for (const where of ['onPointerDown', 'onWindowPointerDown']) {
    const h = harness();
    h.begin(); h.move(330);
    h.ctx[where](h.event({ pointerId: 2, isPrimary: false }));
    h.up(460); h.up(460, { pointerId: 2 });
    await drain();
    assert.equal(h.state().drag, null);
    assert.deepEqual(h.navigations, []);
  }
});

test('Leaving before drag cancels tracking; captured drag survives leave but not distant release', async () => {
  const h = harness();
  h.begin(); h.ctx.onPointerLeave();
  assert.equal(h.state().drag, null);
  h.begin(); h.move(330); h.ctx.onPointerLeave();
  assert.equal(h.state().drag.dragging, true);
  h.up(330, { clientY: 750 });
  await drain();
  assert.deepEqual(h.navigations, []);
  const click = h.event(); h.ctx.onClickCapture(click);
  assert.equal(click.defaultPrevented, true);
});

test('Capture release preserves post-drag suppression without swallowing keyboard or next tap', () => {
  const h = harness();
  h.begin(); h.move(330); h.ctx.cancelGesture();
  const keyboard = h.event({ detail: 0, pointerType: '' });
  h.ctx.onClickCapture(keyboard);
  assert.equal(keyboard.defaultPrevented, false);
  const synthetic = h.event({ detail: 0, pointerType: 'touch' });
  h.ctx.onClickCapture(synthetic);
  assert.equal(synthetic.defaultPrevented, true);
  assert.equal(synthetic.propagationStopped, true);
  const next = h.event(); h.ctx.onClickCapture(next);
  assert.equal(next.defaultPrevented, false);
  h.begin(); h.move(330); h.ctx.cancelGesture();
  h.begin(); h.up(160);
  const tap = h.event(); h.ctx.onClickCapture(tap);
  assert.equal(tap.defaultPrevented, false);
});

test('Unconsumed post-drag suppression expires', () => {
  const h = harness(); h.begin(); h.move(330); h.ctx.cancelGesture();
  h.tick(500);
  const e = h.event(); h.ctx.onClickCapture(e);
  assert.equal(e.defaultPrevented, false);
});

test('Modified and middle clicks keep native behavior and open overlays unchanged', () => {
  for (const modifiers of [{ ctrlKey: true }, { metaKey: true }, { shiftKey: true }, { altKey: true }, { button: 1 }]) {
    const h = harness();
    h.begin(); h.move(330); h.ctx.cancelGesture(); // Browser may omit the synthetic click.
    h.ui.libraryOpen = true; h.ui.panel = 'lyrics';
    h.begin({ pointerType: 'mouse', ...modifiers });
    const e = h.event({ pointerType: 'mouse', ...modifiers });
    h.ctx.onClickCapture(e); h.ctx.onLinkClick(e);
    assert.equal(e.defaultPrevented, false, JSON.stringify(modifiers));
    assert.equal(h.ui.libraryOpen, true);
    assert.equal(h.ui.panel, 'lyrics');
    assert.deepEqual(h.navigations, []);
  }
});

test('Active nested routes and query/hash routes still navigate to their section root', async () => {
  for (const href of ['/library/collection', '/library?filter=downloaded#recent']) {
    const h = harness({ href });
    h.ctx.links[2].on = true;
    h.ctx.navigateTo(2); await drain();
    assert.deepEqual(h.navigations, ['/library']);
  }
  const h = harness({ href: '/library' });
  h.ui.libraryOpen = true; h.ctx.navigateTo(2); await drain();
  assert.deepEqual(h.navigations, []);
  assert.equal(h.ui.libraryOpen, false);
  assert.equal(h.state().settlingIndex, null);
});

test('Rejected navigation restores route-based selection and allows another attempt', async () => {
  const h = harness({ gotoImpl: () => Promise.reject(Error('navigation rejected')) });
  h.ctx.navigateTo(1); await drain();
  assert.deepEqual(h.navigations, ['/search']);
  assert.equal(h.state().pendingHref, null);
  assert.equal(h.state().settlingIndex, null);
  assert.equal(h.page.url.pathname, '/');
  h.ctx.navigateTo(2); await drain();
  assert.deepEqual(h.navigations, ['/search', '/library']);
});

test('Superseded, clicked or destroyed navigation cannot run its queued goto', async () => {
  for (const supersede of [
    h => h.before('/search?q=new'),
    h => h.ctx.onLinkClick(h.event({ detail: 0, pointerType: '' })),
    h => h.destroy()
  ]) {
    const h = harness(); h.ctx.navigateTo(1); supersede(h); await drain();
    assert.deepEqual(h.navigations, []);
  }
});

test('An older completed navigation cannot clear the newer pending indicator', async () => {
  const first = deferred(), second = deferred();
  const h = harness({ gotoImpl: value => value === '/search' ? first.promise : second.promise });
  h.ctx.navigateTo(1); await drain();
  h.ctx.navigateTo(2); await drain();
  first.reject(Error('superseded')); await drain();
  assert.equal(h.state().settlingIndex, 2);
  assert.equal(h.state().pendingHref, 'http://tauri.localhost/library');
  second.resolve(); await drain();
  assert.equal(h.state().settlingIndex, null);
});

test('Route/hash changes, overlays and destruction clear an active gesture', async () => {
  for (const invalidate of [
    h => { h.page.url = new URL('/#changed', h.page.url); h.flushEffects(); },
    h => { h.ui.expanded = true; h.flushEffects(); },
    h => { h.ui.panel = 'queue'; h.flushEffects(); },
    h => h.before('/explore'),
    h => h.destroy()
  ]) {
    const h = harness(); h.begin(); h.move(330); invalidate(h); h.up(330);
    await drain();
    assert.equal(h.state().drag, null);
    assert.deepEqual(h.navigations, []);
  }
});

test('Expanded or hidden navigation cannot start a gesture', () => {
  const expanded = harness(); expanded.ui.expanded = true; expanded.begin();
  assert.equal(expanded.state().drag, null);
  const hidden = harness({ width: 0 }); hidden.begin();
  assert.equal(hidden.state().drag, null);
});
