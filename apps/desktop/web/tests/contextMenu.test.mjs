// Exercises the real menu store and component handlers with only their DOM boundary replaced.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import ts from 'typescript';

const root = new URL('../', import.meta.url);
const storeSource = await readFile(new URL('src/lib/shared/menu.svelte.ts', root), 'utf8');
const component = await readFile(new URL('src/lib/components/shared/ui/ContextMenu.svelte', root), 'utf8');
const script = component.match(/<script[^>]*>([\s\S]*?)<\/script>/)[1];
const ast = ts.createSourceFile('ContextMenu.ts', script, ts.ScriptTarget.ESNext, true);
const names = new Set(['visibleRows', 'focusAfterPlacement', 'focusSubmenuAfterPlacement', 'deactivatePanels', 'dismissDesktop', 'focusTrigger', 'openFly', 'choose', 'closeFly', 'onDesktopKey']);
const handlers = ast.statements.filter((node) => ts.isFunctionDeclaration(node) && names.has(node.name.text)).map((node) => node.getText(ast)).join('\n');
const compiled = ts.transpileModule(storeSource.replace(/^import .*;$/gm, '').replace(/export /g, '') + '\n' + handlers + '\nglobalThis.state = menu;', {
  compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.None }
}).outputText;

function setup() {
  let document;
  class Element {
    constructor(name, values = {}) {
      Object.assign(this, { name, dataset: {}, children: [], isConnected: true, focusable: true, inert: false, attributes: {}, focusCount: 0 }, values);
    }
    closest(selector) {
      if (selector === '[data-dialog-id]') return this.owner ?? null;
      if (selector === '[data-dialog-owner]') return this.portal ?? null;
      if (selector === '.dialog-scrim') return this.scrim ?? null;
      if (selector === '[role="menu"]') return this.menu ?? null;
      if (selector === '[inert]') return this.inert ? this : null;
      return selector.includes('button') && this.focusable ? this : null;
    }
    getAttribute(name) { return this.attributes[name] ?? null; }
    getBoundingClientRect() { return { left: 40, right: 120, top: 24, bottom: 64, width: 80, height: 40 }; }
    querySelectorAll() { return this.children; }
    contains(node) { return node === this || this.children.some((child) => child.contains(node)); }
    focus() { document.activeElement = this; this.focusCount += 1; }
  }
  const body = new Element('body', { focusable: false });
  const owners = [];
  document = { body, activeElement: body, querySelectorAll: () => owners };
  const frames = [];
  const state = Object.assign((value) => value, { raw: (value) => value });
  const context = vm.createContext({
    $state: state, Element, HTMLElement: Element, document,
    getComputedStyle: (element) => ({ zIndex: String(element.zIndex ?? 'auto') }),
    requestAnimationFrame: (fn) => frames.push(fn), clearTimeout, tick: async () => {},
    desktop: () => true, itemKey: (item) => item.id ?? item.label,
    panel: undefined, side: undefined, fly: null, flyFocusPending: false,
    focusLocation: null, closeTimer: undefined, items: []
  });
  vm.runInContext(compiled, context);
  const trigger = new Element('trigger');
  const panel = context.panel = new Element('root menu');
  const side = context.side = new Element('submenu');
  const rows = (labels, nested = false) => labels.map((label, i) => new Element(label, { dataset: { i: String(i), menuKey: label }, menu: nested ? side : panel }));
  const open = (items = [{ label: 'One' }, { label: 'Two' }, { label: 'Three' }]) => {
    context.state.openFrom(items, trigger);
    context.items = items;
    panel.children = rows(items.map((item) => item.id ?? item.label));
    return panel.children;
  };
  const event = (key, extra = {}) => ({ key, defaultPrevented: false, stopped: false, immediate: false,
    preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this.stopped = true; },
    stopImmediatePropagation() { this.immediate = true; }, ...extra });
  return { context, menu: context.state, Element, document, owners, trigger, panel, side, rows, open, event, flush: () => { while (frames.length) frames.shift()(); } };
}

test('menu captures its original trigger, dialog owner and a layer above that dialog', () => {
  const h = setup();
  const owner = new h.Element('dialog', { attributes: { 'data-dialog-id': 'settings' }, scrim: new h.Element('scrim', { zIndex: 130 }) });
  h.trigger.owner = owner;
  h.open();
  assert.equal(h.menu.trigger, h.trigger);
  assert.equal(h.menu.ownerId, 'settings');
  assert.equal(h.menu.layer, 140);
  assert.equal(h.menu.anchor.align, 'end');
  assert.equal(h.menu.anchor.y, 68);
});

test('explicit ownership and opening the same source create a fresh menu session', () => {
  const h = setup();
  h.owners.push(new h.Element('dialog', { attributes: { 'data-dialog-id': 'custom' }, scrim: new h.Element('scrim', { zIndex: 160 }) }));
  const items = [];
  h.menu.openFrom(items, h.trigger, { ownerId: 'custom' });
  const version = h.menu.openVersion;
  h.menu.openFrom(items, h.trigger, { ownerId: 'custom' });
  assert.equal(h.menu.openVersion, version + 1);
  assert.equal(h.menu.ownerId, 'custom');
  assert.equal(h.menu.layer, 170);
});

test('dismissal restores focus but an older dismissal cannot steal it from a new menu', () => {
  const h = setup();
  const rows = h.open(); rows[0].focus();
  h.menu.close({ restoreFocus: true }); h.flush();
  assert.equal(h.document.activeElement, h.trigger);
  h.open()[0].focus();
  h.menu.close({ restoreFocus: true });
  const other = new h.Element('other trigger');
  h.menu.openFrom([], other); other.focus(); h.flush();
  assert.equal(h.document.activeElement, other);
});

test('selection restores the original trigger before opening a new dialog and makes outgoing panels inert', () => {
  const h = setup();
  h.open()[0].focus();
  const dialog = new h.Element('new dialog');
  let captured;
  h.context.choose({ label: 'Settings', onselect() { captured = h.document.activeElement; dialog.focus(); } }, 0, h.panel.children[0]);
  h.flush();
  assert.equal(captured, h.trigger);
  assert.equal(h.document.activeElement, dialog);
  assert.equal(h.menu.items, null);
  assert.equal(h.panel.inert, true);
  assert.equal(h.side.inert, true);
});

test('Home, End and wrapping arrows navigate the actual menu rows', () => {
  const h = setup(); const rows = h.open(); rows[1].focus();
  h.context.onDesktopKey(h.event('End')); assert.equal(h.document.activeElement, rows[2]);
  h.context.onDesktopKey(h.event('ArrowDown')); assert.equal(h.document.activeElement, rows[0]);
  h.context.onDesktopKey(h.event('ArrowUp')); assert.equal(h.document.activeElement, rows[2]);
  h.context.onDesktopKey(h.event('Home')); assert.equal(h.document.activeElement, rows[0]);
});

test('Escape first returns from submenu and then closes only the root menu', () => {
  const h = setup(); const rows = h.open();
  h.context.fly = { item: h.context.items[1], index: 1 };
  h.side.children = h.rows(['Child'], true); h.side.children[0].focus();
  const first = h.event('Escape'); h.context.onDesktopKey(first);
  assert.equal(h.document.activeElement, rows[1]);
  assert.notEqual(h.menu.items, null);
  assert.equal(first.immediate, true);
  const second = h.event('Escape'); h.context.onDesktopKey(second); h.flush();
  assert.equal(h.menu.items, null);
  assert.equal(h.document.activeElement, h.trigger);
  assert.equal(second.immediate, true);
});

test('Tab dismisses and focuses the trigger synchronously before native Tab navigation', () => {
  const h = setup(); h.open()[1].focus(); const event = h.event('Tab');
  h.context.onDesktopKey(event);
  assert.equal(h.menu.items, null);
  assert.equal(h.document.activeElement, h.trigger);
  assert.equal(h.panel.inert, true);
  assert.equal(event.defaultPrevented, false);
});

test('a dynamic source preserves focus, including when the focused DOM row is replaced', () => {
  const h = setup(); const rows = h.open(); rows[1].focus();
  h.context.focusLocation = { nested: false, key: 'Two', index: 1 };
  h.context.focusAfterPlacement(h.panel, false);
  assert.equal(h.document.activeElement, rows[1]);
  rows[1].isConnected = false; h.document.activeElement = h.document.body;
  h.panel.children = h.rows(['New first', 'One', 'Two', 'Three']);
  h.context.focusAfterPlacement(h.panel, false);
  assert.equal(h.document.activeElement, h.panel.children[2]);
});

test('keyboard submenu opening waits for asynchronously supplied rows without losing the request', () => {
  const h = setup(); const rows = h.open([{ label: 'Playlists', submenu: () => [] }]); rows[0].focus();
  h.context.onDesktopKey(h.event('ArrowRight'));
  assert.equal(h.context.flyFocusPending, true);
  h.context.focusSubmenuAfterPlacement(true);
  assert.equal(h.document.activeElement, h.side);
  assert.equal(h.context.flyFocusPending, true);
  h.side.children = h.rows(['Playlist arrived'], true);
  h.context.focusSubmenuAfterPlacement(true);
  assert.equal(h.document.activeElement, h.side.children[0]);
  assert.equal(h.context.flyFocusPending, false);
});

test('composing text and modified shortcuts do not move focus or dismiss menus', () => {
  const h = setup(); const rows = h.open(); rows[0].focus();
  h.context.onDesktopKey(h.event('Escape', { isComposing: true }));
  h.context.onDesktopKey(h.event('End', { ctrlKey: true }));
  assert.notEqual(h.menu.items, null);
  assert.equal(h.document.activeElement, rows[0]);
});
