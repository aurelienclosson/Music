/**
 * Pure queue manipulation and local/session storage persistence helpers for Seaow Music.
 * Maintains the FIFO user-priority queue invariant (`priorityCount` items placed immediately
 * after `index`) across jumps, drag-reorders, removals, shuffle transitions, and restarts.
 */

import type { Track } from '#lib/shared/mock.ts';
import { shuffle, smartShuffle } from './playerShuffle.ts';
import type { RepeatMode, ShuffleMode, VideoQuality } from './playerTypes.ts';

/** The queue survives a refresh of the window (it lives in the window's session storage, on this machine only). */
export const SESSION_KEY = 'seaow:player';
export const VIDEO_QUALITY_KEY = 'seaow:video-quality';
/** At most this many queue entries are kept in it, around the current one, to stay far below the storage limit. */
const SESSION_MAX = 2500;

export interface SavedPlayerPrefs {
	volume: number;
	muted: boolean;
	shuffle: boolean;
	shuffleMode: ShuffleMode;
	repeat: RepeatMode;
	videoQuality: VideoQuality;
}

export interface PersistedPlayerState {
	queue: Track[];
	original: Track[];
	index: number;
	priorityCount: number;
	shuffle: boolean;
	shuffleMode: ShuffleMode;
	repeat: RepeatMode;
	volume: number;
	muted: boolean;
}

export interface QueueState {
	queue: Track[];
	original: Track[];
	index: number;
	priorityCount: number;
	shuffle: boolean;
	shuffleMode: ShuffleMode;
}

export function readSavedPlayerPrefs(isAndroid: boolean): SavedPlayerPrefs {
	let volume = isAndroid ? 100 : 70;
	let muted = false;
	let shuffleOn = false;
	let shuffleMode: ShuffleMode = 'off';
	let repeat: RepeatMode = 'off';
	let videoQuality: VideoQuality = 'auto';
	try {
		if (!isAndroid) {
			const v = localStorage.getItem('seaow:volume');
			if (v !== null) {
				const n = Number(v);
				if (Number.isFinite(n) && n >= 0 && n <= 100) volume = n;
			}
		}
		const q = localStorage.getItem(VIDEO_QUALITY_KEY);
		if (q === 'auto' || q === '1080' || q === '720' || q === '480' || q === '360') videoQuality = q;
		const prefs = JSON.parse(localStorage.getItem('seaow:player:prefs') ?? 'null');
		if (prefs) {
			if (!isAndroid) {
				if (typeof prefs.volume === 'number' && prefs.volume >= 0 && prefs.volume <= 100) volume = prefs.volume;
				if (typeof prefs.muted === 'boolean') muted = prefs.muted;
			}
			if (prefs.shuffleMode === 'off' || prefs.shuffleMode === 'shuffle' || prefs.shuffleMode === 'smart') {
				shuffleMode = prefs.shuffleMode;
				shuffleOn = shuffleMode !== 'off';
			} else if (typeof prefs.shuffle === 'boolean') {
				shuffleOn = prefs.shuffle;
				shuffleMode = shuffleOn ? 'shuffle' : 'off';
			}
			if (prefs.repeat === 'off' || prefs.repeat === 'all' || prefs.repeat === 'one') repeat = prefs.repeat;
		}
	} catch {}
	return { volume, muted, shuffle: shuffleOn, shuffleMode, repeat, videoQuality };
}

export function persistPlayerState(state: PersistedPlayerState): Promise<void> {
	const { queue, index } = state;
	const from = queue.length > SESSION_MAX ? Math.max(0, index - 50) : 0;
	const tracks = queue.slice(from, from + SESSION_MAX);
	const original = state.original.length > 0 ? state.original.slice(0, SESSION_MAX) : [];
	const savedIndex = tracks.length > 0 ? Math.max(0, Math.min(index - from, tracks.length - 1)) : 0;
	const savedPriority = Math.max(0, Math.min(state.priorityCount, Math.max(0, tracks.length - 1 - savedIndex)));
	const payload = {
		tracks,
		original,
		index: savedIndex,
		priorityCount: savedPriority,
		shuffle: state.shuffle,
		shuffleMode: state.shuffleMode,
		repeat: state.repeat,
		volume: state.volume,
		muted: state.muted
	};
	try {
		const serialized = JSON.stringify(payload);
		sessionStorage.setItem(SESSION_KEY, serialized);
		localStorage.setItem(SESSION_KEY, serialized);
		localStorage.setItem('seaow:volume', String(state.volume));
		localStorage.setItem(
			'seaow:player:prefs',
			JSON.stringify({
				volume: state.volume,
				muted: state.muted,
				shuffle: state.shuffle,
				shuffleMode: state.shuffleMode,
				repeat: state.repeat
			})
		);
	} catch {
		// A controlled UI reload must stop if its queue cannot be preserved.
		// Ordinary debounce/unload callers handle this failure explicitly.
		return Promise.reject(new Error('ui_reload_player_storage'));
	}
	return Promise.resolve();
}

export function readRestoredPlayerState(isAndroid: boolean, fallback: PersistedPlayerState): PersistedPlayerState {
	const out: PersistedPlayerState = { ...fallback };
	try {
		let saved = JSON.parse(sessionStorage.getItem(SESSION_KEY) ?? 'null');
		if (!saved) {
			saved = JSON.parse(localStorage.getItem(SESSION_KEY) ?? 'null');
		}
		if (saved && Array.isArray(saved.tracks)) {
			out.queue = saved.tracks;
			out.original = Array.isArray(saved.original) && saved.original.length > 0 ? saved.original : [...saved.tracks];
			out.index = Number.isInteger(saved.index) ? Math.min(Math.max(saved.index, 0), Math.max(saved.tracks.length - 1, 0)) : 0;
			const maxPrio = Math.max(0, out.queue.length - 1 - out.index);
			out.priorityCount = Number.isInteger(saved.priorityCount) ? Math.min(Math.max(saved.priorityCount, 0), maxPrio) : 0;
			if (saved.shuffleMode === 'off' || saved.shuffleMode === 'shuffle' || saved.shuffleMode === 'smart') {
				out.shuffleMode = saved.shuffleMode;
				out.shuffle = saved.shuffleMode !== 'off';
			} else {
				out.shuffle = saved.shuffle === true;
				out.shuffleMode = out.shuffle ? 'shuffle' : 'off';
			}
			out.repeat = saved.repeat === 'all' || saved.repeat === 'one' ? saved.repeat : 'off';
			if (!isAndroid && typeof saved.volume === 'number' && Number.isFinite(saved.volume) && saved.volume >= 0 && saved.volume <= 100) {
				out.volume = saved.volume;
			}
			out.muted = isAndroid ? false : saved.muted === true;
		}
		const hasVolumePref = !isAndroid && localStorage.getItem('seaow:volume') !== null;
		const hasPrefs = localStorage.getItem('seaow:player:prefs') !== null;
		if (hasVolumePref || hasPrefs) {
			const prefs = readSavedPlayerPrefs(isAndroid);
			out.volume = isAndroid ? 100 : prefs.volume;
			if (hasPrefs) {
				out.muted = isAndroid ? false : prefs.muted;
				out.shuffle = prefs.shuffle;
				out.shuffleMode = prefs.shuffleMode;
				out.repeat = prefs.repeat;
			}
		}
	} catch {
		// unreadable: keep defaults
	}
	if (isAndroid) {
		out.volume = 100;
		out.muted = false;
	}
	return out;
}

export function applyJump(
	queue: Track[],
	prevIndex: number,
	prevPriorityCount: number,
	targetIndex: number
): { queue: Track[]; index: number; priorityCount: number } {
	const prevPrio = Math.max(0, Math.min(prevPriorityCount, Math.max(0, queue.length - 1 - prevIndex)));
	const prevPrioEnd = prevIndex + prevPrio;
	if (targetIndex > prevIndex && targetIndex <= prevPrioEnd) {
		return { queue, index: targetIndex, priorityCount: prevPrioEnd - targetIndex };
	}
	if (targetIndex > prevPrioEnd) {
		return { queue, index: targetIndex, priorityCount: 0 };
	}
	if (prevPrio > 0) {
		// Jumping backward while priority tracks are queued: keep them immediately after the new track.
		const prio = queue.slice(prevIndex + 1, prevPrioEnd + 1);
		const withoutPrio = [...queue.slice(0, prevIndex + 1), ...queue.slice(prevPrioEnd + 1)];
		const nextQueue = [...withoutPrio.slice(0, targetIndex + 1), ...prio, ...withoutPrio.slice(targetIndex + 1)];
		return { queue: nextQueue, index: targetIndex, priorityCount: prio.length };
	}
	return { queue, index: targetIndex, priorityCount: prevPriorityCount };
}

export function applyMove(
	queue: Track[],
	oldIndex: number,
	oldPriorityCount: number,
	from: number,
	to: number
): { queue: Track[]; index: number; priorityCount: number } {
	const oldPrio = Math.max(0, Math.min(oldPriorityCount, Math.max(0, queue.length - 1 - oldIndex)));
	const oldPrioEnd = oldIndex + oldPrio;
	const wasPriority = from > oldIndex && from <= oldPrioEnd;
	const next = [...queue];
	const [moved] = next.splice(from, 1);
	next.splice(to, 0, moved!);
	let index = oldIndex;
	if (from === index) index = to;
	else if (from < index && to >= index) index -= 1;
	else if (from > index && to <= index) index += 1;
	let nextPrio = oldPrio;
	if (from === oldIndex) {
		if (to > oldIndex && to <= oldPrioEnd) nextPrio = oldPrioEnd - to;
		else nextPrio = 0;
	} else if (wasPriority) {
		if (to <= oldIndex || to > index + oldPrio) {
			nextPrio = Math.max(0, oldPrio - 1);
		}
	} else if (to > index && to <= index + oldPrio) {
		nextPrio = oldPrio + 1;
	}
	return {
		queue: next,
		index,
		priorityCount: Math.max(0, Math.min(nextPrio, Math.max(0, next.length - 1 - index)))
	};
}

export function applyRemove(
	queue: Track[],
	original: Track[],
	oldIndex: number,
	oldPriorityCount: number,
	removeIndex: number
): { cleared: boolean; reload: boolean; queue: Track[]; original: Track[]; index: number; priorityCount: number } {
	const track = queue[removeIndex];
	const oldPrioEnd = oldIndex + oldPriorityCount;
	const wasPriority = removeIndex > oldIndex && removeIndex <= oldPrioEnd;
	let nextIndex = oldIndex;
	let nextPrio = oldPriorityCount;
	let reload = false;
	if (removeIndex === oldIndex) {
		if (queue.length <= 1) {
			return { cleared: true, reload: false, queue: [], original: [], index: 0, priorityCount: 0 };
		}
		const next = [...queue];
		next.splice(removeIndex, 1);
		if (nextIndex >= next.length) {
			nextIndex = 0;
			nextPrio = 0;
		} else if (nextPrio > 0) {
			nextPrio -= 1;
		}
		reload = true;
		const clampedPrio = Math.max(0, Math.min(nextPrio, Math.max(0, next.length - 1 - nextIndex)));
		const nextOrig = pruneRemovedFromOriginal(original, track, wasPriority);
		return { cleared: false, reload, queue: next, original: nextOrig, index: nextIndex, priorityCount: clampedPrio };
	}
	const next = [...queue];
	next.splice(removeIndex, 1);
	if (removeIndex < nextIndex) {
		nextIndex -= 1;
	} else if (wasPriority) {
		nextPrio = Math.max(0, nextPrio - 1);
	}
	const clampedPrio = Math.max(0, Math.min(nextPrio, Math.max(0, next.length - 1 - nextIndex)));
	const nextOrig = pruneRemovedFromOriginal(original, track, wasPriority);
	return { cleared: false, reload, queue: next, original: nextOrig, index: nextIndex, priorityCount: clampedPrio };
}

function pruneRemovedFromOriginal(original: Track[], track: Track | undefined, wasPriority: boolean): Track[] {
	if (wasPriority || original.length === 0 || !track) return original;
	const origIdx = original.findIndex((t) => t.id === track.id);
	if (origIdx < 0) return original;
	const next = [...original];
	next.splice(origIdx, 1);
	return next;
}

export function applyClearUpcoming(queue: Track[], original: Track[], index: number): { queue: Track[]; original: Track[] } {
	const nextQueue = queue.slice(0, index + 1);
	const remaining = new Map<string, number>();
	for (const track of nextQueue) remaining.set(track.id, (remaining.get(track.id) ?? 0) + 1);
	const nextOriginal = original.filter((track) => {
		const count = remaining.get(track.id) ?? 0;
		if (count === 0) return false;
		remaining.set(track.id, count - 1);
		return true;
	});
	return { queue: nextQueue, original: nextOriginal };
}

export function applyShuffleMode(state: QueueState, mode: ShuffleMode): QueueState {
	const cur = state.queue[state.index];
	const nextState: QueueState = {
		...state,
		shuffleMode: mode,
		shuffle: mode !== 'off'
	};
	if (!cur) return nextState;

	const prioTracks =
		state.priorityCount > 0 ? state.queue.slice(state.index + 1, state.index + 1 + state.priorityCount) : [];
	if (mode === 'off') {
		if (state.original.length > 0) {
			const origIndex = state.original.findIndex((t) => t.id === cur.id);
			const rest =
				origIndex >= 0
					? [...state.original.slice(origIndex + 1), ...state.original.slice(0, origIndex)]
					: [...state.original];
			nextState.queue = [cur, ...prioTracks, ...rest];
			nextState.index = 0;
			nextState.priorityCount = prioTracks.length;
		}
		return nextState;
	}

	let original = state.original;
	if (original.length === 0) {
		original = [
			...state.queue.slice(0, state.index + 1),
			...state.queue.slice(state.index + 1 + prioTracks.length)
		];
	}
	const source = original.length >= state.queue.length - prioTracks.length ? original : state.queue;
	const curIdx = source.findIndex((t) => t.id === cur.id);
	const rest = curIdx >= 0 ? source.filter((_, i) => i !== curIdx) : source.filter((t) => t.id !== cur.id);
	const orderedRest = mode === 'smart' ? smartShuffle(rest, cur) : shuffle(rest);
	nextState.original = original;
	nextState.queue = [cur, ...prioTracks, ...orderedRest];
	nextState.index = 0;
	nextState.priorityCount = prioTracks.length;
	return nextState;
}

export function computeFollowingTracks(
	queue: readonly Track[],
	index: number,
	repeat: RepeatMode,
	count = 2
): Track[] {
	if (queue.length === 0) return [];
	const current = queue[index];
	if (repeat === 'one' && current) return [current];
	const result: Track[] = [];
	for (let i = 1; i <= count; i++) {
		const idx = index + i;
		if (idx < queue.length) {
			result.push(queue[idx]!);
		} else if (repeat === 'all' && queue.length > 1) {
			const wrapped = idx % queue.length;
			if (wrapped !== index && !result.includes(queue[wrapped]!)) {
				result.push(queue[wrapped]!);
			}
		}
	}
	return result;
}

export function computeFollowingIndex(queueLength: number, index: number, repeat: RepeatMode): number | null {
	if (repeat === 'one') return null;
	if (index < queueLength - 1) return index + 1;
	return repeat === 'all' && queueLength > 1 ? 0 : null;
}
