// Self-hosted Node.js 22 HTTP server for Seaow showcase sites (`seaow.com`, `www.seaow.com`,
// and `/`, `/privacy`, `/download` on `music.seaow.com`).
// Reuses `createWebHandler()` directly to preserve 100% of `SECURITY_HEADERS` and routing invariants.

import http from 'node:http';
import { pathToFileURL } from 'node:url';
import { createWebHandler } from './handler.mjs';

const DEFAULT_PORT = Number.parseInt(process.env.PORT || '8101', 10);
const DEFAULT_HOST = process.env.HOST || '0.0.0.0';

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

function resolveRequestHost(req) {
  const remote = req.socket?.remoteAddress || '';
  const forwardedHost = isTrustedProxyIp(remote) ? req.headers['x-forwarded-host'] : null;
  const rawHost =
    (Array.isArray(forwardedHost) ? forwardedHost[0] : forwardedHost) ||
    req.headers.host ||
    'localhost';
  return String(rawHost).split(',')[0].trim();
}

export function createWebNodeServer() {
  const handler = createWebHandler();

  return http.createServer(async (req, res) => {
    try {
      const hostHeader = resolveRequestHost(req);
      const rawUrl = req.url || '/';
      const hostname = hostHeader.replace(/:\d+$/, '').toLowerCase();

      // Internal loopback healthcheck endpoint (never exposed on public domains)
      if (
        (req.method === 'GET' || req.method === 'HEAD') &&
        rawUrl === '/health' &&
        (hostname === '127.0.0.1' || hostname === 'localhost' || hostname === 'seaowweb')
      ) {
        const body = JSON.stringify({ ok: true, service: 'seaowweb', timestamp: new Date().toISOString() });
        res.writeHead(200, {
          'content-type': 'application/json; charset=utf-8',
          'cache-control': 'no-store',
          'content-length': String(Buffer.byteLength(body)),
        });
        res.end(req.method === 'HEAD' ? undefined : body);
        return;
      }

      const webHeaders = new Headers();
      for (const [key, value] of Object.entries(req.headers)) {
        if (value === undefined) continue;
        if (Array.isArray(value)) {
          for (const v of value) webHeaders.append(key, v);
        } else {
          webHeaders.set(key, value);
        }
      }

      const webReq = new Request(`https://${hostHeader}${rawUrl}`, {
        method: req.method || 'GET',
        headers: webHeaders,
      });

      const webRes = await handler.fetch(webReq);
      const outHeaders = {};
      webRes.headers.forEach((value, key) => {
        outHeaders[key] = value;
      });

      const bodyBuf =
        req.method === 'HEAD' || webRes.body === null
          ? Buffer.alloc(0)
          : Buffer.from(await webRes.arrayBuffer());

      if (req.method !== 'HEAD' && webRes.status !== 204 && webRes.status !== 304) {
        outHeaders['content-length'] = String(bodyBuf.length);
      }

      res.writeHead(webRes.status, outHeaders);
      res.end(req.method === 'HEAD' ? undefined : bodyBuf);
    } catch (err) {
      console.error('[seaowweb] request error:', err?.message || err);
      if (!res.headersSent) {
        res.writeHead(500, {
          'content-type': 'text/plain; charset=utf-8',
          'cache-control': 'no-store',
        });
      }
      res.end('Internal Server Error\n');
    }
  });
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const server = createWebNodeServer();
  server.listen(DEFAULT_PORT, DEFAULT_HOST, () => {
    console.log(`[seaowweb] Listening on http://${DEFAULT_HOST}:${DEFAULT_PORT}`);
  });

  const shutdown = (signal) => {
    console.log(`[seaowweb] Received ${signal}, shutting down...`);
    server.close(() => process.exit(0));
    setTimeout(() => process.exit(1), 10_000).unref();
  };
  process.on('SIGTERM', () => shutdown('SIGTERM'));
  process.on('SIGINT', () => shutdown('SIGINT'));
}
