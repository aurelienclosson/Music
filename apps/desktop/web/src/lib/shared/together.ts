import type { Track } from '#lib/shared/mock.ts';

// What "listen together" is made of, apart from the session itself (together.svelte.ts): the invitation, the
// E2E encryption (AES-256-GCM with room-bound AAD + per-sender sequence numbers), and message sanitization.
// Everything members send is encrypted with a key held only by participants, so the Seaow WebSocket
// relay (together.seaow.com) only forwards opaque bytes it cannot read.

/** Production Listen Together WebSocket relay endpoint. */
export const RELAY = 'wss://together.seaow.com';

/** At most this many tracks of the queue are shared (the relay refuses messages above 64 kB). */
export const QUEUE_LIMIT = 100;
/** How many already-played tracks are kept in front of the current one when the queue is shared. */
export const QUEUE_BEHIND = 10;

const PBKDF2_ITERATIONS = 210_000;
const SCHEME = 'seaow-listen://';
const ALLOWED_PROD_HOST = 'together.seaow.com';
const CODE_ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';

export interface Invite {
	/** The relay address: pinned to wss://together.seaow.com (ws://localhost:<port> in dev only). */
	server: string;
	/** Names the room on the relay (128-bit base64url token). Empty until derived for short codes. */
	room: string;
	/** The AES-256-GCM key of the room (base64url, 32 bytes). Empty until derived for short codes. */
	key: string;
	/** Optional human-friendly short code (e.g. `BN2G-XFRUK`) stretched via PBKDF2-SHA256. */
	code?: string;
}

/** A member of a session, as the others see them. */
export interface Member {
	id: string;
	name: string;
}

export type MessageBody =
	| { t: 'hello'; from: string; name: string }
	| { t: 'here'; from: string; name: string }
	| { t: 'bye'; from: string }
	/** Asks whoever leads for the queue (a member that fell out of step). */
	| { t: 'need'; from: string }
	| { t: 'queue'; from: string; tracks: Track[]; index: number; playing: boolean; position: number }
	| { t: 'transport'; from: string; playing: boolean; position: number }
	| { t: 'seek'; from: string; position: number }
	/** The leader's clock, now and then: the others follow it when they drift. */
	| { t: 'beat'; from: string; id: string; playing: boolean; position: number };

export type Message = MessageBody & {
	/** Per-sender monotonically increasing sequence number for replay protection. */
	seq: number;
};

export function bytesToBase64Url(bytes: Uint8Array): string {
	let s = '';
	for (const b of bytes) s += String.fromCharCode(b);
	return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

export function base64UrlToBytes(text: string): Uint8Array | null {
	if (!/^[A-Za-z0-9_-]*$/.test(text)) return null;
	try {
		const s = atob(text.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (text.length % 4)) % 4));
		return Uint8Array.from(s, (c) => c.charCodeAt(0));
	} catch {
		return null;
	}
}

export function randomToken(bytes: number): string {
	return bytesToBase64Url(crypto.getRandomValues(new Uint8Array(bytes)));
}

/** Generates a random 9-character code formatted as `XXXX-XXXXX`. */
export function randomInviteCode(): string {
	const rnd = crypto.getRandomValues(new Uint8Array(9));
	let chars = '';
	for (let i = 0; i < 9; i++) {
		chars += CODE_ALPHABET[rnd[i] % CODE_ALPHABET.length];
	}
	return `${chars.slice(0, 4)}-${chars.slice(4)}`;
}

/** Normalizes a user-entered short code (with or without hyphen/spaces) into `XXXX-XXXXX`, or null if invalid. */
export function normalizeInviteCode(raw: string): string | null {
	const cleaned = raw.trim().replace(/[\s-]+/g, '').toUpperCase();
	if (!/^[A-Z0-9]{9}$/.test(cleaned)) return null;
	return `${cleaned.slice(0, 4)}-${cleaned.slice(4)}`;
}

const isLocalHost = (host: string) => /^(localhost|127\.0\.0\.1):\d{2,5}$/.test(host);

function isDevEnvironment(): boolean {
	try {
		return typeof location !== 'undefined' && /^(localhost|127\.0\.0\.1)$/.test(location.hostname);
	} catch {
		return false;
	}
}

/** Resolves an optional host token against the pinned production relay (or localhost in dev only). */
export function resolveAllowedRelay(host?: string, allowLocal = isDevEnvironment()): string | null {
	if (!host) return RELAY;
	const lower = host.toLowerCase();
	if (lower === ALLOWED_PROD_HOST) return RELAY;
	if (allowLocal && isLocalHost(lower)) return `ws://${lower}`;
	return null;
}

/** Creates a high-entropy E2E room invitation (128-bit room ID + independent 256-bit AES-GCM key). */
export function newInvite(server = RELAY): Invite {
	const normalized = server.trim().replace(/\/+$/, '');
	return {
		server: normalized || RELAY,
		room: randomToken(16),
		key: randomToken(32)
	};
}

/** The text people share: `room#key` (or `XXXX-XXXXX` when created from a short code). */
export function inviteText(invite: Invite): string {
	const own = invite.server !== RELAY;
	const prefix = own ? `${SCHEME}${invite.server.replace(/^wss?:\/\//, '')}/` : '';
	if (invite.code) {
		return `${prefix}${invite.code}`;
	}
	return `${prefix}${invite.room}#${invite.key}`;
}

/**
 * Parses an invitation synchronously for instant UI validation.
 * Pins the relay to `together.seaow.com` (or localhost in development builds only).
 * Supports both full-entropy `room#key` tokens and short `XXXX-XXXXX` codes.
 */
export function parseInvite(text: string, allowLocal = isDevEnvironment()): Invite | null {
	const trimmed = text.trim();
	const tokenMatch = trimmed.match(/^(?:seaow-listen:\/\/([A-Za-z0-9.:-]{1,200})\/)?([A-Za-z0-9_-]{16,64})#([A-Za-z0-9_-]{43})$/);
	if (tokenMatch) {
		const [, host, room, key] = tokenMatch;
		const server = resolveAllowedRelay(host, allowLocal);
		if (!server) return null;
		if (base64UrlToBytes(key)?.length !== 32) return null;
		return { server, room, key };
	}

	const shortMatch = trimmed.match(/^(?:seaow-listen:\/\/([A-Za-z0-9.:-]{1,200})\/)?([A-Za-z0-9]{4}[\s-]?[A-Za-z0-9]{5})$/);
	if (shortMatch) {
		const [, host, rawCode] = shortMatch;
		const server = resolveAllowedRelay(host, allowLocal);
		if (!server) return null;
		const canonical = normalizeInviteCode(rawCode);
		if (!canonical) return null;
		return { server, room: '', key: '', code: canonical };
	}

	return null;
}

/**
 * Derives independent 128-bit room ID + 256-bit AES-GCM key from a short code via PBKDF2-SHA256
 * (210,000 iterations), or returns full-entropy room/key parameters untouched.
 */
export async function resolveInviteKeys(invite: Invite): Promise<Invite> {
	if (invite.room && invite.key) return invite;
	if (!invite.code) throw new Error('missing invite keys');
	const enc = new TextEncoder();
	const baseKey = await crypto.subtle.importKey(
		'raw',
		enc.encode(invite.code),
		'PBKDF2',
		false,
		['deriveBits']
	);
	const derived = new Uint8Array(
		await crypto.subtle.deriveBits(
			{
				name: 'PBKDF2',
				hash: 'SHA-256',
				salt: enc.encode(`seaow-music:together:v2:${invite.server}`),
				iterations: PBKDF2_ITERATIONS
			},
			baseKey,
			384 // 128-bit room + 256-bit AES key
		)
	);
	return {
		...invite,
		room: bytesToBase64Url(derived.slice(0, 16)),
		key: bytesToBase64Url(derived.slice(16, 48))
	};
}

export function roomAddress(invite: Invite): string {
	return `${invite.server}/room/${invite.room}`;
}

export async function importKey(key: string): Promise<CryptoKey> {
	const raw = base64UrlToBytes(key);
	if (!raw || raw.length !== 32) throw new Error('bad key');
	return crypto.subtle.importKey('raw', raw as BufferSource, 'AES-GCM', false, ['encrypt', 'decrypt']);
}

function roomAad(room: string): Uint8Array<ArrayBuffer> {
	const encoded = new TextEncoder().encode(`${room}:v2`);
	const copy = new Uint8Array(new ArrayBuffer(encoded.byteLength));
	copy.set(encoded);
	return copy;
}

/** Seals a message using AES-256-GCM with a fresh 96-bit nonce and room-bound AAD. */
export async function seal(key: CryptoKey, room: string, message: Message): Promise<ArrayBuffer> {
	const iv = crypto.getRandomValues(new Uint8Array(12));
	const body = new Uint8Array(
		await crypto.subtle.encrypt(
			{ name: 'AES-GCM', iv, additionalData: roomAad(room) },
			key,
			new TextEncoder().encode(JSON.stringify(message))
		)
	);
	const out = new Uint8Array(iv.length + body.length);
	out.set(iv);
	out.set(body, iv.length);
	return out.buffer;
}

/** Opens and validates a room-bound AES-256-GCM frame, or returns null if invalid/tampered. */
export async function open(key: CryptoKey, room: string, data: ArrayBuffer): Promise<Message | null> {
	if (data.byteLength < 29) return null; // 12-byte IV + 16-byte GCM tag + >=1 byte plaintext
	try {
		const bytes = new Uint8Array(data);
		const plain = await crypto.subtle.decrypt(
			{ name: 'AES-GCM', iv: bytes.slice(0, 12), additionalData: roomAad(room) },
			key,
			bytes.slice(12)
		);
		return sanitize(JSON.parse(new TextDecoder().decode(plain)));
	} catch {
		return null;
	}
}

// Members hold the key, but they are still other people's machines: whatever arrives is checked before it is
// used, and artwork may only come from official HTTPS YouTube Music image hosts without userinfo or custom ports.

const ID = /^[A-Za-z0-9_-]{1,64}$/;
const COVER_HOST = /^(?:[a-z0-9-]+\.)*(?:googleusercontent\.com|ggpht\.com|ytimg\.com)$/i;

const text = (v: unknown, max = 300): v is string => typeof v === 'string' && v.length <= max;
const num = (v: unknown, max: number): v is number => typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= max;

export function coverOk(v: unknown): v is string {
	if (!text(v, 600)) return false;
	try {
		const u = new URL(v);
		if (u.protocol !== 'https:' || u.username || u.password || u.port) return false;
		return COVER_HOST.test(u.hostname);
	} catch {
		return false;
	}
}

export function sanitizeTrack(raw: unknown): Track | null {
	if (typeof raw !== 'object' || raw === null) return null;
	const r = raw as Record<string, unknown>;
	if (typeof r.id !== 'string' || !ID.test(r.id) || !text(r.title) || !text(r.artist) || !text(r.album)) return null;
	const track: Track = { id: r.id, title: r.title, artist: r.artist, album: r.album, duration: num(r.duration, 86_400) ? r.duration : 0, hue: num(r.hue, 360) ? r.hue : 0 };
	if (r.explicit === true) track.explicit = true;
	if (coverOk(r.cover)) track.cover = r.cover;
	if (typeof r.artistId === 'string' && ID.test(r.artistId)) track.artistId = r.artistId;
	if (typeof r.albumId === 'string' && ID.test(r.albumId)) track.albumId = r.albumId;
	if (Array.isArray(r.artists)) {
		track.artists = r.artists
			.slice(0, 12)
			.filter((a): a is { name: string; id?: string } => typeof a === 'object' && a !== null && text((a as { name?: unknown }).name))
			.map((a) => ({ name: a.name, ...(typeof a.id === 'string' && ID.test(a.id) ? { id: a.id } : {}) }));
	}
	return track;
}

/** A message that is well formed, with its fields and sequence number checked; null for anything else. */
export function sanitize(raw: unknown): Message | null {
	if (typeof raw !== 'object' || raw === null) return null;
	const m = raw as Record<string, unknown>;
	if (typeof m.from !== 'string' || !ID.test(m.from)) return null;
	if (typeof m.seq !== 'number' || !Number.isSafeInteger(m.seq) || m.seq < 1) return null;
	const from = m.from;
	const seq = m.seq;
	switch (m.t) {
		case 'hello':
		case 'here':
			return text(m.name, 40) ? { t: m.t, from, seq, name: m.name } : null;
		case 'bye':
		case 'need':
			return { t: m.t, from, seq };
		case 'queue': {
			if (!Array.isArray(m.tracks) || m.tracks.length === 0 || m.tracks.length > QUEUE_LIMIT + QUEUE_BEHIND) return null;
			const tracks = m.tracks.map(sanitizeTrack);
			if (tracks.some((x) => x === null)) return null;
			if (!Number.isInteger(m.index) || (m.index as number) < 0 || (m.index as number) >= tracks.length) return null;
			if (typeof m.playing !== 'boolean' || !num(m.position, 86_400)) return null;
			return { t: 'queue', from, seq, tracks: tracks as Track[], index: m.index as number, playing: m.playing, position: m.position };
		}
		case 'transport':
			return typeof m.playing === 'boolean' && num(m.position, 86_400) ? { t: 'transport', from, seq, playing: m.playing, position: m.position } : null;
		case 'seek':
			return num(m.position, 86_400) ? { t: 'seek', from, seq, position: m.position } : null;
		case 'beat':
			return typeof m.id === 'string' && ID.test(m.id) && typeof m.playing === 'boolean' && num(m.position, 86_400)
				? { t: 'beat', from, seq, id: m.id, playing: m.playing, position: m.position }
				: null;
		default:
			return null;
	}
}

/** The tracks of the queue that are shared: a window around the current one. */
export function queueWindow(queue: Track[], index: number): { tracks: Track[]; index: number } {
	const from = Math.max(0, index - QUEUE_BEHIND);
	return { tracks: queue.slice(from, from + QUEUE_LIMIT), index: index - from };
}
