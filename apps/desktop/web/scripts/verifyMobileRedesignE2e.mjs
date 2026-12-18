#!/usr/bin/env node
/**
 * Comprehensive Headless Chrome CDP E2E Verification for the Seaow Music Mobile Redesign.
 * Tests all 16 Mobile screens across Daylight & Nocturne, FR & EN, multiple mobile viewports
 * (390x844, 360x780, 412x915, 844x390 landscape, 320x568 ultra-narrow), first-open unsigned flow,
 * AND verifies zero Desktop regressions at 1280x800.
 */

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtemp, readFile, rm, stat } from 'node:fs/promises';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const BUILD_DIR = path.resolve(__dirname, '../build');
const CHROME_BIN =
	process.env.SEAOW_CHROME_BIN ||
	(process.platform === 'win32'
		? 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe'
		: '/usr/bin/google-chrome');

const MIME_TYPES = {
	'.html': 'text/html; charset=utf-8',
	'.js': 'text/javascript; charset=utf-8',
	'.mjs': 'text/javascript; charset=utf-8',
	'.css': 'text/css; charset=utf-8',
	'.json': 'application/json; charset=utf-8',
	'.png': 'image/png',
	'.jpg': 'image/jpeg',
	'.webp': 'image/webp',
	'.svg': 'image/svg+xml',
	'.ico': 'image/x-icon',
	'.woff': 'font/woff',
	'.woff2': 'font/woff2'
};

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function startServer(rootDir) {
	const indexHtml = await readFile(path.join(rootDir, 'index.html'));
	const server = http.createServer(async (req, res) => {
		try {
			const reqUrl = new URL(req.url || '/', 'http://127.0.0.1');
			let rel = decodeURIComponent(reqUrl.pathname);
			if (rel === '/') rel = '/index.html';
			const resolved = path.resolve(rootDir, '.' + rel);
			if (!resolved.startsWith(rootDir + path.sep) && resolved !== rootDir) {
				res.writeHead(403);
				res.end('Forbidden');
				return;
			}
			let fp = resolved;
			let st = await stat(fp).catch(() => null);
			if (st?.isDirectory()) {
				fp = path.join(fp, 'index.html');
				st = await stat(fp).catch(() => null);
			}
			if (!st?.isFile()) {
				res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
				res.end(indexHtml);
				return;
			}
			const ext = path.extname(fp).toLowerCase();
			res.writeHead(200, {
				'Content-Type': MIME_TYPES[ext] || 'application/octet-stream',
				'Cache-Control': 'no-store'
			});
			res.end(await readFile(fp));
		} catch (e) {
			res.writeHead(500);
			res.end(String(e));
		}
	});
	await new Promise((resolve, reject) => {
		server.once('error', reject);
		server.listen(0, '127.0.0.1', resolve);
	});
	const { port } = server.address();
	return {
		baseUrl: `http://127.0.0.1:${port}`,
		close: () => new Promise((r) => server.close(() => r()))
	};
}

class Cdp {
	constructor(ws) {
		this.ws = ws;
		this.id = 1;
		this.pending = new Map();
		this.errors = [];
		ws.addEventListener('message', (ev) => {
			const msg = JSON.parse(String(ev.data));
			if (msg.id) {
				const p = this.pending.get(msg.id);
				if (p) {
					this.pending.delete(msg.id);
					if (msg.error) p.reject(new Error(`CDP ${p.method}: ${msg.error.message}`));
					else p.resolve(msg.result);
				}
			} else if (msg.method === 'Runtime.exceptionThrown') {
				const text = msg.params?.exceptionDetails?.exception?.description || msg.params?.exceptionDetails?.text || 'Exception';
				this.errors.push(`PAGE_ERROR: ${text}`);
			} else if (msg.method === 'Log.entryAdded' && msg.params?.entry?.level === 'error') {
				this.errors.push(`CONSOLE_ERROR: ${msg.params.entry.text}`);
			}
		});
	}
	send(method, params = {}, timeoutMs = 15000) {
		const id = this.id++;
		return new Promise((resolve, reject) => {
			const t = setTimeout(() => {
				if (this.pending.delete(id)) reject(new Error(`CDP timeout: ${method}`));
			}, timeoutMs);
			this.pending.set(id, {
				method,
				resolve: (v) => { clearTimeout(t); resolve(v); },
				reject: (e) => { clearTimeout(t); reject(e); }
			});
			this.ws.send(JSON.stringify({ id, method, params }));
		});
	}
	async eval(expr) {
		const res = await this.send('Runtime.evaluate', {
			expression: expr,
			returnByValue: true,
			awaitPromise: true
		});
		if (res.exceptionDetails) {
			throw new Error(`Eval error: ${res.exceptionDetails.exception?.description || res.exceptionDetails.text}`);
		}
		return res.result?.value;
	}
}

async function launchChrome() {
	const userDataDir = await mkdtemp(path.join(os.tmpdir(), 'seaow-mob-e2e-'));
	const proc = spawn(
		CHROME_BIN,
		[
			'--headless=new',
			'--disable-gpu',
			'--no-sandbox',
			'--disable-dev-shm-usage',
			'--remote-debugging-port=0',
			`--user-data-dir=${userDataDir}`,
			'about:blank'
		],
		{ stdio: ['ignore', 'pipe', 'pipe'] }
	);
	let stderr = '';
	const port = await new Promise((resolve, reject) => {
		const timer = setTimeout(() => reject(new Error(`Chrome did not start:\n${stderr}`)), 15000);
		proc.stderr.on('data', (chunk) => {
			stderr += String(chunk);
			const m = stderr.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//);
			if (m) {
				clearTimeout(timer);
				resolve(Number(m[1]));
			}
		});
		proc.once('exit', (code) => {
			clearTimeout(timer);
			reject(new Error(`Chrome exited (${code}):\n${stderr}`));
		});
	});
	return {
		port,
		async close() {
			proc.kill();
			await sleep(250);
			await rm(userDataDir, { recursive: true, force: true }).catch(() => {});
		}
	};
}

async function openTab(port, { width, height, mobile, userAgent, initScript }) {
	const created = await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' }).then((r) => r.json());
	const ws = new WebSocket(created.webSocketDebuggerUrl);
	await new Promise((resolve, reject) => {
		ws.addEventListener('open', resolve, { once: true });
		ws.addEventListener('error', reject, { once: true });
	});
	const cdp = new Cdp(ws);
	await cdp.send('Page.enable');
	await cdp.send('Runtime.enable');
	await cdp.send('Log.enable');
	await cdp.send('Emulation.setDeviceMetricsOverride', {
		width,
		height,
		deviceScaleFactor: mobile ? 2 : 1,
		mobile
	});
	if (userAgent) {
		await cdp.send('Emulation.setUserAgentOverride', { userAgent });
	}
	if (initScript) {
		await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source: initScript });
	}
	return {
		cdp,
		async goto(url) {
			await cdp.send('Page.navigate', { url });
			await sleep(700);
		},
		async close() {
			ws.close();
			await fetch(`http://127.0.0.1:${port}/json/close/${created.id}`).catch(() => {});
		}
	};
}

async function assertNoOverflow(cdp, label) {
	const ov = await cdp.eval(`({ sw: document.documentElement.scrollWidth, iw: window.innerWidth })`);
	assert.ok(ov.sw <= ov.iw + 1, `[${label}] Horizontal overflow: scrollWidth=${ov.sw} > innerWidth=${ov.iw}`);
}

async function waitForSelector(cdp, selector, timeoutMs = 5000) {
	const start = Date.now();
	while (Date.now() - start < timeoutMs) {
		const found = await cdp.eval(`Boolean(document.querySelector(${JSON.stringify(selector)}))`);
		if (found) return true;
		await sleep(80);
	}
	const diag = await cdp.eval(`({ href: location.href, expanded: Boolean(document.querySelector('#expanded-player')), title: document.title, body: (document.body?.innerText || '').slice(0, 200) })`).catch(() => ({}));
	throw new Error(`Timed out waiting for selector: ${selector} | diag=${JSON.stringify(diag)} | errors=${JSON.stringify(cdp.errors)}`);
}

async function run() {
	const server = await startServer(BUILD_DIR);
	const chrome = await launchChrome();
	const passed = [];
	const record = (name) => {
		passed.push(name);
		console.log(`  PASS  ${name}`);
	};

	try {
		// 1. Desktop Regression Guard (1280x800, Daylight & Nocturne)
		for (const mode of ['light', 'dark']) {
			const tab = await openTab(chrome.port, {
				width: 1280,
				height: 800,
				mobile: false,
				initScript: `localStorage.setItem('seaow:mode', '${mode}'); localStorage.setItem('seaow:settings', JSON.stringify({ theme: '${mode}', locale: 'fr' }));`
			});
			try {
				await tab.goto(server.baseUrl + '/');
				await waitForSelector(tab.cdp, 'main');
				const check = await tab.cdp.eval(`(() => {
					const vis = (el) => { if (!el) return false; const s = getComputedStyle(el); const r = el.getBoundingClientRect(); return s.display !== 'none' && s.visibility !== 'hidden' && r.width > 0 && r.height > 0; };
					const mobHome = document.querySelector('[data-mobile-home]');
					const mobNav = document.querySelector('nav.mobile-nav');
					const topNav = document.querySelector('[data-top-nav]');
					const mobBgVar = getComputedStyle(document.documentElement).getPropertyValue('--mob-bg-canvas').trim();
					return {
						hasMobileHome: Boolean(mobHome),
						mobileNavVisible: vis(mobNav),
						desktopTopNavVisible: vis(topNav),
						mobBgVar,
						dark: document.documentElement.classList.contains('dark')
					};
				})()`);
				assert.equal(check.hasMobileHome, false, 'Desktop must NOT render MobileHomeView');
				assert.equal(check.mobileNavVisible, false, 'Desktop must hide MobileNav');
				assert.equal(check.desktopTopNavVisible, true, 'Desktop TopBar nav must stay visible');
				assert.equal(check.mobBgVar, '', 'Desktop must NOT receive --mob-bg-canvas CSS variables');
				assert.equal(check.dark, mode === 'dark');
				await assertNoOverflow(tab.cdp, `desktop-1280-${mode}`);
				assert.deepEqual(tab.cdp.errors, [], `Console errors on Desktop ${mode}`);
				record(`Desktop 1280x800 untouched (${mode})`);
			} finally {
				await tab.close();
			}
		}

		// 2. Mobile Full 16-Screen Flow (390x844, Daylight & Nocturne, FR & EN)
		for (const { mode, locale } of [
			{ mode: 'light', locale: 'fr' },
			{ mode: 'dark', locale: 'fr' },
			{ mode: 'light', locale: 'en' }
		]) {
			const label = `mobile-390-${mode}-${locale}`;
			const tab = await openTab(chrome.port, {
				width: 390,
				height: 844,
				mobile: true,
				initScript: `localStorage.setItem('seaow:mode', '${mode}'); localStorage.setItem('seaow:settings', JSON.stringify({ theme: '${mode}', locale: '${locale}' }));`
			});
			try {
				// 01 Accueil
				await tab.goto(server.baseUrl + '/');
				await waitForSelector(tab.cdp, '[data-mobile-home]');
				const homeInfo = await tab.cdp.eval(`(() => {
					const bg = getComputedStyle(document.body).backgroundColor;
					const navLinks = [...document.querySelectorAll('nav.mobile-nav a')].map(a => a.textContent.trim());
					const navRect = document.querySelector('nav.mobile-nav').getBoundingClientRect();
					const catTabs = [...document.querySelectorAll('[data-mobile-home] [role="tab"]')].map(b => b.textContent.trim());
					const hasAvatar = Boolean(document.querySelector('[data-mobile-avatar]'));
					const hasTogether = Boolean(document.querySelector('[data-mobile-together-btn]'));
					const hasSettings = Boolean(document.querySelector('[data-mobile-settings-btn]'));
					const logos = document.querySelectorAll('[data-logo], svg[aria-label*="Seaow"]').length;
					const trackCount = document.querySelectorAll('[data-mobile-home] [data-track-index]').length;
					return { bg, navLinks, navW: Math.round(navRect.width), catTabs, hasAvatar, hasTogether, hasSettings, logos, trackCount };
				})()`);
				assert.equal(homeInfo.bg, mode === 'light' ? 'rgb(255, 255, 255)' : 'rgb(11, 11, 15)', `Exact ${mode} canvas color`);
				assert.equal(homeInfo.navLinks.length, 3, 'MobileNav must have exactly 3 tabs');
				assert.ok(homeInfo.navW <= 322, `Floating pill nav width ${homeInfo.navW} <= 322px`);
				assert.equal(homeInfo.catTabs.length, 5, 'Home must have 5 category tabs');
				assert.ok(homeInfo.hasAvatar && homeInfo.hasTogether && homeInfo.hasSettings);
				assert.equal(homeInfo.logos, 0, 'Zero logo inside mobile app');
				assert.ok(homeInfo.trackCount > 0, 'Home renders tracks immediately');
				await assertNoOverflow(tab.cdp, `${label}/home`);

				// 04 Mini-player + 05 Now Playing + 07 Paroles + 08 Queue
				await tab.cdp.eval(`document.querySelector('[data-mobile-home] [data-track-index] button').click()`);
				await waitForSelector(tab.cdp, '[data-mobile-mini-player]');
				const miniInfo = await tab.cdp.eval(`(() => {
					const el = document.querySelector('[data-mobile-mini-player]');
					const rect = el.getBoundingClientRect();
					const hasWave = Boolean(el.querySelector('svg path'));
					const buttons = [...el.querySelectorAll('button')].map(b => b.getAttribute('aria-label') || '');
					return { h: Math.round(rect.height), hasWave, buttons };
				})()`);
				assert.ok(miniInfo.h >= 68 && miniInfo.h <= 80, `Mini-player height ${miniInfo.h}px`);
				assert.equal(miniInfo.hasWave, true, 'Mini-player has Pixel wave SVG');
				assert.ok(!miniInfo.buttons.some((b) => /voiture|car/i.test(b)), 'No Car Mode button in mini-player');

				// Expand 05 Now Playing
				await tab.cdp.eval(`document.querySelector('[data-mobile-mini-player] button').click()`);
				await waitForSelector(tab.cdp, '#expanded-player');
				await sleep(250);
				const npInfo = await tab.cdp.eval(`(() => {
					const heart = document.querySelector('[data-mobile-np-heart]');
					const addPl = document.querySelector('[data-mobile-np-add-playlist]');
					const hr = heart.getBoundingClientRect();
					const ar = addPl.getBoundingClientRect();
					const slider = document.querySelector('#expanded-player [role="slider"]');
					const tabs = [...document.querySelectorAll('[data-mobile-np-tabs] button')].map(b => b.textContent.trim());
					const focusBtn = document.querySelector('[data-mobile-focus-btn]');
					return {
						heartRight: Math.round(hr.right),
						addPlLeft: Math.round(ar.left),
						sameRow: Math.abs(hr.top - ar.top) < 8,
						heartW: Math.round(hr.width),
						addPlW: Math.round(ar.width),
						hasScrubber: Boolean(slider),
						tabs,
						focusInitial: focusBtn?.getAttribute('aria-pressed')
					};
				})()`);
				assert.ok(npInfo.addPlLeft >= npInfo.heartRight - 2 && npInfo.sameRow, 'Add to playlist (list-plus) directly to the right of Heart');
				assert.ok(npInfo.heartW >= 44 && npInfo.addPlW >= 44, 'Heart & Add-to-playlist >= 44px touch targets');
				assert.equal(npInfo.hasScrubber, true, 'Interactive Pixel wave scrubber present');
				assert.equal(npInfo.tabs.length, 3, 'Paroles · Focus · À suivre pills present');
				assert.equal(npInfo.focusInitial, 'false');

				// Toggle Focus (keeps screen awake, stays on Now Playing, no separate screen)
				await tab.cdp.eval(`document.querySelector('[data-mobile-focus-btn]').click()`);
				await sleep(100);
				assert.equal(await tab.cdp.eval(`document.querySelector('[data-mobile-focus-btn]').getAttribute('aria-pressed')`), 'true');
				await tab.cdp.eval(`document.querySelector('[data-mobile-focus-btn]').click()`);
				await sleep(100);
				assert.equal(await tab.cdp.eval(`document.querySelector('[data-mobile-focus-btn]').getAttribute('aria-pressed')`), 'false');
				await assertNoOverflow(tab.cdp, `${label}/now-playing`);

				// 07 Paroles
				await tab.cdp.eval(`document.querySelectorAll('[data-mobile-np-tabs] button')[0].click()`);
				await sleep(250);
				assert.equal(await tab.cdp.eval(`Boolean(document.querySelector('#expanded-player [role="region"]'))`), true, 'Paroles region mounted');
				await assertNoOverflow(tab.cdp, `${label}/lyrics`);

				// 08 File d'attente
				await tab.cdp.eval(`document.querySelectorAll('#expanded-player footer button')[2].click()`);
				await sleep(250);
				assert.equal(await tab.cdp.eval(`Boolean(document.querySelector('#expanded-player ol'))`), true, 'Queue list mounted');
				await assertNoOverflow(tab.cdp, `${label}/queue`);

				// Collapse back to Now Playing then collapse player
				await tab.cdp.eval(`document.querySelector('#expanded-player header button:last-child').click()`);
				await sleep(150);
				await tab.cdp.eval(`document.querySelector('#expanded-player header button').click()`);
				await sleep(250);

				// 02 Recherche
				await tab.cdp.eval(`document.querySelector('nav.mobile-nav a[href="/search"]').click()`);
				await waitForSelector(tab.cdp, '[data-mobile-search]');
				const searchIdle = await tab.cdp.eval(`({
					exploreLinks: document.querySelectorAll('[data-mobile-search] a[href^="/browse/"]').length,
					chips: document.querySelectorAll('[data-mobile-search] [role="tab"]').length
				})`);
				assert.equal(searchIdle.exploreLinks, 3, '3 colored Explorer cards');
				assert.equal(searchIdle.chips, 7, '7 search filter chips');
				await assertNoOverflow(tab.cdp, `${label}/search-idle`);

				// Run search query
				await tab.goto(server.baseUrl + '/search?q=Lueur');
				await waitForSelector(tab.cdp, '[data-mobile-search]');
				await sleep(300);
				await assertNoOverflow(tab.cdp, `${label}/search-results`);

				// 03 Bibliothèque + 15 Morceaux + 10 Téléchargements
				await tab.cdp.eval(`document.querySelector('nav.mobile-nav a[href="/library"]').click()`);
				await waitForSelector(tab.cdp, '[data-mobile-library]');
				const libInfo = await tab.cdp.eval(`({
					chips: document.querySelectorAll('[data-mobile-library] [role="tab"]').length,
					cards: document.querySelectorAll('[data-mobile-library] [data-playlist-id]').length
				})`);
				assert.equal(libInfo.chips, 5, '5 Library chips (Profils merged into Artistes)');
				assert.ok(libInfo.cards >= 1, 'Library shows playlist cards');
				await assertNoOverflow(tab.cdp, `${label}/library`);

				// 15 Morceaux (dedicated /songs route + Library Titres tab)
				await tab.cdp.eval(`document.querySelectorAll('[data-mobile-library] [role="tab"]')[1].click()`);
				await sleep(250);
				await assertNoOverflow(tab.cdp, `${label}/library-tracks`);
				await tab.goto(server.baseUrl + '/songs');
				await waitForSelector(tab.cdp, '[data-mobile-songs]');
				const tracksHeading = await tab.cdp.eval(`document.querySelector('[data-mobile-songs] h1')?.textContent?.trim()`);
				assert.equal(tracksHeading, locale === 'fr' ? 'Morceaux' : 'Tracks');
				await assertNoOverflow(tab.cdp, `${label}/songs`);

				// 10 Téléchargements (dedicated /downloads route + zero jargon)
				await tab.goto(server.baseUrl + '/downloads');
				await waitForSelector(tab.cdp, '[data-mobile-downloads]');
				const dlText = await tab.cdp.eval(`document.querySelector('[data-mobile-downloads]').textContent`);
				assert.ok(!/\.seao|chiffré|encrypted/i.test(dlText), 'Zero technical jargon in Downloads view');
				await assertNoOverflow(tab.cdp, `${label}/downloads`);

				// 12 Playlist / 13 Artiste / 14 Album (full-bleed edge-to-edge)
				await tab.goto(server.baseUrl + '/library');
				await waitForSelector(tab.cdp, '[data-mobile-library]');
				await tab.cdp.eval(`document.querySelectorAll('[data-mobile-library] [role="tab"]')[0].click()`);
				await sleep(150);
				const firstPlHref = await tab.cdp.eval(`document.querySelector('[data-mobile-library] a[href^="/playlist/"]')?.getAttribute('href')`);
				assert.ok(firstPlHref, 'Playlist link available');
				await tab.goto(server.baseUrl + firstPlHref);
				await waitForSelector(tab.cdp, '[data-mobile-immersive="playlist"]');
				const plRect = await tab.cdp.eval(`(() => { const r = document.querySelector('[data-mobile-immersive="playlist"]').getBoundingClientRect(); return { top: r.top, width: r.width }; })()`);
				assert.ok(plRect.top <= 1 && plRect.width >= 388, `Full-bleed Playlist header (top=${plRect.top}, w=${plRect.width})`);
				await assertNoOverflow(tab.cdp, `${label}/playlist`);

				// 13 Artiste & 14 Album (navigate via mock catalog links)
				await tab.goto(server.baseUrl + '/search?q=Lueur');
				await waitForSelector(tab.cdp, '[data-mobile-search]');
				await sleep(250);
				const artistHref = await tab.cdp.eval(`document.querySelector('[data-mobile-search] a[href^="/artist/"]')?.getAttribute('href')`);
				if (artistHref) {
					await tab.goto(server.baseUrl + artistHref);
					await waitForSelector(tab.cdp, '[data-mobile-immersive="artist"]');
					const artRect = await tab.cdp.eval(`(() => { const r = document.querySelector('[data-mobile-immersive="artist"]').getBoundingClientRect(); return { top: r.top, width: r.width }; })()`);
					assert.ok(artRect.top <= 1 && artRect.width >= 388, `Full-bleed Artist header (top=${artRect.top}, w=${artRect.width})`);
					await assertNoOverflow(tab.cdp, `${label}/artist`);
				}
				await tab.goto(server.baseUrl + '/search?q=Lueur');
				await waitForSelector(tab.cdp, '[data-mobile-search]');
				await sleep(250);
				const albumHref = await tab.cdp.eval(`document.querySelector('[data-mobile-search] a[href^="/album/"]')?.getAttribute('href')`);
				if (albumHref) {
					await tab.goto(server.baseUrl + albumHref);
					await waitForSelector(tab.cdp, '[data-mobile-immersive="album"]');
					const albRect = await tab.cdp.eval(`(() => { const r = document.querySelector('[data-mobile-immersive="album"]').getBoundingClientRect(); return { top: r.top, width: r.width }; })()`);
					assert.ok(albRect.top <= 1 && albRect.width >= 388, `Full-bleed Album header (top=${albRect.top}, w=${albRect.width})`);
					await assertNoOverflow(tab.cdp, `${label}/album`);
				}

				// 06 Paramètres + 09 Son & Égaliseur
				await tab.goto(server.baseUrl + '/');
				await waitForSelector(tab.cdp, '[data-mobile-settings-btn]');
				await tab.cdp.eval(`document.querySelector('[data-mobile-settings-btn]').click()`);
				await waitForSelector(tab.cdp, '[data-mobile-settings]');
				const setText = await tab.cdp.eval(`document.querySelector('[data-mobile-settings]').textContent`);
				assert.ok(!/CSS|Densité|Density|\.seao/i.test(setText), 'Zero CSS/Density/.seao jargon in Mobile Settings');
				await assertNoOverflow(tab.cdp, `${label}/settings`);

				// Open 09 Son & Égaliseur — also verify Screen 06 displays the active EQ preset value and updates it
				const eqRowBefore = await tab.cdp.eval(`document.querySelector('[data-mobile-open-eq]').textContent.trim()`);
				assert.ok(/Plat|Flat/i.test(eqRowBefore), `Settings Equalizer row must show active preset (got: ${eqRowBefore})`);
				await tab.cdp.eval(`document.querySelector('[data-mobile-open-eq]').click()`);
				await waitForSelector(tab.cdp, '[data-mobile-sound-eq]');
				const eqSliders = await tab.cdp.eval(`document.querySelectorAll('[data-mobile-sound-eq] [role="slider"][aria-orientation="vertical"]').length`);
				assert.equal(eqSliders, 10, '10 vertical EQ band sliders in 2x5 layout');
				await assertNoOverflow(tab.cdp, `${label}/sound-eq`);
				// Select Bass preset and confirm Settings row reflects it
				await tab.cdp.eval(`(() => {
					const btn = [...document.querySelectorAll('[data-mobile-sound-eq] button[aria-pressed]')].find((b) => /Bass/i.test(b.textContent || ''));
					if (btn) btn.click();
				})()`);
				await sleep(100);
				await tab.cdp.eval(`document.querySelector('[data-mobile-sound-eq] header button').click()`);
				await sleep(150);
				const eqRowAfter = await tab.cdp.eval(`document.querySelector('[data-mobile-open-eq]').textContent.trim()`);
				assert.ok(/Bass/i.test(eqRowAfter), `Settings Equalizer row must reflect updated Bass preset (got: ${eqRowAfter})`);
				await tab.cdp.eval(`document.querySelector('[data-mobile-settings] header button').click()`);
				await sleep(150);

				// 11 Écouter ensemble
				await tab.cdp.eval(`document.querySelector('[data-mobile-together-btn]').click()`);
				await waitForSelector(tab.cdp, '[data-mobile-together-sheet]');
				const togText = await tab.cdp.eval(`document.querySelector('[data-mobile-together-sheet]').textContent`);
				assert.ok(!/AES|E2E|WebSocket/i.test(togText), 'Zero crypto/socket jargon in Listen Together sheet');
				await assertNoOverflow(tab.cdp, `${label}/together`);
				await tab.cdp.eval(`document.querySelector('[data-mobile-together-sheet] button').click()`);
				await sleep(150);

				assert.deepEqual(tab.cdp.errors, [], `Console errors on ${label}`);
				record(`Full 16-screen flow verified (${label})`);
			} finally {
				await tab.close();
			}
		}

		// 3. Multi-viewport layout integrity (360x780, 412x915, 844x390 landscape, 320x568 ultra-narrow)
		for (const vp of [
			{ name: 'mobile-360x780', width: 360, height: 780 },
			{ name: 'mobile-412x915', width: 412, height: 915 },
			{ name: 'mobile-844x390-landscape', width: 844, height: 390 },
			{ name: 'mobile-320x568-narrow', width: 320, height: 568 }
		]) {
			const tab = await openTab(chrome.port, {
				width: vp.width,
				height: vp.height,
				mobile: true,
				initScript: `localStorage.setItem('seaow:mode', 'light'); localStorage.setItem('seaow:settings', JSON.stringify({ theme: 'light', locale: 'fr' }));`
			});
			try {
				await tab.goto(server.baseUrl + '/');
				await waitForSelector(tab.cdp, '[data-mobile-home]');
				await assertNoOverflow(tab.cdp, `${vp.name}/home`);
				await tab.cdp.eval(`document.querySelector('[data-mobile-home] [data-track-index] button')?.click()`);
				await waitForSelector(tab.cdp, '[data-mobile-mini-player]');
				await assertNoOverflow(tab.cdp, `${vp.name}/mini-player`);
				await tab.cdp.eval(`document.querySelector('[data-mobile-mini-player] button')?.click()`);
				await waitForSelector(tab.cdp, '#expanded-player');
				await sleep(200);
				await assertNoOverflow(tab.cdp, `${vp.name}/expanded-player`);
				assert.deepEqual(tab.cdp.errors, [], `Console errors on ${vp.name}`);
				record(`Viewport integrity verified (${vp.name})`);
			} finally {
				await tab.close();
			}
		}

		// 4. First-Open Unsigned Flow (Screen 16 Première ouverture — simulated Android Tauri unsigned)
		const unsignedScript = `
			window.__TAURI_INTERNALS__ = {
				invoke: async (cmd, args) => {
					if (cmd === 'settings_get') return { theme: 'light', locale: 'fr', playlistOrder: [], hiddenPlaylists: ['SE'], recentSearches: [], displayName: '', customCss: '', closeToTray: false, launchAtStartup: false, startMinimized: false, discordPresence: false, legacyImported: true };
					if (cmd === 'settings_update') return args?.patch ?? {};
					if (cmd === 'channel_info') return { name: 'Seaow Music', version: '1.0.3' };
					if (cmd === 'auth_refresh' || cmd === 'auth_state') return { signedIn: false, plan: 'unknown', name: '', avatar: null };
					if (cmd === 'auth_login') throw new Error('login_cancelled');
					if (cmd === 'offline_state') return { generation: 1, revision: 1, tracks: [], collections: [], queue: [], progress: {}, totalBytes: 0 };
					if (cmd === 'ui_update_state') return { supported: false, revision: 0, phase: 'idle', currentUiVersion: '1.0.3-ui.2', currentReleaseId: null, nativeVersion: '1.0.3', nativeVersionCode: 10003, downloadedBytes: 0, totalBytes: 0, completedFiles: 0, totalFiles: 0 };
					if (cmd === 'ytm_home') return {
						tracks: [{ kind: 'track', id: 'demo1', title: 'Midnight Drift', artist: 'Lueur', album: 'Nocturne', duration: 214, explicit: false, cover: null }],
						shelves: [{ title: 'Tendances', entries: [{ kind: 'album', id: 'alb1', title: 'Horizon', artist: 'Lueur', album: '', duration: 0, explicit: false, cover: null }] }],
						continuation: null
					};
					return null;
				},
				transformCallback: () => 1
			};
			window.__SEAOW_ANDROID__ = {
				getAppBuildInfo: () => JSON.stringify({ versionName: '1.0.3', versionCode: 10003 }),
				setCarMode: () => {}
			};
		`;
		const tab16 = await openTab(chrome.port, {
			width: 390,
			height: 844,
			mobile: true,
			userAgent: 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 Chrome/125.0.0.0 Mobile Safari/537.36',
			initScript: unsignedScript
		});
		try {
			await tab16.goto(server.baseUrl + '/');
			await waitForSelector(tab16.cdp, '[data-mobile-home]');
			const s16 = await tab16.cdp.eval(`({
				header: document.querySelector('[data-topbar]')?.textContent?.trim(),
				heading: document.querySelector('[data-mobile-home] h2')?.textContent?.trim(),
				hasLoginWall: Boolean(document.querySelector('button')?.textContent?.includes('Continuer avec Google')),
				trackCount: document.querySelectorAll('[data-mobile-home] [data-track-index]').length
			})`);
			assert.equal(s16.hasLoginWall, false, 'No blocking LoginPage on Mobile first open');
			assert.ok(s16.header.includes('Découvrir'), `TopBar shows Découvrir (got: ${s16.header})`);
			assert.equal(s16.heading, 'Sélection aléatoire', 'Tracks section shows Sélection aléatoire');
			assert.ok(s16.trackCount >= 1, 'Immediate random tracks displayed without account');

			// Open Settings -> Ajouter un compte -> trigger login error -> inline retry appears
			await tab16.cdp.eval(`document.querySelector('[data-mobile-settings-btn]').click()`);
			await waitForSelector(tab16.cdp, '[data-mobile-add-account]');
			const addText = await tab16.cdp.eval(`document.querySelector('[data-mobile-add-account]').textContent`);
			assert.ok(addText.includes('Ajouter un compte'), 'Settings exposes Ajouter un compte');
			await tab16.cdp.eval(`document.querySelector('[data-mobile-add-account]').click()`);
			await sleep(250);
			const retryPresent = await tab16.cdp.eval(`document.querySelector('[data-mobile-settings]').textContent.includes('Réessayer')`);
			assert.equal(retryPresent, true, 'Failed login shows inline error + Réessayer button');
			await assertNoOverflow(tab16.cdp, 'screen-16-unsigned');
			record('Screen 16 first-open unsigned flow + Settings Add Account & retry verified');
		} finally {
			await tab16.close();
		}

		// 5. Review Regression E2E: Android Back steps from Paroles -> NowPlaying (without closing player),
		//    and Offline Library with downloads opens & stays on Téléchargés
		const offlineRegressionScript = `
			Object.defineProperty(navigator, 'onLine', { configurable: true, get: () => false });
			window.__TAURI_INTERNALS__ = {
				invoke: async (cmd, args) => {
					if (cmd === 'settings_get') return { theme: 'light', locale: 'fr', playlistOrder: [], hiddenPlaylists: ['SE'], recentSearches: [], displayName: 'Seaow', customCss: '', closeToTray: false, launchAtStartup: false, startMinimized: false, discordPresence: false, legacyImported: true };
					if (cmd === 'settings_update') return args?.patch ?? {};
					if (cmd === 'channel_info') return { name: 'Seaow Music', version: '1.0.3' };
					if (cmd === 'auth_refresh' || cmd === 'auth_state') return { signedIn: true, plan: 'free', name: 'Seaow', avatar: null };
					if (cmd === 'offline_state') return {
						generation: 1,
						revision: 1,
						tracks: [{ entry: { kind: 'track', id: 'off1', title: 'Offline Echo', artist: 'Lueur', album: 'Nocturne', duration: 205, explicit: false, cover: null }, sizeBytes: 4200000, downloadedAt: 1700000000000, hasLyrics: false }],
						collections: [],
						queue: [],
						progress: {},
						totalBytes: 4200000
					};
					if (cmd === 'ui_update_state') return { supported: false, revision: 0, phase: 'idle', currentUiVersion: '1.0.3-ui.2', currentReleaseId: null, nativeVersion: '1.0.3', nativeVersionCode: 10003, downloadedBytes: 0, totalBytes: 0, completedFiles: 0, totalFiles: 0 };
					if (cmd === 'ytm_home') return {
						tracks: [{ kind: 'track', id: 'off1', title: 'Offline Echo', artist: 'Lueur', album: 'Nocturne', duration: 205, explicit: false, cover: null }],
						shelves: [],
						continuation: null
					};
					if (cmd === 'ytm_library') return [];
					return null;
				},
				transformCallback: () => 1
			};
			window.__SEAOW_ANDROID__ = {
				getAppBuildInfo: () => JSON.stringify({ versionName: '1.0.3', versionCode: 10003 }),
				setCarMode: () => {},
				setClipMode: () => {},
				setVideoFullscreen: () => {}
			};
		`;
		const tabReg = await openTab(chrome.port, {
			width: 390,
			height: 844,
			mobile: true,
			userAgent: 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 Chrome/125.0.0.0 Mobile Safari/537.36',
			initScript: offlineRegressionScript
		});
		try {
			// Verify Offline /library stays on Téléchargés instead of being clobbered to Playlists
			await tabReg.goto(server.baseUrl + '/library');
			await waitForSelector(tabReg.cdp, '[data-mobile-library]');
			await sleep(250);
			const activeLibTab = await tabReg.cdp.eval(`
				document.querySelector('[data-mobile-library] [role="tab"][aria-selected="true"]')?.textContent?.trim()
			`);
			assert.equal(activeLibTab, 'Téléchargés', `Offline Library must stay on Téléchargés (got: ${activeLibTab})`);

			// Play track, expand Now Playing -> open Paroles -> trigger Android Back -> returns to Now Playing (not collapsed!)
			await tabReg.cdp.eval(`document.querySelector('[data-mobile-library] [data-track-index] button')?.click()`);
			await waitForSelector(tabReg.cdp, '[data-mobile-mini-player]');
			await tabReg.cdp.eval(`document.querySelector('[data-mobile-mini-player] button')?.click()`);
			await waitForSelector(tabReg.cdp, '#expanded-player [data-mobile-np-tabs]');
			await tabReg.cdp.eval(`document.querySelector('#expanded-player [data-mobile-np-tabs] button')?.click()`);
			await sleep(200);
			const inLyrics = await tabReg.cdp.eval(`!document.querySelector('#expanded-player [data-mobile-np-actions]')`);
			assert.equal(inLyrics, true, 'Expected Paroles sub-view to be active');
			const back1 = await tabReg.cdp.eval(`window.__SEAOW_ON_ANDROID_BACK__?.()`);
			assert.equal(back1, 'handled');
			await sleep(200);
			const backToPlayer = await tabReg.cdp.eval(`Boolean(document.querySelector('#expanded-player [data-mobile-np-actions]'))`);
			assert.equal(backToPlayer, true, 'First Android Back from Paroles must return to 05 Now Playing, not close the player');
			const back2 = await tabReg.cdp.eval(`window.__SEAOW_ON_ANDROID_BACK__?.()`);
			assert.equal(back2, 'handled');
			let playerCollapsed = false;
			for (let i = 0; i < 20; i++) {
				await sleep(50);
				playerCollapsed = await tabReg.cdp.eval(`!document.querySelector('#expanded-player')`);
				if (playerCollapsed) break;
			}
			assert.equal(playerCollapsed, true, 'Second Android Back must collapse Now Playing');
			record('Review regressions E2E verified (Offline Library Téléchargés + Android Back from Paroles -> NowPlaying)');
		} finally {
			await tabReg.close();
		}

		console.log(`\nALL ${passed.length} MOBILE REDESIGN E2E CHECKS PASSED!`);
	} finally {
		await chrome.close();
		await server.close();
	}
}

run().catch((err) => {
	console.error('\nFAIL:', err?.stack || err);
	process.exit(1);
});
