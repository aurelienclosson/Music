/**
 * Real-time WebSocket hub for Seaow Connect (`services/api`).
 *
 * Tracks authenticated sockets per device group, enforces strict origin checks,
 * payload bounds, and auth timeouts, maintains the single active playback device
 * (`activeDeviceId`) with automatic pause handoff to superseded devices, and
 * relays remote playback commands across paired clients.
 */

import { WebSocketServer, WebSocket } from 'ws';
import { sanitizeDeviceName, sanitizePlaybackSnapshot, validId } from './db.mjs';

export const WS_PING_INTERVAL_MS = 30_000;
export const WS_STALE_TIMEOUT_MS = 90_000;
export const WS_AUTH_TIMEOUT_MS = 15_000;
export const MAX_WS_MESSAGE_BYTES = 64 * 1024;

export const VALID_COMMANDS = new Set([
  'play',
  'pause',
  'toggle',
  'next',
  'prev',
  'seek',
  'volume',
  'transfer',
  'queue_add',
  'play_tracks',
  'play_next',
  'enqueue',
  'queue_jump',
  'queue_remove',
  'queue_clear',
  'shuffle',
  'repeat',
  'activate',
]);

export function createConnectHub({
  store,
  wsLimiter,
  allowedOrigins,
  clientIp,
  extractAuth,
  writeUpgradeError,
  now = Date.now,
}) {
  /** @type {Map<string, Set<WebSocket>>} */
  const groupSockets = new Map();
  /** @type {WeakMap<WebSocket, { groupId: string, deviceId: string, authenticated: boolean, lastActivityAt: number, authTimer: NodeJS.Timeout | null, closed: boolean }>} */
  const socketMeta = new WeakMap();

  const wss = new WebSocketServer({
    noServer: true,
    maxPayload: MAX_WS_MESSAGE_BYTES + 16 * 1024,
  });

  function getGroupSocketSet(groupId, create = false) {
    let set = groupSockets.get(groupId);
    if (!set && create) {
      set = new Set();
      groupSockets.set(groupId, set);
    }
    return set;
  }

  function removeSocketFromGroup(ws) {
    const meta = socketMeta.get(ws);
    if (!meta) return;
    if (meta.authTimer) {
      clearTimeout(meta.authTimer);
      meta.authTimer = null;
    }
    const set = groupSockets.get(meta.groupId);
    if (set) {
      set.delete(ws);
      if (set.size === 0) groupSockets.delete(meta.groupId);
    }
  }

  function onlineDeviceIds(groupId, excludeWs = null) {
    const online = new Set();
    const set = groupSockets.get(groupId);
    if (!set) return online;
    for (const ws of set) {
      if (excludeWs && ws === excludeWs) continue;
      if (ws.readyState !== WebSocket.OPEN) continue;
      const meta = socketMeta.get(ws);
      if (meta && meta.authenticated && meta.deviceId) {
        online.add(meta.deviceId);
      }
    }
    return online;
  }

  function getActiveDeviceId(groupId, excludeWs = null) {
    const stored = store.getStoredActiveDeviceId(groupId);
    if (!stored) return null;
    return onlineDeviceIds(groupId, excludeWs).has(stored) ? stored : null;
  }

  function listDevices(groupId, excludeWs = null) {
    const online = onlineDeviceIds(groupId, excludeWs);
    return store.listGroupDeviceRows(groupId).map((row) => {
      const deviceId = String(row.device_id);
      const isOnline = online.has(deviceId);
      let playback = null;
      if (isOnline && typeof row.playback_json === 'string' && row.playback_json) {
        try {
          playback = JSON.parse(row.playback_json);
        } catch {
          playback = null;
        }
      }
      return {
        deviceId,
        deviceName: String(row.device_name),
        platform: String(row.platform),
        online: isOnline,
        createdAt: Number(row.created_at),
        lastSeenAt: Number(row.last_seen_at),
        playback,
      };
    });
  }

  function broadcast(groupId, payload, excludeDeviceId = null, excludeWs = null) {
    const set = groupSockets.get(groupId);
    if (!set || set.size === 0) return;
    const serialized = JSON.stringify(payload);
    for (const ws of set) {
      if (excludeWs && ws === excludeWs) continue;
      if (ws.readyState !== WebSocket.OPEN) continue;
      const meta = socketMeta.get(ws);
      if (!meta || !meta.authenticated) continue;
      if (excludeDeviceId && meta.deviceId === excludeDeviceId) continue;
      try {
        ws.send(serialized);
      } catch {
        // Ignore broken sockets; close handler cleans them up.
      }
    }
  }

  function sendToDevice(groupId, targetDeviceId, payload) {
    const set = groupSockets.get(groupId);
    if (!set || set.size === 0) return 0;
    const serialized = JSON.stringify(payload);
    let delivered = 0;
    for (const ws of set) {
      if (ws.readyState !== WebSocket.OPEN) continue;
      const meta = socketMeta.get(ws);
      if (!meta || !meta.authenticated || meta.deviceId !== targetDeviceId) continue;
      try {
        ws.send(serialized);
        delivered += 1;
      } catch {
        // Ignore broken socket.
      }
    }
    return delivered;
  }

  function closeDeviceSockets(groupId, targetDeviceId, reason = 'device_unlinked', exceptWs = null) {
    const set = groupSockets.get(groupId);
    if (!set) return;
    for (const ws of [...set]) {
      if (exceptWs && ws === exceptWs) continue;
      const meta = socketMeta.get(ws);
      if (meta && meta.deviceId === targetDeviceId) {
        try {
          ws.close(4003, reason);
        } catch {
          // Ignore closing errors.
        }
      }
    }
  }

  function syncOptionalDeviceName(groupId, deviceId, rawName) {
    const sanitizedName = sanitizeDeviceName(rawName);
    if (!sanitizedName) return false;
    return Boolean(store.updateDeviceName(groupId, deviceId, sanitizedName));
  }

  function finalizeAuthenticatedSocket(ws, groupId, deviceId, ts) {
    closeDeviceSockets(groupId, deviceId, 'replaced_connection', ws);
    store.updateDeviceSeen(ts, groupId, deviceId);
    const devices = listDevices(groupId);
    const activeDeviceId = getActiveDeviceId(groupId);
    ws.send(JSON.stringify({ type: 'welcome', deviceId, activeDeviceId, devices, serverTime: ts }));
    broadcast(groupId, { type: 'devices_updated', activeDeviceId, devices, serverTime: ts }, deviceId);
  }

  function handlePlaybackState(groupId, deviceId, data) {
    const ts = now();
    syncOptionalDeviceName(groupId, deviceId, data.deviceName ?? data.playback?.deviceName);
    const snapshot = sanitizePlaybackSnapshot(data.playback, ts);
    store.updateDevicePlayback(ts, JSON.stringify(snapshot), groupId, deviceId);

    const prevActiveId = getActiveDeviceId(groupId);
    const wantsActive = data.claimActive === true || snapshot.playing;
    if (wantsActive && snapshot.trackId) {
      store.setActiveDeviceId(groupId, deviceId);
      if (prevActiveId && prevActiveId !== deviceId) {
        store.markDeviceSnapshotPaused(groupId, prevActiveId, ts);
        sendToDevice(groupId, prevActiveId, {
          type: 'command',
          fromDeviceId: deviceId,
          command: 'pause',
          payload: { reason: 'superseded' },
          ts,
        });
      }
    } else if (prevActiveId === deviceId && !snapshot.trackId) {
      store.setActiveDeviceId(groupId, null);
    }

    broadcast(groupId, {
      type: 'devices_updated',
      activeDeviceId: getActiveDeviceId(groupId),
      devices: listDevices(groupId),
      serverTime: ts,
    });
  }

  function handleSocketClose(ws) {
    const meta = socketMeta.get(ws);
    removeSocketFromGroup(ws);
    if (!meta || meta.closed || !meta.authenticated) return;
    meta.closed = true;
    const { groupId, deviceId } = meta;
    if (!onlineDeviceIds(groupId, ws).has(deviceId)) {
      store.clearDevicePlayback(groupId, deviceId);
      if (store.getStoredActiveDeviceId(groupId) === deviceId) {
        store.setActiveDeviceId(groupId, null);
      }
    }
    broadcast(
      groupId,
      {
        type: 'devices_updated',
        activeDeviceId: getActiveDeviceId(groupId, ws),
        devices: listDevices(groupId, ws),
        serverTime: now(),
      },
      deviceId,
      ws
    );
  }

  function handleUpgrade(request, socket, head) {
    const origin = typeof request.headers.origin === 'string' ? request.headers.origin : '';
    if (origin && !allowedOrigins.has(origin)) {
      writeUpgradeError(socket, 403, 'Forbidden', { error: 'origin_not_allowed' });
      return;
    }

    let url;
    try {
      url = new URL(request.url || '/', 'https://api.seaow.com');
    } catch {
      writeUpgradeError(socket, 400, 'Bad Request', { error: 'invalid_url' });
      return;
    }

    if (url.pathname !== '/v1/connect/ws') {
      writeUpgradeError(socket, 404, 'Not Found', { error: 'not_found' });
      return;
    }

    const rl = wsLimiter.check(`ws:${clientIp(request)}`, now());
    if (!rl.allowed) {
      writeUpgradeError(socket, 429, 'Too Many Requests', { error: 'rate_limited' }, {
        'Retry-After': String(rl.retryAfterSec),
      });
      return;
    }

    const groupId = (url.searchParams.get('groupId') || '').trim();
    const deviceId = (url.searchParams.get('deviceId') || '').trim();
    if (!validId(groupId) || !validId(deviceId)) {
      writeUpgradeError(socket, 400, 'Bad Request', { error: 'invalid_parameters' });
      return;
    }

    const { token: headerToken } = extractAuth(request);
    let preAuthenticated = false;
    if (headerToken) {
      preAuthenticated = store.verifyDeviceToken(groupId, deviceId, headerToken);
      if (!preAuthenticated) {
        writeUpgradeError(socket, 401, 'Unauthorized', { error: 'unauthorized' });
        return;
      }
    }

    wss.handleUpgrade(request, socket, head, (ws) => {
      wss.emit('connection', ws, { groupId, deviceId, preAuthenticated });
    });
  }

  wss.on('connection', (ws, { groupId, deviceId, preAuthenticated }) => {
    const nowTs = now();
    const meta = {
      groupId,
      deviceId,
      authenticated: preAuthenticated,
      lastActivityAt: nowTs,
      authTimer: null,
      closed: false,
    };
    socketMeta.set(ws, meta);
    getGroupSocketSet(groupId, true).add(ws);

    if (preAuthenticated) {
      finalizeAuthenticatedSocket(ws, groupId, deviceId, nowTs);
    } else {
      meta.authTimer = setTimeout(() => {
        if (!meta.authenticated && ws.readyState === WebSocket.OPEN) {
          ws.close(4001, 'auth_required');
        }
      }, WS_AUTH_TIMEOUT_MS);
      meta.authTimer.unref();
    }

    ws.on('pong', () => {
      meta.lastActivityAt = now();
    });

    ws.on('message', (rawData) => {
      meta.lastActivityAt = now();
      const buf = Buffer.isBuffer(rawData)
        ? rawData
        : Array.isArray(rawData)
          ? Buffer.concat(rawData)
          : Buffer.from(rawData);

      if (buf.byteLength > MAX_WS_MESSAGE_BYTES) {
        ws.close(1009, 'message_too_large');
        return;
      }

      const raw = buf.toString('utf8');
      if (raw.length > MAX_WS_MESSAGE_BYTES) {
        ws.close(1009, 'message_too_large');
        return;
      }

      let data;
      try {
        data = JSON.parse(raw);
      } catch {
        ws.send(JSON.stringify({ type: 'error', error: 'invalid_json' }));
        return;
      }
      if (!data || typeof data !== 'object') return;

      if (!meta.authenticated) {
        if (data.type !== 'auth' || typeof data.token !== 'string') {
          ws.close(4001, 'auth_required');
          return;
        }
        if (!store.verifyDeviceToken(groupId, deviceId, data.token)) {
          ws.close(4001, 'unauthorized');
          return;
        }
        meta.authenticated = true;
        if (meta.authTimer) {
          clearTimeout(meta.authTimer);
          meta.authTimer = null;
        }
        syncOptionalDeviceName(groupId, deviceId, data.deviceName);
        finalizeAuthenticatedSocket(ws, groupId, deviceId, now());
        return;
      }

      if (data.type === 'auth') {
        if (typeof data.token === 'string' && !store.verifyDeviceToken(groupId, deviceId, data.token)) {
          ws.close(4001, 'unauthorized');
          return;
        }
        if (syncOptionalDeviceName(groupId, deviceId, data.deviceName)) {
          const ts = now();
          broadcast(groupId, {
            type: 'devices_updated',
            activeDeviceId: getActiveDeviceId(groupId),
            devices: listDevices(groupId),
            serverTime: ts,
          });
        }
        return;
      }

      if (data.type === 'ping') {
        ws.send(JSON.stringify({ type: 'pong', ts: now() }));
        return;
      }

      if (data.type === 'state' && data.playback && typeof data.playback === 'object') {
        handlePlaybackState(groupId, deviceId, data);
        return;
      }

      if (data.type === 'state' && typeof data.deviceName === 'string') {
        if (syncOptionalDeviceName(groupId, deviceId, data.deviceName)) {
          const ts = now();
          broadcast(groupId, {
            type: 'devices_updated',
            activeDeviceId: getActiveDeviceId(groupId),
            devices: listDevices(groupId),
            serverTime: ts,
          });
        }
        return;
      }

      if (data.type === 'command') {
        const cmd = typeof data.command === 'string' ? data.command : '';
        const targetDeviceId = typeof data.targetDeviceId === 'string' ? data.targetDeviceId : '';
        if (!VALID_COMMANDS.has(cmd) || !validId(targetDeviceId)) {
          ws.send(JSON.stringify({ type: 'error', error: 'invalid_command' }));
          return;
        }
        const delivered = sendToDevice(groupId, targetDeviceId, {
          type: 'command',
          fromDeviceId: deviceId,
          command: cmd,
          payload: data.payload && typeof data.payload === 'object' ? data.payload : {},
          ts: now(),
        });
        ws.send(JSON.stringify({ type: 'command_ack', command: cmd, targetDeviceId, delivered }));
      }
    });

    ws.on('close', () => handleSocketClose(ws));
    ws.on('error', () => handleSocketClose(ws));
  });

  function startHeartbeat() {
    const timer = setInterval(() => {
      const ts = now();
      for (const ws of wss.clients) {
        const meta = socketMeta.get(ws);
        if (meta && ts - meta.lastActivityAt > WS_STALE_TIMEOUT_MS) {
          try {
            ws.terminate();
          } catch {
            // Ignore termination errors.
          }
          continue;
        }
        if (ws.readyState === WebSocket.OPEN) {
          try {
            ws.ping();
          } catch {
            // Ignore ping errors.
          }
        }
      }
    }, WS_PING_INTERVAL_MS);
    timer.unref();
    return timer;
  }

  function closeSockets() {
    for (const ws of wss.clients) {
      try {
        ws.close(1001, 'server_shutdown');
      } catch {
        // Ignore close errors.
      }
    }
  }

  return {
    wss,
    onlineDeviceIds,
    getActiveDeviceId,
    listDevices,
    broadcast,
    sendToDevice,
    closeDeviceSockets,
    handleUpgrade,
    startHeartbeat,
    closeSockets,
  };
}
