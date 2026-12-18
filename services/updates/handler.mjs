const SHOWCASE_HOST = 'music.seaow.com';
const ALLOWED_HOSTS = new Set(['music.seaow.com', 'cdn.seaow.com']);
const SHOWCASE_PATHS = new Set(['/', '/privacy', '/download']);
const METHODS = 'GET, HEAD, OPTIONS';
const NO_CACHE = 'no-cache, no-store, must-revalidate';
const ALLOWED_CORS_ORIGINS = new Set([
  'http://tauri.localhost',
  'https://tauri.localhost',
  'tauri://localhost',
  'https://music.seaow.com',
  'https://cdn.seaow.com'
]);

const HSTS = 'max-age=63072000; includeSubDomains; preload';
const CSP = "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
const PERMISSIONS_POLICY =
  'accelerometer=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()';

const SAFE_UPDATE_PATH = /^\/updates\/(?:[A-Za-z0-9._-]+\/)*[A-Za-z0-9._-]+$/;
const MAX_PATH_LEN = 256;

const RATE_WINDOW_MS = 60_000;
const RATE_LIMIT_MAX_REQUESTS = 180;
const RATE_MAP_MAX_ENTRIES = 4096;

function createRateLimiter({ windowMs = RATE_WINDOW_MS, maxRequests = RATE_LIMIT_MAX_REQUESTS } = {}) {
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
          retryAfterSec: Math.max(1, Math.ceil((existing.resetAt - now) / 1000))
        };
      }
      existing.count += 1;
      return { allowed: true, retryAfterSec: 0 };
    }
  };
}

function clientIp(request) {
  const cfIp = request.headers.get('cf-connecting-ip')?.trim();
  if (cfIp) return cfIp;
  const xff = request.headers.get('x-forwarded-for')?.split(',')[0]?.trim();
  return xff || 'unknown';
}

function baseHeaders(request) {
  const headers = new Headers({
    'Strict-Transport-Security': HSTS,
    'Content-Security-Policy': CSP,
    'X-Content-Type-Options': 'nosniff',
    'X-Frame-Options': 'DENY',
    'Referrer-Policy': 'no-referrer',
    'Permissions-Policy': PERMISSIONS_POLICY,
    'Cross-Origin-Resource-Policy': 'cross-origin',
    'Access-Control-Expose-Headers': 'ETag, Content-Length, Content-Range, Accept-Ranges'
  });
  const origin = request?.headers?.get('origin');
  if (origin && ALLOWED_CORS_ORIGINS.has(origin)) {
    headers.set('Access-Control-Allow-Origin', origin);
    headers.set('Vary', 'Origin');
  }
  return headers;
}

function reply(request, message, status, headers = baseHeaders(request)) {
  if (status >= 400 && !headers.has('Cache-Control')) {
    headers.set('Cache-Control', NO_CACHE);
  }
  return new Response(request.method === 'HEAD' ? null : message, { status, headers });
}

export function isValidUpdatePathname(rawPathname) {
  if (typeof rawPathname !== 'string' || rawPathname.length === 0 || rawPathname.length > MAX_PATH_LEN) {
    return false;
  }
  if (rawPathname.includes('%') || rawPathname.includes('\\') || rawPathname.includes('//')) {
    return false;
  }
  if (!SAFE_UPDATE_PATH.test(rawPathname)) {
    return false;
  }
  const segments = rawPathname.slice(1).split('/');
  for (const segment of segments) {
    if (!segment || segment === '.' || segment === '..' || segment.endsWith('.')) {
      return false;
    }
  }
  return true;
}

function etags(value) {
  return value?.match(/(?:W\/)?"[^"]*"|\*/g) ?? [];
}

function conditionStatus(headers, object) {
  const modified = Math.floor(object.uploaded.getTime() / 1000) * 1000;
  const match = headers.get('if-match');
  if (match !== null) {
    if (!etags(match).some((tag) => tag === '*' || tag === object.httpEtag)) return 412;
  } else {
    const unmodified = Date.parse(headers.get('if-unmodified-since'));
    if (Number.isFinite(unmodified) && modified > unmodified) return 412;
  }
  const noneMatch = headers.get('if-none-match');
  if (noneMatch !== null) {
    if (etags(noneMatch).some((tag) => tag === '*' || tag.replace(/^W\//, '') === object.httpEtag)) return 304;
  } else {
    const since = Date.parse(headers.get('if-modified-since'));
    if (Number.isFinite(since) && modified <= since) return 304;
  }
  return 200;
}

function requestedRange(headers, object) {
  const value = headers.get('range');
  if (!value) return null;
  const ifRange = headers.get('if-range');
  if (ifRange) {
    const date = Date.parse(ifRange);
    const matches =
      ifRange === object.httpEtag ||
      (!ifRange.startsWith('W/') &&
        Number.isFinite(date) &&
        Math.floor(object.uploaded.getTime() / 1000) * 1000 <= date);
    if (!matches) return null;
  }
  // Multiple or malformed ranges fall back to a complete representation.
  const match = /^bytes=(\d*)-(\d*)$/.exec(value.trim());
  if (!match || (!match[1] && !match[2])) return null;
  const first = match[1] ? Number(match[1]) : null;
  const last = match[2] ? Number(match[2]) : null;
  if (
    (first !== null && !Number.isSafeInteger(first)) ||
    (last !== null && !Number.isSafeInteger(last))
  ) {
    return null;
  }
  if (first !== null && last !== null && last < first) return null;
  if (!object.size || (first !== null && first >= object.size) || (first === null && last === 0)) {
    return false;
  }
  const offset = first === null ? Math.max(0, object.size - last) : first;
  const end = first === null || last === null ? object.size - 1 : Math.min(last, object.size - 1);
  return { offset, length: end - offset + 1 };
}

function safeDownloadFilename(key) {
  const raw = key.split('/').pop() || 'download';
  const cleaned = raw.replace(/[^A-Za-z0-9._-]/g, '_');
  return cleaned.startsWith('.') ? `_${cleaned}` : cleaned;
}

function objectHeaders(request, object, key) {
  const headers = baseHeaders(request);
  object.writeHttpMetadata(headers);
  // Always re-apply mandatory security headers so R2 metadata can never weaken them.
  headers.set('Strict-Transport-Security', HSTS);
  headers.set('Content-Security-Policy', CSP);
  headers.set('X-Content-Type-Options', 'nosniff');
  headers.set('X-Frame-Options', 'DENY');
  headers.set('Referrer-Policy', 'no-referrer');
  headers.set('Permissions-Policy', PERMISSIONS_POLICY);
  headers.set('Cross-Origin-Resource-Policy', 'cross-origin');
  headers.set('ETag', object.httpEtag);
  headers.set('Last-Modified', object.uploaded.toUTCString());
  headers.set('Accept-Ranges', 'bytes');

  if (key.endsWith('.json') || key.endsWith('.sig') || key.endsWith('.txt')) {
    headers.set('Cache-Control', NO_CACHE);
    headers.set(
      'Content-Type',
      key.endsWith('.json') ? 'application/json; charset=utf-8' : 'text/plain; charset=utf-8'
    );
  } else {
    headers.set('Cache-Control', 'public, max-age=3600');
    if (!headers.has('Content-Type')) {
      headers.set('Content-Type', 'application/octet-stream');
    }
    headers.set('Content-Disposition', `attachment; filename="${safeDownloadFilename(key)}"`);
  }
  return headers;
}

export function createHandler(installer, options = {}) {
  const limiter = createRateLimiter(options.rateLimit);
  const nowFn = options.now ?? Date.now;
  const staticInstallerLen =
    typeof installer === 'string' ? new TextEncoder().encode(installer).length : null;

  return {
    async fetch(request, env = {}) {
      let url;
      try {
        url = new URL(request.url);
      } catch {
        return reply(request, 'Bad Request', 400);
      }

      const host = url.hostname.toLowerCase();
      const rawPath = url.pathname;

      if (
        host === SHOWCASE_HOST &&
        SHOWCASE_PATHS.has(rawPath) &&
        (request.method === 'GET' || request.method === 'HEAD') &&
        env?.WEB &&
        typeof env.WEB.fetch === 'function'
      ) {
        return env.WEB.fetch(request);
      }

      const isInstaller = rawPath === '/install.sh';
      const isUpdate = isValidUpdatePathname(rawPath);

      if (!ALLOWED_HOSTS.has(host) || (!isInstaller && !isUpdate)) {
        return reply(request, 'Not Found', 404);
      }

      if (request.method === 'OPTIONS') {
        const headers = baseHeaders(request);
        headers.set('Access-Control-Allow-Methods', METHODS);
        headers.set(
          'Access-Control-Allow-Headers',
          'Range, If-Range, If-Match, If-None-Match, If-Modified-Since, If-Unmodified-Since'
        );
        headers.set('Access-Control-Max-Age', '86400');
        return new Response(null, { status: 204, headers });
      }

      if (request.method !== 'GET' && request.method !== 'HEAD') {
        const headers = baseHeaders(request);
        headers.set('Allow', METHODS);
        return reply(request, 'Method Not Allowed', 405, headers);
      }

      const ip = clientIp(request);
      if (env?.RATE_LIMITER && typeof env.RATE_LIMITER.limit === 'function') {
        const outcome = await env.RATE_LIMITER.limit({ key: `updates:${ip}` });
        if (!outcome?.success) {
          const headers = baseHeaders(request);
          headers.set('Retry-After', '60');
          headers.set('Cache-Control', NO_CACHE);
          return reply(request, 'Too Many Requests', 429, headers);
        }
      } else {
        const rate = limiter.check(ip, nowFn());
        if (!rate.allowed) {
          const headers = baseHeaders(request);
          headers.set('Retry-After', String(rate.retryAfterSec));
          headers.set('Cache-Control', NO_CACHE);
          return reply(request, 'Too Many Requests', 429, headers);
        }
      }

      if (isInstaller) {
        const scriptBody = typeof installer === 'function' ? await installer() : installer;
        if (typeof scriptBody !== 'string') {
          return reply(request, 'Not Found', 404);
        }
        const byteLen =
          staticInstallerLen !== null ? staticInstallerLen : new TextEncoder().encode(scriptBody).length;
        const headers = baseHeaders(request);
        headers.set('Content-Type', 'text/plain; charset=utf-8');
        headers.set('Cache-Control', NO_CACHE);
        headers.set('Content-Length', String(byteLen));
        return reply(request, scriptBody, 200, headers);
      }

      if (!env?.UPDATES_BUCKET) {
        const headers = baseHeaders(request);
        headers.set('Retry-After', '5');
        headers.set('Cache-Control', NO_CACHE);
        return reply(request, 'Service Unavailable', 503, headers);
      }

      const key = rawPath.slice(1);
      let object;
      try {
        object = await env.UPDATES_BUCKET.head(key);
      } catch {
        const headers = baseHeaders(request);
        headers.set('Retry-After', '1');
        headers.set('Cache-Control', NO_CACHE);
        return reply(request, 'Temporarily Unavailable', 503, headers);
      }

      // Guard each read with its ETag so a concurrent publication cannot combine
      // the headers of one object version with the body of another.
      for (let attempt = 0; attempt < 2; attempt++) {
        if (!object) return reply(request, 'Not Found', 404);
        const headers = objectHeaders(request, object, key);
        const condition = conditionStatus(request.headers, object);
        if (condition !== 200) return reply(request, null, condition, headers);
        headers.set('Content-Length', String(object.size));
        if (request.method === 'HEAD') return reply(request, null, 200, headers);
        const range = requestedRange(request.headers, object);
        if (range === false) {
          headers.delete('Content-Length');
          headers.set('Content-Range', `bytes */${object.size}`);
          return reply(request, null, 416, headers);
        }
        let body;
        try {
          body = await env.UPDATES_BUCKET.get(key, {
            onlyIf: { etagMatches: object.etag },
            ...(range ? { range } : {})
          });
        } catch {
          const errHeaders = baseHeaders(request);
          errHeaders.set('Retry-After', '1');
          errHeaders.set('Cache-Control', NO_CACHE);
          return reply(request, 'Temporarily Unavailable', 503, errHeaders);
        }
        if (!body) return reply(request, 'Not Found', 404);
        if (!body.body) {
          object = body;
          continue;
        }
        if (range) {
          headers.set('Content-Range', `bytes ${range.offset}-${range.offset + range.length - 1}/${object.size}`);
          headers.set('Content-Length', String(range.length));
        }
        return new Response(body.body, { status: range ? 206 : 200, headers });
      }

      const headers = baseHeaders(request);
      headers.set('Retry-After', '1');
      headers.set('Cache-Control', NO_CACHE);
      return reply(request, 'Temporarily Unavailable', 503, headers);
    }
  };
}
