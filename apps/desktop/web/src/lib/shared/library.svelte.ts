/**
 * Reactive user playlist library store (`lib/shared/library.svelte.ts`).
 * Manages custom playlist ordering, custom cover overrides, optimistic playlist creation/renaming,
 * and filters out automatic YouTube Music system collections (`Titres aimés`, `Téléchargements`,
 * `Épisodes pour plus tard`) that belong exclusively to their dedicated Seaow navigation entries.
 */

import { untrack } from 'svelte';
import { api, isAbort, type NewPlaylist } from '#lib/shared/api.ts';
import { auth } from '#lib/shared/auth.svelte.ts';
import { hueOf, preloadCovers } from '#lib/shared/catalog.ts';
import { membership } from '#lib/shared/membership.svelte.ts';
import { clearPickerCache } from '#lib/shared/picker.svelte.ts';
import { inTauri, settings, type Settings } from '#lib/shared/settings.ts';
import { addToCollection, newPlaylist, playlists as seed, removeFromCollection, type Collection, type Track } from '#lib/shared/mock.ts';

const AUTOMATIC_SYSTEM_PLAYLIST_IDS = new Set([
	'LM',
	'VLLM',
	'SE',
	'VLSE',
	'RDPN',
	'VLRDPN',
	'FEmusic_liked_videos',
	'FEmusic_offline',
	'Downloads',
	'liked'
]);

function normalizeSystemPlaylistId(id: string): string {
	return id.startsWith('VL') ? id.slice(2) : id;
}

/**
 * Returns `true` for automatic YouTube Music system playlists (`Titres aimés` / `LM`,
 * `Téléchargements` / `FEmusic_offline`, `Épisodes pour plus tard` / `SE`, `RDPN`) so they never
 * duplicate inside user playlist lists or inflate `library.hidden`.
 */
export function isAutomaticSystemPlaylist(pl: { id: string; title?: string; subtitle?: string }): boolean {
	const rawId = (pl.id ?? '').trim();
	if (!rawId) return false;
	const normId = normalizeSystemPlaylistId(rawId);
	if (
		AUTOMATIC_SYSTEM_PLAYLIST_IDS.has(rawId) ||
		AUTOMATIC_SYSTEM_PLAYLIST_IDS.has(normId) ||
		/^FEmusic_(?:offline|liked)/i.test(rawId) ||
		/^FEmusic_(?:offline|liked)/i.test(normId)
	) {
		return true;
	}
	const title = (pl.title ?? '').trim();
	const subtitle = (pl.subtitle ?? '').trim();
	if (
		/^(?:Titres aim[ée]s|J['’]aime|Liked Music|Liked Songs|Titres t[ée]l[ée]charg[ée]s|T[ée]l[ée]chargements|Downloads|Downloaded songs)$/i.test(title) &&
		(/automatique|auto/i.test(subtitle) || !rawId.startsWith('PL'))
	) {
		return true;
	}
	return false;
}

/** The user's playlists as shown in the sidebar and the library, in the order they arranged them. */
class Library {
	/** New playlists go first; the user can then drag them wherever they like. */
	playlists = $state.raw<Collection[]>(inTauri ? [] : seed.filter((p) => !isAutomaticSystemPlaylist(p)));

	/** Playlists the user hid from the library (kept by id, so they survive a reload). */
	hidden = $state.raw<Set<string>>(new Set());
	/** Shows the hidden playlists again, dimmed, so they can be brought back. Not remembered: Seaow Music starts with them hidden. */
	showHidden = $state(false);

	/** Custom playlist cover artworks set by the user (normalized id -> image URL / data URL). */
	covers = $state.raw<Record<string, string>>({});

	/** Whether the library playlists are currently being loaded from YouTube Music. */
	isLoading = $state(false);
	/** The last active load failed; previously loaded playlists remain available. */
	loadError = $state(false);

	/** What the library lists: everything, minus the hidden playlists unless they are being shown. */
	readonly shown = $derived(
		this.showHidden ? this.playlists : this.playlists.filter((p) => !this.isHidden(p.id))
	);

	/** The order the user saved; applied to the account's playlists once they have loaded. */
	private order: string[] = [];
	private loading: AbortController | null = null;
	private reloadTimer: ReturnType<typeof setTimeout> | undefined;
	/** Playlists made from Seaow Music: kept in the list until the service's own list shows them (it can lag behind). */
	private created: Collection[] = [];
	private serverCovers = new Map<string, string>();

	init(saved: Settings) {
		this.playlists = this.playlists.filter((p) => !isAutomaticSystemPlaylist(p));
		this.order = Array.isArray(saved.playlistOrder)
			? saved.playlistOrder.filter((id) => !isAutomaticSystemPlaylist({ id }))
			: [];
		const initialHidden = Array.isArray(saved.hiddenPlaylists) ? saved.hiddenPlaylists : [];
		const nextHidden = new Set<string>();
		for (const h of initialHidden) {
			if (typeof h !== 'string' || !h.trim()) continue;
			if (isAutomaticSystemPlaylist({ id: h })) continue;
			const clean = h.trim();
			nextHidden.add(clean);
			nextHidden.add(this.normId(clean));
		}
		this.hidden = nextHidden;
		if (saved.playlistCovers) {
			const normalized: Record<string, string> = {};
			for (const [k, v] of Object.entries(saved.playlistCovers)) {
				if (typeof v === 'string' && v.length > 0) {
					normalized[this.normId(k)] = v;
				}
			}
			this.covers = normalized;
		} else {
			this.covers = {};
		}
		if (this.order.length) this.applyOrder(this.order);
		if (Object.keys(this.covers).length > 0) this.applyCovers();
		preloadCovers(this.playlists, 56, 30);
		preloadCovers(this.playlists, 220, 12);
	}

	private applyCovers() {
		this.playlists = this.playlists.map((p) => {
			const norm = this.normId(p.id);
			const custom = this.covers[norm] ?? this.covers[p.id];
			if (custom !== undefined) {
				return {
					...p,
					cover: custom
				};
			}
			return p;
		});
	}

	/** Covers updated from Seaow Music: kept until YouTube Music's library API cache catches up (lasts up to 20s). */
	private pendingCovers = new Map<string, { cover: string | null; time: number }>();
	/** Titles renamed from Seaow Music: kept until YouTube Music's library API cache catches up (lasts up to 20s). */
	private pendingTitles = new Map<string, { title: string; time: number }>();

	normId(id: string): string {
		return id.startsWith('VL') ? id.slice(2) : id;
	}

	hasCustomCover(id: string): boolean {
		const norm = this.normId(id);
		const pending = this.pendingCovers.get(norm);
		if (pending !== undefined) {
			return pending.cover !== null;
		}
		return Boolean(this.covers[norm] || this.covers[id]);
	}

	hasPendingCover(id: string): boolean {
		const norm = this.normId(id);
		const pending = this.pendingCovers.get(norm);
		if (pending) {
			if (Date.now() - pending.time > 20000) {
				this.pendingCovers.delete(norm);
			} else {
				return true;
			}
		}
		return this.hasCustomCover(norm);
	}

	customCover(id: string): string | undefined {
		const norm = this.normId(id);
		const pending = this.pendingCovers.get(norm);
		if (pending !== undefined) {
			return pending.cover ?? undefined;
		}
		return this.covers[norm] ?? this.covers[id];
	}

	getCover(id: string): string | undefined {
		const norm = this.normId(id);
		const pending = this.pendingCovers.get(norm);
		if (pending !== undefined) {
			return pending.cover ?? undefined;
		}
		return (
			this.covers[norm] ??
			this.covers[id] ??
			this.serverCovers.get(norm) ??
			untrack(() => this.playlists.find((p) => this.normId(p.id) === norm)?.cover)
		);
	}

	setCover(playlistId: string, cover: string | null) {
		const norm = this.normId(playlistId);
		const nextCovers = { ...this.covers };
		if (cover) {
			nextCovers[norm] = cover;
			this.pendingCovers.set(norm, { cover, time: Date.now() });
		} else {
			delete nextCovers[norm];
			delete nextCovers[playlistId];
			this.serverCovers.delete(norm);
			this.serverCovers.delete(playlistId);
			this.pendingCovers.set(norm, { cover: null, time: Date.now() });
		}
		this.covers = nextCovers;

		this.playlists = this.playlists.map((p) => {
			if (this.normId(p.id) === norm) {
				return {
					...p,
					cover: cover ?? undefined
				};
			}
			return p;
		});

		this.save();
	}

	setServerCover(playlistId: string, serverCover: string | null | undefined) {
		const norm = this.normId(playlistId);
		if (serverCover) {
			this.serverCovers.set(norm, serverCover);
		} else if (serverCover === null) {
			this.serverCovers.delete(norm);
		}
		if (this.hasCustomCover(norm) || this.pendingCovers.has(norm)) return;
		const target = serverCover ?? undefined;
		const existing = this.playlists.find((p) => this.normId(p.id) === norm);
		if (!existing || existing.cover === target) return;
		this.playlists = this.playlists.map((p) => {
			if (this.normId(p.id) === norm) {
				return {
					...p,
					cover: target
				};
			}
			return p;
		});
	}

	rename(playlistId: string, title: string) {
		const norm = this.normId(playlistId);
		const nextTitle = title.trim();
		if (!nextTitle) return;
		this.pendingTitles.set(norm, { title: nextTitle, time: Date.now() });
		this.created = this.created.map((p) => (this.normId(p.id) === norm ? { ...p, title: nextTitle } : p));
		this.playlists = this.playlists.map((p) => (this.normId(p.id) === norm ? { ...p, title: nextTitle } : p));
		clearPickerCache();
	}

	async delete(id: string, beforeApply?: () => void): Promise<boolean> {
		if (inTauri) {
			try {
				await api.deletePlaylist(id);
			} catch (e) {
				console.warn('Failed to delete playlist on account:', e);
				throw e;
			}
		}
		beforeApply?.();
		const norm = this.normId(id);
		const nextCovers = { ...this.covers };
		delete nextCovers[norm];
		delete nextCovers[id];
		this.covers = nextCovers;
		this.serverCovers.delete(norm);
		this.serverCovers.delete(id);
		this.pendingCovers.delete(norm);
		this.pendingTitles.delete(norm);
		this.created = this.created.filter((c) => c.id !== id);
		this.playlists = this.playlists.filter((p) => p.id !== id);
		this.order = this.order.filter((x) => x !== id);
		this.save();
		return true;
	}

	/** The playlists of the signed-in account, "Liked songs" first. Does nothing in a browser (demo playlists). */
	async load() {
		if (!inTauri) return;
		this.loading?.abort();
		const ctl = (this.loading = new AbortController());
		this.isLoading = true;
		this.loadError = false;
		try {
			const now = Date.now();
			for (const [key, val] of this.pendingCovers.entries()) {
				if (now - val.time > 20000) this.pendingCovers.delete(key);
			}
			for (const [key, val] of this.pendingTitles.entries()) {
				if (now - val.time > 20000) this.pendingTitles.delete(key);
			}
			const tiles = await api.library(ctl.signal);
			if (ctl.signal.aborted || this.loading !== ctl) return;
			for (const x of tiles) {
				if (x.cover && (x.kind === 'playlist' || x.id.startsWith('PL') || x.id === 'LM' || x.id === 'VLLM')) {
					this.serverCovers.set(this.normId(x.id), x.cover);
				}
			}
			const own = tiles.filter(
				(x) =>
					(x.kind === 'playlist' || x.id.startsWith('PL') || x.id.startsWith('RD')) &&
					!isAutomaticSystemPlaylist(x)
			);
			const listed: Collection[] = own.map((x) => {
				const norm = this.normId(x.id);
				const custom = this.covers[norm] ?? this.covers[x.id];
				const pending = this.pendingCovers.get(norm);
				let cover: string | undefined;
				if (pending !== undefined) {
					cover = pending.cover ?? undefined;
				} else if (custom !== undefined) {
					cover = custom;
				} else {
					cover = x.cover;
				}
				const pendingTitle = this.pendingTitles.get(norm);
				return {
					id: x.id,
					kind: 'playlist' as const,
					title: pendingTitle ? pendingTitle.title : x.title,
					artist: '',
					hue: x.hue,
					mosaic: x.mosaic,
					tracks: [],
					count: 0,
					cover,
					subtitle: x.subtitle
				};
			});
			this.created = this.created.filter((c) => !listed.some((l) => l.id === c.id) && !isAutomaticSystemPlaylist(c));
			this.playlists = [...this.created, ...listed];
			if (this.order.length) this.applyOrder(this.order);
			preloadCovers(this.playlists, 56, 30);
			preloadCovers(this.playlists, 220, 12);
			// Do not enumerate entire playlists at startup. Displayed pages seed known IDs,
			// and the Add-to-playlist menu reads exact membership when it actually opens.
		} catch (e) {
			// On error or abort, keep existing playlists so the library is never blanked out!
			if (!ctl.signal.aborted && this.loading === ctl && !isAbort(e)) {
				this.loadError = true;
				console.warn('Library load error:', e);
			}
		} finally {
			if (this.loading === ctl) {
				this.loading = null;
				this.isLoading = false;
			}
		}
	}

	/** An explicit retry must reach the service instead of returning a stale successful cache entry. */
	async retry() {
		if (this.isLoading) return;
		api.invalidate('library');
		await this.load();
	}

	/** Signed out or switching accounts: the account's playlists and cached state go away. */
	clear() {
		if (this.reloadTimer !== undefined) {
			clearTimeout(this.reloadTimer);
			this.reloadTimer = undefined;
		}
		this.loading?.abort();
		this.loading = null;
		this.isLoading = false;
		this.loadError = false;
		this.created = [];
		this.pendingCovers.clear();
		this.pendingTitles.clear();
		this.serverCovers.clear();
		// Note: this.order is deliberately preserved so that the user's playlist arrangement preference
		// is never wiped when auth refreshes on startup.
		if (inTauri) this.playlists = [];
		membership.clear();
		clearPickerCache();
	}

	/** Saved ids first, in their saved order; playlists the order doesn't know about stay in front. */
	private applyOrder(ids: string[]) {
		if (ids.length === 0 || this.playlists.length === 0) return;
		const rank = new Map<string, number>();
		ids.forEach((id, i) => {
			rank.set(id, i);
			rank.set(this.normId(id), i);
			rank.set(`VL${this.normId(id)}`, i);
		});
		const getRank = (id: string) => rank.get(id) ?? rank.get(this.normId(id));

		const others = this.playlists.filter((p) => !isAutomaticSystemPlaylist(p));

		const known = others
			.filter((p) => getRank(p.id) !== undefined)
			.sort((a, b) => getRank(a.id)! - getRank(b.id)!);
		const fresh = others.filter((p) => getRank(p.id) === undefined);

		this.playlists = [...fresh, ...known];
	}

	/** Put the playlist `id` at position `to` (live while dragging; call `save` when the drop ends). */
	move(id: string, to: number) {
		const from = this.playlists.findIndex((p) => p.id === id);
		if (from < 0 || from === to) return;
		const next = [...this.playlists];
		const [item] = next.splice(from, 1);
		next.splice(Math.max(0, Math.min(next.length, to)), 0, item);
		this.playlists = next;
	}

	/** Adopts a displayed order (e.g. alphabetical) as the base custom order before dragging so cards never jump. */
	setVisualOrder(visibleOrder: Collection[]) {
		if (visibleOrder.length < 2) return;
		let idx = 0;
		const visibleIds = new Set(visibleOrder.map((p) => p.id));
		this.playlists = this.playlists.map((p) => (visibleIds.has(p.id) ? visibleOrder[idx++] : p));
	}

	isHidden(id: string): boolean {
		const norm = this.normId(id);
		return this.hidden.has(norm) || this.hidden.has(id) || this.hidden.has(`VL${norm}`);
	}

	setHidden(id: string, hide: boolean) {
		if (isAutomaticSystemPlaylist({ id })) return;
		const norm = this.normId(id);
		const next = new Set(this.hidden);
		if (hide) {
			next.add(norm);
			next.add(id);
			next.add(`VL${norm}`);
		} else {
			next.delete(norm);
			next.delete(id);
			next.delete(`VL${norm}`);
		}
		this.hidden = next;
		// With nothing left hidden, there is nothing left to show.
		if (next.size === 0) this.showHidden = false;
		void settings.save({ hiddenPlaylists: [...next] });
	}

	save() {
		this.order = this.playlists.map((p) => p.id);
		void settings.save({
			playlistOrder: this.order,
			playlistCovers: this.covers
		});
	}

	/** Adds a track to one of the user's playlists. False when it is already there. */
	add(playlistId: string, track: Track): boolean {
		const current = this.playlists.find((p) => p.id === playlistId);
		if (!current || current.tracks.some((t) => t.id === track.id)) return false;
		const next = addToCollection(playlistId, track);
		if (!next) return false;
		this.playlists = this.playlists.map((p) => (p.id === playlistId ? next : p));
		return true;
	}

	/** Takes a track out of one of the user's playlists. False when it was not there. */
	remove(playlistId: string, trackId: string): boolean {
		const current = this.playlists.find((p) => p.id === playlistId);
		if (!current || !current.tracks.some((t) => t.id === trackId)) return false;
		const next = removeFromCollection(playlistId, trackId);
		if (!next) return false;
		this.playlists = this.playlists.map((p) => (p.id === playlistId ? next : p));
		return true;
	}

	/**
	 * Makes a playlist on the account (a browser keeps it in the demo list). The new playlist goes first, with
	 * the song it was made for already inside; the account's list is read again a moment later.
	 */
	async make(input: NewPlaylist, track: Track | null, beforeApply?: () => void): Promise<Collection> {
		if (!inTauri) return this.create(input.title);
		const accountEpoch = auth.epoch;
		const id = await api.createPlaylist({ ...input, trackId: track?.id });
		const pl: Collection = { id, kind: 'playlist', title: input.title, artist: '', hue: hueOf(id), tracks: [], count: track ? 1 : 0, subtitle: '' };
		if (accountEpoch !== auth.epoch) return pl;
		beforeApply?.();
		this.created = [pl, ...this.created];
		this.playlists = [pl, ...this.playlists];
		if (track) {
			membership.set(id, track.id, true);
			membership.announce(id, track, true);
		}
		this.save();
		if (this.reloadTimer !== undefined) clearTimeout(this.reloadTimer);
		this.reloadTimer = setTimeout(() => {
			this.reloadTimer = undefined;
			if (accountEpoch !== auth.epoch) return;
			void this.load();
		}, 4000);
		return pl;
	}

	create(title: string): Collection {
		const pl = newPlaylist(title);
		this.playlists = [pl, ...this.playlists];
		this.save();
		return pl;
	}
}

export const library = new Library();
