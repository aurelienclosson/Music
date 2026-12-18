/**
 * Shared Seaow Music API contracts, section i18n keys, playlist ID normalization,
 * and AbortSignal helpers used by both Tauri IPC and browser demo clients.
 */

import type { Tile, Track } from '#lib/shared/mock.ts';

export interface SearchResults {
	/** Best single match, shown first on the "all" view. */
	top: Tile | null;
	tracks: Track[];
	artists: Tile[];
	albums: Tile[];
	playlists: Tile[];
	podcasts: Tile[];
	episodes: Track[];
}

/** A row of the home page or of an artist page: tiles, or a list of tracks when it is only songs. */
export interface ShelfView {
	title: string;
	tiles: Tile[];
	tracks: Track[] | null;
}

export type PageKind = 'album' | 'playlist' | 'artist' | 'profile';

/** The pages of the Explore area and Library sections. */
export type Section =
	| 'explore'
	| 'new'
	| 'charts'
	| 'podcasts'
	| 'library'
	| 'library_playlists'
	| 'library_albums'
	| 'library_artists'
	| 'library_profiles'
	| 'library_podcasts';

/** An album, playlist or artist page, ready to show. */
export interface PageView {
	id: string;
	kind: PageKind;
	title: string;
	byline: string;
	bylineHref?: string;
	subtitle?: string;
	stats: string;
	description: string;
	cover: string | null;
	hue: number;
	mosaic?: number[];
	tracks: Track[];
	shelves: ShelfView[];
	/** Number of tracks when it differs from `tracks.length` (demo playlists). */
	count?: number;
	/** For playlists: whether the server returned tracks newest-first or oldest-first. */
	addedOrder?: 'newest-first' | 'oldest-first';
	/** For artists: full Songs playlist ID used to fetch all artist songs across continuation pages. */
	songsPlaylistId?: string | null;
	/** For albums: underlying YouTube Music playlist ID (`OLAK5uy_...`) used to save/remove the album in Library. */
	audioPlaylistId?: string | null;
	/** For albums and public playlists: whether the item is currently saved in the user's Library. */
	inLibrary?: boolean | null;
	/** For artists: whether the user is currently subscribed to this artist channel. */
	subscribed?: boolean | null;
	/** Pass to `more` to get the rest of a long list. */
	continuation: string | null;
}

export interface MoreView {
	tracks: Track[];
	shelves: ShelfView[];
	continuation: string | null;
}

/** The lyrics of a track: timed (karaoke) when the service has the timings, plain text otherwise. */
export interface Lyrics {
	lines: { text: string; startMs?: number | null; endMs?: number | null }[];
	synced: boolean;
	source?: string | null;
}

/** What a new playlist is made of. */
export interface NewPlaylist {
	title: string;
	description: string;
	privacy: 'PRIVATE' | 'UNLISTED' | 'PUBLIC';
	/** A first song, put in the playlist as it is created. */
	trackId?: string;
}

/** Metadata updates for an existing user playlist. */
export interface PlaylistUpdate {
	title?: string;
	description?: string;
}

/** A playlist the account can add a song to, and whether it already holds it. */
export interface PlaylistChoice {
	id: string;
	title: string;
	contains: boolean;
}

export interface SeaowApi {
	search(query: string, signal?: AbortSignal): Promise<SearchResults>;
	/** What people searching for the same start typed next (query texts). */
	suggest(query: string, signal?: AbortSignal): Promise<string[]>;
	home(signal?: AbortSignal, bypassCache?: boolean): Promise<MoreView>;
	browse(section: Section, signal?: AbortSignal): Promise<MoreView>;
	/** Every playlist of the account's library (the first answer and each continuation of it). */
	library(signal?: AbortSignal): Promise<Tile[]>;
	/** Creates a playlist on the account and gives its id. */
	createPlaylist(input: NewPlaylist): Promise<string>;
	/** Deletes a playlist of the account. */
	deletePlaylist(id: string): Promise<void>;
	page(kind: PageKind, id: string, signal?: AbortSignal): Promise<PageView>;
	more(token: string, signal?: AbortSignal): Promise<MoreView>;
	/** What the account listened to, one shelf per period (empty when signed out). */
	history(signal?: AbortSignal): Promise<ShelfView[]>;
	/** The lyrics of a track (no lines when the service has none). */
	lyrics(id: string, signal?: AbortSignal): Promise<Lyrics>;
	/** The playlists a song can go to (the demo playlists live in library.svelte.ts instead). */
	playlistsFor(id: string, signal?: AbortSignal): Promise<PlaylistChoice[]>;
	/** The ids of every song a playlist of the account holds (read from its own pages). */
	playlistIds(playlist: string): Promise<string[]>;
	/** All tracks of a playlist across all continuation pages. */
	playlistTracks(playlist: string, signal?: AbortSignal): Promise<Track[]>;
	/** Adds a song to a playlist of the account, or takes it out. */
	/** With allowDuplicate the song is added even if the playlist already holds it; otherwise a refused duplicate fails with "duplicate". */
	editPlaylist(playlist: string, id: string, add: boolean, allowDuplicate?: boolean, setVideoId?: string): Promise<void>;
	/** Adds multiple tracks to a playlist of the account in fast batches. Returns count of tracks added. */
	addTracksToPlaylist(playlist: string, ids: string[]): Promise<number>;
	/** Renames a user playlist and/or updates its description on YouTube Music. */
	updatePlaylist(playlistId: string, update: PlaylistUpdate): Promise<void>;
	/** Extensible allowlisted InnerTube call for signed OTA UI features. */
	innertube(
		endpoint: string,
		body: Record<string, unknown>,
		options?: { invalidatePlaylist?: string; invalidateLibrary?: boolean; signal?: AbortSignal }
	): Promise<Record<string, unknown>>;
	/** Sets or removes the custom playlist cover image and synchronises it with YouTube Music. */
	setPlaylistCover(playlistId: string, imageData: string | null): Promise<void>;
	/** Saves or removes an album (via its audioPlaylistId) or public playlist in YouTube Music's Library. */
	saveToLibrary(playlistId: string, save: boolean): Promise<void>;
	/** Subscribes or unsubscribes to an artist channel on YouTube Music. */
	toggleSubscribe(channelId: string, subscribe: boolean): Promise<void>;
	/** Synchronously peek cached data if present. */
	getCached<T>(key: string): T | undefined;
	/** Manually store or update data in the client cache. */
	setCached<T>(key: string, data: T): void;
	/** Subscribe to cache updates (e.g. background revalidations). */
	subscribe<T>(key: string, fn: (data: T) => void): () => void;
	/** Invalidate cache entries matching a pattern or key string/regex. */
	invalidate(pattern?: string | RegExp): void;
	/** Clear all cached entries. */
	clearCache(): void;
	/** Prefetch route data into the cache on hover. */
	prefetchRoute(href: string): void;
}

export type BaseSeaowApi = Omit<
	SeaowApi,
	'getCached' | 'setCached' | 'subscribe' | 'invalidate' | 'clearCache' | 'prefetchRoute'
>;

export const sectionKeys = {
	explore: 'nav.explore',
	new: 'explore.new',
	charts: 'explore.charts',
	podcasts: 'search.tab.podcasts',
	library: 'library.title',
	library_playlists: 'search.tab.playlists',
	library_albums: 'search.tab.albums',
	library_artists: 'search.tab.artists',
	library_profiles: 'search.tab.profiles',
	library_podcasts: 'search.tab.podcasts'
} as const;

export const normPlaylistId = (id: string) => (id.startsWith('VL') ? id.slice(2) : id);

export const abortError = () => new DOMException('Aborted', 'AbortError');

export const isAbort = (e: unknown) => e instanceof DOMException && e.name === 'AbortError';

/** A pending call stops waiting as soon as it is cancelled (the request itself may still finish). */
export function raceAbort<T>(promise: Promise<T>, signal?: AbortSignal): Promise<T> {
	if (!signal) return promise;
	return new Promise((resolve, reject) => {
		const onAbort = () => reject(abortError());
		if (signal.aborted) onAbort();
		else signal.addEventListener('abort', onAbort, { once: true });
		promise.then(
			(value) => {
				signal.removeEventListener('abort', onAbort);
				resolve(value);
			},
			(error: unknown) => {
				signal.removeEventListener('abort', onAbort);
				reject(error);
			}
		);
	});
}
