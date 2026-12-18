/**
 * Primary UI-to-catalog API facade for Seaow Music.
 * Routes calls to the Rust client (`apps/desktop/shell/src/shared/ytm`) via Tauri IPC when running
 * inside the app, or to the browser demo fixtures (`apiDemo.ts`) in standalone web dev mode,
 * wrapped with locale-scoped SWR caching (`apiCache.ts`).
 */

import { artistHref } from '#lib/shared/links.ts';
import { hueOf, preloadCovers, tilesOf, toTile, toTrack, type Entry, type PageData, type SearchData } from '#lib/shared/catalog.ts';
import { i18n, t } from '#lib/shared/i18n.svelte.ts';
import { inTauri } from '#lib/shared/settings.ts';
import { notifyOfflineCollectionChanged } from '#lib/shared/offlineSync.ts';
import {
	clearCache,
	getCached,
	getCacheEpoch,
	invalidate,
	queueWarmPages,
	setCached,
	subscribe,
	swrFetch
} from './apiCache.ts';
import { demoApi } from './apiDemo.ts';
import {
	isAbort,
	normPlaylistId,
	raceAbort,
	sectionKeys,
	type BaseSeaowApi,
	type Lyrics,
	type MoreView,
	type NewPlaylist,
	type PageKind,
	type PageView,
	type PlaylistChoice,
	type PlaylistUpdate,
	type SeaowApi,
	type SearchResults,
	type Section,
	type ShelfView
} from './apiTypes.ts';

export {
	clearCache,
	getCached,
	invalidate,
	isAbort,
	raceAbort,
	sectionKeys,
	setCached,
	subscribe,
	type BaseSeaowApi,
	type Lyrics,
	type MoreView,
	type NewPlaylist,
	type PageKind,
	type PageView,
	type PlaylistChoice,
	type PlaylistUpdate,
	type SeaowApi,
	type SearchResults,
	type Section,
	type ShelfView
};

async function call<T>(command: string, args: Record<string, unknown>, signal?: AbortSignal): Promise<T> {
	const lang = i18n.locale;
	const { invoke } = await import('@tauri-apps/api/core');
	return raceAbort(invoke<T>(command, { ...args, lang }), signal);
}

/** Songs/episodes only: shown as a list. Anything else: shown as cards. */
function shelfOf(title: string, entries: Entry[]): ShelfView | null {
	if (!entries || entries.length === 0) return null;
	const isCardShelf = entries.some(
		(e) => e.kind === 'album' || e.kind === 'playlist' || e.kind === 'artist' || e.kind === 'podcast' || e.kind === 'profile'
	);
	const tracks = isCardShelf ? null : entries.filter((e) => e.id).map(toTrack);
	const tiles = tilesOf(entries);
	if (tiles.length === 0 && (!tracks || tracks.length === 0)) return null;
	if (tiles.length > 0) preloadCovers(tiles, 220, 12);
	if (tracks && tracks.length > 0) preloadCovers(tracks, 56, 12);
	return { title, tiles, tracks: tracks && tracks.length > 0 ? tracks : null };
}

const shelvesOf = (shelves?: PageData['shelves']): ShelfView[] => (shelves ?? []).flatMap((s) => shelfOf(s.title, s.entries) ?? []);

function moreView(d: PageData): MoreView {
	const tracks = (d.tracks ?? []).filter((e) => e.kind === 'track' || e.kind === 'episode').map(toTrack);
	if (tracks.length > 0) preloadCovers(tracks, 56, 20);
	return { tracks, shelves: shelvesOf(d.shelves), continuation: d.continuation ?? null };
}

function pageView(kind: PageKind, id: string, d: PageData): PageView {
	const h = d.header;
	if (h?.cover) preloadCovers([{ cover: h.cover }], 320, 1);
	const addedOrder =
		kind === 'playlist'
			? id.replace(/^VL/, '') === 'LM' || h?.order !== 'oldest-first'
				? 'newest-first'
				: 'oldest-first'
			: undefined;
	return {
		id,
		kind,
		title: h?.title ?? '',
		byline: kind === 'artist' || kind === 'profile' ? '' : (h?.artist ?? ''),
		bylineHref: kind === 'artist' || kind === 'profile' || !h?.artistId || !h?.artist ? undefined : artistHref(h.artist, h.artistId),
		subtitle: h?.subtitle ?? '',
		stats: h?.stats ?? '',
		description: h?.description ?? '',
		cover: h?.cover ?? null,
		hue: hueOf(id),
		...(addedOrder ? { addedOrder } : {}),
		...(kind === 'artist' && d.songsPlaylistId ? { songsPlaylistId: d.songsPlaylistId } : {}),
		...(h?.audioPlaylistId ? { audioPlaylistId: h.audioPlaylistId } : {}),
		...(typeof h?.inLibrary === 'boolean' ? { inLibrary: h.inLibrary } : {}),
		...(typeof h?.subscribed === 'boolean' ? { subscribed: h.subscribed } : {}),
		...moreView(d)
	};
}

const tauriApi: BaseSeaowApi = {
	async search(query, signal) {
		const d = await call<SearchData>('ytm_search', { query }, signal);
		const of = (kind: Entry['kind']) => d.entries.filter((e) => e.kind === kind);
		const tracks = of('track').map(toTrack);
		const episodes = of('episode').map(toTrack);
		const artists = tilesOf(of('artist'));
		const albums = tilesOf(of('album'));
		const playlists = tilesOf(of('playlist'));
		const podcasts = tilesOf(of('podcast'));
		preloadCovers(tracks, 56, 10);
		preloadCovers([...artists, ...albums, ...playlists, ...podcasts], 220, 16);
		return {
			top: d.top ? toTile(d.top) : null,
			tracks,
			artists,
			albums,
			playlists,
			podcasts,
			episodes
		};
	},
	suggest: (query, signal) => call<string[]>('ytm_suggest', { query }, signal),
	async home(signal) {
		return moreView(await call<PageData>('ytm_home', {}, signal));
	},
	async browse(section, signal) {
		const view = moreView(await call<PageData>('ytm_browse', { section }, signal));
		// A grid has no title of its own: it takes the one of the page.
		return { ...view, shelves: view.shelves.map((s) => (s.title ? s : { ...s, title: t(sectionKeys[section]) })) };
	},
	async library(signal) {
		const items = tilesOf((await call<Entry[]>('ytm_library', {}, signal)).filter((e) => e.kind === 'playlist' || e.kind === 'podcast'));
		preloadCovers(items, 56, 30);
		preloadCovers(items, 220, 12);
		return items;
	},
	createPlaylist: ({ title, description, privacy, trackId }) => call<string>('ytm_playlist_create', { title, description, privacy, id: trackId }),
	deletePlaylist: (id: string) => call<void>('ytm_playlist_delete', { id }),
	async page(kind, id, signal) {
		return pageView(kind, id, await call<PageData>('ytm_page', { kind, id }, signal));
	},
	async more(token, signal) {
		return moreView(await call<PageData>('ytm_continue', { token }, signal));
	},
	async history(signal) {
		const page = await call<PageData>('ytm_history', {}, signal);
		return (page.shelves ?? [])
			.map((s) => ({
				title: s.title,
				tiles: tilesOf(s.entries),
				tracks: (s.entries ?? []).filter((e) => e.id).map(toTrack)
			}))
			.filter((s) => (s.tracks?.length ?? 0) > 0);
	},
	lyrics: (id, signal) => call<Lyrics>('ytm_lyrics', { id }, signal),
	playlistsFor: (id, signal) => call<PlaylistChoice[]>('ytm_playlists_for', { id }, signal),
	playlistIds: (playlist) => call<string[]>('ytm_playlist_ids', { playlist }),
	async playlistTracks(playlist, signal) {
		const entries = await call<Entry[]>('ytm_playlist_tracks', { playlist }, signal);
		return entries.map(toTrack);
	},
	editPlaylist: async (playlist, id, add, allowDuplicate, setVideoId) => {
		await call('ytm_playlist_edit', { playlist, id, add, allowDuplicate, setVideoId });
	},
	addTracksToPlaylist: (playlist, ids) => call<number>('ytm_playlist_add_tracks', { playlist, ids }),
	updatePlaylist: async (playlistId, update) => {
		await call('ytm_playlist_update', {
			playlistId,
			title: update.title,
			description: update.description
		});
	},
	innertube: (endpoint, body, options) =>
		call<Record<string, unknown>>(
			'ytm_innertube',
			{
				endpoint,
				body,
				invalidatePlaylist: options?.invalidatePlaylist,
				invalidateLibrary: options?.invalidateLibrary
			},
			options?.signal
		),
	setPlaylistCover: async (playlistId, imageData) => {
		await call('ytm_playlist_set_cover', { playlistId, imageData });
	},
	saveToLibrary: async (playlistId, save) => {
		await tauriApi.innertube(
			save ? 'like/like' : 'like/removelike',
			{ target: { playlistId: normPlaylistId(playlistId) } },
			{ invalidateLibrary: true }
		);
	},
	toggleSubscribe: async (channelId, subscribe) => {
		await tauriApi.innertube(
			subscribe ? 'subscription/subscribe' : 'subscription/unsubscribe',
			{ channelIds: [channelId] },
			{ invalidateLibrary: true }
		);
	}
};

export function prefetchRoute(href: string): void {
	if (!href || href.startsWith('http') || href.startsWith('#') || href.startsWith('mailto:')) return;
	const silent = (p: Promise<unknown>) => void p.catch(() => {});
	try {
		const url = new URL(href, 'http://localhost');
		if (url.origin !== 'http://localhost') return;
		const path = url.pathname;
		if (path === '/') {
			silent(api.home());
		} else if (path === '/explore') {
			silent(api.browse('explore'));
		} else if (path === '/browse/new') {
			silent(api.browse('new'));
		} else if (path === '/browse/charts') {
			silent(api.browse('charts'));
		} else if (path.startsWith('/browse/')) {
			const sec = path.slice('/browse/'.length) as Section;
			if (Object.prototype.hasOwnProperty.call(sectionKeys, sec)) silent(api.browse(sec));
		} else if (path === '/library') {
			silent(api.library());
			silent(api.page('playlist', 'LM'));
		} else if (path === '/history') {
			silent(api.history());
		} else if (path.startsWith('/playlist/')) {
			const id = decodeURIComponent(path.slice('/playlist/'.length));
			if (id) silent(api.page('playlist', id));
		} else if (path.startsWith('/album/')) {
			const id = decodeURIComponent(path.slice('/album/'.length));
			if (id) silent(api.page('album', id));
		} else if (path.startsWith('/artist/')) {
			const id = decodeURIComponent(path.slice('/artist/'.length));
			if (id) silent(api.page('artist', id));
		} else if (path.startsWith('/profile/')) {
			const id = decodeURIComponent(path.slice('/profile/'.length));
			if (/^UC[A-Za-z0-9_-]{22}$/.test(id)) silent(api.page('profile', id));
		}
	} catch {
		// Ignore invalid URLs
	}
}

function wrapWithCache(base: BaseSeaowApi): SeaowApi {
	return {
		search: (query, signal) => swrFetch(`search:${query}`, (s) => base.search(query, s), signal),
		suggest: (query, signal) => swrFetch(`suggest:${query}`, (s) => base.suggest(query, s), signal),
		async home(signal, bypassCache) {
			const epoch = getCacheEpoch();
			const locale = i18n.locale;
			const view = await swrFetch('home', (s) => base.home(s), signal, bypassCache);
			queueWarmPages(
				(['explore', 'charts', 'podcasts'] as const).map((section) => ({
					key: `browse:${section}`,
					fetch: () => api.browse(section)
				})),
				epoch,
				locale
			);
			return view;
		},
		browse: (section, signal) => swrFetch(`browse:${section}`, (s) => base.browse(section, s), signal),
		async library(signal) {
			const epoch = getCacheEpoch();
			const locale = i18n.locale;
			const items = await swrFetch('library', (s) => base.library(s), signal);
			queueWarmPages(
				items
					.filter((item) => item.kind === 'playlist' && item.id)
					.slice(0, 4)
					.map((item) => {
						const id = normPlaylistId(item.id);
						return { key: `page:playlist:${id}`, fetch: () => api.page('playlist', id) };
					}),
				epoch,
				locale
			);
			return items;
		},
		page: (kind, id, signal) => {
			const normId = kind === 'playlist' ? normPlaylistId(id) : id;
			return swrFetch(`page:${kind}:${normId}`, (s) => base.page(kind, normId, s), signal);
		},
		history: (signal) => swrFetch('history', (s) => base.history(s), signal),
		playlistTracks: (playlist, signal) => {
			const normId = normPlaylistId(playlist);
			return swrFetch(`playlistTracks:${normId}`, (s) => base.playlistTracks(normId, s), signal);
		},
		playlistIds: (playlist) => {
			const normId = normPlaylistId(playlist);
			return swrFetch(`playlistIds:${normId}`, () => base.playlistIds(normId));
		},
		playlistsFor: (id, signal) => swrFetch(`playlistsFor:${id}`, (s) => base.playlistsFor(id, s), signal),
		lyrics: (id, signal) => swrFetch(`lyrics:${id}`, (s) => base.lyrics(id, s), signal),
		more: (token, signal) => base.more(token, signal),

		async createPlaylist(input) {
			const res = await base.createPlaylist(input);
			invalidate('library');
			invalidate('browse:library');
			return res;
		},
		async deletePlaylist(id) {
			const normId = normPlaylistId(id);
			await base.deletePlaylist(id);
			invalidate(`page:playlist:${normId}`);
			invalidate(`playlistTracks:${normId}`);
			invalidate(`playlistIds:${normId}`);
			invalidate('library');
			invalidate('browse:library');
		},
		async editPlaylist(playlist, id, add, allowDuplicate, setVideoId) {
			const normId = normPlaylistId(playlist);
			const epoch = getCacheEpoch();
			await base.editPlaylist(playlist, id, add, allowDuplicate, setVideoId);
			invalidate(`page:playlist:${normId}`);
			invalidate(`playlistTracks:${normId}`);
			invalidate(`playlistIds:${normId}`);
			invalidate('playlistsFor:');
			invalidate('library');
			invalidate('browse:library');
			if (epoch === getCacheEpoch()) notifyOfflineCollectionChanged(normId);
		},
		async addTracksToPlaylist(playlist, ids) {
			const normId = normPlaylistId(playlist);
			const epoch = getCacheEpoch();
			const res = await base.addTracksToPlaylist(playlist, ids);
			invalidate(`page:playlist:${normId}`);
			invalidate(`playlistTracks:${normId}`);
			invalidate(`playlistIds:${normId}`);
			invalidate('playlistsFor:');
			if (res > 0 && epoch === getCacheEpoch()) notifyOfflineCollectionChanged(normId);
			return res;
		},
		async updatePlaylist(playlistId, update) {
			const normId = normPlaylistId(playlistId);
			await base.updatePlaylist(playlistId, update);
			invalidate(`page:playlist:${normId}`);
			invalidate('library');
			invalidate('browse:library');
			invalidate('playlistsFor:');
		},
		async innertube(endpoint, body, options) {
			const res = await base.innertube(endpoint, body, options);
			if (options?.invalidatePlaylist) {
				const normId = normPlaylistId(options.invalidatePlaylist);
				invalidate(`page:playlist:${normId}`);
				invalidate(`playlistTracks:${normId}`);
				invalidate(`playlistIds:${normId}`);
				invalidate('playlistsFor:');
			}
			if (options?.invalidateLibrary) {
				invalidate('library');
				invalidate('browse:library');
			}
			return res;
		},
		async setPlaylistCover(playlistId, imageData) {
			const normId = normPlaylistId(playlistId);
			await base.setPlaylistCover(playlistId, imageData);
			invalidate(`page:playlist:${normId}`);
			invalidate('library');
			invalidate('browse:library');
		},
		async saveToLibrary(playlistId, save) {
			const normId = normPlaylistId(playlistId);
			await base.saveToLibrary(normId, save);
			invalidate(`page:playlist:${normId}`);
			invalidate('page:album:');
			invalidate('library');
			invalidate('browse:library');
		},
		async toggleSubscribe(channelId, subscribe) {
			await base.toggleSubscribe(channelId, subscribe);
			invalidate(`page:artist:${channelId}`);
			invalidate('browse:library');
		},

		getCached,
		setCached,
		subscribe,
		invalidate,
		clearCache,
		prefetchRoute
	};
}

export const api: SeaowApi = wrapWithCache(inTauri ? tauriApi : demoApi);
