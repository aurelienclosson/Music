/**
 * Optimistic Seaow Connect remote-session state transitions and Tauri stream prefetch throttling
 * extracted from `player.svelte.ts` so the reactive player store stays concise and modular.
 */

import type { Track } from '#lib/shared/mock.ts';
import { computeFollowingIndex } from './playerQueue.ts';
import { shuffleFrom } from './playerShuffle.ts';
import {
	compactTracksWindow,
	type ConnectRemoteBridge,
	type ConnectRemoteSession,
	type EngineSnapshot,
	type ReloadResumeState,
	type RepeatMode,
	type ShuffleMode,
	type VideoQuality
} from './playerTypes.ts';

/** Only throttle repeated IPC requests here: the engine owns actual stream expiry and failed lookups. */
const WARM_REQUEST_THROTTLE_MS = 10_000;
const WARM_REQUEST_LIMIT = 160;

export async function invokePlayerEngine(command: string, args: Record<string, unknown> = {}) {
	const { invoke } = await import('@tauri-apps/api/core');
	return invoke(command, args);
}

export function estimateRemoteElapsed(rs: ConnectRemoteSession, nowMs: number): number {
	if (!rs.playing) return rs.position;
	const deltaSec = Math.max(0, (nowMs - rs.updatedAtMs) / 1000);
	const maxDur = rs.duration > 0 ? rs.duration : (rs.queue[rs.index]?.duration || 0);
	const est = rs.position + deltaSec;
	return maxDur > 0 ? Math.min(maxDur, est) : est;
}

export function dispatchRemotePlay(
	rs: ConnectRemoteSession,
	bridge: ConnectRemoteBridge,
	tracks: Track[],
	from: number
): { session: ConnectRemoteSession; now: number } {
	const packed = compactTracksWindow(tracks, from, 25);
	const now = Date.now();
	bridge.send('play_tracks', { tracks: packed.tracks, index: packed.index });
	return {
		now,
		session: {
			...rs,
			playing: true,
			position: 0,
			duration: packed.tracks[packed.index]?.duration ?? 0,
			updatedAtMs: now,
			queue: packed.tracks.map((tr) => ({ ...tr, cover: tr.cover ?? undefined })),
			index: packed.index,
			priorityCount: 0
		}
	};
}

export function dispatchRemotePlayShuffled(
	rs: ConnectRemoteSession,
	bridge: ConnectRemoteBridge,
	tracks: Track[],
	from?: number
): { session: ConnectRemoteSession; now: number } {
	const shuffledList = shuffleFrom(tracks, from);
	const packed = compactTracksWindow(shuffledList, 0, 25);
	const now = Date.now();
	bridge.send('play_tracks', { tracks: packed.tracks, index: 0, shuffle: true });
	return {
		now,
		session: {
			...rs,
			playing: true,
			position: 0,
			duration: packed.tracks[0]?.duration ?? 0,
			updatedAtMs: now,
			shuffleMode: rs.shuffleMode === 'off' ? 'shuffle' : rs.shuffleMode,
			queue: packed.tracks.map((tr) => ({ ...tr, cover: tr.cover ?? undefined })),
			index: 0,
			priorityCount: 0
		}
	};
}

export function dispatchRemoteJump(
	rs: ConnectRemoteSession,
	bridge: ConnectRemoteBridge,
	index: number
): { session: ConnectRemoteSession; now: number } | null {
	if (!Number.isInteger(index) || index < 0 || index >= rs.queue.length) return null;
	const track = rs.queue[index];
	const now = Date.now();
	bridge.send('queue_jump', { index, trackId: track?.id ?? null });
	return {
		now,
		session: { ...rs, index, playing: true, position: 0, duration: track?.duration ?? 0, updatedAtMs: now }
	};
}

export function dispatchRemoteShuffle(
	rs: ConnectRemoteSession,
	bridge: ConnectRemoteBridge,
	mode: ShuffleMode
): ConnectRemoteSession {
	bridge.send('shuffle', { mode });
	return { ...rs, shuffleMode: mode };
}

export function dispatchRemoteRepeat(
	rs: ConnectRemoteSession,
	bridge: ConnectRemoteBridge,
	repeat: RepeatMode
): ConnectRemoteSession {
	bridge.send('repeat', { repeat });
	return { ...rs, repeat };
}

export function dispatchRemoteToggle(
	rs: ConnectRemoteSession,
	bridge: ConnectRemoteBridge,
	currentElapsed: number
): { session: ConnectRemoteSession; now: number; nextPlaying: boolean } {
	const nextPlaying = !rs.playing;
	const now = Date.now();
	bridge.send(nextPlaying ? 'play' : 'pause', {});
	return { now, nextPlaying, session: { ...rs, playing: nextPlaying, position: currentElapsed, updatedAtMs: now } };
}

export function dispatchRemoteResume(
	rs: ConnectRemoteSession,
	bridge: ConnectRemoteBridge,
	currentElapsed: number
): { session: ConnectRemoteSession; now: number } {
	const now = Date.now();
	bridge.send('play', {});
	return { now, session: { ...rs, playing: true, position: currentElapsed, updatedAtMs: now } };
}

export function dispatchRemoteSeek(
	rs: ConnectRemoteSession,
	bridge: ConnectRemoteBridge,
	seconds: number
): { session: ConnectRemoteSession; now: number } {
	const now = Date.now();
	bridge.send('seek', { seconds });
	return { now, session: { ...rs, position: seconds, updatedAtMs: now } };
}

export function pickShuffledStartIndex(tracks: readonly Track[], from: number | undefined, currentId: string | undefined, randomIntFn: (max: number) => number): number {
	if (from !== undefined && from >= 0 && from < tracks.length) return from;
	if (tracks.length > 1 && currentId) {
		const candidates = tracks.map((_, i) => i).filter((i) => tracks[i]?.id !== currentId);
		return candidates.length > 0 ? candidates[randomIntFn(candidates.length)]! : randomIntFn(tracks.length);
	}
	return randomIntFn(tracks.length);
}

export function insertPlayNext(
	queue: Track[],
	original: Track[],
	index: number,
	priorityCount: number,
	tracks: Track[]
): { queue: Track[]; original: Track[]; priorityCount: number } {
	const nextOriginal = original.length === 0 ? [...queue] : original;
	const insertAt = index + 1;
	const nextQueue = [...queue.slice(0, insertAt), ...tracks, ...queue.slice(insertAt)];
	const nextPriority = Math.min(priorityCount + tracks.length, Math.max(0, nextQueue.length - 1 - index));
	return { queue: nextQueue, original: nextOriginal, priorityCount: nextPriority };
}

export function insertEnqueue(
	queue: Track[],
	original: Track[],
	index: number,
	priorityCount: number,
	tracks: Track[]
): { queue: Track[]; original: Track[]; priorityCount: number } {
	const nextOriginal = original.length === 0 ? [...queue] : original;
	const clampedPrio = Math.max(0, Math.min(priorityCount, Math.max(0, queue.length - 1 - index)));
	const insertAt = Math.min(queue.length, index + 1 + clampedPrio);
	const nextQueue = [...queue.slice(0, insertAt), ...tracks, ...queue.slice(insertAt)];
	const nextPriority = Math.min(clampedPrio + tracks.length, Math.max(0, nextQueue.length - 1 - index));
	return { queue: nextQueue, original: nextOriginal, priorityCount: nextPriority };
}

export function isMatchingReloadResume(
	resume: ReloadResumeState | null,
	currentId: string | undefined,
	queueVersion: number,
	loadVersion: number,
	accountEpoch: number
): resume is ReloadResumeState {
	return (
		resume !== null &&
		resume.id === currentId &&
		resume.queueVersion === queueVersion &&
		resume.loadVersion === loadVersion &&
		resume.accountEpoch === accountEpoch
	);
}

export interface ParsedSnapshotRestore {
	idle: boolean;
	playing: boolean;
	elapsed: number;
	duration: number;
	reloadResume: ReloadResumeState | null;
	videoQuality?: VideoQuality;
	videoShown: boolean;
	videoUrl: string | null;
}

export function parseSnapshotRestore(
	s: EngineSnapshot,
	trackId: string,
	isAndroidPlatform: boolean,
	hasWebTrack: boolean,
	versions: { queueVersion: number; loadVersion: number; accountEpoch: number }
): ParsedSnapshotRestore {
	const needsReload = isAndroidPlatform && !hasWebTrack;
	const elapsed = Number.isFinite(s.position) ? Math.max(0, s.position) : 0;
	const duration = Number.isFinite(s.duration) ? Math.max(0, s.duration) : 0;
	const videoActive = Boolean(s.video && s.videoUrl);
	return {
		idle: needsReload,
		playing: !needsReload && !s.paused,
		elapsed,
		duration,
		reloadResume: needsReload
			? { id: trackId, position: elapsed, ...versions, video: Boolean(s.video) }
			: null,
		videoQuality: s.videoQuality,
		videoShown: videoActive,
		videoUrl: videoActive ? (s.videoUrl ?? null) : null
	};
}

export function buildLocalPlayerSnapshot(state: {
	queue: Track[];
	index: number;
	current: Track | undefined;
	playing: boolean;
	elapsed: number;
	length: number;
	shuffleMode: ShuffleMode;
	repeat: RepeatMode;
	priorityCount: number;
}) {
	const compact = compactTracksWindow(state.queue, state.index, 25);
	const clampedPrio = Math.max(0, Math.min(state.priorityCount, Math.max(0, compact.tracks.length - 1 - compact.index)));
	return {
		current: state.current,
		playing: state.playing,
		position: state.elapsed,
		duration: state.length,
		shuffleMode: state.shuffleMode,
		repeat: state.repeat,
		queue: compact.tracks,
		queueIndex: compact.index,
		priorityCount: clampedPrio
	};
}

export function resolveCrossfadeTarget(opts: {
	enabled: boolean;
	rawSeconds: number;
	crossing: boolean;
	idle: boolean;
	playing: boolean;
	loading: boolean;
	video: boolean;
	videoShown: boolean;
	position: number;
	duration: number;
	queue: Track[];
	index: number;
	repeat: RepeatMode;
}): { nextIndex: number; nextTrack: Track; seconds: number } | null {
	if (!Number.isFinite(opts.position) || !Number.isFinite(opts.duration) || opts.duration <= 0) return null;
	const seconds = Number.isFinite(opts.rawSeconds) ? Math.min(12, Math.max(1, opts.rawSeconds)) : 5;
	if (!opts.enabled || opts.crossing || opts.idle || !opts.playing || opts.loading || opts.video || opts.videoShown) return null;
	if (opts.duration < seconds * 2 + 2 || opts.duration - opts.position > seconds) return null;
	const nextIndex = computeFollowingIndex(opts.queue.length, opts.index, opts.repeat);
	const nextTrack = nextIndex === null ? undefined : opts.queue[nextIndex];
	return nextIndex === null || !nextTrack ? null : { nextIndex, nextTrack, seconds };
}

export function shouldBumpRemoteEpoch(
	prev: ConnectRemoteSession | null,
	next: ConnectRemoteSession,
	prevPos: number
): boolean {
	const prevTrackId = prev?.queue[prev.index]?.id;
	const nextTrackId = next.queue[next.index]?.id;
	return prevTrackId !== nextTrackId || Math.abs(prevPos - next.position) > 1.5 || prev?.playing !== next.playing;
}

export class StreamPrefetchThrottler {
	readonly warmed = new Map<string, number>();
	private warmScope = '';

	prefetch(tracks: Track[], scope: string): void {
		const now = Date.now();
		if (scope !== this.warmScope) {
			this.warmed.clear();
			this.warmScope = scope;
		}
		for (const [id, at] of this.warmed) {
			if (now - at >= WARM_REQUEST_THROTTLE_MS) this.warmed.delete(id);
		}
		const ids = [...new Set(tracks.map((tr) => tr.id))].filter((id) => id && !this.warmed.has(id)).slice(0, 6);
		if (ids.length === 0) return;
		for (const id of ids) this.warmed.set(id, now);
		while (this.warmed.size > WARM_REQUEST_LIMIT) {
			this.warmed.delete(this.warmed.keys().next().value!);
		}
		invokePlayerEngine('player_prefetch', { ids }).catch(() => {
			if (scope !== this.warmScope) return;
			for (const id of ids) {
				if (this.warmed.get(id) === now) this.warmed.delete(id);
			}
		});
	}
}
