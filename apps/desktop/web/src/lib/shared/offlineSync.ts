/** Pure mutation bus: importing this module never starts IPC, timers or a store. */
const collectionListeners = new Set<(id: string) => void>();

export function normalizeOfflineCollectionId(id: string): string {
	const clean = id.trim();
	return clean.startsWith('VL') ? clean.slice(2) : clean;
}

export function notifyOfflineCollectionChanged(id: string): void {
	const normalized = normalizeOfflineCollectionId(id);
	if (!normalized) return;
	for (const listener of collectionListeners) {
		try { listener(normalized); } catch { /* A committed mutation must stay successful. */ }
	}
}

export function subscribeOfflineCollectionChanges(listener: (id: string) => void): () => void {
	collectionListeners.add(listener);
	return () => collectionListeners.delete(listener);
}

export interface OfflineSyncResult {
	/** Complete membership has been applied; audio transfers may still be running. */
	syncedIds: string[];
	deferredIds: string[];
}

interface SyncClock {
	now(): number;
	setTimeout(callback: () => void, delay: number): ReturnType<typeof setTimeout>;
	clearTimeout(timer: ReturnType<typeof setTimeout>): void;
}

interface OfflineSyncOptions {
	getIds(): Iterable<string>;
	canRun(): boolean;
	getScope(): unknown;
	run(ids: string[]): Promise<OfflineSyncResult>;
	clock?: SyncClock;
}

export interface OfflineSyncScheduler {
	request(ids?: Iterable<string>, urgent?: boolean): void;
	reset(): void;
	dispose(): void;
}

/** Coalesces pinned-only work without keeping a hidden/offline page awake. */
export function createOfflineSyncScheduler(options: OfflineSyncOptions): OfflineSyncScheduler {
	const clock: SyncClock = options.clock ?? {
		now: () => Date.now(),
		setTimeout: (callback, delay) => setTimeout(callback, delay),
		clearTimeout: timer => clearTimeout(timer)
	};
	const pending = new Set<string>();
	let timer: ReturnType<typeof setTimeout> | undefined;
	let running = false;
	let disposed = false;
	let resetSequence = 0;
	let failures = 0;
	let retryAt = 0;
	let urgentPending = false;
	const pinnedIds = () => new Set(Array.from(options.getIds(), normalizeOfflineCollectionId).filter(Boolean));
	const cancelTimer = () => {
		if (timer !== undefined) clock.clearTimeout(timer);
		timer = undefined;
	};
	function schedule(): void {
		if (disposed || running || timer !== undefined || pending.size === 0 || !options.canRun()) return;
		const delay = urgentPending ? 300 : Math.max(300, retryAt - clock.now());
		timer = clock.setTimeout(() => {
			timer = undefined;
			void drain();
		}, delay);
	}
	async function drain(): Promise<void> {
		if (disposed || running || !options.canRun()) return;
		const pinned = pinnedIds();
		const ids = Array.from(pending).filter(id => pinned.has(id));
		pending.clear();
		if (ids.length === 0) return;
		urgentPending = false;
		running = true;
		const sequence = resetSequence;
		const scope = options.getScope();
		const current = () => !disposed && sequence === resetSequence && scope === options.getScope();
		try {
			const result = await options.run(ids);
			if (!current()) return;
			const requested = new Set(ids);
			const remaining = pinnedIds();
			const deferred = new Set(result.deferredIds.map(normalizeOfflineCollectionId)
				.filter(id => requested.has(id) && remaining.has(id)));
			for (const id of deferred) pending.add(id);
			if (deferred.size > 0) {
				failures++;
				retryAt = clock.now() + Math.min(300_000, 15_000 * 2 ** Math.min(5, failures - 1));
			} else {
				failures = 0;
				retryAt = 0;
			}
		} catch {
			if (!current()) return;
			const remaining = pinnedIds();
			for (const id of ids) if (remaining.has(id)) pending.add(id);
			failures++;
			retryAt = clock.now() + Math.min(300_000, 15_000 * 2 ** Math.min(5, failures - 1));
		} finally {
			running = false;
			schedule();
		}
	}
	function reset(): void {
		resetSequence++;
		cancelTimer();
		pending.clear();
		failures = 0;
		retryAt = 0;
		urgentPending = false;
	}
	return {
		request(ids, urgent = false) {
			if (disposed) return;
			const pinned = pinnedIds();
			const requested = Array.from(ids ?? pinned, normalizeOfflineCollectionId).filter(id => pinned.has(id));
			if (urgent && requested.length > 0) {
				const previous = Array.from(pending);
				pending.clear();
				for (const id of requested) pending.add(id);
				for (const id of previous) pending.add(id);
			} else {
				for (const id of requested) pending.add(id);
			}
			if (urgent && requested.length > 0) {
				urgentPending = true;
				cancelTimer();
			}
			schedule();
		},
		reset,
		dispose() {
			reset();
			disposed = true;
		}
	};
}
