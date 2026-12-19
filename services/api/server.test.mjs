/**
 * Integration and WebSocket synchronization tests for the Seaow Connect API (`services/api`).
 */

import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { WebSocket } from 'ws';
import { createApiNodeServer, normalizePairCode } from './server.mjs';

function nextJsonMessage(ws, predicate = () => true, timeoutMs = 4000) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      ws.off('message', onMsg);
      reject(new Error('Timed out waiting for WS message'));
    }, timeoutMs);
    function onMsg(data) {
      const parsed = JSON.parse(Buffer.from(data).toString('utf8'));
      if (predicate(parsed)) {
        clearTimeout(timer);
        ws.off('message', onMsg);
        resolve(parsed);
      }
    }
    ws.on('message', onMsg);
  });
}

function connectWs(url, headers = {}) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(url, { headers });
    ws.once('open', () => resolve(ws));
    ws.once('error', reject);
  });
}

test('seaowapi Node + SQLite server handles health, CORS (incl. cdn.seaow.com), full pairing lifecycle, SQLite persistence across restarts, and rate limits', async (t) => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'seaowapi-test-'));
  const sqlitePath = path.join(tmpDir, 'connect.sqlite3');
  const closers = [];
  t.after(async () => {
    for (const fn of closers) await fn();
    await fs.rm(tmpDir, { recursive: true, force: true });
  });

  const srv1 = createApiNodeServer({ sqlitePath, pairClaimMaxPerMin: 3 });
  closers.push(() => srv1.close());
  await new Promise((resolve) => srv1.httpServer.listen(0, '127.0.0.1', resolve));
  const port1 = srv1.httpServer.address().port;
  const base1 = `http://127.0.0.1:${port1}`;

  // 1. Health & CORS allowlist (including https://cdn.seaow.com)
  const health = await fetch(`${base1}/health`, { headers: { Origin: 'https://cdn.seaow.com' } });
  assert.equal(health.status, 200);
  assert.equal(health.headers.get('access-control-allow-origin'), 'https://cdn.seaow.com');
  assert.equal(health.headers.get('x-frame-options'), 'DENY');
  assert.equal((await health.json()).ok, true);

  const evil = await fetch(`${base1}/health`, { headers: { Origin: 'https://evil.example' } });
  assert.equal(evil.status, 403);

  // 2. Create pair code -> Claim -> Reject reuse
  const createRes = await fetch(`${base1}/v1/connect/pair/create`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: 'https://tauri.localhost' },
    body: JSON.stringify({ deviceId: 's26-ultra', deviceName: 'S26 Ultra', platform: 'android' }),
  });
  assert.equal(createRes.status, 200);
  const created = await createRes.json();
  assert.ok(created.groupId);
  assert.ok(created.deviceToken);
  assert.equal(normalizePairCode(created.code), created.code);

  const claimRes = await fetch(`${base1}/v1/connect/pair/claim`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-forwarded-for': '198.51.100.10' },
    body: JSON.stringify({ code: created.code.toLowerCase(), deviceId: 'pc-win', deviceName: 'PC Windows', platform: 'windows' }),
  });
  assert.equal(claimRes.status, 200);
  const claimed = await claimRes.json();
  assert.equal(claimed.groupId, created.groupId);
  assert.equal(claimed.devices.length, 2);

  // Reuse fails with 404
  const reuse = await fetch(`${base1}/v1/connect/pair/claim`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-forwarded-for': '198.51.100.10' },
    body: JSON.stringify({ code: created.code, deviceId: 'other-1', deviceName: 'Other', platform: 'web' }),
  });
  assert.equal(reuse.status, 404);

  // Rate limit triggers on 4th claim from same IP
  const claim3 = await fetch(`${base1}/v1/connect/pair/claim`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-forwarded-for': '198.51.100.10' },
    body: JSON.stringify({ code: 'ABC234', deviceId: 'other-2', deviceName: 'Other', platform: 'web' }),
  });
  assert.equal(claim3.status, 404);
  const claim4 = await fetch(`${base1}/v1/connect/pair/claim`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-forwarded-for': '198.51.100.10' },
    body: JSON.stringify({ code: 'ABC234', deviceId: 'other-3', deviceName: 'Other', platform: 'web' }),
  });
  assert.equal(claim4.status, 429);
  assert.ok(Number(claim4.headers.get('retry-after')) >= 1);

  // 3. Restart server pointing at the SAME SQLite file and verify devices & tokens survive!
  await srv1.close();

  const srv2 = createApiNodeServer({ sqlitePath });
  closers.push(() => srv2.close());
  await new Promise((resolve) => srv2.httpServer.listen(0, '127.0.0.1', resolve));
  const port2 = srv2.httpServer.address().port;
  const base2 = `http://127.0.0.1:${port2}`;

  const listAfterRestart = await fetch(`${base2}/v1/connect/devices?groupId=${created.groupId}`, {
    headers: {
      authorization: `Bearer ${created.deviceToken}`,
      'x-seaow-device-id': 's26-ultra',
    },
  });
  assert.equal(listAfterRestart.status, 200);
  const listed = await listAfterRestart.json();
  assert.equal(listed.devices.length, 2);

  // 4. WebSocket live Spotify-Connect sync: auth -> state -> activeDeviceId -> auto-pause superseded -> 64KB limit -> unlink 4003
  const wsPhone = await connectWs(`ws://127.0.0.1:${port2}/v1/connect/ws?groupId=${created.groupId}&deviceId=s26-ultra`, {
    Origin: 'https://tauri.localhost',
  });
  const wsPc = await connectWs(`ws://127.0.0.1:${port2}/v1/connect/ws?groupId=${created.groupId}&deviceId=pc-win`, {
    Origin: 'https://tauri.localhost',
  });
  t.after(() => {
    wsPhone.close();
    wsPc.close();
  });

  const phoneWelcomeP = nextJsonMessage(wsPhone, (m) => m.type === 'welcome');
  wsPhone.send(JSON.stringify({ type: 'auth', token: created.deviceToken }));
  assert.equal((await phoneWelcomeP).deviceId, 's26-ultra');

  const pcWelcomeP = nextJsonMessage(wsPc, (m) => m.type === 'welcome');
  wsPc.send(JSON.stringify({ type: 'auth', token: claimed.deviceToken }));
  assert.equal((await pcWelcomeP).deviceId, 'pc-win');

  // PC starts playing -> activeDeviceId becomes pc-win
  const phoneSeesPcActiveP = nextJsonMessage(wsPhone, (m) => m.type === 'devices_updated' && m.activeDeviceId === 'pc-win');
  wsPc.send(
    JSON.stringify({
      type: 'state',
      playback: {
        trackId: 'trk1',
        title: 'Lose Control',
        artist: 'Teddy Swims',
        playing: true,
        position: 12,
        duration: 210,
        queue: [{ id: 'trk1', title: 'Lose Control', artist: 'Teddy Swims', duration: 210, hue: 200 }],
        queueIndex: 0,
      },
    })
  );
  const phoneSeesPcActive = await phoneSeesPcActiveP;
  assert.equal(phoneSeesPcActive.activeDeviceId, 'pc-win');
  assert.equal(phoneSeesPcActive.devices.find((d) => d.deviceId === 'pc-win')?.playback?.title, 'Lose Control');

  // Phone claims active playback -> PC receives superseded pause command
  const pcSupersededP = nextJsonMessage(
    wsPc,
    (m) => m.type === 'command' && m.command === 'pause' && m.payload?.reason === 'superseded'
  );
  wsPhone.send(
    JSON.stringify({
      type: 'state',
      claimActive: true,
      playback: { trackId: 'trk2', title: 'SNAP', artist: 'Rosa Linn', playing: true, position: 5, duration: 180 },
    })
  );
  assert.equal((await pcSupersededP).fromDeviceId, 's26-ultra');

  // Unlink pc-win -> closes PC socket with 4003 device_unlinked
  const pcClosedP = new Promise((resolve) => wsPc.once('close', (code, reason) => resolve({ code, reason: reason.toString('utf8') })));
  const unlinkRes = await fetch(`${base2}/v1/connect/devices/pc-win?groupId=${created.groupId}`, {
    method: 'DELETE',
    headers: {
      authorization: `Bearer ${created.deviceToken}`,
      'x-seaow-device-id': 's26-ultra',
    },
  });
  assert.equal(unlinkRes.status, 200);
  const pcClosed = await pcClosedP;
  assert.equal(pcClosed.code, 4003);
  assert.equal(pcClosed.reason, 'device_unlinked');

  // Oversized WS message closes phone socket with 1009
  const phoneOversizedP = new Promise((resolve) => wsPhone.once('close', (code) => resolve(code)));
  wsPhone.send('x'.repeat(70_000));
  assert.equal(await phoneOversizedP, 1009);
});

test('already-paired "PC Windows" device connecting over WS with a real hostname updates listDevices() and broadcasts to peers', async (t) => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'seaowapi-hostname-'));
  const sqlitePath = path.join(tmpDir, 'connect.sqlite3');
  const srv = createApiNodeServer({ sqlitePath });
  t.after(async () => {
    await srv.close();
    await fs.rm(tmpDir, { recursive: true, force: true });
  });

  await new Promise((resolve) => srv.httpServer.listen(0, '127.0.0.1', resolve));
  const port = srv.httpServer.address().port;
  const base = `http://127.0.0.1:${port}`;

  const createRes = await fetch(`${base}/v1/connect/pair/create`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: 'https://tauri.localhost' },
    body: JSON.stringify({ deviceId: 's26-ultra', deviceName: 'S26 Ultra de Aurelien', platform: 'android' }),
  });
  const created = await createRes.json();

  const claimRes = await fetch(`${base}/v1/connect/pair/claim`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: created.code, deviceId: 'pc-win', deviceName: 'PC Windows', platform: 'windows' }),
  });
  const claimed = await claimRes.json();
  assert.equal(srv.hub.listDevices(created.groupId).find((d) => d.deviceId === 'pc-win')?.deviceName, 'PC Windows');

  const wsPhone = await connectWs(`ws://127.0.0.1:${port}/v1/connect/ws?groupId=${created.groupId}&deviceId=s26-ultra`, {
    Origin: 'https://tauri.localhost',
  });
  const wsPc = await connectWs(`ws://127.0.0.1:${port}/v1/connect/ws?groupId=${created.groupId}&deviceId=pc-win`, {
    Origin: 'https://tauri.localhost',
  });
  t.after(() => {
    wsPhone.close();
    wsPc.close();
  });

  const phoneWelcomeP = nextJsonMessage(wsPhone, (m) => m.type === 'welcome');
  wsPhone.send(JSON.stringify({ type: 'auth', token: created.deviceToken }));
  await phoneWelcomeP;

  // PC authenticates with its real OS hostname -> stored name updates BEFORE welcome & peer broadcast.
  const phoneSeesHostnameP = nextJsonMessage(
    wsPhone,
    (m) => m.type === 'devices_updated' && m.devices?.some((d) => d.deviceId === 'pc-win' && d.deviceName === 'DESKTOP-AURELIEN')
  );
  const pcWelcomeP = nextJsonMessage(wsPc, (m) => m.type === 'welcome');
  wsPc.send(JSON.stringify({ type: 'auth', token: claimed.deviceToken, deviceName: '  DESKTOP-AURELIEN\r\n ' }));

  const pcWelcome = await pcWelcomeP;
  assert.equal(pcWelcome.devices.find((d) => d.deviceId === 'pc-win')?.deviceName, 'DESKTOP-AURELIEN');
  const phoneUpdated = await phoneSeesHostnameP;
  assert.equal(phoneUpdated.devices.find((d) => d.deviceId === 'pc-win')?.deviceName, 'DESKTOP-AURELIEN');
  assert.equal(srv.hub.listDevices(created.groupId).find((d) => d.deviceId === 'pc-win')?.deviceName, 'DESKTOP-AURELIEN');

  // Empty/control-only deviceName on state message must not clobber the stored hostname.
  const ignoreEmptyP = nextJsonMessage(wsPhone, (m) => m.type === 'devices_updated');
  wsPc.send(
    JSON.stringify({
      type: 'state',
      deviceName: '  \r\n\0 ',
      playback: { trackId: 'trk1', title: 'Midnight City', artist: 'M83', playing: true, position: 1, duration: 243 },
    })
  );
  assert.equal((await ignoreEmptyP).devices.find((d) => d.deviceId === 'pc-win')?.deviceName, 'DESKTOP-AURELIEN');

  // Late hostname update on an already-open socket (via state message) also updates listDevices() and broadcasts.
  const lateUpdateP = nextJsonMessage(
    wsPhone,
    (m) => m.type === 'devices_updated' && m.devices?.some((d) => d.deviceId === 'pc-win' && d.deviceName === 'AURELIEN-STUDIO')
  );
  wsPc.send(
    JSON.stringify({
      type: 'state',
      deviceName: 'AURELIEN-STUDIO',
      playback: { trackId: 'trk1', title: 'Midnight City', artist: 'M83', playing: true, position: 4, duration: 243 },
    })
  );
  assert.equal((await lateUpdateP).devices.find((d) => d.deviceId === 'pc-win')?.deviceName, 'AURELIEN-STUDIO');
  assert.equal(srv.hub.listDevices(created.groupId).find((d) => d.deviceId === 'pc-win')?.deviceName, 'AURELIEN-STUDIO');
});
