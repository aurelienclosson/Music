// Exercise the real popup scripts with DOM/service boundaries, without rendering or snapshotting CSS.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { test } from 'node:test';
import { compileModule } from 'svelte/compiler';
import { effect_root, flush } from 'svelte/internal/client';
import ts from 'typescript';

const settle = () => new Promise((resolve) => setImmediate(resolve));
const deferred = () => {
  let resolve;
  const promise = new Promise((ok) => { resolve = ok; });
  return { promise, resolve };
};

function dom() {
  const document = { activeElement: null };
  class Element {
    constructor(name, role) {
      this.name = name;
      this.role = role;
      this.children = [];
      this.attributes = new Map();
      this.scrollHeight = 200;
    }
    appendChild(child) { this.children.push(child); return child; }
    contains(node) { return this === node || this.children.some((child) => child.contains(node)); }
    matches(selector) {
      return selector.split(',').some((part) => {
        const value = part.trim();
        const attribute = value.match(/^\[([\w-]+)(?:="([^"]*)")?\]$/);
        if (attribute) return this.hasAttribute(attribute[1]) && (attribute[2] === undefined || this.getAttribute(attribute[1]) === attribute[2]);
        return value === this.name;
      });
    }
    descendants() { return this.children.flatMap((child) => [child, ...child.descendants()]); }
    querySelector() { return this.descendants().find((node) => node.name === 'button'); }
    querySelectorAll(selector) {
      return this.descendants().filter((node) => selector.includes('role="menuitem"')
        ? node.role === 'menuitem'
        : ['button', 'input', 'a'].includes(node.name) && !node.hasAttribute('disabled'));
    }
    hasAttribute(name) { return this.attributes.has(name); }
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    removeAttribute(name) { this.attributes.delete(name); }
    getClientRects() { return [{}]; }
    getBoundingClientRect() { return { top: 20, bottom: 64, left: 700, right: 744 }; }
    closest() { return null; }
    scrollIntoView() {}
    focus() { document.activeElement = this; }
  }
  document.body = new Element('body');
  const root = document.body.appendChild(new Element('root'));
  const trigger = root.appendChild(new Element('button'));
  const panel = document.body.appendChild(new Element('panel'));
  const first = panel.appendChild(new Element('button', 'menuitem'));
  const disabled = panel.appendChild(new Element('button', 'menuitem'));
  disabled.setAttribute('disabled', '');
  const last = panel.appendChild(new Element('button', 'menuitem'));
  const outside = document.body.appendChild(new Element('button'));
  trigger.focus();
  return { Element, document, root, trigger, panel, first, last, outside };
}

function key(key, target, modifiers = {}) {
  return {
    key, target, defaultPrevented: false, stopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopImmediatePropagation() { this.stopped = true; },
    stopPropagation() { this.stopped = true; },
    ...modifiers
  };
}

async function loadPopup(kind, scene, togetherOverrides = {}) {
  const relative = kind === 'menu' ? 'Popover' : 'TogetherButton';
  const file = new URL(`../src/lib/components/shared/ui/${relative}.svelte`, import.meta.url);
  const input = await readFile(file, 'utf8');
  // Component props are a boundary; the event handlers and Svelte state below remain the real source.
  let script = input.match(/<script[^>]*>([\s\S]*?)<\/script>/)[1]
    .replaceAll('$props.id()', "'test-popup'")
    .replaceAll('$props()', '{}');
  // A bound component prop is reactive in the renderer; represent that same state in module mode.
  if (kind === 'menu') script = script.replace('open = $bindable(false),', '') + '\nlet open = $state(false);';
  const exports = kind === 'menu'
    ? 'export const controller = { onKey, onPress, toggle, close, attach(anchor, menu) { root = anchor; panel = menu; }, get open() { return open; } };'
    : 'export const controller = { onKey, outside, toggle, close, invite, join, pasted, joinKey, attach(anchor, menu, button) { root = anchor; panel = menu; triggerButton = button; }, get open() { return open; }, get busy() { return busy; } };';
  const code = compileModule(ts.transpileModule(`${script}\n${exports}`, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
  }).outputText, { filename: file.pathname, generate: 'client' }).js.code;
  const together = { active: false, members: [], problem: '', status: 'off', ...togetherOverrides };
  const mocks = {
    svelte: { onDestroy: () => {}, tick: async () => { await Promise.resolve(); flush(); } },
    '#lib/mobile/back.ts': { registerMobileOverlay: () => () => {} },
    '#lib/mobile/viewport.ts': {
      visibleViewport: () => ({ left: 0, top: 0, right: 1024, bottom: 768, width: 1024, height: 768 }),
      fitMobileMenu: () => ({ left: 400, top: 80, width: 340, maxHeight: 400 })
    },
    '#lib/shared/settings.ts': { isAndroid: false },
    '#lib/shared/together.svelte.ts': { together },
    '#lib/shared/together.ts': { parseInvite: (text) => text.includes('ABCD-EFGHJ') ? { code: 'ABCD-EFGHJ', server: 'wss://relay.example' } : null },
    '#lib/shared/auth.svelte.ts': { auth: {} },
    '#lib/shared/i18n.svelte.ts': { t: (text) => text }
  };
  const window = { innerWidth: 1024, innerHeight: 768, addEventListener() {}, removeEventListener() {} };
  const context = vm.createContext({
    console, window, document: scene.document, Node: scene.Element, HTMLElement: scene.Element,
    MutationObserver: class { observe() {} disconnect() {} },
    requestAnimationFrame: (callback) => setTimeout(callback, 0), cancelAnimationFrame: clearTimeout
  });
  const modules = new Map();
  const module = new vm.SourceTextModule(code, { context, identifier: file.href });
  await module.link(async (name) => {
    if (modules.has(name)) return modules.get(name);
    const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : undefined);
    if (!values) throw new Error(`Missing boundary mock: ${name}`);
    const boundary = new vm.SyntheticModule(Object.keys(values), function () {
      for (const [name, value] of Object.entries(values)) this.setExport(name, value);
    }, { context, identifier: name });
    modules.set(name, boundary);
    return boundary;
  });
  let evaluated;
  const destroy = effect_root(() => { evaluated = module.evaluate(); });
  await evaluated;
  flush();
  const controller = module.namespace.controller;
  controller.attach(scene.root, scene.panel, scene.trigger);
  flush();
  return { controller, destroy };
}

test('account menu keyboard skips disabled actions and Escape returns to its trigger', async () => {
  const scene = dom();
  const { controller, destroy } = await loadPopup('menu', scene);
  try {
    controller.onKey(key('ArrowDown', scene.trigger));
    flush(); await settle();
    assert.equal(scene.document.activeElement, scene.first);
    controller.onKey(key('ArrowDown', scene.first));
    assert.equal(scene.document.activeElement, scene.last);
    controller.onKey(key('Home', scene.last));
    assert.equal(scene.document.activeElement, scene.first);
    controller.onKey(key('End', scene.first));
    assert.equal(scene.document.activeElement, scene.last);
    const escape = key('Escape', scene.last);
    controller.onKey(escape);
    assert.equal(controller.open, false);
    assert.equal(scene.document.activeElement, scene.trigger);
    assert.equal(escape.defaultPrevented, true);
    assert.equal(escape.stopped, true);
    assert.equal(scene.panel.hasAttribute('inert'), true);
  } finally { destroy(); }
});

test('account menu ignores another surface Escape and leaves natural Tab movement intact', async () => {
  const scene = dom();
  const { controller, destroy } = await loadPopup('menu', scene);
  try {
    controller.onKey(key('ArrowUp', scene.trigger));
    flush(); await settle();
    assert.equal(scene.document.activeElement, scene.last);
    const unrelated = key('Escape', scene.outside);
    controller.onKey(unrelated);
    assert.equal(controller.open, true);
    assert.equal(unrelated.defaultPrevented, false);
    const tab = key('Tab', scene.last);
    controller.onKey(tab);
    assert.equal(controller.open, false);
    assert.equal(tab.defaultPrevented, false);
    assert.equal(scene.document.activeElement, scene.trigger);
    controller.toggle();
    scene.outside.focus();
    controller.onPress({ target: scene.outside });
    assert.equal(controller.open, false);
    assert.equal(scene.document.activeElement, scene.outside);
  } finally { destroy(); }
});

test('listen together preserves a pasted custom relay invitation and prevents duplicate joins', async () => {
  const scene = dom();
  const joining = deferred();
  const received = [];
  const { controller, destroy } = await loadPopup('together', scene, {
    join: (text) => { received.push(text); return joining.promise; }
  });
  try {
    const text = 'seaow-listen://together.seaow.com/ABCD-EFGHJ';
    let prevented = 0;
    const paste = () => ({ clipboardData: { getData: () => text }, preventDefault: () => { prevented++; } });
    controller.pasted(paste());
    controller.pasted(paste());
    controller.joinKey(key('Enter', scene.first));
    assert.deepEqual(received, [text]);
    assert.equal(controller.busy, true);
    assert.equal(prevented, 2);
    joining.resolve(true);
    await settle();
    assert.equal(controller.busy, false);
  } finally { destroy(); }
});

test('listen together stays non-modal and restores focus only for its own dismissal', async () => {
  const scene = dom();
  const { controller, destroy } = await loadPopup('together', scene);
  try {
    controller.toggle();
    flush(); await settle();
    assert.equal(scene.document.activeElement, scene.panel);
    scene.last.focus();
    const tab = key('Tab', scene.last);
    controller.onKey(tab);
    assert.equal(controller.open, false);
    assert.equal(tab.defaultPrevented, false);
    assert.equal(scene.document.activeElement, scene.trigger);
    controller.toggle();
    flush(); await settle();
    const unrelated = key('Escape', scene.outside);
    controller.onKey(unrelated);
    assert.equal(controller.open, true);
    const escape = key('Escape', scene.panel);
    controller.onKey(escape);
    assert.equal(controller.open, false);
    assert.equal(escape.defaultPrevented, true);
    assert.equal(escape.stopped, true);
    assert.equal(scene.document.activeElement, scene.trigger);
    controller.toggle();
    scene.outside.focus();
    controller.outside({ target: scene.outside });
    assert.equal(scene.document.activeElement, scene.outside);
  } finally { destroy(); }
});
