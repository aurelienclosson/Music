/**
 * SQLite persistence, input sanitization, and device authentication for the
 * Seaow Connect API (`services/api`).
 *
 * Manages three WAL-backed tables (`pair_codes`, `devices`, `hub_meta`), hashes
 * per-device bearer tokens with SHA-256 verified via `crypto.timingSafeEqual`,
 * and enforces bounded lengths/allowlists on every synced metadata field.
 */

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';

export const PAIR_CODE_ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
export const PAIR_CODE_LENGTH = 6;
export const PAIR_CODE_TTL_MS = 5 * 60 * 1000;
export const MAX_DEVICES_PER_GROUP = 16;
export const MAX_SYNC_QUEUE_ITEMS = 25;

export const VALID_PLATFORMS = new Set(['android', 'windows', 'linux', 'macos', 'web']);
export const VALID_SHUFFLE_MODES = new Set(['off', 'shuffle', 'smart']);
export const VALID_REPEAT_MODES = new Set(['off', 'all', 'one']);

export function normalizePairCode(raw) {
  if (typeof raw !== 'string') return '';
  const cleaned = raw.toUpperCase().replace(/[^A-Z0-9]/g, '');
  if (cleaned.length !== PAIR_CODE_LENGTH) return '';
  for (const ch of cleaned) {
    if (!PAIR_CODE_ALPHABET.includes(ch)) return '';
  }
  return cleaned;
}

function generatePairCode() {
  const bytes = crypto.randomBytes(PAIR_CODE_LENGTH);
  let out = '';
  for (let i = 0; i < PAIR_CODE_LENGTH; i++) {
    out += PAIR_CODE_ALPHABET[bytes[i] % PAIR_CODE_ALPHABET.length];
  }
  return out;
}

function generateSecretToken() {
  return crypto.randomBytes(32).toString('hex');
}

function sha256Hex(value) {
  return crypto.createHash('sha256').update(String(value)).digest('hex');
}

function constantTimeEqualHex(a, b) {
  if (typeof a !== 'string' || typeof b !== 'string') return false;
  const bufA = Buffer.from(a, 'utf8');
  const bufB = Buffer.from(b, 'utf8');
  if (bufA.length !== bufB.length) return false;
  return crypto.timingSafeEqual(bufA, bufB);
}

export function validId(value, maxLen = 80) {
  return typeof value === 'string' && value.length >= 4 && value.length <= maxLen && /^[A-Za-z0-9._-]+$/.test(value);
}

export function sanitizeLabel(value, fallback, maxLen = 64) {
  if (typeof value !== 'string') return fallback;
  const trimmed = value.replace(/[\u0000-\u001F\u007F]/g, '').trim().slice(0, maxLen);
  return trimmed || fallback;
}

export function sanitizeDeviceName(value) {
  if (typeof value !== 'string') return '';
  return value.replace(/[\u0000-\u001F\u007F-\u009F]/g, '').trim().slice(0, 64).trim();
}

export function sanitizeCompactTrack(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const id = typeof raw.id === 'string' ? raw.id.replace(/[\u0000-\u001F\u007F]/g, '').trim().slice(0, 64) : '';
  if (!id) return null;
  const hue = typeof raw.hue === 'number' && Number.isFinite(raw.hue) ? Math.max(0, Math.min(360, Math.round(raw.hue))) : 0;
  const duration = typeof raw.duration === 'number' && Number.isFinite(raw.duration) ? Math.max(0, Math.round(raw.duration)) : 0;
  const cover = typeof raw.cover === 'string' && raw.cover.startsWith('https://') ? raw.cover.slice(0, 512) : null;
  return {
    id,
    title: sanitizeLabel(raw.title, id, 140),
    artist: sanitizeLabel(raw.artist, '', 140),
    album: sanitizeLabel(raw.album, '', 140),
    cover,
    duration,
    hue,
  };
}

export function sanitizeSyncQueue(rawQueue) {
  if (!Array.isArray(rawQueue)) return [];
  const out = [];
  for (const item of rawQueue) {
    if (out.length >= MAX_SYNC_QUEUE_ITEMS) break;
    const clean = sanitizeCompactTrack(item);
    if (clean) out.push(clean);
  }
  return out;
}

export function sanitizePlaybackSnapshot(rawPlayback, ts) {
  const queue = sanitizeSyncQueue(rawPlayback.queue);
  const rawIdx = typeof rawPlayback.queueIndex === 'number' && Number.isInteger(rawPlayback.queueIndex) ? rawPlayback.queueIndex : 0;
  const queueIndex = queue.length > 0 ? Math.max(0, Math.min(rawIdx, queue.length - 1)) : 0;
  const priorityCount =
    typeof rawPlayback.priorityCount === 'number' && Number.isInteger(rawPlayback.priorityCount)
      ? Math.max(0, Math.min(rawPlayback.priorityCount, Math.max(0, queue.length - 1 - queueIndex)))
      : 0;
  return {
    trackId: typeof rawPlayback.trackId === 'string' && rawPlayback.trackId.trim() ? rawPlayback.trackId.trim().slice(0, 64) : null,
    title: sanitizeLabel(rawPlayback.title, '', 140),
    artist: sanitizeLabel(rawPlayback.artist, '', 140),
    album: sanitizeLabel(rawPlayback.album, '', 140),
    cover: typeof rawPlayback.cover === 'string' && rawPlayback.cover.startsWith('https://') ? rawPlayback.cover.slice(0, 512) : null,
    hue: typeof rawPlayback.hue === 'number' && Number.isFinite(rawPlayback.hue) ? Math.max(0, Math.min(360, Math.round(rawPlayback.hue))) : 0,
    playing: Boolean(rawPlayback.playing),
    position: typeof rawPlayback.position === 'number' && Number.isFinite(rawPlayback.position) ? Math.max(0, rawPlayback.position) : 0,
    duration: typeof rawPlayback.duration === 'number' && Number.isFinite(rawPlayback.duration) ? Math.max(0, rawPlayback.duration) : 0,
    volume: typeof rawPlayback.volume === 'number' && Number.isFinite(rawPlayback.volume) ? Math.min(100, Math.max(0, Math.round(rawPlayback.volume))) : 100,
    shuffleMode: VALID_SHUFFLE_MODES.has(rawPlayback.shuffleMode) ? rawPlayback.shuffleMode : 'off',
    repeat: VALID_REPEAT_MODES.has(rawPlayback.repeat) ? rawPlayback.repeat : 'off',
    outputName: sanitizeLabel(rawPlayback.outputName, '', 80),
    queue,
    queueIndex,
    priorityCount,
    updatedAt: ts,
  };
}

function openConnectDatabase(sqlitePath) {
  if (sqlitePath !== ':memory:') {
    fs.mkdirSync(path.dirname(path.resolve(sqlitePath)), { recursive: true });
  }
  const db = new DatabaseSync(sqlitePath);
  db.exec(`
    PRAGMA journal_mode = WAL;
    PRAGMA synchronous = NORMAL;
    PRAGMA busy_timeout = 5000;

    CREATE TABLE IF NOT EXISTS pair_codes (
      code TEXT PRIMARY KEY,
      group_id TEXT NOT NULL,
      created_by TEXT NOT NULL,
      expires_at INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_pair_codes_expires ON pair_codes (expires_at);

    CREATE TABLE IF NOT EXISTS devices (
      group_id TEXT NOT NULL,
      device_id TEXT NOT NULL,
      device_name TEXT NOT NULL,
      platform TEXT NOT NULL,
      token_hash TEXT NOT NULL,
      created_at INTEGER NOT NULL,
      last_seen_at INTEGER NOT NULL,
      playback_json TEXT,
      PRIMARY KEY (group_id, device_id)
    );

    CREATE TABLE IF NOT EXISTS hub_meta (
      group_id TEXT NOT NULL,
      key TEXT NOT NULL,
      value TEXT,
      PRIMARY KEY (group_id, key)
    );
  `);
  return db;
}

export function createConnectStore(sqlitePath) {
  const db = openConnectDatabase(sqlitePath);

  const stmts = {
    pruneExpiredPairs: db.prepare('DELETE FROM pair_codes WHERE expires_at <= ?'),
    deletePairByCreator: db.prepare('DELETE FROM pair_codes WHERE group_id = ? AND created_by = ?'),
    findPairCode: db.prepare('SELECT code FROM pair_codes WHERE code = ?'),
    insertPairCode: db.prepare('INSERT INTO pair_codes (code, group_id, created_by, expires_at) VALUES (?, ?, ?, ?)'),
    getPairCodeRow: db.prepare('SELECT code, group_id, expires_at FROM pair_codes WHERE code = ?'),
    deletePairCode: db.prepare('DELETE FROM pair_codes WHERE code = ?'),

    countGroupDevices: db.prepare('SELECT COUNT(*) AS cnt FROM devices WHERE group_id = ?'),
    findDevice: db.prepare('SELECT device_id FROM devices WHERE group_id = ? AND device_id = ?'),
    getDeviceName: db.prepare('SELECT device_name FROM devices WHERE group_id = ? AND device_id = ?'),
    getDeviceTokenHash: db.prepare('SELECT token_hash FROM devices WHERE group_id = ? AND device_id = ?'),
    getDevicePlayback: db.prepare('SELECT playback_json FROM devices WHERE group_id = ? AND device_id = ?'),
    upsertDevice: db.prepare(`
      INSERT INTO devices (group_id, device_id, device_name, platform, token_hash, created_at, last_seen_at)
      VALUES (?, ?, ?, ?, ?, ?, ?)
      ON CONFLICT(group_id, device_id) DO UPDATE SET
        device_name = excluded.device_name,
        platform = excluded.platform,
        token_hash = excluded.token_hash,
        last_seen_at = excluded.last_seen_at
    `),
    updateDeviceMeta: db.prepare(
      'UPDATE devices SET device_name = ?, platform = ?, last_seen_at = ? WHERE group_id = ? AND device_id = ?'
    ),
    updateDeviceName: db.prepare(
      'UPDATE devices SET device_name = ? WHERE group_id = ? AND device_id = ?'
    ),
    updateDeviceSeen: db.prepare('UPDATE devices SET last_seen_at = ? WHERE group_id = ? AND device_id = ?'),
    updateDevicePlayback: db.prepare(
      'UPDATE devices SET last_seen_at = ?, playback_json = ? WHERE group_id = ? AND device_id = ?'
    ),
    clearDevicePlayback: db.prepare('UPDATE devices SET playback_json = NULL WHERE group_id = ? AND device_id = ?'),
    listGroupDevices: db.prepare(
      'SELECT device_id, device_name, platform, created_at, last_seen_at, playback_json FROM devices WHERE group_id = ? ORDER BY created_at ASC'
    ),
    deleteDevice: db.prepare('DELETE FROM devices WHERE group_id = ? AND device_id = ?'),

    getHubMeta: db.prepare('SELECT value FROM hub_meta WHERE group_id = ? AND key = ?'),
    upsertHubMeta: db.prepare(`
      INSERT INTO hub_meta (group_id, key, value) VALUES (?, ?, ?)
      ON CONFLICT(group_id, key) DO UPDATE SET value = excluded.value
    `),
    deleteHubMeta: db.prepare('DELETE FROM hub_meta WHERE group_id = ? AND key = ?'),
  };

  function verifyDeviceToken(groupId, deviceId, rawToken) {
    if (!validId(groupId) || !validId(deviceId) || typeof rawToken !== 'string' || rawToken.length < 32) {
      return false;
    }
    const row = stmts.getDeviceTokenHash.get(groupId, deviceId);
    if (!row || typeof row.token_hash !== 'string') return false;
    return constantTimeEqualHex(row.token_hash, sha256Hex(rawToken));
  }

  function registerDevice(groupId, deviceId, deviceName, platform, nowTs) {
    const existing = stmts.findDevice.get(groupId, deviceId);
    if (!existing) {
      const count = Number(stmts.countGroupDevices.get(groupId)?.cnt ?? 0);
      if (count >= MAX_DEVICES_PER_GROUP) {
        throw Object.assign(new Error('device_limit_reached'), { status: 409 });
      }
    }
    const token = generateSecretToken();
    stmts.upsertDevice.run(groupId, deviceId, deviceName, platform, sha256Hex(token), nowTs, nowTs);
    return token;
  }

  function issuePairCode(groupId, deviceId, nowTs) {
    stmts.pruneExpiredPairs.run(nowTs);
    stmts.deletePairByCreator.run(groupId, deviceId);
    let code = '';
    for (let attempt = 0; attempt < 8; attempt++) {
      const candidate = generatePairCode();
      if (!stmts.findPairCode.get(candidate)) {
        code = candidate;
        break;
      }
    }
    if (!code) {
      throw Object.assign(new Error('code_allocation_failed'), { status: 503 });
    }
    const expiresAt = nowTs + PAIR_CODE_TTL_MS;
    stmts.insertPairCode.run(code, groupId, deviceId, expiresAt);
    return { code, expiresAt, qrUri: `seaow://connect/pair?code=${code}` };
  }

  function consumePairCode(rawCode, nowTs) {
    stmts.pruneExpiredPairs.run(nowTs);
    const code = normalizePairCode(rawCode);
    if (!code) throw Object.assign(new Error('invalid_code'), { status: 400 });
    const row = stmts.getPairCodeRow.get(code);
    if (!row) throw Object.assign(new Error('code_not_found'), { status: 404 });
    stmts.deletePairCode.run(code);
    if (Number(row.expires_at) <= nowTs) {
      throw Object.assign(new Error('code_expired'), { status: 410 });
    }
    return String(row.group_id);
  }

  function getStoredActiveDeviceId(groupId) {
    const row = stmts.getHubMeta.get(groupId, 'active_device_id');
    return typeof row?.value === 'string' && row.value.trim() ? row.value.trim() : null;
  }

  function setActiveDeviceId(groupId, deviceId) {
    if (deviceId && validId(deviceId)) {
      stmts.upsertHubMeta.run(groupId, 'active_device_id', deviceId);
    } else {
      stmts.deleteHubMeta.run(groupId, 'active_device_id');
    }
  }

  function markDeviceSnapshotPaused(groupId, deviceId, nowTs) {
    const raw = stmts.getDevicePlayback.get(groupId, deviceId)?.playback_json;
    if (typeof raw !== 'string' || !raw) return;
    try {
      const snap = JSON.parse(raw);
      if (snap && typeof snap === 'object' && snap.playing) {
        snap.playing = false;
        snap.updatedAt = nowTs;
        stmts.updateDevicePlayback.run(nowTs, JSON.stringify(snap), groupId, deviceId);
      }
    } catch {
      // Ignore malformed stored snapshots.
    }
  }

  function updateDeviceName(groupId, deviceId, deviceName) {
    if (!validId(groupId) || !validId(deviceId)) return false;
    const clean = sanitizeDeviceName(deviceName);
    if (!clean) return false;
    const row = stmts.getDeviceName.get(groupId, deviceId);
    if (!row || typeof row.device_name !== 'string' || row.device_name === clean) return false;
    const res = stmts.updateDeviceName.run(clean, groupId, deviceId);
    return Number(res?.changes ?? 0) > 0;
  }

  return {
    db,
    close: () => db.close(),
    pruneExpiredPairs: (ts) => stmts.pruneExpiredPairs.run(ts),
    countGroupDevices: (groupId) => Number(stmts.countGroupDevices.get(groupId)?.cnt ?? 0),
    verifyDeviceToken,
    registerDevice,
    updateDeviceName,
    updateDeviceMeta: (deviceName, platform, ts, groupId, deviceId) =>
      stmts.updateDeviceMeta.run(deviceName, platform, ts, groupId, deviceId),
    updateDeviceSeen: (ts, groupId, deviceId) => stmts.updateDeviceSeen.run(ts, groupId, deviceId),
    updateDevicePlayback: (ts, json, groupId, deviceId) => stmts.updateDevicePlayback.run(ts, json, groupId, deviceId),
    clearDevicePlayback: (groupId, deviceId) => stmts.clearDevicePlayback.run(groupId, deviceId),
    deleteDevice: (groupId, deviceId) => stmts.deleteDevice.run(groupId, deviceId),
    listGroupDeviceRows: (groupId) => stmts.listGroupDevices.all(groupId),
    getStoredActiveDeviceId,
    setActiveDeviceId,
    markDeviceSnapshotPaused,
    issuePairCode,
    consumePairCode,
  };
}
