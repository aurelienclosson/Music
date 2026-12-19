/**
 * Seaow Connect protocol contracts, pairing code parsing, remote playback payload normalization,
 * and incoming remote-command execution for multi-device playback handoff.
 */

import type { Track } from '#lib/shared/mock.ts';
import type { ConnectRemoteSession, RepeatMode, ShuffleMode } from '#lib/shared/player.svelte.ts';

export const SEAOW_API_ORIGIN = 'https://api.seaow.com';

export type ConnectCommand =
	| 'play'
	| 'pause'
	| 'toggle'
	| 'next'
	| 'prev'
	| 'seek'
	| 'volume'
	| 'transfer'
	| 'play_tracks'
	| 'play_next'
	| 'enqueue'
	| 'queue_jump'
	| 'queue_remove'
	| 'queue_clear'
	| 'shuffle'
	| 'repeat'
	| 'activate';

export type ConnectPlatform = 'android' | 'windows' | 'linux' | 'macos' | 'web';

export interface AudioOutputDevice {
	id: string;
	name: string;
	kind: 'bluetooth' | 'wired' | 'speaker';
	active: boolean;
}

export interface LinkedDeviceTrack {
	id: string;
	title: string;
	artist: string;
	album?: string;
	cover?: string | null;
	duration?: number;
	hue?: number;
}

export interface LinkedDevicePlayback {
	trackId?: string | null;
	title?: string;
	artist?: string;
	album?: string;
	cover?: string | null;
	hue?: number;
	playing?: boolean;
	position?: number;
	duration?: number;
	volume?: number;
	shuffleMode?: ShuffleMode;
	repeat?: RepeatMode;
	outputName?: string;
	queue?: LinkedDeviceTrack[];
	queueIndex?: number;
	priorityCount?: number;
	updatedAt?: number;
}

export interface LinkedDevice {
	deviceId: string;
	deviceName: string;
	platform: ConnectPlatform;
	online: boolean;
	createdAt?: number;
	lastSeenAt?: number;
	playback?: LinkedDevicePlayback | null;
}

export interface StoredConnectCreds {
	groupId: string;
	deviceId: string;
	deviceName: string;
	deviceToken: string;
}

/**
 * Extracts a normalized 6-character Seaow Connect pairing code from either a raw code
 * (`A7B 9K2`, `a7b9k2`) or a QR deep-link URI (`seaow://connect/pair?code=A7B9K2`).
 */
export function extractPairCode(raw: string): string {
	if (typeof raw !== 'string') return '';
	const trimmed = raw.trim();
	if (!trimmed) return '';
	const queryMatch = trimmed.match(/[?&]code=([A-Za-z0-9\s-]{6,12})/i);
	const candidate = queryMatch ? queryMatch[1] : trimmed;
	const clean = candidate.toUpperCase().replace(/[^A-Z0-9]/g, '');
	return clean.length === 6 ? clean : '';
}

export function formatPairCode(code: string): string {
	const clean = code.toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, 6);
	return clean.length > 3 ? `${clean.slice(0, 3)} ${clean.slice(3)}` : clean;
}

export function generateLocalDeviceId(): string {
	if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
		return `dev_${crypto.randomUUID().replace(/-/g, '').slice(0, 16)}`;
	}
	return `dev_${Date.now().toString(36)}_${Math.floor(Math.random() * 1e6).toString(36)}`;
}

export const GENERIC_DEVICE_NAMES = new Set([
	'PC Windows',
	'PC Linux',
	'Mac',
	'Android',
	'Seaow Web',
	'Desktop',
	'Haut-parleur',
	'Speaker',
	'Cet appareil',
	'This device'
]);

export function sanitizeDeviceName(raw: unknown): string {
	if (typeof raw !== 'string') return '';
	return raw.replace(/[\u0000-\u001f\u007f]/g, '').trim().slice(0, 64);
}

export function isGenericDeviceName(name: string | null | undefined): boolean {
	const clean = sanitizeDeviceName(name);
	return !clean || GENERIC_DEVICE_NAMES.has(clean);
}

export function detectPlatform(android: boolean): ConnectPlatform {
	if (android) return 'android';
	if (typeof navigator === 'undefined') return 'web';
	const ua = navigator.userAgent.toLowerCase();
	if (ua.includes('windows')) return 'windows';
	if (ua.includes('mac os') || ua.includes('macintosh')) return 'macos';
	if (ua.includes('linux')) return 'linux';
	return 'web';
}

export function hashHue(seed: string): number {
	let h = 0;
	for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) % 360;
	return Math.abs(h);
}

export function parseIncomingTrack(raw: unknown): Track | null {
	if (!raw || typeof raw !== 'object') return null;
	const rec = raw as Record<string, unknown>;
	const id = typeof rec.id === 'string' ? rec.id.trim().slice(0, 64) : '';
	if (!id) return null;
	return {
		id,
		title: typeof rec.title === 'string' && rec.title.trim() ? rec.title.trim().slice(0, 140) : id,
		artist: typeof rec.artist === 'string' ? rec.artist.trim().slice(0, 140) : '',
		album: typeof rec.album === 'string' ? rec.album.trim().slice(0, 140) : '',
		duration: typeof rec.duration === 'number' && Number.isFinite(rec.duration) ? Math.max(0, rec.duration) : 0,
		hue: typeof rec.hue === 'number' && Number.isFinite(rec.hue) ? rec.hue : hashHue(id),
		cover: typeof rec.cover === 'string' && rec.cover.startsWith('https://') ? rec.cover : undefined
	};
}

export function parseIncomingTracks(rawList: unknown): Track[] {
	if (!Array.isArray(rawList)) return [];
	const out: Track[] = [];
	for (const item of rawList) {
		const tr = parseIncomingTrack(item);
		if (tr) out.push(tr);
	}
	return out;
}

export function parseShuffleMode(value: unknown): ShuffleMode {
	return value === 'shuffle' || value === 'smart' ? value : 'off';
}

export function parseRepeatMode(value: unknown): RepeatMode {
	return value === 'all' || value === 'one' ? value : 'off';
}

export function buildRemoteSession(active: LinkedDevice, serverClockOffsetMs: number): ConnectRemoteSession | null {
	const pb = active.playback;
	const pbTrackId = pb?.trackId;
	if (!pb || !pbTrackId) return null;

	let queue: Track[] = parseIncomingTracks(pb.queue);
	let index = typeof pb.queueIndex === 'number' && Number.isInteger(pb.queueIndex) ? pb.queueIndex : 0;
	if (queue.length === 0 || !queue[index] || queue[index].id !== pbTrackId) {
		const foundIdx = queue.findIndex((tr) => tr.id === pbTrackId);
		if (foundIdx >= 0) {
			index = foundIdx;
		} else {
			const fallbackTrack: Track = {
				id: pbTrackId,
				title: pb.title || pbTrackId,
				artist: pb.artist || '',
				album: pb.album || '',
				duration: typeof pb.duration === 'number' && Number.isFinite(pb.duration) ? Math.max(0, pb.duration) : 0,
				hue: typeof pb.hue === 'number' && Number.isFinite(pb.hue) ? pb.hue : hashHue(pbTrackId),
				cover: pb.cover ?? undefined
			};
			queue = [fallbackTrack, ...queue.filter((tr) => tr.id !== pbTrackId)];
			index = 0;
		}
	}

	const serverUpdatedAt =
		typeof pb.updatedAt === 'number' && Number.isFinite(pb.updatedAt) ? pb.updatedAt : Date.now() + serverClockOffsetMs;
	const updatedAtMs = serverUpdatedAt - serverClockOffsetMs;

	return {
		deviceId: active.deviceId,
		deviceName: active.deviceName,
		platform: active.platform,
		outputName: pb.outputName || active.deviceName,
		playing: Boolean(pb.playing),
		position: typeof pb.position === 'number' && Number.isFinite(pb.position) ? Math.max(0, pb.position) : 0,
		duration:
			typeof pb.duration === 'number' && Number.isFinite(pb.duration) ? Math.max(0, pb.duration) : (queue[index]?.duration ?? 0),
		updatedAtMs,
		shuffleMode: parseShuffleMode(pb.shuffleMode),
		repeat: parseRepeatMode(pb.repeat),
		queue,
		index,
		priorityCount:
			typeof pb.priorityCount === 'number' && Number.isInteger(pb.priorityCount)
				? Math.max(0, Math.min(pb.priorityCount, Math.max(0, queue.length - 1 - index)))
				: 0
	};
}

export interface ConnectPlayerAdapter {
	readonly queue: readonly Track[];
	readonly localCurrent: Track | undefined;
	readonly localIsPlaying: boolean;
	setConnectSession(session: ConnectRemoteSession | null, bridge: null): void;
	resumePlayback(): void;
	pauseLocalOnly(): void;
	toggle(): void;
	next(): void;
	prev(): void;
	seek(seconds: number): void;
	setShuffleMode(mode: ShuffleMode): void;
	setRepeatMode(mode: RepeatMode): void;
	play(tracks: Track[], from?: number): void;
	playShuffled(tracks: Track[], from?: number): void;
	playNext(tracks: Track[]): void;
	enqueue(tracks: Track[]): void;
	jump(index: number): void;
	remove(index: number): void;
	clearUpcoming(): void;
	applyRemoteQueue(tracks: Track[], index: number, playing: boolean, position: number): void;
	localSnapshot(): { current: Track | undefined; playing: boolean };
}

export interface ConnectCommandHost {
	readonly isAndroid: boolean;
	readonly player: ConnectPlayerAdapter;
	markLocalActive(): void;
	publishPlaybackState(opts: { claimActive?: boolean }): void;
	setOutputVolume(percent: number): void;
}

/**
 * Applies an incoming Seaow Connect remote command received over the group WebSocket.
 */
export function applyConnectCommand(host: ConnectCommandHost, command: string, payload: Record<string, unknown>): void {
	const { player } = host;
	switch (command) {
		case 'play':
			player.setConnectSession(null, null);
			player.resumePlayback();
			host.markLocalActive();
			host.publishPlaybackState({ claimActive: true });
			return;
		case 'pause':
			if (payload.reason === 'superseded') {
				player.pauseLocalOnly();
				return;
			}
			if (player.localIsPlaying) player.pauseLocalOnly();
			host.publishPlaybackState({ claimActive: false });
			return;
		case 'toggle': {
			player.setConnectSession(null, null);
			const willPlay = !player.localIsPlaying;
			player.toggle();
			if (willPlay) host.markLocalActive();
			host.publishPlaybackState({ claimActive: willPlay });
			return;
		}
		case 'next':
			player.setConnectSession(null, null);
			player.next();
			host.publishPlaybackState({ claimActive: player.localIsPlaying });
			return;
		case 'prev':
			player.setConnectSession(null, null);
			player.prev();
			host.publishPlaybackState({ claimActive: player.localIsPlaying });
			return;
		case 'seek':
			if (typeof payload.seconds === 'number') {
				player.setConnectSession(null, null);
				player.seek(payload.seconds);
				host.publishPlaybackState({ claimActive: player.localIsPlaying });
			}
			return;
		case 'shuffle':
			if (payload.mode === 'off' || payload.mode === 'shuffle' || payload.mode === 'smart') {
				player.setConnectSession(null, null);
				player.setShuffleMode(payload.mode);
				host.publishPlaybackState({ claimActive: player.localIsPlaying });
			}
			return;
		case 'repeat':
			if (payload.repeat === 'off' || payload.repeat === 'all' || payload.repeat === 'one') {
				player.setConnectSession(null, null);
				player.setRepeatMode(payload.repeat);
				host.publishPlaybackState({ claimActive: player.localIsPlaying });
			}
			return;
		case 'play_tracks': {
			const tracks = parseIncomingTracks(payload.tracks);
			if (tracks.length === 0) return;
			const idx =
				typeof payload.index === 'number' && Number.isInteger(payload.index)
					? Math.max(0, Math.min(payload.index, tracks.length - 1))
					: 0;
			player.setConnectSession(null, null);
			if (payload.shuffle) player.playShuffled(tracks, idx);
			else player.play(tracks, idx);
			host.markLocalActive();
			host.publishPlaybackState({ claimActive: true });
			return;
		}
		case 'play_next': {
			const tracks = parseIncomingTracks(payload.tracks);
			if (tracks.length === 0) return;
			player.setConnectSession(null, null);
			player.playNext(tracks);
			host.publishPlaybackState({ claimActive: player.localIsPlaying });
			return;
		}
		case 'enqueue': {
			const tracks = parseIncomingTracks(payload.tracks);
			if (tracks.length === 0) return;
			player.setConnectSession(null, null);
			player.enqueue(tracks);
			host.publishPlaybackState({ claimActive: player.localIsPlaying });
			return;
		}
		case 'queue_jump': {
			player.setConnectSession(null, null);
			const snap = player.localSnapshot();
			const trackId = typeof payload.trackId === 'string' ? payload.trackId : '';
			let targetIdx = trackId ? player.queue.findIndex((tr) => tr.id === trackId) : -1;
			if (targetIdx < 0 && typeof payload.index === 'number' && Number.isInteger(payload.index)) {
				targetIdx = payload.index;
			}
			if (targetIdx >= 0 && targetIdx < player.queue.length) {
				player.jump(targetIdx);
				host.markLocalActive();
				host.publishPlaybackState({ claimActive: true });
			} else if (snap.current) {
				host.publishPlaybackState({ claimActive: snap.playing });
			}
			return;
		}
		case 'queue_remove': {
			player.setConnectSession(null, null);
			const trackId = typeof payload.trackId === 'string' ? payload.trackId : '';
			let targetIdx = trackId ? player.queue.findIndex((tr) => tr.id === trackId) : -1;
			if (targetIdx < 0 && typeof payload.index === 'number' && Number.isInteger(payload.index)) {
				targetIdx = payload.index;
			}
			if (targetIdx >= 0 && targetIdx < player.queue.length) {
				player.remove(targetIdx);
				host.publishPlaybackState({ claimActive: player.localIsPlaying });
			}
			return;
		}
		case 'queue_clear':
			player.setConnectSession(null, null);
			player.clearUpcoming();
			host.publishPlaybackState({ claimActive: player.localIsPlaying });
			return;
		case 'activate':
			if (player.localCurrent) {
				player.setConnectSession(null, null);
				player.resumePlayback();
				host.markLocalActive();
				host.publishPlaybackState({ claimActive: true });
			}
			return;
		case 'transfer': {
			let tracks = parseIncomingTracks(payload.tracks);
			let idx = typeof payload.index === 'number' && Number.isInteger(payload.index) ? payload.index : 0;
			if (tracks.length === 0) {
				const single = parseIncomingTrack(payload.track);
				if (single) {
					tracks = [single];
					idx = 0;
				}
			}
			if (tracks.length === 0) return;
			idx = Math.max(0, Math.min(idx, tracks.length - 1));
			const pos = typeof payload.position === 'number' && Number.isFinite(payload.position) ? Math.max(0, payload.position) : 0;
			const playing = payload.playing !== false;
			player.setConnectSession(null, null);
			player.applyRemoteQueue(tracks, idx, playing, pos);
			if (payload.repeat === 'off' || payload.repeat === 'all' || payload.repeat === 'one') {
				player.setRepeatMode(payload.repeat);
			}
			host.markLocalActive();
			host.publishPlaybackState({ claimActive: true });
			return;
		}
		case 'volume':
			if (!host.isAndroid && typeof payload.volume === 'number') {
				host.setOutputVolume(payload.volume);
			}
			return;
	}
}
