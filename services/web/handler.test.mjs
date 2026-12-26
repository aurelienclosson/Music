import assert from 'node:assert/strict';
import test from 'node:test';
import { createWebHandler } from './handler.mjs';

const worker = createWebHandler();

test('seaow.com serves bilingual hub and redirects www.seaow.com canonically', async () => {
  const fr = await worker.fetch(new Request('https://seaow.com/', { headers: { 'accept-language': 'fr-FR,fr;q=0.9' } }));
  assert.equal(fr.status, 200);
  assert.match(fr.headers.get('content-security-policy') || '', /script-src|default-src 'none'/);
  assert.equal(fr.headers.get('x-frame-options'), 'DENY');
  const frBody = await fr.text();
  assert.match(frBody, /Seaow Music/);
  assert.match(frBody, /api\.seaow\.com/);
  assert.doesNotMatch(frBody, /<script/i);

  const en = await worker.fetch(new Request('https://seaow.com/?lang=en'));
  assert.equal(en.status, 200);
  assert.match(await en.text(), /Native software built with restraint/);

  const www = await worker.fetch(new Request('https://www.seaow.com/?lang=en'));
  assert.equal(www.status, 301);
  assert.equal(www.headers.get('location'), 'https://seaow.com/?lang=en');
});

test('music.seaow.com serves landing, download, and privacy while isolating /updates/* and /install.sh', async () => {
  const home = await worker.fetch(new Request('https://music.seaow.com/'));
  assert.equal(home.status, 200);
  assert.equal(home.headers.get('vary'), 'Accept-Language');
  const body = await home.text();
  assert.match(body, /Seaow Music/);
  assert.match(body, /install\.sh/);
  assert.match(body, /Android Auto/);
  assert.match(body, /\/updates\/android\/SeaowMusic_latest_arm64\.apk/);
  assert.doesNotMatch(body, /latest-windows\.json|latest-android\.json/);

  const download = await worker.fetch(new Request('https://music.seaow.com/download?lang=en'));
  assert.equal(download.status, 200);
  assert.equal(download.headers.get('vary'), 'Accept-Language');
  const downloadBody = await download.text();
  assert.match(downloadBody, /Download Seaow Music/);
  assert.match(downloadBody, /\/updates\/release\/latest\.json/);
  assert.match(downloadBody, /\/updates\/beta\/latest\.json/);
  assert.match(downloadBody, /\/updates\/nightly\/latest\.json/);
  assert.match(downloadBody, /\/updates\/android\/latest\.json/);
  assert.match(downloadBody, /\/updates\/android\/beta\/latest\.json/);
  assert.match(downloadBody, /\/updates\/android\/nightly\/latest\.json/);
  assert.match(downloadBody, /\/updates\/android\/SeaowMusic_latest_arm64\.apk/);
  assert.match(downloadBody, /#161210/);
  assert.match(downloadBody, /#FFF8F4/);
  assert.match(downloadBody, /#12141E/);

  const privacy = await worker.fetch(new Request('https://music.seaow.com/privacy?lang=en'));
  assert.equal(privacy.status, 200);
  assert.match(await privacy.text(), /Your listening stays yours/);

  const head = await worker.fetch(new Request('https://music.seaow.com/', { method: 'HEAD' }));
  assert.equal(head.status, 200);
  assert.equal(await head.text(), '');

  const post = await worker.fetch(new Request('https://music.seaow.com/', { method: 'POST' }));
  assert.equal(post.status, 405);

  const isolatedUpdate = await worker.fetch(new Request('https://music.seaow.com/updates/latest-android.json'));
  assert.equal(isolatedUpdate.status, 404);
  const isolatedScript = await worker.fetch(new Request('https://music.seaow.com/install.sh'));
  assert.equal(isolatedScript.status, 404);
});
