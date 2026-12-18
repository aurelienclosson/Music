import assert from 'node:assert/strict';
import http from 'node:http';
import test from 'node:test';
import { WebSocket } from 'ws';
import { createTogetherServer } from './build/server.js';

function httpRequest(port, { method = 'GET', path = '/', headers = {} } = {}) {
  return new Promise((resolve, reject) => {
    const req = http.request({ hostname: '127.0.0.1', port, method, path, headers }, (res) => {
      const chunks = [];
      res.on('data', (c) => chunks.push(c));
      res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body: Buffer.concat(chunks).toString('utf8') }));
    });
    req.on('error', reject);
    req.end();
  });
}

test('seaowtogether Node server enforces security headers, rate limits, Origin checks and relays E2E room messages', async (t) => {
  let now = 1_000_000;
  const { httpServer, close } = createTogetherServer({
    allowDevOrigin: false,
    httpRateLimit: { windowMs: 60_000, maxRequests: 5 },
    wsRateLimit: { windowMs: 60_000, maxRequests: 4 },
    now: () => now,
  });
  await new Promise((resolve) => httpServer.listen(0, '127.0.0.1', resolve));
  t.after(() => close());
  const { port } = httpServer.address();

  const health = await httpRequest(port, { path: '/health' });
  assert.equal(health.status, 200);
  assert.equal(health.headers['x-frame-options'], 'DENY');
  assert.equal(JSON.parse(health.body).status, 'healthy');

  const noUpgrade = await httpRequest(port, { path: '/room/ABCDEFGHIJKLMNOP1234' });
  assert.equal(noUpgrade.status, 426);

  const badMethod = await httpRequest(port, { method: 'POST', path: '/health' });
  assert.equal(badMethod.status, 405);

  // Reject untrusted Origin on WebSocket upgrade
  await new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${port}/room/ABCDEFGHIJKLMNOP1234`, {
      headers: { Origin: 'https://evil.example', 'X-Forwarded-For': '198.51.100.1' },
    });
    ws.on('unexpected-response', (_req, res) => {
      assert.equal(res.statusCode, 403);
      resolve();
    });
    ws.on('open', () => reject(new Error('Should have rejected evil origin')));
  });

  // Two trusted peers join the same room and relay opaque bytes
  const ws1 = new WebSocket(`ws://127.0.0.1:${port}/room/ABCDEFGHIJKLMNOP1234`, {
    headers: { Origin: 'https://tauri.localhost', 'X-Forwarded-For': '198.51.100.2' },
  });
  const ws2 = new WebSocket(`ws://127.0.0.1:${port}/room/ABCDEFGHIJKLMNOP1234`, {
    headers: { Origin: 'tauri://localhost', 'X-Forwarded-For': '198.51.100.3' },
  });
  t.after(() => {
    ws1.close();
    ws2.close();
  });
  await Promise.all([
    new Promise((resolve, reject) => {
      ws1.once('open', resolve);
      ws1.once('error', reject);
    }),
    new Promise((resolve, reject) => {
      ws2.once('open', resolve);
      ws2.once('error', reject);
    }),
  ]);

  const received = new Promise((resolve) => ws2.once('message', (data) => resolve(Buffer.from(data).toString('utf8'))));
  ws1.send('opaque-e2e-payload');
  assert.equal(await received, 'opaque-e2e-payload');

  // HTTP rate limit triggers 429 with Retry-After via X-Forwarded-For
  for (let i = 0; i < 5; i++) {
    assert.equal((await httpRequest(port, { path: '/health', headers: { 'X-Forwarded-For': '203.0.113.99' } })).status, 200);
  }
  const limited = await httpRequest(port, { path: '/health', headers: { 'X-Forwarded-For': '203.0.113.99' } });
  assert.equal(limited.status, 429);
  assert.ok(Number(limited.headers['retry-after']) >= 1);
});
