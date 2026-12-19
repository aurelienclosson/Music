/**
 * Headless Chrome CDP E2E harness for Seaow Music.
 * Provides the ephemeral static SPA server, Chrome launcher, raw WebSocket CDP client,
 * console/pageerror listeners, and reusable navigation/dialog/player DOM helpers.
 */

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { readFile, stat } from 'node:fs/promises';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
export const BUILD_DIR = path.resolve(__dirname, '../../build');
const DEFAULT_CHROME_CANDIDATES = [
	'/usr/bin/google-chrome',
	'/usr/bin/google-chrome-stable',
	'/usr/bin/chromium',
	'/usr/bin/chromium-browser',
	'/snap/bin/chromium'
];
export const CHROME_BIN =
	process.env.SEAOW_CHROME_BIN ||
	DEFAULT_CHROME_CANDIDATES.find((candidate) => existsSync(candidate)) ||
	'/usr/bin/google-chrome';

export const DESKTOP_VIEWPORTS = [
	{ name: 'desktop-1440', width: 1440, height: 900, mobile: false },
	{ name: 'desktop-1280', width: 1280, height: 800, mobile: false },
	{ name: 'desktop-768', width: 768, height: 700, mobile: false }
];

export const MOBILE_VIEWPORTS = [
	{ name: 'mobile-390', width: 390, height: 844, mobile: true },
	{ name: 'mobile-360', width: 360, height: 780, mobile: true },
	{ name: 'mobile-412', width: 412, height: 915, mobile: true },
	{ name: 'mobile-landscape-844', width: 844, height: 390, mobile: true }
];

export const ALL_VIEWPORTS = [...DESKTOP_VIEWPORTS, ...MOBILE_VIEWPORTS];
export const ROUTES = ['/', '/explore', '/search?q=Lueur', '/library', '/browse/podcasts', '/playlist/MPSPdemo'];

const MIME_TYPES = {
	'.html': 'text/html; charset=utf-8',
	'.js': 'text/javascript; charset=utf-8',
	'.mjs': 'text/javascript; charset=utf-8',
	'.css': 'text/css; charset=utf-8',
	'.json': 'application/json; charset=utf-8',
	'.png': 'image/png',
	'.jpg': 'image/jpeg',
	'.jpeg': 'image/jpeg',
	'.webp': 'image/webp',
	'.svg': 'image/svg+xml',
	'.ico': 'image/x-icon',
	'.woff': 'font/woff',
	'.woff2': 'font/woff2',
	'.txt': 'text/plain; charset=utf-8'
};

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function startStaticServer(rootDir) {
	const indexHtml = await readFile(path.join(rootDir, 'index.html'));
	const server = http.createServer(async (req, res) => {
		try {
			const reqUrl = new URL(req.url || '/', 'http://127.0.0.1');
			let relPath = decodeURIComponent(reqUrl.pathname);
			if (relPath === '/') relPath = '/index.html';
			const resolved = path.resolve(rootDir, '.' + relPath);
			if (!resolved.startsWith(rootDir + path.sep) && resolved !== rootDir) {
				res.writeHead(403);
				res.end('Forbidden');
				return;
			}
			let filePath = resolved;
			let fileStat = await stat(filePath).catch(() => null);
			if (fileStat?.isDirectory()) {
				filePath = path.join(filePath, 'index.html');
				fileStat = await stat(filePath).catch(() => null);
			}
			if (!fileStat || !fileStat.isFile()) {
				res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
				res.end(indexHtml);
				return;
			}
			const ext = path.extname(filePath).toLowerCase();
			const body = await readFile(filePath);
			res.writeHead(200, {
				'Content-Type': MIME_TYPES[ext] || 'application/octet-stream',
				'Cache-Control': 'no-store'
			});
			res.end(body);
		} catch (err) {
			res.writeHead(500);
			res.end(String(err));
		}
	});
	await new Promise((resolve, reject) => {
		server.once('error', reject);
		server.listen(0, '127.0.0.1', resolve);
	});
	const addr = server.address();
	return {
		server,
		baseUrl: `http://127.0.0.1:${addr.port}`,
		close: () => new Promise((resolve) => server.close(() => resolve()))
	};
}

export class CdpClient {
	constructor(ws) {
		this.ws = ws;
		this.nextId = 1;
		this.pending = new Map();
		this.listeners = new Map();
		ws.addEventListener('message', (event) => {
			const msg = JSON.parse(String(event.data));
			if (msg.id) {
				const entry = this.pending.get(msg.id);
				if (entry) {
					this.pending.delete(msg.id);
					if (msg.error) entry.reject(new Error(`CDP ${entry.method}: ${msg.error.message}`));
					else entry.resolve(msg.result);
				}
			} else if (msg.method) {
				const set = this.listeners.get(msg.method);
				if (set) {
					for (const fn of set) fn(msg.params);
				}
			}
		});
		ws.addEventListener('close', () => {
			for (const entry of this.pending.values()) {
				entry.reject(new Error(`CDP socket closed before ${entry.method} completed`));
			}
			this.pending.clear();
		});
	}

	send(method, params = {}, timeoutMs = 15_000) {
		const id = this.nextId++;
		return new Promise((resolve, reject) => {
			const timer = setTimeout(() => {
				if (this.pending.has(id)) {
					this.pending.delete(id);
					reject(new Error(`CDP timeout after ${timeoutMs}ms: ${method}`));
				}
			}, timeoutMs);
			this.pending.set(id, {
				method,
				resolve: (val) => { clearTimeout(timer); resolve(val); },
				reject: (err) => { clearTimeout(timer); reject(err); }
			});
			this.ws.send(JSON.stringify({ id, method, params }));
		});
	}

	on(method, fn) {
		if (!this.listeners.has(method)) this.listeners.set(method, new Set());
		this.listeners.get(method).add(fn);
		return () => this.listeners.get(method)?.delete(fn);
	}

	async eval(expression, timeoutMs = 15_000) {
		const res = await this.send(
			'Runtime.evaluate',
			{ expression, awaitPromise: true, returnByValue: true },
			timeoutMs
		);
		if (res.exceptionDetails) {
			const text =
				res.exceptionDetails.exception?.description ||
				res.exceptionDetails.text ||
				'Runtime evaluation failed';
			throw new Error(text);
		}
		return res.result?.value;
	}

	async close() {
		try {
			this.ws.close();
		} catch {}
	}
}

export async function launchChrome(userDataDir) {
	const proc = spawn(
		CHROME_BIN,
		[
			'--headless',
			'--remote-debugging-port=0',
			`--user-data-dir=${userDataDir}`,
			'--no-sandbox',
			'--disable-gpu',
			'--disable-dev-shm-usage',
			'--no-first-run',
			'--no-default-browser-check',
			'--autoplay-policy=no-user-gesture-required',
			'about:blank'
		],
		{ stdio: ['ignore', 'pipe', 'pipe'] }
	);

	const wsBrowserUrl = await new Promise((resolve, reject) => {
		let stderr = '';
		const timer = setTimeout(() => reject(new Error(`Timed out waiting for Chrome DevTools URL. stderr:\n${stderr}`)), 15_000);
		proc.once('exit', (code) => {
			clearTimeout(timer);
			reject(new Error(`Chrome exited early (${code}). stderr:\n${stderr}`));
		});
		proc.stderr.on('data', (chunk) => {
			stderr += chunk.toString();
			const match = stderr.match(/DevTools listening on (ws:\/\/[^\s]+)/);
			if (match) {
				clearTimeout(timer);
				resolve(match[1]);
			}
		});
	});

	const origin = wsBrowserUrl.replace(/^ws:/, 'http:').replace(/\/devtools\/browser\/.*$/, '');
	let targets = [];
	for (let i = 0; i < 20; i++) {
		const res = await fetch(`${origin}/json/list`);
		targets = await res.json();
		if (targets.some((t) => t.type === 'page' && t.webSocketDebuggerUrl)) break;
		await sleep(100);
	}
	const pageTarget = targets.find((t) => t.type === 'page' && t.webSocketDebuggerUrl);
	assert.ok(pageTarget, 'No DevTools page target found');

	const ws = new WebSocket(pageTarget.webSocketDebuggerUrl);
	await new Promise((resolve, reject) => {
		ws.addEventListener('open', resolve, { once: true });
		ws.addEventListener('error', (e) => reject(new Error(`WebSocket error: ${e.message || 'failed'}`)), { once: true });
	});

	const cdp = new CdpClient(ws);
	await cdp.send('Page.enable');
	await cdp.send('Runtime.enable');
	await cdp.send('DOM.enable');
	await cdp.send('Emulation.setFocusEmulationEnabled', { enabled: true });

	return { proc, cdp };
}

export async function waitForAppReady(cdp) {
	await cdp.eval(`(async () => {
		const deadline = Date.now() + 10_000;
		while (Date.now() < deadline) {
			const hasMain = Boolean(document.querySelector('main') || document.querySelector('#login-error') || document.querySelector('h1'));
			if (hasMain) return true;
			await new Promise((r) => setTimeout(r, 40));
		}
		throw new Error('Timed out waiting for app shell or LoginPage to mount');
	})()`);
}

export async function waitForRouteSettled(cdp, expectedPath) {
	await cdp.eval(`(async () => {
		const target = ${JSON.stringify(expectedPath)};
		const deadline = Date.now() + 8_000;
		while (Date.now() < deadline) {
			if (location.pathname + location.search === target || location.pathname === target.split('?')[0]) {
				const busy = document.querySelector('main [aria-busy="true"], main [role="status"][aria-label="Chargement"], main [role="status"][aria-label="Loading"]');
				if (!busy) {
					await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
					return true;
				}
			}
			await new Promise((r) => setTimeout(r, 50));
		}
		return true;
	})()`);
	await sleep(120);
}

export async function navigateSpa(cdp, route) {
	await cdp.eval(`(() => {
		const url = ${JSON.stringify(route)};
		const existing = document.querySelector('a[href="' + url + '"]');
		if (existing) {
			existing.click();
			return 'link';
		}
		const a = document.createElement('a');
		a.href = url;
		a.style.display = 'none';
		document.body.appendChild(a);
		a.click();
		a.remove();
		return 'synthetic-link';
	})()`);
	await waitForRouteSettled(cdp, route);
}

export async function openSettings(cdp) {
	const hasTrigger = await cdp.eval(`Boolean([...document.querySelectorAll('[data-topbar] button')].find((b) => {
		const r = b.getBoundingClientRect();
		return r.width > 0 && r.height > 0 && /param|setting/i.test(b.getAttribute('aria-label') || '');
	}))`);
	if (!hasTrigger) {
		await navigateSpa(cdp, '/');
	}
	await cdp.eval(`(() => {
		const btns = [...document.querySelectorAll('[data-topbar] button')].filter((b) => {
			const r = b.getBoundingClientRect();
			return r.width > 0 && r.height > 0 && /param|setting/i.test(b.getAttribute('aria-label') || '');
		});
		if (!btns.length) throw new Error('Settings trigger button not found');
		btns[0].click();
	})()`);
	await cdp.eval(`(async () => {
		const deadline = Date.now() + 4_000;
		while (Date.now() < deadline) {
			const d = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
			if (d && d.getBoundingClientRect().height > 0) return true;
			await new Promise((r) => setTimeout(r, 30));
		}
		throw new Error('SettingsDialog did not open');
	})()`);
	await sleep(260);
}

export async function closeTopDialog(cdp) {
	await cdp.eval(`(() => {
		const dialogs = [...document.querySelectorAll('[role="dialog"]')].filter((x) => x.id !== 'expanded-player' && x.getBoundingClientRect().height > 0);
		const top = dialogs.at(-1);
		if (!top) return false;
		const closeBtn = top.querySelector('header button');
		if (closeBtn) closeBtn.click();
		return true;
	})()`);
	await sleep(280);
}

export async function closeAllDialogs(cdp) {
	for (let i = 0; i < 4; i++) {
		const openCount = await cdp.eval(`[...document.querySelectorAll('[role="dialog"]')].filter((x) => x.id !== 'expanded-player').length`);
		if (!openCount) break;
		await closeTopDialog(cdp);
	}
	await cdp.eval(`(async () => {
		const deadline = Date.now() + 2_000;
		while (Date.now() < deadline) {
			const count = [...document.querySelectorAll('[role="dialog"]')].filter((x) => x.id !== 'expanded-player').length;
			if (count === 0) return true;
			await new Promise((r) => setTimeout(r, 30));
		}
		return false;
	})()`);
}

export async function openSoundFromSettings(cdp) {
	await cdp.eval(`(() => {
		const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player' && x.getBoundingClientRect().height > 0);
		if (!dlg) throw new Error('SettingsDialog not open');
		const btn = [...dlg.querySelectorAll('button')].find((b) => b.hasAttribute('data-mobile-open-eq') || /personnaliser le son|customize the sound/i.test(b.textContent || ''));
		if (!btn) throw new Error('Customize sound button not found in SettingsDialog');
		btn.click();
	})()`);
	await sleep(280);
}

export async function openNowPlaying(cdp, isMobile) {
	await cdp.eval(`(() => {
		if (${isMobile ? 'true' : 'false'}) {
			const btn = document.querySelector('footer.mini-player button[aria-label]');
			if (!btn) throw new Error('MobilePlayerBar expand trigger not found');
			btn.click();
		} else {
			const btn = document.querySelector('footer button[aria-controls="expanded-player"]');
			if (!btn) throw new Error('PlayerBar expand trigger not found');
			btn.click();
		}
	})()`);
	await cdp.eval(`(async () => {
		const deadline = Date.now() + 4_000;
		let prevTop = null;
		let stableFrames = 0;
		while (Date.now() < deadline) {
			const el = document.querySelector('#expanded-player');
			if (el) {
				const r = el.getBoundingClientRect();
				if (r.height > 0 && r.top >= -0.5 && r.bottom <= window.innerHeight + 0.5) {
					if (prevTop !== null && Math.abs(r.top - prevTop) < 0.25) {
						stableFrames++;
						if (stableFrames >= 3) return true;
					} else {
						stableFrames = 0;
					}
					prevTop = r.top;
				}
			}
			await new Promise((r) => setTimeout(r, 40));
		}
		throw new Error('#expanded-player did not finish opening');
	})()`);
}

export async function closeNowPlaying(cdp) {
	await cdp.eval(`(() => {
		const np = document.querySelector('#expanded-player');
		if (!np) return;
		const btn = np.querySelector('[data-desktop-player-close], header button, button[aria-label="Fermer"], button[aria-label="Close"], button[aria-label="Réduire le lecteur"], button[aria-label="Collapse player"]');
		if (btn) btn.click();
	})()`);
	await sleep(260);
}

export function attachErrorListeners(cdp, errorList) {
	const off1 = cdp.on('Runtime.exceptionThrown', (params) => {
		const desc = params?.exceptionDetails?.exception?.description || params?.exceptionDetails?.text || 'Unknown exception';
		errorList.push(`pageerror: ${desc}`);
	});
	const off2 = cdp.on('Runtime.consoleAPICalled', (params) => {
		if (params?.type === 'error') {
			const text = (params.args || []).map((a) => a.value ?? a.description ?? '').join(' ');
			errorList.push(`console.error: ${text}`);
		}
	});
	return () => { off1(); off2(); };
}
