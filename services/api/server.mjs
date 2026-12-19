/**
 * Self-hosted Node.js 22 + SQLite (`node:sqlite`) + WebSocket (`ws`) entry point
 * for the Seaow Connect API (`api.seaow.com`).
 *
 * Composes SQLite persistence (`db.mjs`), the live WebSocket hub (`connectHub.mjs`),
 * and REST route handlers (`routes.mjs`) with periodic pair-code cleanup, socket
 * heartbeats, and graceful shutdown.
 */

import http from 'node:http';
import { pathToFileURL } from 'node:url';
import { createConnectHub } from './connectHub.mjs';
import { createConnectStore, normalizePairCode } from './db.mjs';
import {
  ALLOWED_ORIGINS,
  clientIp,
  createHttpHandler,
  createRateLimiter,
  extractAuth,
  writeUpgradeError,
} from './routes.mjs';

const DEFAULT_PORT = Number.parseInt(process.env.PORT || '8104', 10);
const DEFAULT_HOST = process.env.HOST || '0.0.0.0';
const DEFAULT_SQLITE_PATH = process.env.SQLITE_PATH || '/data/connect.sqlite3';
const PAIR_CLEANUP_INTERVAL_MS = 60_000;

export { normalizePairCode };

export function createApiNodeServer({
  sqlitePath = DEFAULT_SQLITE_PATH,
  pairCreateMaxPerMin = 20,
  pairClaimMaxPerMin = 15,
  wsMaxPerMin = 60,
  now = Date.now,
} = {}) {
  const store = createConnectStore(sqlitePath);
  const pairCreateLimiter = createRateLimiter({ maxRequests: pairCreateMaxPerMin });
  const pairClaimLimiter = createRateLimiter({ maxRequests: pairClaimMaxPerMin });
  const wsLimiter = createRateLimiter({ maxRequests: wsMaxPerMin });

  const hub = createConnectHub({
    store,
    wsLimiter,
    allowedOrigins: ALLOWED_ORIGINS,
    clientIp,
    extractAuth,
    writeUpgradeError,
    now,
  });

  const httpServer = http.createServer(
    createHttpHandler({ store, hub, pairCreateLimiter, pairClaimLimiter, now })
  );
  httpServer.on('upgrade', (request, socket, head) => hub.handleUpgrade(request, socket, head));

  const cleanupInterval = setInterval(() => {
    try {
      store.pruneExpiredPairs(now());
    } catch {
      // Ignore cleanup errors during shutdown.
    }
  }, PAIR_CLEANUP_INTERVAL_MS);
  cleanupInterval.unref();

  const heartbeatInterval = hub.startHeartbeat();

  let closed = false;
  function closeAll() {
    if (closed) return Promise.resolve();
    closed = true;
    clearInterval(cleanupInterval);
    clearInterval(heartbeatInterval);
    hub.closeSockets();
    return new Promise((resolve) => {
      hub.wss.close(() => {
        httpServer.close(() => {
          try {
            store.close();
          } catch {
            // Ignore close errors.
          }
          resolve();
        });
        httpServer.closeAllConnections?.();
      });
    });
  }

  return { httpServer, wss: hub.wss, db: store.db, store, hub, close: closeAll };
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const api = createApiNodeServer();
  api.httpServer.listen(DEFAULT_PORT, DEFAULT_HOST, () => {
    console.log(`[seaowapi] Listening on http://${DEFAULT_HOST}:${DEFAULT_PORT} (sqlite=${DEFAULT_SQLITE_PATH})`);
  });

  const shutdown = (signal) => {
    console.log(`[seaowapi] Received ${signal}, shutting down...`);
    api.close().then(() => process.exit(0));
    setTimeout(() => process.exit(1), 10_000).unref();
  };
  process.on('SIGTERM', () => shutdown('SIGTERM'));
  process.on('SIGINT', () => shutdown('SIGINT'));
}
