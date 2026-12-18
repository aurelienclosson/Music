// Exercise the actual Desktop shortcut dispatcher without a native video/audio engine.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import ts from 'typescript';

const source = await readFile(new URL('../src/lib/desktop/videoShortcuts.ts', import.meta.url), 'utf8');
const compiled = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
const { videoWindowShortcut: shortcut } = await import(`data:text/javascript;base64,${Buffer.from(compiled).toString('base64')}`);
const ready = { fullscreen: false, mediaAvailable: true, qualityOpen: false };
const key = (value, extra = {}) => ({ key: value, target: null, defaultPrevented: false, repeat: false, isComposing: false, altKey: false, ctrlKey: false, metaKey: false, ...extra });
const target = (control, surface = false) => ({ closest: (selector) => selector === '[data-video-surface]' ? (surface ? {} : null) : (control ? {} : null) });

test('Space and F act once on the video background', () => {
  assert.equal(shortcut(key(' '), ready), 'toggle');
  assert.equal(shortcut(key('F'), ready), 'fullscreen');
  assert.equal(shortcut(key(' ', { repeat: true }), ready), null);
});

test('buttons, sliders and quality choices keep ownership of Space and F', () => {
  for (const value of [' ', 'F']) assert.equal(shortcut(key(value, { target: target(true) }), ready), null);
});

test('the focused video surface supports Enter, Space and F', () => {
  const surface = target(true, true);
  assert.equal(shortcut(key('Enter', { target: surface }), ready), 'toggle');
  assert.equal(shortcut(key(' ', { target: surface }), ready), 'toggle');
  assert.equal(shortcut(key('f', { target: surface }), ready), 'fullscreen');
  assert.equal(shortcut(key('Enter'), ready), null);
});

test('modified, composing and already handled keys never trigger a second command', () => {
  for (const flag of ['ctrlKey', 'altKey', 'metaKey', 'isComposing', 'defaultPrevented']) {
    assert.equal(shortcut(key(' ', { [flag]: true }), ready), null);
    assert.equal(shortcut(key('F', { [flag]: true }), ready), null);
  }
});

test('playback and entering fullscreen are unavailable without a video', () => {
  const empty = { ...ready, mediaAvailable: false };
  assert.equal(shortcut(key(' '), empty), null);
  assert.equal(shortcut(key('f'), empty), null);
  assert.equal(shortcut(key('Escape'), { ...empty, fullscreen: true }), 'exit-fullscreen');
});

test('Escape closes a quality menu before leaving fullscreen', () => {
  assert.equal(shortcut(key('Escape'), { ...ready, qualityOpen: true, fullscreen: true }), 'close-quality');
  assert.equal(shortcut(key('Escape'), { ...ready, fullscreen: true }), 'exit-fullscreen');
  assert.equal(shortcut(key('Escape'), ready), null);
});
