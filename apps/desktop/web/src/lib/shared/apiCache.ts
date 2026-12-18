/**
 * In-memory locale-scoped SWR / LRU cache and serialized background route-warming queue.
 * Prevents duplicate in-flight fetches, enforces cache-epoch invalidation across account switches,
 * and respects data-saver / 2G connection hints before speculative warming.
 */

import { i18n } from '#lib/shared/i18n.svelte.ts';
import { raceAbort } from './apiTypes.ts';

interface CacheEntry<T = unknown> {
	data?: T;
	timestamp: number;
	inFlight?: Promise<T>;
}

const LRU_CAPACITY = 160;
const STALE_TIME = 45 * 1000; // 45s fresh window before revalidation is queued
const MAX_AGE = 15 * 60 * 1000; // 15 minutes max retention

const cache = new Map<string, CacheEntry<unknown>>();
const subscribers = new Map<string, Set<(data: unknown) => void>>();
let cacheEpoch = 0;
const keyVersions = new Map<string, number>();

// Warm a small set of likely destinations after the first screen can paint. One background
// request at a time leaves foreground navigation/playback free to use the connection; its
// request joins the same SWR in-flight promise instead of downloading the page twice.
const WARM_BUDGET = 8;
type WarmPage = { key: string; fetch: () => Promise<unknown>; epoch: number; locale: string };
let warmQueue: WarmPage[] = [];
let warmSeen = new Set<string>();
let warmLocale = '';
let warmTimer: ReturnType<typeof setTimeout> | undefined;
let warmRunning = false;

export function getCacheEpoch(): number {
	return cacheEpoch;
}

export function queueWarmPages(pages: { key: string; fetch: () => Promise<unknown> }[], epoch: number, locale: string): void {
	if (epoch !== cacheEpoch || locale !== i18n.locale) return;
	if (typeof navigator !== 'undefined') {
		const connection = (navigator as Navigator & { connection?: { saveData?: boolean; effectiveType?: string } }).connection;
		if (connection?.saveData || /(^|-)2g$/.test(connection?.effectiveType ?? '')) return;
	}
	if (warmLocale !== locale) {
		warmQueue = [];
		warmSeen.clear();
		warmLocale = locale;
	}
	for (const page of pages) {
		if (warmSeen.size >= WARM_BUDGET) break;
		if (warmSeen.has(page.key) || getCached(page.key) !== undefined) continue;
		warmSeen.add(page.key);
		warmQueue.push({ ...page, epoch, locale });
	}
	scheduleWarmPages();
}

function scheduleWarmPages(): void {
	if (warmTimer !== undefined || warmRunning || warmQueue.length === 0) return;
	warmTimer = setTimeout(() => {
		warmTimer = undefined;
		void runWarmPage();
	}, 160);
}

async function runWarmPage(): Promise<void> {
	const page = warmQueue.shift();
	if (!page) return;
	if (page.epoch !== cacheEpoch || page.locale !== i18n.locale || getCached(page.key) !== undefined) {
		scheduleWarmPages();
		return;
	}
	warmRunning = true;
	try {
		await page.fetch();
	} catch {
		// Speculation must never produce a visible error or block an explicit retry.
	} finally {
		warmRunning = false;
		scheduleWarmPages();
	}
}

export function resetWarmPages(): void {
	if (warmTimer !== undefined) clearTimeout(warmTimer);
	warmTimer = undefined;
	warmQueue = [];
	warmSeen.clear();
	warmLocale = '';
}

function getKeyVersion(sk: string): string {
	return `${cacheEpoch}:${keyVersions.get(sk) ?? 0}`;
}

function scopedKey(key: string): string {
	const normalized = key.startsWith('page:playlist:VL')
		? `page:playlist:${key.slice('page:playlist:VL'.length)}`
		: key;
	return `${i18n.locale}:${normalized}`;
}

function touch(key: string, entry: CacheEntry<unknown>): void {
	cache.delete(key);
	cache.set(key, entry);
	if (cache.size > LRU_CAPACITY) {
		const oldest = cache.keys().next().value;
		if (oldest !== undefined) cache.delete(oldest);
	}
}

export function getCached<T>(key: string): T | undefined {
	const sk = scopedKey(key);
	const entry = cache.get(sk) as CacheEntry<T> | undefined;
	if (entry?.data !== undefined && Date.now() - entry.timestamp < MAX_AGE) {
		touch(sk, entry as CacheEntry<unknown>);
		return entry.data;
	}
	return undefined;
}

export function setCached<T>(key: string, data: T): void {
	const sk = scopedKey(key);
	keyVersions.set(sk, (keyVersions.get(sk) ?? 0) + 1);
	touch(sk, { data, timestamp: Date.now() });
	notifySubscribers(sk, data);
}

export function subscribe<T>(key: string, fn: (data: T) => void): () => void {
	const sk = scopedKey(key);
	if (!subscribers.has(sk)) {
		subscribers.set(sk, new Set());
	}
	const set = subscribers.get(sk)!;
	set.add(fn as (data: unknown) => void);
	return () => {
		set.delete(fn as (data: unknown) => void);
		if (set.size === 0) subscribers.delete(sk);
	};
}

function notifySubscribers<T>(sk: string, data: T): void {
	const set = subscribers.get(sk);
	if (set) {
		for (const fn of set) {
			try {
				fn(data);
			} catch (e) {
				console.error('Cache subscriber error:', e);
			}
		}
	}
}

export function invalidate(pattern?: string | RegExp): void {
	if (!pattern) {
		clearCache();
		return;
	}
	for (const k of Array.from(cache.keys())) {
		const matches = typeof pattern === 'string' ? k.includes(pattern) : pattern.test(k);
		if (matches) {
			cache.delete(k);
			keyVersions.set(k, (keyVersions.get(k) ?? 0) + 1);
		}
	}
	if (typeof pattern === 'string') {
		const sk = scopedKey(pattern);
		keyVersions.set(sk, (keyVersions.get(sk) ?? 0) + 1);
	}
}

export function clearCache(): void {
	cache.clear();
	cacheEpoch++;
	keyVersions.clear();
	resetWarmPages();
}

async function revalidate<T>(
	key: string,
	sk: string,
	fetcher: (signal?: AbortSignal) => Promise<T>
): Promise<T> {
	const entry = cache.get(sk) as CacheEntry<T> | undefined;
	if (entry?.inFlight) {
		return entry.inFlight;
	}

	const versionAtStart = getKeyVersion(sk);

	const promise = (async () => {
		try {
			const freshData = await fetcher();
			// Only commit to cache and notify subscribers if cache was not invalidated/cleared during fetch
			if (getKeyVersion(sk) === versionAtStart) {
				const newEntry: CacheEntry<T> = {
					data: freshData,
					timestamp: Date.now()
				};
				touch(sk, newEntry as CacheEntry<unknown>);
				notifySubscribers(sk, freshData);
			}
			return freshData;
		} finally {
			const current = cache.get(sk) as CacheEntry<T> | undefined;
			if (current && getKeyVersion(sk) === versionAtStart) {
				delete current.inFlight;
			}
		}
	})();

	if (entry) {
		entry.inFlight = promise;
	} else {
		touch(sk, { timestamp: 0, inFlight: promise } as CacheEntry<unknown>);
	}

	return promise;
}

export async function swrFetch<T>(
	key: string,
	fetcher: (signal?: AbortSignal) => Promise<T>,
	signal?: AbortSignal,
	bypassCache = false
): Promise<T> {
	const sk = scopedKey(key);
	const entry = cache.get(sk) as CacheEntry<T> | undefined;
	const now = Date.now();

	if (!bypassCache && entry?.data !== undefined) {
		const age = now - entry.timestamp;
		if (age < MAX_AGE) {
			touch(sk, entry as CacheEntry<unknown>);
			// Stale-While-Revalidate: if older than STALE_TIME and within MAX_AGE, revalidate in background
			if (age > STALE_TIME) {
				void revalidate(key, sk, fetcher).catch(() => {
					// Background revalidation error: gracefully keep showing cached data
				});
			}
			// Return cached data instantaneously (0ms)
			return entry.data;
		}
	}

	// No valid cached data yet, expired beyond MAX_AGE, or bypassing cache
	if (!bypassCache && entry?.inFlight) {
		return raceAbort(entry.inFlight, signal);
	}

	return raceAbort(revalidate(key, sk, fetcher), signal);
}
