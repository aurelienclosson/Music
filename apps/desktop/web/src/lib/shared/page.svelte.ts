import { untrack } from 'svelte';
import { api, isAbort, type PageKind, type PageView } from '#lib/shared/api.ts';
import { auth } from '#lib/shared/auth.svelte.ts';
import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
import type { Track } from '#lib/shared/mock.ts';
import { offline } from '#lib/shared/offline.svelte.ts';

const normPageId = (kind: PageKind, id: string) => (kind === 'playlist' ? playlistKey(id) : id);

function buildOfflinePageView(kind: PageKind, id: string): PageView | null {
	if (kind !== 'album' && kind !== 'playlist') return null;
	const col = offline.getCollection(id);
	if (!col) return null;
	const tracks: Track[] = col.trackIds
		.map((tid) => offline.getTrack(tid))
		.filter((t): t is Track => t !== null);
	return {
		kind,
		id: col.id,
		title: col.title,
		byline: col.artist || (kind === 'album' ? col.subtitle : ''),
		subtitle: col.subtitle,
		hue: col.hue,
		cover: col.cover ?? null,
		count: tracks.length,
		stats: '',
		description: col.description ?? '',
		tracks,
		shelves: [],
		continuation: null
	};
}

function reconcilePlaylistView(kind: PageKind, id: string, view: PageView): PageView {
	if (kind !== 'playlist') return view;
	const tracks = membership.reconcile(id, view.tracks, view.addedOrder);
	membership.seed(id, tracks.map((t) => t.id));
	if (tracks === view.tracks) return view;
	const delta = tracks.length - view.tracks.length;
	const count = view.count === undefined ? undefined : Math.max(0, view.count + delta);
	return { ...view, tracks, count, stats: delta !== 0 ? '' : view.stats };
}

/** Loads an album, playlist or artist page, with loading and error states and "load more". */
export class PageLoader {
	status = $state<'loading' | 'ready' | 'error'>('loading');
	view = $state.raw<PageView | null>(null);
	loadingMore = $state(false);
	private activeId = '';
	private generation = 0;
	private moreController: AbortController | null = null;

	constructor(kind?: PageKind, id?: string) {
		if (kind && id) {
			const normId = normPageId(kind, id);
			this.activeId = normId;
			const cached = api.getCached<PageView>(`page:${kind}:${normId}`) ?? buildOfflinePageView(kind, normId);
			if (cached) {
				this.view = reconcilePlaylistView(kind, normId, cached);
				this.status = 'ready';
			}
		}
	}

	/** Starts loading; returns the function that cancels it (use it as an effect's cleanup). */
	load(kind: PageKind, id: string): () => void {
		const generation = ++this.generation;
		const accountEpoch = auth.epoch;
		const ctl = new AbortController();
		this.moreController?.abort();
		this.moreController = null;
		this.loadingMore = false;
		const normId = normPageId(kind, id);
		this.activeId = normId;
		const key = `page:${kind}:${normId}`;
		untrack(() => {
			const cached = api.getCached<PageView>(key) ?? buildOfflinePageView(kind, normId);
			if (cached) {
				this.view = reconcilePlaylistView(kind, normId, cached);
				this.status = 'ready';
			} else if (!this.view || normPageId(kind, this.view.id) !== normId) {
				this.status = 'loading';
				this.view = null;
			}
		});

		const unsub = api.subscribe<PageView>(key, (fresh) => {
			if (ctl.signal.aborted || generation !== this.generation || accountEpoch !== auth.epoch) return;
			const reconciled = reconcilePlaylistView(kind, normId, fresh);
			if (this.view !== reconciled) {
				this.view = reconciled;
			}
			this.status = 'ready';
		});

		api
			.page(kind, normId, ctl.signal)
			.then((v) => {
				if (ctl.signal.aborted || generation !== this.generation || accountEpoch !== auth.epoch) return;
				const reconciled = reconcilePlaylistView(kind, normId, v);
				const prev = this.view;
				// If a complete offline track list is already on screen and the fresh network response
				// is only page 1 (has continuation), merge fresh header metadata without shrinking the list
				// until background continuation completes.
				if (
					prev &&
					normPageId(kind, prev.id) === normId &&
					!prev.continuation &&
					reconciled.continuation &&
					prev.tracks.length > reconciled.tracks.length
				) {
					this.view = {
						...reconciled,
						tracks: prev.tracks
					};
				} else {
					this.view = reconciled;
					if (reconciled !== v) {
						api.setCached(key, reconciled);
					}
				}
				this.status = 'ready';
			})
			.catch((e: unknown) => {
				if (ctl.signal.aborted || generation !== this.generation || accountEpoch !== auth.epoch) return;
				if (!this.view) {
					const fallback = buildOfflinePageView(kind, normId);
					if (fallback) {
						this.view = fallback;
						this.status = 'ready';
						return;
					}
				}
				if (!isAbort(e) && !this.view) this.status = 'error';
			});

		return () => {
			ctl.abort();
			unsub();
			if (generation === this.generation) {
				this.generation += 1;
				this.moreController?.abort();
				this.moreController = null;
				this.loadingMore = false;
			}
		};
	}

	/** A song went into the playlist or out of it (every copy goes out): the list shown follows at once. */
	applyEdit(add: boolean, track: Track) {
		const v = this.view;
		if (!v) return;
		if (add && v.tracks.some((x) => x.id === track.id)) return;
		const isNewestFirst = membership.orderOf(v.id, v.addedOrder) === 'newest-first';
		const tracks = add
			? isNewestFirst
				? [track, ...v.tracks]
				: [...v.tracks, track]
			: v.tracks.filter((x) => x.id !== track.id);
		const delta = tracks.length - v.tracks.length;
		const count = v.count === undefined ? undefined : Math.max(0, v.count + delta);
		this.view = {
			...v,
			tracks,
			...(count !== undefined ? { count } : {}),
			...(delta !== 0 ? { stats: '' } : {})
		};
		api.setCached(`page:${v.kind}:${normPageId(v.kind, v.id)}`, this.view);
	}

	/** Appends the rest of a long list. A failure leaves what is shown as it is. */
	async more() {
		const v = this.view;
		if (!v?.continuation || this.loadingMore) return;
		this.loadingMore = true;
		const generation = this.generation;
		const accountEpoch = auth.epoch;
		const ctl = new AbortController();
		this.moreController = ctl;
		try {
			const next = await api.more(v.continuation, ctl.signal);
			if (ctl.signal.aborted || generation !== this.generation || accountEpoch !== auth.epoch) return;
			const cur = this.view;
			if (!cur || cur.kind !== v.kind || normPageId(cur.kind, cur.id) !== normPageId(v.kind, v.id)) return;
			if (cur.continuation !== v.continuation) return;
			const seen = new Set(cur.tracks.map((t) => t.id));
			const extra = next.tracks.filter((track) => {
				if (seen.has(track.id)) return false;
				seen.add(track.id);
				return true;
			});
			if (cur.kind === 'playlist' && extra.length > 0) {
				membership.seed(cur.id, extra.map((t) => t.id));
			}
			const nextContinuation =
				next.continuation === v.continuation && extra.length === 0 && next.shelves.length === 0
					? null
					: next.continuation;
			this.view = { ...cur, tracks: [...cur.tracks, ...extra], shelves: [...cur.shelves, ...next.shelves], continuation: nextContinuation };
			api.setCached(`page:${cur.kind}:${normPageId(cur.kind, cur.id)}`, this.view);
		} catch {
			// the button stays: try again
		} finally {
			if (this.moreController === ctl) {
				this.moreController = null;
				this.loadingMore = false;
			}
		}
	}
}
