import http from 'node:http';
import { pathToFileURL } from 'node:url';
import { WebSocketServer, WebSocket } from 'ws';
import { RoomManager, MAX_MESSAGE_BYTES, ROOM_ID_PATTERN } from './room_manager.js';

const DEFAULT_PORT = parseInt(process.env.PORT || '8080', 10);
const DEFAULT_HOST = process.env.HOST || '0.0.0.0';
const PING_INTERVAL_MS = 30_000;
const STALE_TIMEOUT_MS = 90_000;
const HTTP_RATE_WINDOW_MS = 60_000;
const HTTP_RATE_MAX = 120;
const WS_UPGRADE_RATE_WINDOW_MS = 60_000;
const WS_UPGRADE_RATE_MAX = 30;
const RATE_MAP_MAX_ENTRIES = 4096;

const ALLOWED_ORIGINS = new Set([
	'http://tauri.localhost',
	'https://tauri.localhost',
	'tauri://localhost'
]);

const DEV_ORIGINS = new Set(['http://localhost:5183', 'http://127.0.0.1:5183']);

const SECURITY_HEADERS: Record<string, string> = {
	'Strict-Transport-Security': 'max-age=63072000; includeSubDomains; preload',
	'Content-Security-Policy': "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
	'X-Content-Type-Options': 'nosniff',
	'X-Frame-Options': 'DENY',
	'Referrer-Policy': 'no-referrer',
	'Permissions-Policy':
		'accelerometer=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()',
	'Cache-Control': 'no-store'
};

interface RateLimitConfig {
	windowMs: number;
	maxRequests: number;
}

function createFixedWindowLimiter({ windowMs, maxRequests }: RateLimitConfig) {
	const buckets = new Map<string, { count: number; resetAt: number }>();
	return {
		check(key: string, now = Date.now()): { allowed: boolean; retryAfterSec: number } {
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

function isTrustedProxyIp(addr = ''): boolean {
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

function clientIp(req: http.IncomingMessage): string {
	const remote = req.socket?.remoteAddress || '';
	if (isTrustedProxyIp(remote)) {
		const rawXff = req.headers['x-forwarded-for'];
		const xff = (Array.isArray(rawXff) ? rawXff[0] : rawXff)?.split(',')[0]?.trim();
		if (xff) return xff;
	}
	return remote.replace(/^::ffff:/, '') || 'unknown';
}

function isAllowedOrigin(origin: string | undefined, allowDevOrigin: boolean): boolean {
	if (!origin || origin.length > 128) return false;
	if (ALLOWED_ORIGINS.has(origin)) return true;
	return allowDevOrigin && DEV_ORIGINS.has(origin);
}

export interface TogetherServerOptions {
	allowDevOrigin?: boolean;
	httpRateLimit?: RateLimitConfig;
	wsRateLimit?: RateLimitConfig;
	now?: () => number;
}

export function createTogetherServer(options: TogetherServerOptions = {}) {
	const allowDevOrigin = options.allowDevOrigin ?? process.env.ALLOW_DEV_ORIGIN === 'true';
	const nowFn = options.now ?? Date.now;
	const httpLimiter = createFixedWindowLimiter(
		options.httpRateLimit ?? { windowMs: HTTP_RATE_WINDOW_MS, maxRequests: HTTP_RATE_MAX }
	);
	const wsLimiter = createFixedWindowLimiter(
		options.wsRateLimit ?? { windowMs: WS_UPGRADE_RATE_WINDOW_MS, maxRequests: WS_UPGRADE_RATE_MAX }
	);

	const roomManager = new RoomManager();

	const httpServer = http.createServer((req, res) => {
		const isHead = req.method === 'HEAD';
		if (req.method !== 'GET' && !isHead) {
			res.writeHead(405, {
				...SECURITY_HEADERS,
				Allow: 'GET, HEAD',
				'Content-Type': 'text/plain; charset=utf-8'
			});
			res.end('Method Not Allowed\n');
			return;
		}

		let url: URL;
		try {
			url = new URL(req.url || '/', 'http://localhost');
		} catch {
			res.writeHead(400, { ...SECURITY_HEADERS, 'Content-Type': 'text/plain; charset=utf-8' });
			res.end(isHead ? undefined : 'Bad Request\n');
			return;
		}

		const ip = clientIp(req);
		const isRoom = url.pathname.startsWith('/room/');
		const limiter = isRoom ? wsLimiter : httpLimiter;
		const rate = limiter.check(ip, nowFn());
		if (!rate.allowed) {
			res.writeHead(429, {
				...SECURITY_HEADERS,
				'Retry-After': String(rate.retryAfterSec),
				'Content-Type': 'text/plain; charset=utf-8'
			});
			res.end(isHead ? undefined : 'Too Many Requests\n');
			return;
		}

		if (url.pathname === '/health') {
			res.writeHead(200, { ...SECURITY_HEADERS, 'Content-Type': 'application/json; charset=utf-8' });
			res.end(
				isHead
					? undefined
					: JSON.stringify({
							status: 'healthy',
							service: 'seaow-together',
							timestamp: new Date(nowFn()).toISOString()
						})
			);
			return;
		}

		if (url.pathname === '/stats') {
			res.writeHead(200, { ...SECURITY_HEADERS, 'Content-Type': 'application/json; charset=utf-8' });
			res.end(
				isHead
					? undefined
					: JSON.stringify({
							status: 'healthy',
							service: 'seaow-together',
							runtime: 'node-relay'
						})
			);
			return;
		}

		if (url.pathname === '/') {
			res.writeHead(200, { ...SECURITY_HEADERS, 'Content-Type': 'text/plain; charset=utf-8' });
			res.end(isHead ? undefined : 'Seaow Music Listen Together WebSocket Relay\nStatus: Operational\n');
			return;
		}

		const match = url.pathname.match(/^\/room\/([A-Za-z0-9_-]{16,64})$/);
		if (match && ROOM_ID_PATTERN.test(match[1])) {
			if (isHead) {
				res.writeHead(405, {
					...SECURITY_HEADERS,
					Allow: 'GET',
					'Content-Type': 'text/plain; charset=utf-8'
				});
				res.end();
				return;
			}
			res.writeHead(426, {
				...SECURITY_HEADERS,
				Upgrade: 'websocket',
				'Content-Type': 'text/plain; charset=utf-8'
			});
			res.end('Expected Upgrade: websocket\n');
			return;
		}

		res.writeHead(404, { ...SECURITY_HEADERS, 'Content-Type': 'text/plain; charset=utf-8' });
		res.end(isHead ? undefined : 'Not Found\n');
	});

	const wss = new WebSocketServer({ noServer: true, maxPayload: MAX_MESSAGE_BYTES + 1024 });

	httpServer.on('upgrade', (request, socket, head) => {
		const ip = clientIp(request);
		const rate = wsLimiter.check(ip, nowFn());
		if (!rate.allowed) {
			socket.write(
				`HTTP/1.1 429 Too Many Requests\r\nRetry-After: ${rate.retryAfterSec}\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\nToo Many Requests\n`
			);
			socket.destroy();
			return;
		}

		if (!isAllowedOrigin(request.headers.origin, allowDevOrigin)) {
			socket.write('HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\nForbidden Origin\n');
			socket.destroy();
			return;
		}

		let url: URL;
		try {
			url = new URL(request.url || '/', 'http://localhost');
		} catch {
			socket.write('HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n');
			socket.destroy();
			return;
		}

		const match = url.pathname.match(/^\/room\/([A-Za-z0-9_-]{16,64})$/);
		if (!match || !ROOM_ID_PATTERN.test(match[1])) {
			socket.write('HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n');
			socket.destroy();
			return;
		}

		const roomName = match[1];
		wss.handleUpgrade(request, socket, head, (ws) => {
			wss.emit('connection', ws, request, roomName);
		});
	});

	wss.on('connection', (ws: WebSocket, _request: http.IncomingMessage, roomName: string) => {
		const joinResult = roomManager.joinRoom(roomName, ws);

		if (!joinResult.success) {
			ws.close(4003, joinResult.reason || 'Room unavailable');
			return;
		}

		ws.on('message', (data, isBinary) => {
			roomManager.handleMessage(roomName, ws, data, isBinary);
		});

		ws.on('pong', () => {
			roomManager.updatePing(roomName, ws);
		});

		ws.on('close', () => {
			roomManager.leaveRoom(roomName, ws);
		});

		ws.on('error', () => {
			roomManager.leaveRoom(roomName, ws);
		});
	});

	const heartbeatInterval = setInterval(() => {
		roomManager.evictStaleMembers(STALE_TIMEOUT_MS);
		for (const client of wss.clients) {
			if (client.readyState === WebSocket.OPEN) {
				client.ping();
			}
		}
	}, PING_INTERVAL_MS);
	heartbeatInterval.unref();

	let closed = false;
	const close = (): Promise<void> => {
		if (closed) return Promise.resolve();
		closed = true;
		clearInterval(heartbeatInterval);
		for (const client of wss.clients) {
			try {
				client.terminate();
			} catch {
				// ignore
			}
		}
		return new Promise((resolve) => {
			wss.close(() => {
				httpServer.close(() => resolve());
				httpServer.closeAllConnections?.();
			});
		});
	};

	return { httpServer, wss, roomManager, close };
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
	const { httpServer, wss } = createTogetherServer();

	httpServer.listen(DEFAULT_PORT, DEFAULT_HOST, () => {
		console.log(`[Seaow Together Relay] Listening on http://${DEFAULT_HOST}:${DEFAULT_PORT}`);
		console.log(`[Seaow Together Relay] Healthcheck at http://${DEFAULT_HOST}:${DEFAULT_PORT}/health`);
	});

	const shutdown = (signal: string) => {
		console.log(`[Seaow Together Relay] Received ${signal}, closing server...`);
		for (const client of wss.clients) {
			client.close(1001, 'Server shutting down');
		}
		wss.close(() => {
			httpServer.close(() => {
				console.log('[Seaow Together Relay] Server terminated cleanly.');
				process.exit(0);
			});
		});
		setTimeout(() => {
			console.error('[Seaow Together Relay] Forced termination due to timeout.');
			process.exit(1);
		}, 10_000).unref();
	};

	process.on('SIGTERM', () => shutdown('SIGTERM'));
	process.on('SIGINT', () => shutdown('SIGINT'));
}
