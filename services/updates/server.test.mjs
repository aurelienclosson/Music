import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { createWebNodeServer } from '../web/server.mjs';
import { createUpdatesNodeServer } from './server.mjs';

function httpRequest(port, { method = 'GET', path: reqPath = '/', headers = {} } = {}) {
  return new Promise((resolve, reject) => {
    const req = http.request({ hostname: '127.0.0.1', port, method, path: reqPath, headers }, (res) => {
      const chunks = [];
      res.on('data', (c) => chunks.push(c));
      res.on('end', () => {
        resolve({
          status: res.statusCode,
          headers: res.headers,
          body: Buffer.concat(chunks),
        });
      });
    });
    req.on('error', reject);
    req.end();
  });
}

test('seaowupdates Node server serves cdn.seaow.com & music.seaow.com updates, Range 206/416, ETag 304, CORS, rate limits, install.sh and forwards music.seaow.com showcase to seaowweb', async (t) => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'seaowupdates-test-'));
  t.after(() => fs.rm(tmpDir, { recursive: true, force: true }));

  await fs.mkdir(path.join(tmpDir, 'release'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'android'), { recursive: true });
  await fs.writeFile(path.join(tmpDir, 'install.sh'), '#!/bin/sh\necho seaow\n', 'utf8');
  await fs.writeFile(path.join(tmpDir, 'release', 'latest.json'), '{"version":"1.0.5"}', 'utf8');
  await fs.writeFile(path.join(tmpDir, 'android', 'app.apk'), '0123456789ABCDEF', 'utf8');

  const webServer = createWebNodeServer();
  await new Promise((resolve) => webServer.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise((resolve) => {
    webServer.close(resolve);
    webServer.closeAllConnections?.();
  }));
  const webPort = webServer.address().port;

  let now = 1_000_000;
  const updatesServer = createUpdatesNodeServer({
    updatesDir: tmpDir,
    webUpstream: `http://127.0.0.1:${webPort}`,
    rateLimit: { windowMs: 60_000, maxRequests: 50 },
    now: () => now,
  });
  await new Promise((resolve) => updatesServer.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise((resolve) => {
    updatesServer.close(resolve);
    updatesServer.closeAllConnections?.();
  }));
  const port = updatesServer.address().port;

  // 1. Loopback healthcheck
  const health = await httpRequest(port, { path: '/health', headers: { Host: '127.0.0.1' } });
  assert.equal(health.status, 200);
  assert.equal(JSON.parse(health.body.toString('utf8')).ok, true);

  // 2. cdn.seaow.com serves /install.sh and /updates/* with strict security headers & no-store on JSON
  const inst = await httpRequest(port, { path: '/install.sh', headers: { Host: 'cdn.seaow.com' } });
  assert.equal(inst.status, 200);
  assert.match(inst.body.toString('utf8'), /echo seaow/);
  assert.match(inst.headers['cache-control'] || '', /no-store/);
  assert.equal(inst.headers['x-frame-options'], 'DENY');

  const manifest = await httpRequest(port, {
    path: '/updates/release/latest.json',
    headers: { Host: 'cdn.seaow.com', Origin: 'https://cdn.seaow.com' },
  });
  assert.equal(manifest.status, 200);
  assert.equal(manifest.body.toString('utf8'), '{"version":"1.0.5"}');
  assert.equal(manifest.headers['access-control-allow-origin'], 'https://cdn.seaow.com');
  assert.match(manifest.headers['cache-control'] || '', /no-store/);
  const etag = manifest.headers.etag;
  assert.ok(etag && etag.startsWith('"') && etag.endsWith('"'));

  // 3. ETag 304 and If-Match 412
  const notModified = await httpRequest(port, {
    path: '/updates/release/latest.json',
    headers: { Host: 'cdn.seaow.com', 'If-None-Match': etag },
  });
  assert.equal(notModified.status, 304);
  assert.equal(notModified.body.length, 0);

  const precondFail = await httpRequest(port, {
    path: '/updates/release/latest.json',
    headers: { Host: 'cdn.seaow.com', 'If-Match': '"stale-etag"' },
  });
  assert.equal(precondFail.status, 412);

  // 4. Binary Range 206, 416 and Content-Disposition on both music.seaow.com and cdn.seaow.com
  const apkFull = await httpRequest(port, {
    path: '/updates/android/app.apk',
    headers: { Host: 'music.seaow.com' },
  });
  assert.equal(apkFull.status, 200);
  assert.equal(apkFull.body.toString('utf8'), '0123456789ABCDEF');
  assert.equal(apkFull.headers['content-type'], 'application/vnd.android.package-archive');
  assert.equal(apkFull.headers['content-disposition'], 'attachment; filename="app.apk"');
  assert.equal(apkFull.headers['cache-control'], 'public, max-age=3600');

  const apkRange = await httpRequest(port, {
    path: '/updates/android/app.apk',
    headers: { Host: 'cdn.seaow.com', Range: 'bytes=4-9', 'If-Range': apkFull.headers.etag },
  });
  assert.equal(apkRange.status, 206);
  assert.equal(apkRange.body.toString('utf8'), '456789');
  assert.equal(apkRange.headers['content-range'], 'bytes 4-9/16');

  const apkBadRange = await httpRequest(port, {
    path: '/updates/android/app.apk',
    headers: { Host: 'cdn.seaow.com', Range: 'bytes=99-' },
  });
  assert.equal(apkBadRange.status, 416);
  assert.equal(apkBadRange.headers['content-range'], 'bytes */16');

  // 5. OPTIONS CORS & 405
  const opts = await httpRequest(port, {
    method: 'OPTIONS',
    path: '/updates/release/latest.json',
    headers: { Host: 'cdn.seaow.com', Origin: 'http://tauri.localhost' },
  });
  assert.equal(opts.status, 204);
  assert.equal(opts.headers['access-control-allow-origin'], 'http://tauri.localhost');

  const post = await httpRequest(port, {
    method: 'POST',
    path: '/updates/release/latest.json',
    headers: { Host: 'cdn.seaow.com' },
  });
  assert.equal(post.status, 405);

  // 6. music.seaow.com forwards showcase routes to seaowweb, while cdn.seaow.com returns 404 on /
  const musicHome = await httpRequest(port, {
    path: '/download?lang=en',
    headers: { Host: 'music.seaow.com' },
  });
  assert.equal(musicHome.status, 200);
  assert.match(musicHome.body.toString('utf8'), /Download Seaow Music/);

  const cdnRoot = await httpRequest(port, {
    path: '/',
    headers: { Host: 'cdn.seaow.com' },
  });
  assert.equal(cdnRoot.status, 404);

  // 7. Traversal blocked
  const traversal = await httpRequest(port, {
    path: '/updates/../install.sh',
    headers: { Host: 'cdn.seaow.com' },
  });
  assert.equal(traversal.status, 404);

  // 8. Per-IP rate limit via X-Forwarded-For
  const rlServer = createUpdatesNodeServer({
    updatesDir: tmpDir,
    webUpstream: `http://127.0.0.1:${webPort}`,
    rateLimit: { windowMs: 60_000, maxRequests: 2 },
    now: () => now,
  });
  await new Promise((resolve) => rlServer.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise((resolve) => {
    rlServer.close(resolve);
    rlServer.closeAllConnections?.();
  }));
  const rlPort = rlServer.address().port;

  assert.equal((await httpRequest(rlPort, { path: '/install.sh', headers: { Host: 'cdn.seaow.com', 'X-Forwarded-For': '198.51.100.7' } })).status, 200);
  assert.equal((await httpRequest(rlPort, { path: '/install.sh', headers: { Host: 'cdn.seaow.com', 'X-Forwarded-For': '198.51.100.7' } })).status, 200);
  const limited = await httpRequest(rlPort, { path: '/install.sh', headers: { Host: 'cdn.seaow.com', 'X-Forwarded-For': '198.51.100.7' } });
  assert.equal(limited.status, 429);
  assert.ok(Number(limited.headers['retry-after']) >= 1);
});
