/**
 * HTTP request routing, CORS/security headers, rate limiting, and bounded JSON
 * body parsing for the Seaow Connect API (`services/api`).
 */

import crypto from 'node:crypto';
import { normalizePairCode, sanitizeLabel, VALID_PLATFORMS, validId } from './db.mjs';

export const MAX_BODY_BYTES = 16 * 1024;
export const RATE_WINDOW_MS = 60_000;
export const RATE_MAP_MAX_ENTRIES = 4096;

export const ALLOWED_ORIGINS = new Set([
  'tauri://localhost',
  'http://tauri.localhost',
  'https://tauri.localhost',
  'https://seaow.com',
  'https://music.seaow.com',
  'https://cdn.seaow.com',
  'https://api.seaow.com',
  'http://localhost:5183',
  'http://127.0.0.1:5183',
]);

export const BASE_HEADERS = {
  'cache-control': 'no-store',
  'x-content-type-options': 'nosniff',
  'referrer-policy': 'no-referrer',
  'x-frame-options': 'DENY',
  'strict-transport-security': 'max-age=63072000; includeSubDomains; preload',
};

export function createRateLimiter({ windowMs = RATE_WINDOW_MS, maxRequests = 30 } = {}) {
  const buckets = new Map();
  return {
    check(key, now = Date.now()) {
      if (buckets.size >= RATE_MAP_MAX_ENTRIES) {
        for (const [entryKey, entry] of buckets) {
          if (entry.resetAt <= now) buckets.delete(entryKey);
        }
        if (buckets.size >= RATE_MAP_MAX_ENTRIES) {
          const oldest = buckets.keys().next().value;
          if (oldest !== undefined) buckets.delete(oldest);
        }
      }
      const existing = buckets.get(key);
      if (!existing || existing.resetAt <= now) {
        buckets.set(key, { count: 1, resetAt: now + windowMs });
        return { allowed: true, retryAfterSec: 0 };
      }
      if (existing.count >= maxRequests) {
        return {
          allowed: false,
          retryAfterSec: Math.max(1, Math.ceil((existing.resetAt - now) / 1000)),
        };
      }
      existing.count += 1;
      return { allowed: true, retryAfterSec: 0 };
    },
  };
}

function isTrustedProxyIp(addr = '') {
  return (
    addr === '127.0.0.1' ||
    addr === '::1' ||
    addr === '::ffff:127.0.0.1' ||
    addr.startsWith('10.') ||
    addr.startsWith('::ffff:10.') ||
    addr.startsWith('172.') ||
    addr.startsWith('::ffff:172.') ||
    addr.startsWith('192.168.') ||
    addr.startsWith('::ffff:192.168.')
  );
}

export function clientIp(req) {
  const remote = req.socket?.remoteAddress || '';
  if (isTrustedProxyIp(remote)) {
    const rawCf = req.headers['cf-connecting-ip'];
    const cfIp = (Array.isArray(rawCf) ? rawCf[0] : rawCf)?.trim();
    if (cfIp) return cfIp;
    const rawXff = req.headers['x-forwarded-for'];
    const xff = (Array.isArray(rawXff) ? rawXff[0] : rawXff)?.split(',')[0]?.trim();
    if (xff) return xff;
  }
  return remote.replace(/^::ffff:/, '') || 'unknown';
}

function corsHeaders(origin) {
  if (!origin || !ALLOWED_ORIGINS.has(origin)) return {};
  return {
    'access-control-allow-origin': origin,
    'access-control-allow-methods': 'GET, POST, DELETE, OPTIONS',
    'access-control-allow-headers': 'Content-Type, Authorization, X-Seaow-Device-Id',
    'access-control-max-age': '86400',
    vary: 'Origin',
  };
}

export function sendJson(req, res, status, body, extraHeaders = {}) {
  const origin = typeof req.headers.origin === 'string' ? req.headers.origin : '';
  const payload = JSON.stringify(body);
  res.writeHead(status, {
    ...BASE_HEADERS,
    ...corsHeaders(origin),
    'content-type': 'application/json; charset=utf-8',
    'content-length': String(Buffer.byteLength(payload)),
    ...extraHeaders,
  });
  res.end(req.method === 'HEAD' ? undefined : payload);
}

export function writeUpgradeError(socket, status, reason, bodyObj, extraHeaders = {}) {
  const body = JSON.stringify(bodyObj);
  const lines = [
    `HTTP/1.1 ${status} ${reason}`,
    'Content-Type: application/json; charset=utf-8',
    `Content-Length: ${Buffer.byteLength(body)}`,
    'Cache-Control: no-store',
    'Connection: close',
    ...Object.entries(extraHeaders).map(([k, v]) => `${k}: ${v}`),
    '',
    body,
  ];
  try {
    socket.write(lines.join('\r\n'));
  } catch {
    // Ignore broken socket.
  }
  socket.destroy();
}

export function extractAuth(req) {
  const auth = typeof req.headers.authorization === 'string' ? req.headers.authorization : '';
  const token = auth.startsWith('Bearer ') ? auth.slice(7).trim() : '';
  const rawDev = req.headers['x-seaow-device-id'];
  const deviceId = (Array.isArray(rawDev) ? rawDev[0] : rawDev || '').trim();
  return { token, deviceId };
}

function readJsonBody(req) {
  return new Promise((resolve, reject) => {
    const lenHeader = req.headers['content-length'];
    if (lenHeader && Number(lenHeader) > MAX_BODY_BYTES) {
      reject(Object.assign(new Error('payload_too_large'), { status: 413 }));
      return;
    }
    const chunks = [];
    let total = 0;
    let settled = false;

    req.on('data', (chunk) => {
      if (settled) return;
      total += chunk.length;
      if (total > MAX_BODY_BYTES) {
        settled = true;
        reject(Object.assign(new Error('payload_too_large'), { status: 413 }));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });

    req.on('end', () => {
      if (settled) return;
      settled = true;
      const raw = Buffer.concat(chunks).toString('utf8');
      if (raw.length > MAX_BODY_BYTES) {
        reject(Object.assign(new Error('payload_too_large'), { status: 413 }));
        return;
      }
      if (!raw.trim()) {
        resolve({});
        return;
      }
      try {
        const parsed = JSON.parse(raw);
        if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
          reject(Object.assign(new Error('invalid_json'), { status: 400 }));
          return;
        }
        resolve(parsed);
      } catch {
        reject(Object.assign(new Error('invalid_json'), { status: 400 }));
      }
    });

    req.on('error', () => {
      if (settled) return;
      settled = true;
      reject(Object.assign(new Error('invalid_json'), { status: 400 }));
    });
  });
}

export function createHttpHandler({ store, hub, pairCreateLimiter, pairClaimLimiter, now = Date.now }) {
  return async function handleRequest(req, res) {
    const origin = typeof req.headers.origin === 'string' ? req.headers.origin : '';
    if (origin && !ALLOWED_ORIGINS.has(origin)) {
      sendJson(req, res, 403, { error: 'origin_not_allowed' });
      return;
    }

    if (req.method === 'OPTIONS') {
      res.writeHead(204, { ...BASE_HEADERS, ...corsHeaders(origin) });
      res.end();
      return;
    }

    let url;
    try {
      url = new URL(req.url || '/', 'https://api.seaow.com');
    } catch {
      sendJson(req, res, 400, { error: 'invalid_url' });
      return;
    }

    if (url.pathname === '/health' || url.pathname === '/v1/status') {
      if (req.method !== 'GET' && req.method !== 'HEAD') {
        sendJson(req, res, 405, { error: 'method_not_allowed' });
        return;
      }
      sendJson(req, res, 200, {
        ok: true,
        service: 'seaow-api',
        version: '1.1.0',
        features: ['connect', 'pair', 'ws-live', 'remote-sync'],
      });
      return;
    }

    const ip = clientIp(req);
    const nowTs = now();

    try {
      if (req.method === 'POST' && url.pathname === '/v1/connect/pair/create') {
        const rl = pairCreateLimiter.check(`create:${ip}`, nowTs);
        if (!rl.allowed) {
          sendJson(req, res, 429, { error: 'rate_limited' }, { 'retry-after': String(rl.retryAfterSec) });
          return;
        }
        const body = await readJsonBody(req);
        if (!validId(body.deviceId)) {
          sendJson(req, res, 400, { error: 'invalid_device_id' });
          return;
        }
        const groupId = validId(body.groupId) ? body.groupId : crypto.randomUUID();
        const deviceName = sanitizeLabel(body.deviceName, 'Seaow Device');
        const platform = VALID_PLATFORMS.has(body.platform) ? body.platform : 'web';

        let deviceToken;
        if (store.countGroupDevices(groupId) > 0) {
          if (!store.verifyDeviceToken(groupId, body.deviceId, body.deviceToken)) {
            sendJson(req, res, 401, { error: 'unauthorized' });
            return;
          }
          store.updateDeviceMeta(deviceName, platform, nowTs, groupId, body.deviceId);
        } else {
          deviceToken = store.registerDevice(groupId, body.deviceId, deviceName, platform, nowTs);
        }

        const pairData = store.issuePairCode(groupId, body.deviceId, nowTs);
        sendJson(req, res, 200, {
          groupId,
          deviceId: body.deviceId,
          ...(deviceToken ? { deviceToken } : {}),
          activeDeviceId: hub.getActiveDeviceId(groupId),
          devices: hub.listDevices(groupId),
          serverTime: nowTs,
          ...pairData,
        });
        return;
      }

      if (req.method === 'POST' && url.pathname === '/v1/connect/pair/claim') {
        const rl = pairClaimLimiter.check(`claim:${ip}`, nowTs);
        if (!rl.allowed) {
          sendJson(req, res, 429, { error: 'rate_limited' }, { 'retry-after': String(rl.retryAfterSec) });
          return;
        }
        const body = await readJsonBody(req);
        const code = normalizePairCode(body.code);
        if (!code || !validId(body.deviceId)) {
          sendJson(req, res, 400, { error: 'invalid_code_or_device' });
          return;
        }
        const groupId = store.consumePairCode(code, nowTs);
        const deviceName = sanitizeLabel(body.deviceName, 'Seaow Device');
        const platform = VALID_PLATFORMS.has(body.platform) ? body.platform : 'web';
        const deviceToken = store.registerDevice(groupId, body.deviceId, deviceName, platform, nowTs);
        const devices = hub.listDevices(groupId);
        const activeDeviceId = hub.getActiveDeviceId(groupId);
        hub.broadcast(groupId, { type: 'devices_updated', activeDeviceId, devices, serverTime: nowTs });
        sendJson(req, res, 200, {
          groupId,
          deviceId: body.deviceId,
          deviceToken,
          activeDeviceId,
          devices,
          serverTime: nowTs,
        });
        return;
      }

      if (url.pathname === '/v1/connect/devices' && req.method === 'GET') {
        const groupId = (url.searchParams.get('groupId') || '').trim();
        if (!validId(groupId)) {
          sendJson(req, res, 400, { error: 'invalid_group_id' });
          return;
        }
        const { token, deviceId } = extractAuth(req);
        if (!store.verifyDeviceToken(groupId, deviceId, token)) {
          sendJson(req, res, 401, { error: 'unauthorized' });
          return;
        }
        store.updateDeviceSeen(nowTs, groupId, deviceId);
        sendJson(req, res, 200, {
          activeDeviceId: hub.getActiveDeviceId(groupId),
          devices: hub.listDevices(groupId),
          serverTime: nowTs,
        });
        return;
      }

      if (url.pathname.startsWith('/v1/connect/devices/') && req.method === 'DELETE') {
        const groupId = (url.searchParams.get('groupId') || '').trim();
        let targetId = '';
        try {
          targetId = decodeURIComponent(url.pathname.slice('/v1/connect/devices/'.length));
        } catch {
          sendJson(req, res, 400, { error: 'invalid_parameters' });
          return;
        }
        if (!validId(groupId) || !validId(targetId)) {
          sendJson(req, res, 400, { error: 'invalid_parameters' });
          return;
        }
        const { token, deviceId } = extractAuth(req);
        if (!store.verifyDeviceToken(groupId, deviceId, token)) {
          sendJson(req, res, 401, { error: 'unauthorized' });
          return;
        }
        store.deleteDevice(groupId, targetId);
        if (store.getStoredActiveDeviceId(groupId) === targetId) {
          store.setActiveDeviceId(groupId, null);
        }
        hub.closeDeviceSockets(groupId, targetId, 'device_unlinked');
        const devices = hub.listDevices(groupId);
        const activeDeviceId = hub.getActiveDeviceId(groupId);
        hub.broadcast(groupId, { type: 'devices_updated', activeDeviceId, devices, serverTime: nowTs });
        sendJson(req, res, 200, { ok: true, activeDeviceId, devices, serverTime: nowTs });
        return;
      }

      if (url.pathname === '/v1/connect/ws' && req.method === 'GET') {
        sendJson(req, res, 426, { error: 'websocket_required' }, { upgrade: 'websocket' });
        return;
      }

      sendJson(req, res, 404, { error: 'not_found' });
    } catch (err) {
      const status = Number(err?.status) || 500;
      const message = status < 500 ? err.message : 'internal_error';
      if (status >= 500) {
        console.error('[seaowapi] internal error:', err);
      }
      sendJson(req, res, status, { error: message });
    }
  };
}
