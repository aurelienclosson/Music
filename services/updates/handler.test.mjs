import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createHandler, isValidUpdatePathname } from './handler.mjs';

const installer = await readFile(new URL('../../apps/desktop/assets/linux/install.sh', import.meta.url), 'utf8');
const uploaded = new Date('2026-12-05T10:00:00.500Z');

function freshHandler(options = {}) {
  return createHandler(installer, options);
}

function bucketFixture(text = '0123456789', etag = 'current') {
  const bytes = new TextEncoder().encode(text);
  const calls = [];
  const metadata = {
    etag,
    httpEtag: `"${etag}"`,
    uploaded,
    size: bytes.length,
    writeHttpMetadata(headers) {
      headers.set('Content-Type', 'application/custom');
      headers.set('Cache-Control', 'public, max-age=31536000, immutable');
      headers.set('X-Frame-Options', 'ALLOWALL');
    }
  };
  return {
    calls,
    metadata,
    async head(key) {
      calls.push(['head', key]);
      return metadata;
    },
    async get(key, options) {
      calls.push(['get', key, options]);
      assert.equal(options.onlyIf.etagMatches, etag);
      const range = options.range;
      const body = range ? bytes.slice(range.offset, range.offset + range.length) : bytes;
      return { ...metadata, body: new Response(body).body };
    }
  };
}

function fetchWith(bucket, path, init = {}, handler = freshHandler()) {
  return handler.fetch(new Request(`https://music.seaow.com${path}`, init), { UPDATES_BUCKET: bucket });
}

function assertSecurityHeaders(response) {
  assert.match(response.headers.get('Strict-Transport-Security') ?? '', /max-age=63072000; includeSubDomains; preload/);
  assert.equal(
    response.headers.get('Content-Security-Policy'),
    "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"
  );
  assert.equal(response.headers.get('X-Content-Type-Options'), 'nosniff');
  assert.equal(response.headers.get('X-Frame-Options'), 'DENY');
  assert.equal(response.headers.get('Referrer-Policy'), 'no-referrer');
  assert.match(response.headers.get('Permissions-Policy') ?? '', /camera=\(\)/);
}

test('Windows and Android manifests retain bytes, signatures, security headers and no-store headers', async () => {
  const json = '{"version":"1.0.0","signature":"signed-value"}';
  for (const path of ['/updates/release/latest.json', '/updates/android/latest.json', '/updates/android/ui/1/latest.json']) {
    const bucket = bucketFixture(json);
    const response = await fetchWith(bucket, path);
    assert.equal(response.status, 200);
    assertSecurityHeaders(response);
    assert.equal(await response.text(), json);
    assert.equal(response.headers.get('Content-Type'), 'application/json; charset=utf-8');
    assert.match(response.headers.get('Cache-Control'), /no-store/);
    assert.equal(response.headers.get('ETag'), '"current"');
    assert.equal(response.headers.get('Content-Length'), String(Buffer.byteLength(json)));
    assert.equal(bucket.calls[0][1], path.slice(1));
  }
  const signature = await fetchWith(bucketFixture('untrusted comment\nsignature\n'), '/updates/ptb/app.exe.sig');
  assert.equal(await signature.text(), 'untrusted comment\nsignature\n');
  assertSecurityHeaders(signature);
  assert.match(signature.headers.get('Cache-Control'), /no-store/);
});

test('binary GET preserves full bytes, metadata, download policy and enforces non-overridable security headers', async () => {
  const response = await fetchWith(bucketFixture(), '/updates/release/1.0.0/app.exe');
  assert.equal(response.status, 200);
  assertSecurityHeaders(response);
  assert.equal(await response.text(), '0123456789');
  assert.equal(response.headers.get('Content-Type'), 'application/custom');
  assert.equal(response.headers.get('Cache-Control'), 'public, max-age=3600');
  assert.equal(response.headers.get('Content-Disposition'), 'attachment; filename="app.exe"');
});

test('bounded, open and suffix ranges return correct 206 bytes and lengths', async () => {
  for (const [range, expected, contentRange] of [
    ['bytes=2-4', '234', 'bytes 2-4/10'],
    ['bytes=7-', '789', 'bytes 7-9/10'],
    ['bytes=-3', '789', 'bytes 7-9/10'],
    ['bytes=8-100', '89', 'bytes 8-9/10'],
    ['bytes=-100', '0123456789', 'bytes 0-9/10']
  ]) {
    const response = await fetchWith(bucketFixture(), '/updates/release/app.exe', { headers: { Range: range } });
    assert.equal(response.status, 206, range);
    assertSecurityHeaders(response);
    assert.equal(await response.text(), expected, range);
    assert.equal(response.headers.get('Content-Range'), contentRange, range);
    assert.equal(response.headers.get('Content-Length'), String(expected.length), range);
  }
});

test('unsatisfiable ranges return 416 without downloading the object', async () => {
  for (const range of ['bytes=10-', 'bytes=-0']) {
    const bucket = bucketFixture();
    const response = await fetchWith(bucket, '/updates/release/app.exe', { headers: { Range: range } });
    assert.equal(response.status, 416);
    assertSecurityHeaders(response);
    assert.equal(response.headers.get('Content-Range'), 'bytes */10');
    assert.deepEqual(bucket.calls.map((call) => call[0]), ['head']);
  }
});

test('malformed and multiple ranges fall back to the complete response', async () => {
  for (const range of ['bytes=0-1,4-5', 'bytes=5-2', 'items=0-2', 'bytes=-']) {
    const response = await fetchWith(bucketFixture(), '/updates/release/app.exe', { headers: { Range: range } });
    assert.equal(response.status, 200);
    assert.equal(await response.text(), '0123456789');
  }
});

test('If-Range requires the current strong ETag or a current date', async () => {
  for (const [condition, expectedStatus] of [
    ['"current"', 206],
    ['W/"current"', 200],
    ['"old"', 200],
    ['Sat, 05 Dec 2026 10:00:00 GMT', 206],
    ['Fri, 04 Dec 2026 10:00:00 GMT', 200]
  ]) {
    const response = await fetchWith(bucketFixture(), '/updates/release/app.exe', {
      headers: { Range: 'bytes=0-1', 'If-Range': condition }
    });
    assert.equal(response.status, expectedStatus, condition);
    assert.equal(await response.text(), expectedStatus === 206 ? '01' : '0123456789');
  }
});

test('cache conditions return 304 with no body and do not read binary data', async () => {
  for (const headers of [
    { 'If-None-Match': 'W/"current"' },
    { 'If-None-Match': '*' },
    { 'If-Modified-Since': 'Sat, 05 Dec 2026 10:00:00 GMT' }
  ]) {
    const bucket = bucketFixture();
    const response = await fetchWith(bucket, '/updates/release/app.exe', { headers });
    assert.equal(response.status, 304);
    assertSecurityHeaders(response);
    assert.equal(await response.text(), '');
    assert.equal(response.headers.get('ETag'), '"current"');
    assert.equal(response.headers.get('Content-Length'), null);
    assert.deepEqual(bucket.calls.map((call) => call[0]), ['head']);
  }
});

test('failed preconditions return 412, while entity tags take priority over dates', async () => {
  for (const headers of [
    { 'If-Match': '"old"', 'If-None-Match': '"current"' },
    { 'If-Match': 'W/"current"' },
    { 'If-Unmodified-Since': 'Fri, 04 Dec 2026 10:00:00 GMT' }
  ]) {
    const bucket = bucketFixture();
    const response = await fetchWith(bucket, '/updates/release/app.exe', { headers });
    assert.equal(response.status, 412);
    assert.deepEqual(bucket.calls.map((call) => call[0]), ['head']);
  }
  const response = await fetchWith(bucketFixture(), '/updates/release/app.exe', {
    headers: {
      'If-Match': '"current"',
      'If-Unmodified-Since': 'Fri, 04 Dec 2026 10:00:00 GMT',
      'If-None-Match': '"old"',
      'If-Modified-Since': 'Sun, 06 Dec 2026 10:00:00 GMT'
    }
  });
  assert.equal(response.status, 200);
});

test('HEAD returns full metadata, ignores Range and honors conditional requests', async () => {
  const bucket = bucketFixture();
  const response = await fetchWith(bucket, '/updates/release/app.exe', { method: 'HEAD', headers: { Range: 'bytes=1-2' } });
  assert.equal(response.status, 200);
  assertSecurityHeaders(response);
  assert.equal(await response.text(), '');
  assert.equal(response.headers.get('Content-Length'), '10');
  assert.deepEqual(bucket.calls.map((call) => call[0]), ['head']);
  assert.equal(
    (
      await fetchWith(bucketFixture(), '/updates/release/app.exe', {
        method: 'HEAD',
        headers: { 'If-None-Match': '"current"' }
      })
    ).status,
    304
  );
});

test('installer is the Seaow Music Linux source, GET and HEAD work without R2', async () => {
  const response = await fetchWith(null, '/install.sh');
  assert.equal(response.status, 200);
  assertSecurityHeaders(response);
  assert.equal(await response.text(), installer);
  assert.match(installer, /https:\/\/cdn\.seaow\.com\/updates\/release/);
  assert.match(installer, /run_priv pacman -S --needed/);
  assert.match(response.headers.get('Cache-Control'), /no-store/);
  const head = await fetchWith(null, '/install.sh', { method: 'HEAD' });
  assert.equal(head.status, 200);
  assertSecurityHeaders(head);
  assert.equal(await head.text(), '');
  assert.equal(head.headers.get('Content-Length'), String(Buffer.byteLength(installer)));
});

test('CORS only reflects trusted app origins and unsupported methods cannot modify objects', async () => {
  const trusted = await fetchWith(null, '/updates/android/latest.json', {
    method: 'OPTIONS',
    headers: { Origin: 'http://tauri.localhost' }
  });
  assert.equal(trusted.status, 204);
  assertSecurityHeaders(trusted);
  assert.equal(trusted.headers.get('Access-Control-Allow-Origin'), 'http://tauri.localhost');
  assert.equal(trusted.headers.get('Vary'), 'Origin');
  assert.match(trusted.headers.get('Access-Control-Allow-Headers'), /Range/);

  const untrusted = await fetchWith(null, '/updates/android/latest.json', {
    method: 'OPTIONS',
    headers: { Origin: 'https://evil.example' }
  });
  assert.equal(untrusted.status, 204);
  assert.equal(untrusted.headers.get('Access-Control-Allow-Origin'), null);

  for (const method of ['POST', 'PUT', 'DELETE', 'PATCH']) {
    const response = await fetchWith(null, '/updates/release/app.exe', { method });
    assert.equal(response.status, 405);
    assertSecurityHeaders(response);
    assert.equal(response.headers.get('Allow'), 'GET, HEAD, OPTIONS');
  }
});

test('unknown paths, traversal encodings and unknown hosts stay 404 without touching R2', async () => {
  for (const path of [
    '/',
    '/privacy',
    '/App/index.html',
    '/Assets/logo.png',
    '/updates/',
    '/updates/release/',
    '/updates/%2e%2e/secret',
    '/updates/release//latest.json',
    '/updates/release/file%00.json',
    '/updates/release/file;evil=1.exe',
    '/updates/release/trailing-dot.'
  ]) {
    const response = await fetchWith(null, path);
    assert.equal(response.status, 404, path);
    assertSecurityHeaders(response);
  }
  assert.equal(isValidUpdatePathname('/updates/..'), false);
  assert.equal(isValidUpdatePathname('/updates/a\\b'), false);

  for (const host of ['seaow.com', 'www.seaow.com', 'together.seaow.com', 'legacy.example.com', 'example.workers.dev']) {
    const response = await freshHandler().fetch(new Request(`https://${host}/updates/release/latest.json`), {});
    assert.equal(response.status, 404, host);
    assertSecurityHeaders(response);
  }
});

test('rate limiting returns 429 with Retry-After and security headers', async () => {
  let now = 1_000_000;
  const handler = freshHandler({ rateLimit: { windowMs: 60_000, maxRequests: 2 }, now: () => now });
  const init = { headers: { 'cf-connecting-ip': '203.0.113.10' } };
  assert.equal((await fetchWith(null, '/install.sh', init, handler)).status, 200);
  assert.equal((await fetchWith(null, '/install.sh', init, handler)).status, 200);
  const limited = await fetchWith(null, '/install.sh', init, handler);
  assert.equal(limited.status, 429);
  assertSecurityHeaders(limited);
  assert.ok(Number(limited.headers.get('Retry-After')) >= 1);

  now += 61_000;
  assert.equal((await fetchWith(null, '/install.sh', init, handler)).status, 200);
});

test('R2 backend exceptions return sanitized 503 with security headers', async () => {
  const brokenBucket = {
    async head() {
      throw new Error('R2 internal outage details');
    }
  };
  const response = await fetchWith(brokenBucket, '/updates/release/latest.json');
  assert.equal(response.status, 503);
  assertSecurityHeaders(response);
  const body = await response.text();
  assert.equal(body, 'Temporarily Unavailable');
  assert.doesNotMatch(body, /outage/i);
});

test('object replacement during a download re-evaluates metadata before returning bytes', async () => {
  const initial = bucketFixture('old', 'old');
  const current = bucketFixture('replacement', 'new');
  let first = true;
  const bucket = {
    head: initial.head,
    get: async (key, options) => {
      if (first) {
        first = false;
        return current.metadata;
      }
      return current.get(key, options);
    }
  };
  const response = await fetchWith(bucket, '/updates/release/latest.json');
  assert.equal(response.status, 200);
  assertSecurityHeaders(response);
  assert.equal(await response.text(), 'replacement');
  assert.equal(response.headers.get('ETag'), '"new"');
  assert.equal(response.headers.get('Content-Length'), '11');
});

test('WEB service binding forwards ONLY GET/HEAD showcase routes on music.seaow.com while keeping /updates/* and /install.sh isolated', async () => {
  const forwarded = [];
  const webBinding = {
    async fetch(req) {
      forwarded.push(`${req.method} ${new URL(req.url).pathname}${new URL(req.url).search}`);
      return new Response(req.method === 'HEAD' ? null : `web:${new URL(req.url).pathname}`, {
        status: 200,
        headers: { 'content-type': 'text/html; charset=utf-8' }
      });
    }
  };
  const handler = freshHandler();

  for (const [method, path] of [
    ['GET', '/'],
    ['HEAD', '/'],
    ['GET', '/privacy?lang=en'],
    ['GET', '/download'],
    ['HEAD', '/download']
  ]) {
    const res = await handler.fetch(new Request(`https://music.seaow.com${path}`, { method }), {
      UPDATES_BUCKET: bucketFixture(),
      WEB: webBinding
    });
    assert.equal(res.status, 200, `${method} ${path}`);
  }
  assert.deepEqual(forwarded, ['GET /', 'HEAD /', 'GET /privacy?lang=en', 'GET /download', 'HEAD /download']);

  // Non-GET/HEAD showcase requests, unknown paths, non-music hosts, /install.sh, and /updates/* must NEVER hit WEB
  const countBefore = forwarded.length;
  assert.equal(
    (await handler.fetch(new Request('https://music.seaow.com/', { method: 'POST' }), { WEB: webBinding })).status,
    404
  );
  assert.equal(
    (await handler.fetch(new Request('https://music.seaow.com/unknown'), { WEB: webBinding })).status,
    404
  );
  assert.equal(
    (await handler.fetch(new Request('https://seaow.com/'), { WEB: webBinding })).status,
    404
  );
  const inst = await handler.fetch(new Request('https://music.seaow.com/install.sh'), { WEB: webBinding });
  assert.equal(inst.status, 200);
  const upd = await handler.fetch(new Request('https://music.seaow.com/updates/release/latest.json'), {
    UPDATES_BUCKET: bucketFixture('{"version":"1.0.2"}'),
    WEB: webBinding
  });
  assert.equal(upd.status, 200);
  assert.equal(forwarded.length, countBefore, 'WEB binding must never be invoked for POST, unknown paths, other hosts, /install.sh, or /updates/*');
});
