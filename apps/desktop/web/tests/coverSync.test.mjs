// Execute the real injected webview script against local fetch/XHR/DOM stubs; no account or network.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import vm from 'node:vm';

const rust = await readFile(new URL('../../shell/src/shared/ytm/sync_cover.rs', import.meta.url), 'utf8');
const template = rust.match(/let script = format!\(\s*r#"([\s\S]*?)"#\s*\);/)[1];
const endpoint = 'https://music.youtube.com/youtubei/v1/browse/edit_playlist';
const body = (action = 'ACTION_SET_PLAYLIST_THUMBNAIL', playlistId = 'PLtarget') => JSON.stringify({ playlistId, actions: [{ action }] });

function harness(removing = false) {
  const messages = [];
  const intervals = new Set();
  const timeouts = [];
  let response = new Response(JSON.stringify({ status: 'STATUS_SUCCEEDED' }), { status: 200 });
  let rejection;
  class Xhr {
    constructor() { this.listeners = new Map(); }
    open() {}
    send() {}
    addEventListener(type, callback) { this.listeners.set(type, callback); }
    dispatch(type) { this.listeners.get(type)?.(); }
  }
  class Input { click() {} }
  const location = { hostname: 'music.youtube.com', get href() { return 'https://music.youtube.com/playlist?list=PLtarget'; }, set href(value) { messages.push(value); } };
  const document = { readyState: 'loading', documentElement: null, contains: () => false };
  const window = { addEventListener() {}, getComputedStyle: () => ({ display: 'none', visibility: 'hidden' }), fetch: async () => { if (rejection) throw rejection; return response; } };
  window.top = window;
  const context = vm.createContext({ window, document, location, URL, XMLHttpRequest: Xhr, HTMLInputElement: Input,
    setInterval: (callback) => { intervals.add(callback); return callback; }, clearInterval: (callback) => intervals.delete(callback),
    setTimeout: (callback) => { timeouts.push(callback); return callback; },
    PointerEvent: class {}, MouseEvent: class { constructor(type) { this.type = type; } }
  });
  const script = template.replaceAll('{is_remove}', String(removing)).replaceAll('{image_payload}', JSON.stringify('data:image/jpeg;base64,QQ==')).replaceAll('{playlist_payload}', JSON.stringify('PLtarget')).replaceAll('{{', '{').replaceAll('}}', '}')
    .replace(/\}\)\(\);\s*$/, 'globalThis.control = { coverMutationRequest, classifyCoverResponse, watchForCompletion, waitForNetworkOrClose, triggerClick, start() { mutationStarted = true; }, state() { return { mutationConfirmed, finished }; } }; })();');
  new vm.Script(script, { filename: 'cover-sync-injection.js' }).runInContext(context);
  const control = context.control;
  control.start();
  return { control, window, Xhr, messages, response: (value, status = 200) => { response = new Response(JSON.stringify(value), { status }); }, reject: (error) => { rejection = error; },
    tick: () => { for (const callback of [...intervals]) callback(); }, flushTimeouts: () => { timeouts.splice(0).forEach((callback) => callback()); } };
}

test('unrelated image GETs and upload preparation cannot confirm a saved playlist cover', async () => {
  const h = harness();
  for (const [url, options] of [
    ['https://music.youtube.com/image/thumbnail.jpg', {}],
    ['https://music.youtube.com/upload', { method: 'POST', body: body() }],
    [endpoint, { method: 'GET', body: body() }],
    [endpoint, { method: 'POST', body: body('ACTION_ADD_VIDEO') }],
    [endpoint, { method: 'POST', body: body(undefined, 'PLsomeoneelse') }],
    ['https://unrelated.test/youtubei/v1/browse/edit_playlist', { method: 'POST', body: body() }]
  ]) await h.window.fetch(url, options);
  assert.equal(h.control.state().mutationConfirmed, false);
  assert.equal(h.control.state().finished, false);
});

test('matching acknowledged cover updates succeed and leave the original fetch body readable', async () => {
  const h = harness();
  const result = await h.window.fetch(endpoint, { method: 'POST', body: body() });
  assert.equal((await result.json()).status, 'STATUS_SUCCEEDED');
  assert.equal(h.control.state().mutationConfirmed, true);
  h.control.watchForCompletion();
  h.tick();
  assert.ok(h.messages.includes('seaow-probe://finish/ok/playlist_cover_update_verified'));
});

test('fetch Request objects correlate their cloned JSON body without consuming the original', async () => {
  const h = harness();
  const request = { url: endpoint, method: 'POST', clone: () => ({ text: async () => body() }) };
  await h.window.fetch(request);
  assert.equal(h.control.state().mutationConfirmed, true);
  const unreadable = harness();
  await unreadable.window.fetch({ ...request, clone: () => ({ text: async () => { throw new Error('unreadable'); } }) });
  assert.equal(unreadable.control.state().mutationConfirmed, false);
});

test('HTTP success without an application acknowledgement stays unconfirmed', async () => {
  for (const answer of [{}, { responseContext: {} }, null]) {
    const h = harness();
    h.response(answer);
    await h.window.fetch(endpoint, { method: 'POST', body: body() });
    assert.equal(h.control.state().mutationConfirmed, false);
    assert.equal(h.control.state().finished, false);
  }
});

test('HTTP and application rejection terminate as errors instead of successful uploads', async () => {
  for (const [answer, status] of [[{ status: 'STATUS_FAILED' }, 200], [{ error: { message: 'private' } }, 200], [{ status: 'STATUS_SUCCEEDED' }, 403]]) {
    const h = harness();
    h.response(answer, status);
    await h.window.fetch(endpoint, { method: 'POST', body: body() });
    assert.equal(h.control.state().mutationConfirmed, false);
    assert.ok(h.messages.includes('seaow-probe://finish/err/playlist_cover_rejected'));
    assert.equal(h.messages.some((message) => message.includes('private')), false);
  }
});

test('network rejection is reported only for a matching cover mutation', async () => {
  const h = harness();
  h.reject(new Error('network unavailable'));
  await assert.rejects(h.window.fetch(endpoint, { method: 'POST', body: body() }));
  assert.ok(h.messages.includes('seaow-probe://finish/err/playlist_cover_network_failed'));
});

test('XHR observes the same acknowledged mutation and failure contract as fetch', () => {
  const h = harness();
  const request = new h.Xhr();
  request.open('POST', endpoint);
  request.send(body());
  request.status = 200;
  request.responseText = JSON.stringify({ status: 'STATUS_SUCCEEDED' });
  request.dispatch('load');
  assert.equal(h.control.state().mutationConfirmed, true);
  const failed = harness();
  const other = new failed.Xhr();
  other.open('POST', endpoint);
  other.send(body());
  other.dispatch('error');
  assert.ok(failed.messages.includes('seaow-probe://finish/err/playlist_cover_network_failed'));
});

test('a removal requires a matching remove acknowledgement', async () => {
  const h = harness(true);
  await h.window.fetch(endpoint, { method: 'POST', body: body() });
  assert.equal(h.control.state().mutationConfirmed, false);
  await h.window.fetch(endpoint, { method: 'POST', body: body('ACTION_REMOVE_PLAYLIST_THUMBNAIL') });
  h.control.watchForCompletion();
  h.tick();
  assert.ok(h.messages.includes('seaow-probe://finish/ok/playlist_cover_remove_verified'));
});

test('closing the crop dialog alone never proves a save, even after delayed callbacks', () => {
  const h = harness();
  h.control.waitForNetworkOrClose({ getAttribute: () => 'true', style: { display: 'none' } });
  h.tick(); h.tick(); h.tick();
  h.flushTimeouts();
  assert.equal(h.control.state().mutationConfirmed, false);
  assert.equal(h.control.state().finished, false);
  assert.equal(h.messages.some((message) => message.includes('finish/ok/')), false);
  for (let i = 0; i < 40; i++) h.tick();
  assert.ok(h.messages.some((message) => message.includes('finish/warn/')));
});

test('activating a native target dispatches one click instead of duplicating the mutation', () => {
  const h = harness();
  let clicks = 0;
  const target = { querySelector: () => null, getBoundingClientRect: () => ({ left: 0, top: 0, width: 20, height: 20 }), dispatchEvent: (event) => { if (event.type === 'click') clicks++; }, click: () => clicks++ };
  h.control.triggerClick(target);
  assert.equal(clicks, 1);
});
