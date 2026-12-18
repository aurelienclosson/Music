// Self-hosted Node.js 22 HTTP server for Seaow Music update distribution (`cdn.seaow.com` & alias `music.seaow.com`).
// Reuses `createHandler()` from `./handler.mjs` with a filesystem-backed bucket adapter over `/data/updates`
// (mapped from `/opt/seaow/updates` on GCP VM `seaow`) and forwards showcase routes on `music.seaow.com` to `seaowweb`.

import fs from 'node:fs';
import fsp from 'node:fs/promises';
import http from 'node:http';
import path from 'node:path';
import { Readable } from 'node:stream';
import { pathToFileURL } from 'node:url';
import { createHandler } from './handler.mjs';

const DEFAULT_PORT = Number.parseInt(process.env.PORT || '8102', 10);
const DEFAULT_HOST = process.env.HOST || '0.0.0.0';
const DEFAULT_UPDATES_DIR = process.env.UPDATES_DIR || '/data/updates';
const DEFAULT_WEB_UPSTREAM = process.env.WEB_UPSTREAM || 'http://seaowweb:8101';

const MIME_BY_EXT = {
  '.json': 'application/json; charset=utf-8',
  '.sig': 'text/plain; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8',
  '.sh': 'text/plain; charset=utf-8',
  '.apk': 'application/vnd.android.package-archive',
  '.exe': 'application/vnd.microsoft.portable-executable',
  '.msi': 'application/x-msi',
  '.deb': 'application/vnd.debian.binary-package',
  '.rpm': 'application/x-rpm',
  '.appimage': 'application/octet-stream',
  '.tar': 'application/x-tar',
  '.gz': 'application/gzip',
  '.zip': 'application/zip',
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.gif': 'image/gif',
  '.webp': 'image/webp',
  '.avif': 'image/avif',
  '.ico': 'image/x-icon',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.otf': 'font/otf',
};

function mimeForKey(key) {
  const ext = path.extname(key).toLowerCase();
  return MIME_BY_EXT[ext] || 'application/octet-stream';
}

function makeEtag(stat) {
  const sizeHex = stat.size.toString(16);
  const mtimeHex = Math.trunc(stat.mtimeMs).toString(16);
  const inoHex = Number.isFinite(stat.ino) ? Math.trunc(stat.ino).toString(16) : '0';
  return `${sizeHex}-${mtimeHex}-${inoHex}`;
}

export function createFsBucket(updatesDir) {
  const rootDir = path.resolve(updatesDir);
  let resolvedRootPromise = null;

  async function getResolvedRoot() {
    if (!resolvedRootPromise) {
      resolvedRootPromise = fsp.realpath(rootDir).catch(() => rootDir);
    }
    return resolvedRootPromise;
  }

  async function resolveSafeFile(key) {
    if (typeof key !== 'string' || !key.startsWith('updates/')) return null;
    const rel = key.slice('updates/'.length);
    if (!rel || rel.includes('\\') || rel.includes('\0')) return null;
    const candidate = path.resolve(rootDir, rel);
    const rootWithSep = rootDir.endsWith(path.sep) ? rootDir : `${rootDir}${path.sep}`;
    if (!candidate.startsWith(rootWithSep)) return null;

    let realPath;
    try {
      realPath = await fsp.realpath(candidate);
    } catch (err) {
      if (err && (err.code === 'ENOENT' || err.code === 'ENOTDIR')) return null;
      throw err;
    }

    const realRoot = await getResolvedRoot();
    const realRootWithSep = realRoot.endsWith(path.sep) ? realRoot : `${realRoot}${path.sep}`;
    if (!realPath.startsWith(realRootWithSep)) return null;

    let stat;
    try {
      stat = await fsp.stat(realPath);
    } catch (err) {
      if (err && (err.code === 'ENOENT' || err.code === 'ENOTDIR')) return null;
      throw err;
    }
    if (!stat.isFile()) return null;

    const etag = makeEtag(stat);
    return {
      realPath,
      metadata: {
        etag,
        httpEtag: `"${etag}"`,
        uploaded: new Date(stat.mtimeMs),
        size: stat.size,
        writeHttpMetadata(headers) {
          headers.set('Content-Type', mimeForKey(key));
        },
      },
    };
  }

  return {
    async head(key) {
      const entry = await resolveSafeFile(key);
      return entry ? entry.metadata : null;
    },

    async get(key, options = {}) {
      const entry = await resolveSafeFile(key);
      if (!entry) return null;
      if (options?.onlyIf?.etagMatches && entry.metadata.etag !== options.onlyIf.etagMatches) {
        return entry.metadata;
      }

      const range = options?.range;
      if (entry.metadata.size === 0) {
        return { ...entry.metadata, body: Readable.toWeb(Readable.from([])) };
      }

      const streamOpts = range
        ? { start: range.offset, end: range.offset + range.length - 1 }
        : {};
      const nodeStream = fs.createReadStream(entry.realPath, streamOpts);
      return {
        ...entry.metadata,
        body: Readable.toWeb(nodeStream),
      };
    },
  };
}

function createWebUpstreamBinding(webUpstreamUrl) {
  if (!webUpstreamUrl) return null;
  const upstream = new URL(webUpstreamUrl);
  const port = upstream.port ? Number.parseInt(upstream.port, 10) : 80;

  return {
    async fetch(request) {
      const targetUrl = new URL(request.url);
      const outHeaders = {
        host: targetUrl.host,
        'x-forwarded-host': targetUrl.host,
        'x-forwarded-proto': 'https',
      };
      const acceptLang = request.headers.get('accept-language');
      if (acceptLang) outHeaders['accept-language'] = acceptLang;
      const xff = request.headers.get('x-forwarded-for');
      if (xff) outHeaders['x-forwarded-for'] = xff;

      return new Promise((resolve) => {
        const proxyReq = http.request(
          {
            hostname: upstream.hostname,
            port,
            method: request.method,
            path: `${targetUrl.pathname}${targetUrl.search}`,
            headers: outHeaders,
            timeout: 10_000,
          },
          (proxyRes) => {
            const chunks = [];
            proxyRes.on('data', (c) => chunks.push(c));
            proxyRes.on('end', () => {
              const respHeaders = new Headers();
              for (const [k, v] of Object.entries(proxyRes.headers)) {
                if (v === undefined) continue;
                if (k.toLowerCase() === 'transfer-encoding' || k.toLowerCase() === 'connection') continue;
                if (Array.isArray(v)) {
                  for (const item of v) respHeaders.append(k, item);
                } else {
                  respHeaders.set(k, v);
                }
              }
              const body = request.method === 'HEAD' ? null : Buffer.concat(chunks);
              resolve(new Response(body, { status: proxyRes.statusCode || 502, headers: respHeaders }));
            });
          }
        );

        proxyReq.on('timeout', () => {
          proxyReq.destroy(new Error('web_upstream_timeout'));
        });

        proxyReq.on('error', () => {
          resolve(
            new Response('Bad Gateway', {
              status: 502,
              headers: {
                'content-type': 'text/plain; charset=utf-8',
                'cache-control': 'no-cache, no-store, must-revalidate',
              },
            })
          );
        });

        proxyReq.end();
      });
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

export function createUpdatesNodeServer({
  updatesDir = DEFAULT_UPDATES_DIR,
  webUpstream = DEFAULT_WEB_UPSTREAM,
  rateLimit,
  now,
} = {}) {
  const rootDir = path.resolve(updatesDir);
  const installerPath = path.join(rootDir, 'install.sh');
  const bucket = createFsBucket(rootDir);
  const webBinding = createWebUpstreamBinding(webUpstream);

  const loadInstaller = async () => {
    try {
      return await fsp.readFile(installerPath, 'utf8');
    } catch {
      return null;
    }
  };

  const handler = createHandler(loadInstaller, { rateLimit, now });

  return http.createServer(async (req, res) => {
    try {
      const remoteAddr = req.socket?.remoteAddress || '';
      const rawHost =
        (isTrustedProxyIp(remoteAddr) && req.headers['x-forwarded-host']
          ? String(Array.isArray(req.headers['x-forwarded-host']) ? req.headers['x-forwarded-host'][0] : req.headers['x-forwarded-host'])
          : String(req.headers.host || 'localhost'))
          .split(',')[0]
          .trim();
      const hostname = rawHost.replace(/:\d+$/, '').toLowerCase();
      const rawUrl = req.url || '/';
      const rawPathOnly = rawUrl.split('?')[0];

      // Reject raw dot-segment / traversal / encoded traversal before URL normalization can collapse `..`
      if (
        rawPathOnly.includes('..') ||
        rawPathOnly.includes('\\') ||
        rawPathOnly.includes('//') ||
        rawPathOnly.includes('%')
      ) {
        const body = 'Not Found';
        res.writeHead(404, {
          'Strict-Transport-Security': 'max-age=63072000; includeSubDomains; preload',
          'Content-Security-Policy': "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
          'X-Content-Type-Options': 'nosniff',
          'X-Frame-Options': 'DENY',
          'Referrer-Policy': 'no-referrer',
          'Permissions-Policy':
            'accelerometer=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()',
          'Cross-Origin-Resource-Policy': 'cross-origin',
          'Cache-Control': 'no-cache, no-store, must-revalidate',
          'Content-Type': 'text/plain; charset=utf-8',
          'Content-Length': String(Buffer.byteLength(body)),
        });
        res.end(req.method === 'HEAD' ? undefined : body);
        return;
      }

      // Internal loopback healthcheck endpoint
      if (
        (req.method === 'GET' || req.method === 'HEAD') &&
        rawUrl === '/health' &&
        (hostname === '127.0.0.1' || hostname === 'localhost' || hostname === 'seaowupdates')
      ) {
        const body = JSON.stringify({ ok: true, service: 'seaowupdates', timestamp: new Date().toISOString() });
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
        // Strip untrusted proxy headers if connection is not from loopback/private proxy
        const lower = key.toLowerCase();
        if ((lower === 'x-forwarded-for' || lower === 'cf-connecting-ip') && !isTrustedProxyIp(remoteAddr)) {
          continue;
        }
        if (Array.isArray(value)) {
          for (const v of value) webHeaders.append(key, v);
        } else {
          webHeaders.set(key, value);
        }
      }
      if (!webHeaders.has('x-forwarded-for') && remoteAddr) {
        webHeaders.set('x-forwarded-for', remoteAddr.replace(/^::ffff:/, ''));
      }

      const webReq = new Request(`https://${rawHost}${rawUrl}`, {
        method: req.method || 'GET',
        headers: webHeaders,
      });

      const webRes = await handler.fetch(webReq, {
        UPDATES_BUCKET: bucket,
        WEB: webBinding,
      });

      const outHeaders = {};
      webRes.headers.forEach((value, key) => {
        outHeaders[key] = value;
      });

      res.writeHead(webRes.status, outHeaders);

      if (req.method === 'HEAD' || !webRes.body) {
        res.end();
        return;
      }

      const nodeStream = Readable.fromWeb(webRes.body);
      const cleanup = () => {
        if (!nodeStream.destroyed) nodeStream.destroy();
      };
      res.once('close', cleanup);
      nodeStream.on('error', () => {
        if (!res.destroyed) res.destroy();
      });
      nodeStream.pipe(res);
    } catch (err) {
      console.error('[seaowupdates] request error:', err?.message || err);
      if (!res.headersSent) {
        res.writeHead(500, {
          'content-type': 'text/plain; charset=utf-8',
          'cache-control': 'no-cache, no-store, must-revalidate',
        });
      }
      res.end('Internal Server Error\n');
    }
  });
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const server = createUpdatesNodeServer();
  server.listen(DEFAULT_PORT, DEFAULT_HOST, () => {
    console.log(
      `[seaowupdates] Listening on http://${DEFAULT_HOST}:${DEFAULT_PORT} (dir=${path.resolve(DEFAULT_UPDATES_DIR)})`
    );
  });

  const shutdown = (signal) => {
    console.log(`[seaowupdates] Received ${signal}, shutting down...`);
    server.close(() => process.exit(0));
    setTimeout(() => process.exit(1), 10_000).unref();
  };
  process.on('SIGTERM', () => shutdown('SIGTERM'));
  process.on('SIGINT', () => shutdown('SIGINT'));
}
