/**
 * Shared Seaow Music player types, engine/video IPC event shapes, and compact
 * Seaow Connect queue window serializers.
 */

import type { Track } from '#lib/shared/mock.ts';

export type RepeatMode = 'off' | 'all' | 'one';
export type ShuffleMode = 'off' | 'shuffle' | 'smart';
export type VideoQuality = 'auto' | '1080' | '720' | '480' | '360';

export interface ConnectRemoteSession {
	deviceId: string;
	deviceName: string;
	platform: 'android' | 'windows' | 'linux' | 'macos' | 'web';
	outputName: string;
	playing: boolean;
	position: number;
	duration: number;
	updatedAtMs: number;
	shuffleMode: ShuffleMode;
	repeat: RepeatMode;
	queue: Track[];
	index: number;
	priorityCount: number;
}

export interface ConnectRemoteBridge {
	send: (command: string, payload?: Record<string, unknown>) => boolean;
}

/** What the Rust audio engine reports (player.rs, event `seaow://playback`). */
export type EngineEvent =
	| { type: 'loading' | 'loaded' | 'ended' | 'halted'; id?: string | null }
	| { type: 'position'; id?: string | null; position: number; duration: number }
	| { type: 'paused'; id?: string | null; paused: boolean }
	| { type: 'buffering'; id?: string | null; buffering: boolean }
	| { type: 'error'; id?: string | null; message: string };

/** What the video side reports (video.rs and player.rs, event `seaow://video`). */
export type VideoEvent =
	| { type: 'showing'; on: boolean; reason?: 'none' | 'failed'; videoUrl?: string | null }
	| { type: 'floating'; on: boolean }
	| { type: 'fullscreen'; on: boolean };

/** What the engine reports when asked (player_snapshot). */
export interface EngineSnapshot {
	active: boolean;
	id: string | null;
	title?: string | null;
	position: number;
	duration: number;
	paused: boolean;
	video?: boolean;
	videoUrl?: string | null;
	videoQuality?: VideoQuality;
	volume?: number;
	muted?: boolean;
}

/** One-shot native playback snapshot preserved across an Android document reload. */
export interface ReloadResumeState {
	id: string;
	position: number;
	queueVersion: number;
	loadVersion: number;
	accountEpoch: number;
	video: boolean;
}

export function compactTrackForConnect(track: Track) {
	return {
		id: track.id,
		title: track.title,
		artist: track.artist,
		album: track.album ?? '',
		cover: track.cover ?? null,
		duration: Number.isFinite(track.duration) ? Math.max(0, Math.round(track.duration)) : 0,
		hue: Number.isFinite(track.hue) ? Math.max(0, Math.min(360, Math.round(track.hue))) : 0
	};
}

export function compactTracksWindow(
	tracks: readonly Track[],
	from = 0,
	maxItems = 25
): { tracks: ReturnType<typeof compactTrackForConnect>[]; index: number } {
	if (tracks.length === 0) return { tracks: [], index: 0 };
	const safeFrom = Number.isInteger(from) ? Math.max(0, Math.min(from, tracks.length - 1)) : 0;
	if (tracks.length <= maxItems) {
		return { tracks: tracks.map(compactTrackForConnect), index: safeFrom };
	}
	const before = Math.min(4, safeFrom);
	const start = Math.max(0, Math.min(safeFrom - before, tracks.length - maxItems));
	const slice = tracks.slice(start, start + maxItems);
	return { tracks: slice.map(compactTrackForConnect), index: safeFrom - start };
}
