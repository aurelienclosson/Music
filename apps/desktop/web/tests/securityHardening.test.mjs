// Security hardening & V1 regression tests: CSS sanitizer, Together E2E AAD/PBKDF2/relay pinning,
// HTTPS external link guard, Android store-managed update guidance, strict CSP HTML, and i18n parity.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import vm from 'node:vm';
import { compileModule } from 'svelte/compiler';
import ts from 'typescript';

const root = new URL('../src/', import.meta.url);
const readSrc = (rel) => readFile(new URL(rel, root), 'utf8');
const transpile = (source) =>
	ts.transpileModule(source, {
		compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
	}).outputText;

async function loadModule(rel, mocks = {}) {
	const code = transpile(await readSrc(rel));
	const context = vm.createContext({
		console,
		ArrayBuffer: globalThis.ArrayBuffer,
		Uint8Array: globalThis.Uint8Array,
		crypto: globalThis.crypto,
		TextEncoder: globalThis.TextEncoder,
		TextDecoder: globalThis.TextDecoder,
		URL: globalThis.URL,
		btoa: globalThis.btoa,
		atob: globalThis.atob
	});
	const cache = new Map();
	const linkDep = async (name) => {
		if (cache.has(name)) return cache.get(name);
		const values = mocks[name];
		assert.ok(values, `Unexpected dependency: ${name}`);
		const mod = new vm.SyntheticModule(
			Object.keys(values),
			function () {
				for (const [k, v] of Object.entries(values)) this.setExport(k, v);
			},
			{ context, identifier: name }
		);
		cache.set(name, mod);
		await mod.link(() => {
			throw new Error('Unexpected nested dependency');
		});
		await mod.evaluate();
		return mod;
	};
	const mod = new vm.SourceTextModule(code, { context, identifier: rel, importModuleDynamically: linkDep });
	await mod.link(linkDep);
	await mod.evaluate();
	return mod.namespace;
}

test('app.html contains zero inline <script> tags for strict CSP script-src self', async () => {
	const html = await readSrc('app.html');
	const inlineScript = /<script(?![^>]*\bsrc=)[^>]*>[\s\S]*?<\/script>/i;
	assert.equal(inlineScript.test(html), false, 'app.html must not contain inline scripts');
	assert.match(html, /bootTheme\.js/);
	assert.match(html, /bootCss\.js/);
});

test('custom CSS sanitizer strips @import, url(), expression(), behavior, -moz-binding and closing style tags', async () => {
	const source = await readSrc('lib/desktop/customCss.svelte.ts');
	const fnMatch = source.match(/export function sanitizeCustomCss\([\s\S]*?\n\}/);
	assert.ok(fnMatch, 'sanitizeCustomCss must be exported');
	const code = transpile(`const MAX_CSS = 100_000;\n${fnMatch[0]}`);
	const mod = new vm.SourceTextModule(code, { context: vm.createContext({}) });
	await mod.link(() => {
		throw new Error('no deps');
	});
	await mod.evaluate();
	const { sanitizeCustomCss } = mod.namespace;
	const hostile = `@import url("https://evil.test/x.css"); body { background: url(https://evil.test/p.png); width: expression(alert(1)); behavior: url(x.htc); -moz-binding: url(x.xml); } </style><script>alert(1)</script>`;
	const safe = sanitizeCustomCss(hostile);
	assert.doesNotMatch(safe, /@import/i);
	assert.doesNotMatch(safe, /url\s*\(/i);
	assert.doesNotMatch(safe, /expression\s*\(/i);
	assert.doesNotMatch(safe, /behavior\s*:/i);
	assert.doesNotMatch(safe, /-moz-binding\s*:/i);
	assert.doesNotMatch(safe, /<\/style/i);
});

test('Listen Together pins relay to together.seaow.com, authenticates room AAD, and stretches short codes with PBKDF2', async () => {
	const together = await loadModule('lib/shared/together.ts');
	assert.equal(together.RELAY, 'wss://together.seaow.com');

	// Rejects untrusted relay hosts
	assert.equal(together.parseInvite('seaow-listen://evil.example/ABCD-EFGHJ', false), null);
	assert.equal(together.parseInvite('seaow-listen://localhost:8787/ABCD-EFGHJ', false), null);
	// Localhost permitted strictly when allowLocal = true (DEV builds only)
	assert.equal(together.parseInvite('seaow-listen://localhost:8787/ABCD-EFGHJ', true)?.server, 'ws://localhost:8787');

	// High-entropy default invitation
	const inv = together.newInvite();
	assert.equal(inv.server, 'wss://together.seaow.com');
	assert.ok(inv.room.length >= 20);
	assert.equal(together.base64UrlToBytes(inv.key)?.length, 32);
	const parsed = together.parseInvite(together.inviteText(inv), false);
	assert.deepEqual(parsed, inv);

	// Room-bound AES-256-GCM AAD prevents cross-room ciphertext replay
	const cryptoKey = await together.importKey(inv.key);
	const sealed = await together.seal(cryptoKey, inv.room, { t: 'hello', from: 'peer1', name: 'Seaow', seq: 1 });
	const opened = await together.open(cryptoKey, inv.room, sealed);
	assert.equal(opened?.t, 'hello');
	assert.equal(opened?.seq, 1);
	assert.equal(await together.open(cryptoKey, 'different-room-id', sealed), null);

	// Rejects messages without a valid monotonic sequence number
	assert.equal(together.sanitize({ t: 'bye', from: 'peer1' }), null);
	assert.equal(together.sanitize({ t: 'bye', from: 'peer1', seq: 0 }), null);
	assert.equal(together.sanitize({ t: 'bye', from: 'peer1', seq: 1 })?.seq, 1);

	// Cover URL guard rejects userinfo, custom ports, and non-HTTPS
	assert.equal(together.coverOk('https://lh3.googleusercontent.com/cover.jpg'), true);
	assert.equal(together.coverOk('https://user:pass@lh3.googleusercontent.com/cover.jpg'), false);
	assert.equal(together.coverOk('https://lh3.googleusercontent.com:8443/cover.jpg'), false);
	assert.equal(together.coverOk('http://lh3.googleusercontent.com/cover.jpg'), false);

	// PBKDF2-SHA256 deterministic short-code derivation
	const shortInv = together.parseInvite('ABCD-EFGHJ', false);
	assert.ok(shortInv);
	const derivedA = await together.resolveInviteKeys(shortInv);
	const derivedB = await together.resolveInviteKeys(shortInv);
	assert.equal(derivedA.room, derivedB.room);
	assert.equal(derivedA.key, derivedB.key);
	assert.equal(together.base64UrlToBytes(derivedA.key)?.length, 32);
});

test('external URL guard allows only clean HTTPS URLs', async () => {
	const openMod = await loadModule('lib/shared/open.ts', {
		'#lib/shared/settings.ts': { inTauri: false }
	});
	assert.equal(openMod.isSafeExternalUrl('https://music.seaow.com/help'), true);
	assert.equal(openMod.isSafeExternalUrl('http://music.seaow.com/help'), false);
	assert.equal(openMod.isSafeExternalUrl('javascript:alert(1)'), false);
	assert.equal(openMod.isSafeExternalUrl('https://user:pass@music.seaow.com/'), false);
	assert.equal(openMod.isSafeExternalUrl('file:///etc/passwd'), false);
});

test('Android update guidance maps store_managed_update cleanly in FR and EN', async () => {
	const mod = await loadModule('lib/mobile/updateGuidance.ts');
	const g = mod.getUpdateGuidance({ stage: 'error', errorReason: 'store_managed_update' });
	assert.equal(g.kind, 'store');
	assert.equal(g.retry, 'store');
	assert.match(mod.getMobileUpdateCopy('fr').openStoreAction('Samsung Galaxy Store'), /Samsung Galaxy Store/);
	assert.match(mod.getMobileUpdateCopy('en').openStoreAction('Google Play'), /Google Play/);
});

test('French and English i18n dictionaries have 100% key parity', async () => {
	const frMod = await loadModule('lib/i18n/fr.ts');
	const enMod = await loadModule('lib/i18n/en.ts');
	const frKeys = Object.keys(frMod.fr).sort();
	const enKeys = Object.keys(enMod.en).sort();
	assert.deepEqual(enKeys, frKeys);
});

test('Listen Together rotates sender identity on rejoin, serializes seq under async seal, and drops stale receives after leave', async () => {
	const togetherProto = await loadModule('lib/shared/together.ts');
	const source = await readSrc('lib/shared/together.svelte.ts');
	const plain = transpile(source);
	const code = compileModule(plain, { filename: 'together.svelte.ts', generate: 'client' }).js.code;

	const sockets = [];
	class MockWebSocket {
		static OPEN = 1;
		static CONNECTING = 0;
		static CLOSED = 3;
		readyState = 0;
		binaryType = '';
		sent = [];
		onopen = null;
		onmessage = null;
		onclose = null;
		constructor(url) {
			this.url = url;
			sockets.push(this);
		}
		send(data) {
			this.sent.push(data);
		}
		close() {
			this.readyState = 3;
		}
	}

	const applied = [];
	const playerMock = {
		sync: null,
		current: { id: 'track1' },
		queue: [{ id: 'track1', title: 'Track 1', artist: 'Artist', album: 'Album', duration: 180, hue: 0 }],
		index: 0,
		playing: true,
		elapsed: 12,
		applyRemoteQueue(tracks, index, playing, position) {
			applied.push({ t: 'queue', tracks, index, playing, position });
		},
		applyRemoteTransport(playing, position) {
			applied.push({ t: 'transport', playing, position });
		},
		applyRemoteSeek(position) {
			applied.push({ t: 'seek', position });
		}
	};

	const intervals = new Set();
	const context = vm.createContext({
		console,
		ArrayBuffer: globalThis.ArrayBuffer,
		Uint8Array: globalThis.Uint8Array,
		crypto: globalThis.crypto,
		TextEncoder: globalThis.TextEncoder,
		TextDecoder: globalThis.TextDecoder,
		URL: globalThis.URL,
		btoa: globalThis.btoa,
		atob: globalThis.atob,
		setTimeout,
		clearTimeout,
		setInterval(fn, ms) {
			const id = setInterval(fn, ms);
			intervals.add(id);
			return id;
		},
		clearInterval(id) {
			intervals.delete(id);
			clearInterval(id);
		},
		WebSocket: MockWebSocket
	});

	const mocks = {
		'#lib/shared/auth.svelte.ts': { auth: { name: 'Host' } },
		'#lib/shared/i18n.svelte.ts': { t: (k) => k },
		'#lib/shared/player.svelte.ts': { player: playerMock },
		'#lib/shared/together.ts': togetherProto,
		'#lib/shared/toast.svelte.ts': { toast: { show() {} } },
		'#lib/shared/ui.svelte.ts': { ui: { displayName: 'Host' } }
	};
	const cache = new Map();
	const linkDep = async (name) => {
		if (cache.has(name)) return cache.get(name);
		const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : null);
		assert.ok(values, `Unexpected dep: ${name}`);
		const mod = new vm.SyntheticModule(
			Object.keys(values),
			function () {
				for (const [k, v] of Object.entries(values)) this.setExport(k, v);
			},
			{ context, identifier: name }
		);
		cache.set(name, mod);
		await mod.link(() => { throw new Error('nested'); });
		await mod.evaluate();
		return mod;
	};
	const mod = new vm.SourceTextModule(code, { context, identifier: 'together.svelte.ts', importModuleDynamically: linkDep });
	await mod.link(linkDep);
	await mod.evaluate();
	const { together } = mod.namespace;

	try {
		await together.start();
		const firstMe = together.me;
		const sock1 = sockets[0];
		sock1.readyState = 1;
		sock1.onopen();

		// Fire concurrent sync announcements; FIFO sendChain must preserve monotonic seq 1, 2, 3
		await Promise.all([
			playerMock.sync('transport'),
			playerMock.sync('seek'),
			playerMock.sync('queue')
		]);
		await new Promise((r) => setTimeout(r, 20));

		const parsedInvite = togetherProto.parseInvite(together.invitation, false);
		const key = await togetherProto.importKey(parsedInvite.key);
		const openedSent = [];
		for (const frame of sock1.sent) {
			const msg = await togetherProto.open(key, parsedInvite.room, frame);
			if (msg) openedSent.push(msg);
		}
		assert.deepEqual(openedSent.map((m) => m.t), ['hello', 'transport', 'seek', 'queue']);
		assert.deepEqual(openedSent.map((m) => m.seq), [1, 2, 3, 4]);

		// Reconnect onopen immediately emits hello (seq 5) + heartbeat (seq 6) when leader
		sock1.onopen();
		await new Promise((r) => setTimeout(r, 20));
		const lastMsg = await togetherProto.open(key, parsedInvite.room, sock1.sent.at(-1));
		assert.equal(lastMsg?.t, 'beat');

		// Stale encrypted message arriving right before leave() must not apply after leave()
		const remoteFrame = await togetherProto.seal(key, parsedInvite.room, {
			t: 'seek',
			from: 'remote-peer',
			seq: 1,
			position: 99
		});
		sock1.onmessage({ data: remoteFrame });
		together.leave();
		await new Promise((r) => setTimeout(r, 20));
		assert.equal(applied.length, 0, 'stale receive must not apply after leave()');
		const byeMsg = await togetherProto.open(key, parsedInvite.room, sock1.sent.at(-1));
		assert.equal(byeMsg?.t, 'bye');
		assert.equal(byeMsg?.seq, 7, 'bye must carry monotonic seq > previous outSeq');
		assert.equal(sock1.readyState, 3, 'socket must close promptly once bye is flushed');

		// Rejoining rotates `me` so peers do not reject seq=1 as replay
		await together.join(togetherProto.inviteText(parsedInvite));
		assert.notEqual(together.me, firstMe);
	} finally {
		together.leave();
		for (const id of intervals) clearInterval(id);
	}
});

test('Listen Together serializes out-of-order open() decryptions and closes old socket before immediate rejoin', async () => {
	const togetherProto = await loadModule('lib/shared/together.ts');
	const source = await readSrc('lib/shared/together.svelte.ts');
	const plain = transpile(source);
	const code = compileModule(plain, { filename: 'together.svelte.ts', generate: 'client' }).js.code;

	const sockets = [];
	const events = [];
	let openCount = 0;
	class MockWebSocket {
		static OPEN = 1;
		static CONNECTING = 0;
		static CLOSED = 3;
		readyState = 0;
		binaryType = '';
		sent = [];
		onopen = null;
		onmessage = null;
		onclose = null;
		constructor(url) {
			this.url = url;
			sockets.push(this);
			events.push(`open:${sockets.length}`);
			if (openCount >= 1) {
				this.readyState = 3;
				queueMicrotask(() => this.onclose?.({ code: 4003 }));
				return;
			}
			openCount += 1;
		}
		send(data) {
			this.sent.push(data);
		}
		close() {
			if (this.readyState !== 3) {
				this.readyState = 3;
				openCount = Math.max(0, openCount - 1);
				events.push(`close:${sockets.indexOf(this) + 1}`);
			}
		}
	}

	let delayNextOpen = false;
	const applied = [];
	const playerMock = {
		sync: null,
		current: { id: 'track0' },
		queue: [{ id: 'track0', title: 'Track 0', artist: 'Artist', album: 'Album', duration: 180, hue: 0 }],
		index: 0,
		playing: true,
		elapsed: 0,
		applyRemoteQueue(tracks, index, playing, position) {
			playerMock.current = tracks[index] ?? null;
			playerMock.playing = playing;
			playerMock.elapsed = position;
			applied.push({ t: 'queue', tracks, index, playing, position });
		},
		applyRemoteTransport(playing, position) {
			playerMock.playing = playing;
			playerMock.elapsed = position;
			applied.push({ t: 'transport', playing, position });
		},
		applyRemoteSeek(position) {
			playerMock.elapsed = position;
			applied.push({ t: 'seek', position });
		}
	};

	const intervals = new Set();
	const context = vm.createContext({
		console,
		ArrayBuffer: globalThis.ArrayBuffer,
		Uint8Array: globalThis.Uint8Array,
		crypto: globalThis.crypto,
		TextEncoder: globalThis.TextEncoder,
		TextDecoder: globalThis.TextDecoder,
		URL: globalThis.URL,
		btoa: globalThis.btoa,
		atob: globalThis.atob,
		setTimeout,
		clearTimeout,
		setInterval(fn, ms) {
			const id = setInterval(fn, ms);
			intervals.add(id);
			return id;
		},
		clearInterval(id) {
			intervals.delete(id);
			clearInterval(id);
		},
		WebSocket: MockWebSocket
	});

	const mocks = {
		'#lib/shared/auth.svelte.ts': { auth: { name: 'Guest' } },
		'#lib/shared/i18n.svelte.ts': { t: (k) => k },
		'#lib/shared/player.svelte.ts': { player: playerMock },
		'#lib/shared/together.ts': {
			...togetherProto,
			async open(key, room, data) {
				const shouldDelay = delayNextOpen;
				delayNextOpen = false;
				if (shouldDelay) await new Promise((r) => setTimeout(r, 25));
				return togetherProto.open(key, room, data);
			}
		},
		'#lib/shared/toast.svelte.ts': { toast: { show() {} } },
		'#lib/shared/ui.svelte.ts': { ui: { displayName: 'Guest' } }
	};
	const cache = new Map();
	const linkDep = async (name) => {
		if (cache.has(name)) return cache.get(name);
		const values = mocks[name] ?? (name.startsWith('svelte') ? await import(name) : null);
		const mod = new vm.SyntheticModule(
			Object.keys(values),
			function () {
				for (const [k, v] of Object.entries(values)) this.setExport(k, v);
			},
			{ context, identifier: name }
		);
		cache.set(name, mod);
		await mod.link(() => { throw new Error('nested'); });
		await mod.evaluate();
		return mod;
	};
	const mod = new vm.SourceTextModule(code, { context, identifier: 'together.svelte.ts', importModuleDynamically: linkDep });
	await mod.link(linkDep);
	await mod.evaluate();
	const { together } = mod.namespace;

	try {
		await together.start();
		const sock1 = sockets[0];
		sock1.readyState = 1;
		sock1.onopen();
		await new Promise((r) => setTimeout(r, 15));

		const parsedInvite = togetherProto.parseInvite(together.invitation, false);
		const key = await togetherProto.importKey(parsedInvite.key);

		// queue(seq=3) decrypts slowly (25ms), beat(seq=4) decrypts immediately (0ms).
		// Both must still process in arrival order so seq=3 is never rejected as <= seq=4.
		const queueFrame = await togetherProto.seal(key, parsedInvite.room, {
			t: 'queue',
			from: 'leader1',
			seq: 3,
			tracks: [{ id: 'q1', title: 'Queued', artist: 'Artist', album: 'Album', duration: 120, hue: 1 }],
			index: 0,
			playing: true,
			position: 10
		});
		const beatFrame = await togetherProto.seal(key, parsedInvite.room, {
			t: 'beat',
			from: 'leader1',
			seq: 4,
			id: 'q1',
			playing: true,
			position: 30
		});
		delayNextOpen = true;
		sock1.onmessage({ data: queueFrame });
		sock1.onmessage({ data: beatFrame });
		await new Promise((r) => setTimeout(r, 60));

		assert.equal(applied[0]?.t, 'queue', 'slower seq=3 queue message must not be dropped by fast seq=4 beat');
		assert.equal(applied[1]?.t, 'seek', 'beat seq=4 must follow after queue seq=3 applies');
		assert.equal(applied[1]?.position, 30);

		// Immediate leave() -> join() in a full 8/8 room (openCount cap = 1) must close sock1 before opening sock2
		together.leave();
		await together.join(togetherProto.inviteText(parsedInvite));
		await new Promise((r) => setTimeout(r, 20));
		assert.equal(together.problem, '', 'immediate rejoin must not hit 4003 full due to 300ms lingering close');
		assert.equal(sockets.length, 2);
		assert.ok(events.indexOf('close:1') !== -1 && events.indexOf('close:1') < events.indexOf('open:2'));
	} finally {
		together.leave();
		for (const id of intervals) clearInterval(id);
	}
});
