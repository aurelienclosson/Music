/**
 * Cryptographically-backed Fisher-Yates shuffle and artist-spread smart shuffle
 * algorithms for Seaow Music queue ordering.
 */

import type { Track } from '#lib/shared/mock.ts';

let lastShuffledKeys: unknown[] = [];

function itemKey(item: unknown): unknown {
	return item !== null && typeof item === 'object' && 'id' in item ? (item as { id: unknown }).id : item;
}

export function randomInt(max: number): number {
	if (max <= 1) return 0;
	if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
		const buf = new Uint32Array(1);
		crypto.getRandomValues(buf);
		return Math.floor((buf[0]! / 0x100000000) * max);
	}
	return Math.floor(Math.random() * max);
}

function rawShuffle<T>(items: readonly T[]): T[] {
	const a = [...items];
	const n = a.length;
	if (n <= 1) return a;

	if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
		const buf = new Uint32Array(n);
		// Web Crypto accepts at most 65,536 bytes in one request (16,384 uint32 values).
		for (let offset = 0; offset < n; offset += 16_384) {
			crypto.getRandomValues(buf.subarray(offset, Math.min(offset + 16_384, n)));
		}
		for (let i = n - 1; i > 0; i--) {
			const j = Math.floor((buf[i]! / 0x100000000) * (i + 1));
			const temp = a[i]!;
			a[i] = a[j]!;
			a[j] = temp;
		}
	} else {
		for (let i = n - 1; i > 0; i--) {
			const j = Math.floor(Math.random() * (i + 1));
			const temp = a[i]!;
			a[i] = a[j]!;
			a[j] = temp;
		}
	}
	return a;
}

/**
 * Unbiased Fisher-Yates shuffle across the entire array using crypto.getRandomValues
 * when available, guaranteed to produce a different order and leading track than the previous shuffle.
 */
export function shuffle<T>(items: readonly T[]): T[] {
	if (items.length <= 1) return [...items];
	let next = rawShuffle(items);
	const prev = lastShuffledKeys;
	if (prev.length > 0) {
		for (let attempt = 0; attempt < 6; attempt++) {
			const sameFirst = itemKey(next[0]) === prev[0];
			const checkLen = Math.min(5, next.length, prev.length);
			let samePrefix = checkLen > 0;
			for (let k = 0; k < checkLen; k++) {
				if (itemKey(next[k]) !== prev[k]) {
					samePrefix = false;
					break;
				}
			}
			if (!sameFirst && !samePrefix) break;
			next = rawShuffle(items);
		}
		if (itemKey(next[0]) === prev[0] && next.length > 1) {
			const swapIdx = next.findIndex((x) => itemKey(x) !== prev[0]);
			if (swapIdx > 0) {
				const tmp = next[0]!;
				next[0] = next[swapIdx]!;
				next[swapIdx] = tmp;
			}
		}
	}
	lastShuffledKeys = next.map(itemKey);
	return next;
}

export const shuffled = shuffle;

export function shuffleFrom(tracks: Track[], from?: number): Track[] {
	if (tracks.length <= 1) return [...tracks];
	const startIdx = from !== undefined && from >= 0 && from < tracks.length ? from : randomInt(tracks.length);
	const first = tracks[startIdx];
	if (!first) return shuffle(tracks);
	const rest = tracks.filter((_, i) => i !== startIdx);
	return [first, ...shuffle(rest)];
}

/**
 * Artist-spread smart shuffle: shuffles uniformly, then avoids consecutive tracks from the same
 * primary artist whenever another artist bucket is available, delivering fresher pacing.
 */
export function smartShuffle(tracks: readonly Track[], seedCurrent?: Track): Track[] {
	if (tracks.length <= 1) return [...tracks];
	const base = shuffle(tracks);
	const buckets = new Map<string, Track[]>();
	for (const tr of base) {
		const key = tr.artist?.split(',')[0]?.trim().toLowerCase() || tr.id;
		const arr = buckets.get(key);
		if (arr) arr.push(tr);
		else buckets.set(key, [tr]);
	}
	if (buckets.size <= 1) return base;
	const result: Track[] = [];
	let lastKey = seedCurrent ? seedCurrent.artist?.split(',')[0]?.trim().toLowerCase() || '' : '';
	while (result.length < base.length) {
		let bestKey = '';
		let bestCount = -1;
		for (const [key, list] of buckets) {
			if (list.length === 0) continue;
			if (key === lastKey && buckets.size > 1) continue;
			if (list.length > bestCount) {
				bestCount = list.length;
				bestKey = key;
			}
		}
		if (!bestKey) {
			for (const [key, list] of buckets) {
				if (list.length > 0) {
					bestKey = key;
					break;
				}
			}
		}
		if (!bestKey) break;
		const list = buckets.get(bestKey)!;
		result.push(list.shift()!);
		if (list.length === 0) buckets.delete(bestKey);
		lastKey = bestKey;
	}
	return result;
}

export function smartShuffleFrom(tracks: Track[], from?: number): Track[] {
	if (tracks.length <= 1) return [...tracks];
	const startIdx = from !== undefined && from >= 0 && from < tracks.length ? from : randomInt(tracks.length);
	const first = tracks[startIdx];
	if (!first) return smartShuffle(tracks);
	const rest = tracks.filter((_, i) => i !== startIdx);
	return [first, ...smartShuffle(rest, first)];
}
