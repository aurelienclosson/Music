import assert from 'node:assert/strict';
import http from 'node:http';
import test from 'node:test';
import { createWebNodeServer } from './server.mjs';

function httpRequest(port, { method = 'GET', path = '/', headers = {} } = {}) {
  return new Promise((resolve, reject) => {
    const req = http.request({ hostname: '127.0.0.1', port, method, path, headers }, (res) => {
      const chunks = [];
      res.on('data', (c) => chunks.push(c));
      res.on('end', () => {
        resolve({
          status: res.statusCode,
          headers: res.headers,
          body: Buffer.concat(chunks).toString('utf8'),
        });
      });
    });
    req.on('error', reject);
    req.end();
  });
}

test('seaowweb Node server serves seaow.com, redirects www.seaow.com, serves music.seaow.com showcase and enforces security headers', async (t) => {
  const server = createWebNodeServer();
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise((resolve) => {
    server.close(resolve);
    server.closeAllConnections?.();
  }));
  const { port } = server.address();

  const health = await httpRequest(port, { path: '/health', headers: { Host: '127.0.0.1' } });
  assert.equal(health.status, 200);
  assert.equal(JSON.parse(health.body).ok, true);

  const root = await httpRequest(port, { path: '/', headers: { Host: 'seaow.com', 'Accept-Language': 'fr-FR' } });
  assert.equal(root.status, 200);
  assert.equal(root.headers['x-frame-options'], 'DENY');
  assert.equal(root.headers['x-content-type-options'], 'nosniff');
  assert.match(root.headers['strict-transport-security'] || '', /max-age=63072000/);
  assert.match(root.headers['content-security-policy'] || '', /default-src 'none'/);
  assert.equal(root.headers.vary, 'Accept-Language');
  assert.match(root.body, /Seaow Music/);

  const www = await httpRequest(port, { path: '/?lang=en', headers: { Host: 'www.seaow.com' } });
  assert.equal(www.status, 301);
  assert.equal(www.headers.location, 'https://seaow.com/?lang=en');

  const music = await httpRequest(port, { path: '/download?lang=en', headers: { Host: 'music.seaow.com' } });
  assert.equal(music.status, 200);
  assert.match(music.body, /Download Seaow Music/);

  const privacy = await httpRequest(port, { path: '/privacy?lang=en', headers: { Host: 'music.seaow.com' } });
  assert.equal(privacy.status, 200);
  assert.doesNotMatch(privacy.body, /Cloudflare/i);

  const head = await httpRequest(port, { method: 'HEAD', path: '/', headers: { Host: 'music.seaow.com' } });
  assert.equal(head.status, 200);
  assert.equal(head.body, '');

  const post = await httpRequest(port, { method: 'POST', path: '/', headers: { Host: 'seaow.com' } });
  assert.equal(post.status, 405);

  const isolated = await httpRequest(port, { path: '/updates/release/latest.json', headers: { Host: 'music.seaow.com' } });
  assert.equal(isolated.status, 404);

  const publicHealth = await httpRequest(port, { path: '/health', headers: { Host: 'seaow.com' } });
  assert.equal(publicHealth.status, 404);
});
