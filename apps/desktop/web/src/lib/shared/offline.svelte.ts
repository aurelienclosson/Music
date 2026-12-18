import { invoke } from '@tauri-apps/api/core';
import { listen } from '#lib/shared/events.ts';
import { untrack } from 'svelte';
import { auth } from '#lib/shared/auth.svelte.ts';
import { hueOf, toTrack, type Entry } from '#lib/shared/catalog.ts';
import { i18n, t } from '#lib/shared/i18n.svelte.ts';
import type { Tile, Track } from '#lib/shared/mock.ts';
import { createOfflineSyncScheduler, subscribeOfflineCollectionChanges, type OfflineSyncResult, type OfflineSyncScheduler } from '#lib/shared/offlineSync.ts';
import { inTauri } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';

export interface OfflineTrackView {
	entry: Entry;
	sizeBytes: number;
	downloadedAt: number;
	hasLyrics: boolean;
}

export interface OfflineCollectionView {
	id: string;
	kind: 'album' | 'playlist' | 'podcast';
	title: string;
	subtitle: string;
	artist: string;
	artistId?: string;
	description: string;
	cover?: string;
	trackIds: string[];
	/** Exact new transfers reserved by this launch; absent when no batch is known. */
	transferTrackIds?: string[];
	/** Only an authoritative full membership may confirm collection availability. */
	sourceComplete?: boolean;
	lastSyncedAt?: number;
	downloadedCount: number;
	totalCount: number;
	downloadedAt: number;
}

interface OfflineStatePayload {
	generation: number;
	revision: number;
	tracks: OfflineTrackView[];
	collections: OfflineCollectionView[];
	queue: string[];
	progress: Record<string, number>;
	totalBytes: number;
	unavailableTrackIds?: string[];
}

export interface OfflineTrackItem {
	track: Track;
	entry: Entry;
	sizeBytes: number;
	downloadedAt: number;
	hasLyrics: boolean;
}

export interface OfflineCollectionItem extends OfflineCollectionView {
	hue: number;
	tile: Tile;
}

export interface OfflineTrackDownloadState {
	state: 'none' | 'queued' | 'downloading' | 'downloaded';
	percent: number;
}

export interface OfflineCollectionStatus {
	state: 'none' | 'downloading' | 'downloaded';
	registered: boolean;
	transferStarted: boolean;
	downloadedCount: number;
	totalCount: number;
	reusedCount: number;
	transferDownloadedCount: number;
	transferTotalCount: number;
	percent: number;
	/** Membership needs reconciliation; separate from queued audio transfers. */
	syncing?: boolean;
}

export interface OfflineCollectionProgress extends OfflineCollectionStatus {
	downloaded: boolean;
	downloading: boolean;
}

type OfflineEvent =
	| { type: 'state'; state: OfflineStatePayload }
	| { type: 'progress'; generation: number; revision: number; id: string; percent: number };

function hasStamp(value: { generation: number; revision: number }): boolean {
	return Number.isSafeInteger(value.generation) && value.generation >= 0
		&& Number.isSafeInteger(value.revision) && value.revision >= 0;
}

function clampProgress(percent: unknown): number {
	return typeof percent === 'number' && Number.isFinite(percent)
		? Math.max(0, Math.min(100, percent))
		: 0;
}

function trackToEntry(track: Track): Entry {
	return {
		kind: 'track',
		id: track.id,
		title: track.title,
		artist: track.artist,
		artistId: track.artistId ?? null,
		artists: track.artists?.map((a) => ({ name: a.name, id: a.id ?? '' })),
		album: track.album,
		albumId: track.albumId ?? null,
		duration: track.duration,
		explicit: track.explicit ?? false,
		cover: track.cover ?? null
	};
}

class OfflineManager {
	tracks = $state.raw<OfflineTrackItem[]>([]);
	collections = $state.raw<OfflineCollectionItem[]>([]);
	downloadedSet = $state.raw<Set<string>>(new Set());
	queuedSet = $state.raw<Set<string>>(new Set());
	unavailableSet = $state.raw<Set<string>>(new Set());
	progressMap = $state.raw<Record<string, number>>({});
	totalBytes = $state(0);

	private trackById = new Map<string, OfflineTrackItem>();
	private initialized = false;
	private generation: number | undefined;
	private stateRevision = -1;
	private operationScope = 0;
	private progressUpdates = new Map<string, { percent: number; revision: number }>();
	private refreshSequence = 0;
	private collectionBaselines = $state.raw<Map<string, ReadonlySet<string>>>(new Map());
	private pendingCollections = new Map<string, object>();
	private registeredTransfers = new Set<string>();
	private accountEpoch = $state(auth.epoch);
	private stopAccountWatch: (() => void) | undefined;
	private stopListening: (() => void) | undefined;
	private lifecycle = 0;
	private automaticSync: OfflineSyncScheduler | undefined;
	private stopAutomaticSync: (() => void) | undefined;
	private dirtyCollections = $state.raw<Map<string, number>>(new Map());
	private observationSequence = 0;
	private observedCollections = new Map<string, string>();

	private get currentAccount(): boolean {
		return this.accountEpoch === auth.epoch;
	}

	private syncAccountScope() {
		if (this.currentAccount) return;
		this.accountEpoch = auth.epoch;
		this.clearAccountData();
	}

	private clearAccountData() {
		this.operationScope++;
		this.automaticSync?.reset();
		this.dirtyCollections = new Map();
		this.observedCollections.clear();
		this.collectionBaselines = new Map();
		this.pendingCollections.clear();
		this.registeredTransfers.clear();
		this.progressUpdates.clear();
		this.trackById = new Map();
		this.tracks = [];
		this.collections = [];
		this.downloadedSet = new Set();
		this.queuedSet = new Set();
		this.unavailableSet = new Set();
		this.progressMap = {};
		this.totalBytes = 0;
	}

	private currentOperation(epoch: number, scope: number): boolean {
		return epoch === auth.epoch && this.currentAccount && scope === this.operationScope;
	}

	/** A generation changes only when the native store is purged, including account changes. */
	private acceptGeneration(generation: number): boolean {
		if (this.generation !== undefined && generation < this.generation) return false;
		if (this.generation !== undefined && generation > this.generation) {
			this.clearAccountData();
			this.stateRevision = -1;
		}
		this.generation = generation;
		return true;
	}

	get queueIds(): string[] {
		return this.currentAccount ? Array.from(this.queuedSet) : [];
	}

	init(): () => void {
		if (this.initialized || !inTauri) return () => {};
		this.initialized = true;
		const lifecycle = ++this.lifecycle;
		this.startAutomaticSync(lifecycle);
		if (typeof window !== 'undefined') {
			let observedEpoch = auth.epoch;
			let observedEligible = false;
			this.stopAccountWatch = $effect.root(() => {
				$effect(() => {
					const epoch = auth.epoch;
					const eligible = Boolean(auth.ready && auth.allowed && !auth.busy && !auth.switching);
					untrack(() => {
						if (epoch !== observedEpoch) {
							observedEpoch = epoch;
							this.syncAccountScope();
							void this.refreshState().then(() => this.automaticSync?.request());
						} else if (eligible && !observedEligible) {
							this.automaticSync?.request();
						}
						if (!eligible) this.automaticSync?.reset();
						observedEligible = eligible;
					});
				});
			});
		}

		void listen<OfflineEvent>('seaow://offline', ({ payload }) => {
			if (!payload || !this.initialized || lifecycle !== this.lifecycle) return;
			if (payload.type === 'state') {
				this.receiveState(payload.state);
			} else if (payload.type === 'progress') {
				if (!this.currentAccount || !hasStamp(payload) || !this.acceptGeneration(payload.generation)) return;
				if (payload.revision <= this.stateRevision || payload.revision <= (this.progressUpdates.get(payload.id)?.revision ?? -1)) return;
				const percent = clampProgress(payload.percent);
				this.progressUpdates.set(payload.id, { percent, revision: payload.revision });
				this.progressMap = { ...this.progressMap, [payload.id]: percent };
				if (!this.queuedSet.has(payload.id)) {
					const nextQ = new Set(this.queuedSet);
					nextQ.add(payload.id);
					this.queuedSet = nextQ;
				}
			}
		}).then(stopListening => {
			if (!this.initialized || lifecycle !== this.lifecycle) {
				stopListening();
				return;
			}
			this.stopListening = stopListening;
			return this.refreshState().then(() => this.automaticSync?.request());
		}).catch(() => {
			if (lifecycle === this.lifecycle) this.destroy();
		});
		return () => {
			if (lifecycle === this.lifecycle) this.destroy();
		};
	}

	/** Release the native subscription and account watcher when the root layout unmounts. */
	destroy() {
		this.initialized = false;
		this.lifecycle++;
		this.refreshSequence++;
		this.stopAutomaticSync?.();
		this.stopAutomaticSync = undefined;
		this.stopAccountWatch?.();
		this.stopAccountWatch = undefined;
		this.stopListening?.();
		this.stopListening = undefined;
	}

	private async refreshState(): Promise<boolean> {
		const epoch = auth.epoch;
		const request = ++this.refreshSequence;
		try {
			const state = await invoke<OfflineStatePayload>('offline_state');
			if (epoch !== auth.epoch || request !== this.refreshSequence) return false;
			this.receiveState(state);
			return hasStamp(state) && state.generation === this.generation && state.revision <= this.stateRevision;
		} catch {
			// A later backend event will reconcile the store when IPC is available again.
			return false;
		}
	}

	private pinnedPlaylistIds(): string[] {
		return this.currentAccount ? this.collections.filter(col => col.kind === 'playlist').map(col => this.normId(col.id)) : [];
	}

	private markCollectionDirty(id: string) {
		this.dirtyCollections = new Map(this.dirtyCollections).set(id, ++this.observationSequence);
	}

	/** A view may reveal additions, but a subset or its pagination flag cannot prove full membership. */
	observeCollection(id: string, tracks: { id: string }[], _options: { complete: boolean }) {
		if (!this.currentAccount) return;
		const col = this.getCollection(id);
		if (!col || col.kind !== 'playlist') return;
		const bare = this.normId(id);
		const known = new Set(col.trackIds);
		const visible = new Set(tracks.map(track => track.id).filter(Boolean));
		const additions = Array.from(visible).filter(tid => !known.has(tid) && !this.unavailableSet.has(tid));
		const uncertainMissing = col.sourceComplete === false
			? Array.from(visible).filter(tid => !this.downloadedSet.has(tid) && !this.unavailableSet.has(tid)) : [];
		if (additions.length === 0 && uncertainMissing.length === 0) {
			this.observedCollections.delete(bare);
			return;
		}
		const witness = JSON.stringify([additions.sort(), uncertainMissing.sort()]);
		if (this.observedCollections.get(bare) === witness) return;
		this.observedCollections.set(bare, witness);
		this.markCollectionDirty(bare);
		this.automaticSync?.request([bare], true);
	}

	private startAutomaticSync(lifecycle: number) {
		if (typeof window === 'undefined' || typeof document === 'undefined'
			|| typeof window.addEventListener !== 'function') return;
		const visible = () => document.visibilityState !== 'hidden';
		const online = () => typeof navigator === 'undefined' || navigator.onLine !== false;
		const scheduler = createOfflineSyncScheduler({
			getIds: () => this.pinnedPlaylistIds(),
			getScope: () => this.operationScope,
			canRun: () => this.initialized && lifecycle === this.lifecycle && this.currentAccount
				&& auth.ready && auth.allowed && !auth.busy && !auth.switching && visible() && online(),
			run: async ids => {
				const epoch = auth.epoch;
				const scope = this.operationScope;
				const dirty = new Map(ids.map(id => [id, this.dirtyCollections.get(id)]));
				const current = () => lifecycle === this.lifecycle && this.currentOperation(epoch, scope);
				const result = await invoke<OfflineSyncResult>('offline_sync_collections', { ids, lang: i18n.locale });
				if (!current()) return { syncedIds: [], deferredIds: [] };
				if (!await this.refreshState()) throw new Error('offline_sync_snapshot_unavailable');
				if (!current()) return { syncedIds: [], deferredIds: [] };
				const nextDirty = new Map(this.dirtyCollections);
				for (const id of result.syncedIds.map(id => this.normId(id))) {
					if (dirty.has(id) && nextDirty.get(id) === dirty.get(id)) nextDirty.delete(id);
				}
				this.dirtyCollections = nextDirty;
				return result;
			}
		});
		this.automaticSync = scheduler;
		const stopBus = subscribeOfflineCollectionChanges(id => {
			if (!this.pinnedPlaylistIds().includes(id)) return;
			this.markCollectionDirty(id);
			scheduler.request([id], true);
		});
		let poll: ReturnType<typeof setTimeout> | undefined;
		const cancelPoll = () => {
			if (poll !== undefined) clearTimeout(poll);
			poll = undefined;
		};
		const schedulePoll = () => {
			cancelPoll();
			if (!visible()) return;
			poll = setTimeout(() => {
				poll = undefined;
				scheduler.request();
				schedulePoll();
			}, 300_000);
		};
		const foreground = () => { if (visible()) { scheduler.request(); schedulePoll(); } };
		const visibility = () => { if (visible()) foreground(); else cancelPoll(); };
		const reconnect = () => scheduler.request(undefined, true);
		window.addEventListener('focus', foreground);
		window.addEventListener('online', reconnect);
		document.addEventListener('visibilitychange', visibility);
		schedulePoll();
		this.stopAutomaticSync = () => {
			cancelPoll();
			stopBus();
			scheduler.dispose();
			if (this.automaticSync === scheduler) this.automaticSync = undefined;
			window.removeEventListener('focus', foreground);
			window.removeEventListener('online', reconnect);
			document.removeEventListener('visibilitychange', visibility);
		};
	}

	private receiveState(state: OfflineStatePayload) {
		if (!state || !hasStamp(state)) return;
		this.syncAccountScope();
		if (!this.acceptGeneration(state.generation) || state.revision <= this.stateRevision) return;
		// A state may carry useful durable metadata while a later progress delta is
		// already displayed. Merge that delta rather than rejecting the whole state.
		const progress = { ...state.progress };
		const queue = new Set(state.queue);
		for (const [id, update] of this.progressUpdates) {
			if (update.revision > state.revision) {
				progress[id] = update.percent;
				queue.add(id);
			} else {
				this.progressUpdates.delete(id);
			}
		}
		this.stateRevision = state.revision;
		this.applyState({ ...state, progress, queue: Array.from(queue) });
	}

	private applyState(state: OfflineStatePayload) {
		this.syncAccountScope();
		const nextTracks: OfflineTrackItem[] = [];
		const nextDownloaded = new Set<string>();
		const nextMap = new Map<string, OfflineTrackItem>();

		for (const item of state.tracks ?? []) {
			const track = toTrack(item.entry);
			const wrapped: OfflineTrackItem = {
				track,
				entry: item.entry,
				sizeBytes: item.sizeBytes,
				downloadedAt: item.downloadedAt,
				hasLyrics: item.hasLyrics
			};
			nextTracks.push(wrapped);
			nextDownloaded.add(track.id);
			nextMap.set(track.id, wrapped);
		}

		const nextCollections: OfflineCollectionItem[] = (state.collections ?? []).map((col) => {
			const tileKind = col.kind === 'album' ? 'album' : 'playlist';
			const hue = hueOf(col.id);
			const tile: Tile = {
				id: col.id,
				kind: tileKind,
				title: col.title,
				subtitle: col.subtitle || col.artist || '',
				hue,
				cover: col.cover
			};
			return {
				...col,
				hue,
				tile
			};
		});

		this.trackById = nextMap;
		this.tracks = nextTracks;
		this.collections = nextCollections;
		this.downloadedSet = nextDownloaded;
		this.queuedSet = new Set((state.queue ?? []).filter(id => !nextDownloaded.has(id)));
		this.unavailableSet = new Set((state.unavailableTrackIds ?? []).filter(id => Boolean(id) && !nextDownloaded.has(id)));
		this.progressMap = Object.fromEntries(Object.entries(state.progress ?? {})
			.filter(([id]) => this.queuedSet.has(id)).map(([id, percent]) => [id, clampProgress(percent)]));
		this.totalBytes = state.totalBytes ?? 0;

		// Pending local launches retain their provisional baseline until registration.
		// Registered batches come from transferTrackIds; never reconstruct a launch
		// from the current queue after restart or after shared files have completed.
		const baselines = new Map(this.collectionBaselines);
		const registered = new Set(nextCollections.map(col => this.normId(col.id)));
		for (const id of baselines.keys()) {
			if (registered.has(id)) this.registeredTransfers.add(id);
			else if (this.registeredTransfers.has(id) && !this.pendingCollections.has(id)) {
				baselines.delete(id);
				this.registeredTransfers.delete(id);
			}
		}
		this.collectionBaselines = baselines;
	}

	normId(id: string): string {
		return id.startsWith('VL') ? id.slice(2) : id;
	}

	isDownloaded(id: string | undefined | null): boolean {
		if (!id || !this.currentAccount) return false;
		return this.downloadedSet.has(id);
	}

	isUnavailable(id: string | undefined | null): boolean {
		if (!id || !this.currentAccount) return false;
		return this.unavailableSet.has(id);
	}

	isTrackDownloaded(id: string | undefined | null): boolean {
		return this.isDownloaded(id);
	}

	isDownloading(id: string | undefined | null): boolean {
		if (!id || !this.currentAccount) return false;
		return this.queuedSet.has(id);
	}

	isTrackDownloading(id: string | undefined | null): boolean {
		return this.isDownloading(id);
	}

	getTrack(id: string | undefined | null): Track | null {
		if (!id || !this.currentAccount) return null;
		void this.downloadedSet;
		return this.trackById.get(id)?.track ?? null;
	}

	getCollection(id: string | undefined | null): OfflineCollectionItem | null {
		if (!id || !this.currentAccount) return null;
		const bare = this.normId(id);
		return this.collections.find((c) => c.id === bare || c.id === id) ?? null;
	}

	trackProgress(id: string | undefined | null): number {
		if (!id || !this.currentAccount) return 0;
		return clampProgress(this.progressMap[id]);
	}

	/** Constant-time row status. Only a state snapshot can confirm a completed file. */
	trackDownloadState(id: string | undefined | null): OfflineTrackDownloadState {
		if (!id || !this.currentAccount) return { state: 'none', percent: 0 };
		if (this.downloadedSet.has(id)) return { state: 'downloaded', percent: 100 };
		if (!this.queuedSet.has(id)) return { state: 'none', percent: 0 };
		if (!Object.hasOwn(this.progressMap, id)) return { state: 'queued', percent: 0 };
		return { state: 'downloading', percent: this.trackProgress(id) };
	}

	collectionStatus(
		id: string | undefined | null,
		fallbackTracks?: { id: string }[]
	): OfflineCollectionStatus {
		const empty: OfflineCollectionStatus = { state: 'none', registered: false, transferStarted: false, downloadedCount: 0, totalCount: 0, reusedCount: 0, transferDownloadedCount: 0, transferTotalCount: 0, percent: 0, syncing: false };
		if (!id) return empty;
		if (!this.currentAccount) {
			const totalCount = new Set(fallbackTracks?.map(track => track.id).filter(Boolean) ?? []).size;
			return { ...empty, totalCount };
		}
		const bare = this.normId(id);
		const col = this.collections.find((c) => c.id === bare || c.id === id);
		const baseline = this.collectionBaselines.get(bare);
		const trackIds = col
			? col.trackIds
			: (fallbackTracks?.map((t) => t.id).filter(Boolean) ?? []);
		const ids = new Set(trackIds.filter(Boolean));
		const transfers = col?.transferTrackIds;
		const batchIds = Array.isArray(transfers)
			? new Set(transfers.filter(tid => ids.has(tid)))
			: baseline ? new Set(Array.from(ids).filter(tid => !baseline.has(tid))) : new Set<string>();
		const transferStarted = Array.isArray(transfers) || Boolean(baseline);
		// Positive witnesses may invalidate a stale check even from a partial view.
		// They cannot register a collection or make a partial list complete.
		const visibleAddition = Boolean(
			col && fallbackTracks?.some(track => track.id && !ids.has(track.id) && !this.unavailableSet.has(track.id))
		);
		const syncing = Boolean(col && (col.sourceComplete === false || this.dirtyCollections.has(bare) || visibleAddition));

		let downloadedCount = 0;
		let activeCount = 0;
		let unavailableCount = 0;
		let activeProgress = 0;
		let reusedCount = 0;
		let transferDownloadedCount = 0;
		for (const tid of ids) {
			const downloaded = this.downloadedSet.has(tid);
			const transferred = batchIds.has(tid);
			if (transferStarted ? !transferred : downloaded) reusedCount++;
			if (downloaded) {
				downloadedCount++;
				if (transferred) transferDownloadedCount++;
			} else if (this.queuedSet.has(tid)) {
				activeCount++;
				if (transferred) activeProgress += this.trackProgress(tid);
			} else if (col && this.unavailableSet.has(tid)) {
				unavailableCount++;
			}
		}

		const totalCount = ids.size;
		const downloadableCount = Math.max(0, totalCount - unavailableCount);
		const transferTotalCount = batchIds.size;
		const allDownloadableDone = totalCount === 0 || (downloadableCount > 0 && downloadedCount >= downloadableCount);
		// Cached files are global, but a collection is pinned only once the backend
		// registers its metadata. A different playlist's queue must not cancel it.
		const state = !col ? 'none' : activeCount > 0 ? 'downloading' : !syncing && allDownloadableDone ? 'downloaded' : 'none';
		// A worker can report 100 before the durable-file state event arrives. Keep
		// completion/checkmarks tied to that confirmation, including after rounding.
		const percent = state === 'downloaded' ? 100 : transferTotalCount > 0 && transferStarted
			? Math.min(99, (transferDownloadedCount * 100 + activeProgress) / transferTotalCount)
			: 0;
		return { state, registered: Boolean(col), transferStarted, downloadedCount, totalCount, reusedCount, transferDownloadedCount, transferTotalCount, percent, syncing };
	}

	getCollectionProgress(
		id: string | undefined | null,
		fallbackTracks?: { id: string }[]
	): OfflineCollectionProgress {
		const st = this.collectionStatus(id, fallbackTracks);
		return {
			...st,
			downloaded: st.state === 'downloaded',
			downloading: st.state === 'downloading'
		};
	}

	getCollectionTracks(id: string): Track[] {
		if (!this.currentAccount) return [];
		const bare = this.normId(id);
		const col = this.collections.find((c) => c.id === bare || c.id === id);
		if (!col) return [];
		const out: Track[] = [];
		for (const tid of col.trackIds) {
			const found = this.trackById.get(tid);
			if (found) out.push(found.track);
		}
		return out;
	}

	async downloadTrack(track: Track) {
		if (!inTauri) return;
		this.syncAccountScope();
		const epoch = auth.epoch;
		const scope = this.operationScope;
		const entry = trackToEntry(track);
		try {
			await invoke('offline_download_track', {
				track: entry,
				lang: i18n.locale
			});
			if (this.currentOperation(epoch, scope)) toast.show(t('toast.downloadStarted'));
		} catch (e) {
			if (!this.currentOperation(epoch, scope)) return;
			const msg = String(e);
			if (msg.includes('signin_required') || msg.includes('premium_required')) {
				auth.gate = msg.includes('premium_required') ? 'premium' : 'signin';
			} else {
				toast.show(t('toast.loadFailed'));
			}
		}
	}

	async removeTrack(id: string) {
		if (!inTauri || !id) return;
		this.syncAccountScope();
		const epoch = auth.epoch;
		const scope = this.operationScope;
		try {
			await invoke('offline_remove_track', { id });
			if (this.currentOperation(epoch, scope)) toast.show(t('toast.downloadRemoved'));
		} catch {
			if (this.currentOperation(epoch, scope)) toast.show(t('toast.loadFailed'));
		}
	}

	async toggleTrack(track: Track) {
		if (this.isDownloaded(track.id) || this.isDownloading(track.id)) {
			await this.removeTrack(track.id);
		} else {
			await this.downloadTrack(track);
		}
	}

	async downloadCollection(opts: {
		kind: 'album' | 'playlist' | 'podcast';
		id: string;
		title?: string;
		subtitle?: string;
		hue?: number;
		cover?: string | null;
		tracks?: Track[];
	}) {
		if (!inTauri || !opts.id) return;
		this.syncAccountScope();
		const epoch = auth.epoch;
		const scope = this.operationScope;
		const bare = this.normId(opts.id);
		const entries = opts.tracks?.length ? opts.tracks.map(trackToEntry) : undefined;
		const previous = this.collectionBaselines.get(bare);
		const previouslyRegistered = this.registeredTransfers.has(bare);
		const keepBaseline = previous && (this.pendingCollections.has(bare) || this.collectionStatus(bare, opts.tracks).state === 'downloading');
		const baseline = keepBaseline ? previous : new Set([...this.downloadedSet, ...this.queuedSet]);
		this.collectionBaselines = new Map(this.collectionBaselines).set(bare, baseline);
		if (this.getCollection(bare)) this.registeredTransfers.add(bare);
		const request = {};
		this.pendingCollections.set(bare, request);
		const current = () => this.currentOperation(epoch, scope) && this.pendingCollections.get(bare) === request;
		try {
			await invoke('offline_download_collection', {
				kind: opts.kind,
				id: bare,
				title: opts.title ?? null,
				subtitle: opts.subtitle ?? null,
				cover: opts.cover ?? null,
				tracks: entries ?? null,
				lang: i18n.locale
			});
			if (!current()) return;
			toast.show(t('toast.downloadStarted'));
		} catch (e) {
			if (!current()) return;
			if (!keepBaseline && this.collectionBaselines.get(bare) === baseline) {
				const baselines = new Map(this.collectionBaselines);
				if (previous) baselines.set(bare, previous);
				else baselines.delete(bare);
				this.collectionBaselines = baselines;
				if (previouslyRegistered) this.registeredTransfers.add(bare);
				else this.registeredTransfers.delete(bare);
			}
			const msg = String(e);
			if (msg.includes('signin_required') || msg.includes('premium_required')) {
				auth.gate = msg.includes('premium_required') ? 'premium' : 'signin';
			} else {
				toast.show(t('toast.loadFailed'));
			}
		} finally {
			if (current()) this.pendingCollections.delete(bare);
		}
	}

	async removeCollection(id: string) {
		if (!inTauri || !id) return;
		this.syncAccountScope();
		const epoch = auth.epoch;
		const scope = this.operationScope;
		const bare = this.normId(id);
		// A later response from the cancelled launch cannot restore its UI state.
		this.pendingCollections.delete(bare);
		try {
			await invoke('offline_remove_collection', { id: bare });
			if (!this.currentOperation(epoch, scope)) return;
			const baselines = new Map(this.collectionBaselines);
			baselines.delete(bare);
			this.collectionBaselines = baselines;
			this.registeredTransfers.delete(bare);
			this.dirtyCollections = new Map(Array.from(this.dirtyCollections).filter(([key]) => key !== bare));
			this.observedCollections.delete(bare);
			toast.show(t('toast.downloadRemoved'));
		} catch {
			if (this.currentOperation(epoch, scope)) toast.show(t('toast.loadFailed'));
		}
	}

	async toggleCollection(opts: {
		kind: 'album' | 'playlist' | 'podcast';
		id: string;
		title?: string;
		subtitle?: string;
		hue?: number;
		cover?: string | null;
		tracks?: Track[];
	}) {
		const status = this.collectionStatus(opts.id, opts.tracks);
		if (status.state === 'downloaded' || status.state === 'downloading' || (status.registered && status.syncing)) {
			await this.removeCollection(opts.id);
		} else {
			await this.downloadCollection(opts);
		}
	}

	async clearAll() {
		if (!inTauri) return;
		this.syncAccountScope();
		const epoch = auth.epoch;
		const scope = this.operationScope;
		try {
			await invoke('offline_clear_all');
			if (epoch !== auth.epoch || !this.currentAccount) return;
			// Its purge event may already have advanced the generation and the user
			// may have launched fresh work before this IPC promise finishes.
			if (this.currentOperation(epoch, scope)) {
				this.collectionBaselines = new Map();
				this.registeredTransfers.clear();
				this.pendingCollections.clear();
			}
			toast.show(t('toast.downloadsCleared'));
		} catch {
			if (epoch === auth.epoch) toast.show(t('toast.loadFailed'));
		}
	}

	formatBytes(bytes: number): string {
		if (!Number.isFinite(bytes) || bytes <= 0) {
			return i18n.locale === 'fr' ? '0 Mo' : '0 MB';
		}
		const mb = bytes / (1024 * 1024);
		if (mb >= 1024) {
			const gb = (mb / 1024).toFixed(2);
			return i18n.locale === 'fr' ? `${gb.replace('.', ',')} Go` : `${gb} GB`;
		}
		const formatted = mb >= 10 ? mb.toFixed(1) : mb.toFixed(2);
		return i18n.locale === 'fr' ? `${formatted.replace('.', ',')} Mo` : `${formatted} MB`;
	}
}

export const offline = new OfflineManager();
