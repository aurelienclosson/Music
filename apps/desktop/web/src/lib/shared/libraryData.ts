/**
 * Shared Library route configuration and pure data helpers.
 * Keeps tab descriptors, sorting helpers, offline liked-songs fallback, and mobile playlist
 * action-sheet payload construction out of the Library route shell.
 */

import type { MoreView, PageView, Section } from '#lib/shared/api.ts';
import type { Key } from '#lib/shared/i18n.svelte.ts';
import type { Collection, Tile, Track } from '#lib/shared/mock.ts';

export interface LibraryTabDef {
	id: string;
	label: Key;
	section?: Section;
}

export const LIBRARY_TABS: LibraryTabDef[] = [
	{ id: 'playlists', label: 'search.tab.playlists' },
	{ id: 'tracks', label: 'search.tab.tracks' },
	{ id: 'downloads', label: 'library.downloads' },
	{ id: 'albums', label: 'search.tab.albums', section: 'library_albums' },
	{ id: 'artists', label: 'search.tab.artists', section: 'library_artists' },
	{ id: 'profiles', label: 'search.tab.profiles', section: 'library_profiles' },
	{ id: 'podcasts', label: 'search.tab.podcasts', section: 'library_podcasts' }
];

export function sortByTitleIfNeeded<T extends { title: string }>(
	list: readonly T[],
	sort: 'recent' | 'alphabetical',
	collator: Intl.Collator
): T[] {
	if (sort === 'alphabetical') {
		return [...list].sort((a, b) => collator.compare(a.title, b.title));
	}
	return list as T[];
}

export function resolveOfflineLikedFallback(offline: {
	getCollection?: (id: string) => { trackIds: string[] } | null | undefined;
	getTrack?: (id: string) => Track | null;
}): Track[] {
	const offlineLm = offline.getCollection?.('LM');
	if (!offlineLm || !offline.getTrack) return [];
	return offlineLm.trackIds
		.map((tid) => offline.getTrack!(tid))
		.filter((tr): tr is Track => tr !== null);
}

export function buildMobilePlaylistSheetPayload(
	pl: Collection,
	normId: (id: string) => string,
	customCover: (id: string) => string | null | undefined,
	likedLabel: string
) {
	const norm = normId(pl.id);
	const isOwn =
		norm !== 'LM' &&
		norm !== 'SE' &&
		!norm.startsWith('RD') &&
		!norm.startsWith('MPSP');
	return {
		kind: (norm.startsWith('MPSP') ? 'podcast' : 'playlist') as 'podcast' | 'playlist',
		id: pl.id,
		title: norm === 'LM' ? likedLabel : pl.title,
		subtitle: pl.subtitle ?? '',
		hue: pl.hue,
		mosaic: pl.mosaic,
		cover: customCover(pl.id) ?? pl.cover ?? null,
		tracks: pl.tracks,
		isOwnPlaylist: isOwn
	};
}

export function runBrowseSectionFetch(opts: {
	section: Section;
	signal: AbortSignal;
	browse: (section: Section, signal: AbortSignal) => Promise<MoreView>;
	isAbort: (e: unknown) => boolean;
	uniqueTiles: (tiles: Tile[]) => Tile[];
	onData: (view: MoreView, tiles: Tile[]) => void;
	onError: () => void;
	onDone: () => void;
}): void {
	opts
		.browse(opts.section, opts.signal)
		.then((v) => {
			if (opts.signal.aborted) return;
			opts.onData(v, opts.uniqueTiles(v.shelves.flatMap((s) => s.tiles)));
		})
		.catch((e: unknown) => {
			if (!opts.signal.aborted && !opts.isAbort(e)) opts.onError();
		})
		.finally(() => {
			if (!opts.signal.aborted) opts.onDone();
		});
}

export function runLikedTracksFetch(opts: {
	signal: AbortSignal;
	api: {
		page: (kind: 'playlist', id: string, signal: AbortSignal) => Promise<PageView>;
		playlistTracks: (id: string, signal: AbortSignal) => Promise<Track[]>;
		setCached: (key: string, value: PageView) => void;
	};
	membership: {
		reconcile: (id: string, tracks: Track[], order: 'newest-first') => Track[];
		seed: (id: string, ids: string[]) => void;
	};
	offline: {
		getCollection?: (id: string) => { trackIds: string[] } | null | undefined;
		getTrack?: (id: string) => Track | null;
	};
	isAbort: (e: unknown) => boolean;
	hasExisting: () => boolean;
	onFirstPage: (tracks: Track[], continuation: string | null) => void;
	onFullPage: (tracks: Track[]) => void;
	onLoadingMore: (loading: boolean) => void;
	onMoreError: () => void;
	onError: () => void;
	onDone: () => void;
}): void {
	opts.api
		.page('playlist', 'LM', opts.signal)
		.then((v) => {
			if (opts.signal.aborted) return;
			const first = opts.membership.reconcile('LM', v.tracks, 'newest-first');
			opts.membership.seed('LM', first.map((tr) => tr.id));
			opts.onFirstPage(first, v.continuation);
			if (!v.continuation) return;
			opts.onLoadingMore(true);
			void opts.api
				.playlistTracks('LM', opts.signal)
				.then((raw) => {
					if (opts.signal.aborted) return;
					const all = opts.membership.reconcile('LM', raw, 'newest-first');
					opts.membership.seed('LM', all.map((tr) => tr.id));
					if (all.length > 0) {
						opts.onFullPage(all);
						opts.api.setCached('page:playlist:LM', { ...v, tracks: all, continuation: null });
					}
				})
				.catch((e: unknown) => {
					if (!opts.signal.aborted && !opts.isAbort(e)) opts.onMoreError();
				})
				.finally(() => {
					if (!opts.signal.aborted) opts.onLoadingMore(false);
				});
		})
		.catch((e: unknown) => {
			if (!opts.signal.aborted && !opts.isAbort(e) && !opts.hasExisting()) {
				const fallbackTracks = resolveOfflineLikedFallback(opts.offline);
				if (fallbackTracks.length > 0) {
					opts.onFullPage(fallbackTracks);
					return;
				}
				opts.onError();
			}
		})
		.finally(() => {
			if (!opts.signal.aborted) opts.onDone();
		});
}
