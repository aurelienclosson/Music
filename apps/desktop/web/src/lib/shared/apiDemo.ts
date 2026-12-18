/**
 * Browser demo API implementation backed by mock catalog fixtures.
 * Used when running outside Tauri (`pnpm dev` or headless browser previews) so loading,
 * empty, and navigation flows can be exercised deterministically without live credentials.
 */

import { artistHref } from '#lib/shared/links.ts';
import { hueOf } from '#lib/shared/catalog.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import {
	artist as demoArtist,
	collection as demoCollection,
	lyricsDemo,
	quickPicks,
	remixes,
	shelves as demoShelves,
	type Tile
} from '#lib/shared/mock.ts';
import { suggest, type Suggestion } from '#lib/shared/suggest.ts';
import { abortError, type BaseSeaowApi, type ShelfView } from './apiTypes.ts';

/** Simulated network time for the demo data, so the loading state is exercised too. */
const DEMO_LATENCY_MS = 450;

function wait(ms: number, signal?: AbortSignal): Promise<void> {
	return new Promise((resolve, reject) => {
		if (signal?.aborted) return reject(abortError());
		const onAbort = () => {
			clearTimeout(id);
			reject(abortError());
		};
		const id = setTimeout(() => {
			signal?.removeEventListener('abort', onAbort);
			resolve();
		}, ms);
		signal?.addEventListener('abort', onAbort, { once: true });
	});
}

const suggestionTile = (s: Suggestion): Tile => ({
	id: s.href?.split('/').pop() ?? s.title,
	kind: s.kind === 'track' ? 'track' : s.kind,
	title: s.title,
	subtitle: s.subtitle,
	hue: s.hue,
	mosaic: s.mosaic,
	track: s.track
});

const demoPodcasts: Tile[] = [
	{ id: 'MPSP_demo_1', kind: 'playlist', title: 'Ondes Nocturnes', subtitle: 'Seaow Studio', hue: 195 },
	{ id: 'MPSP_demo_2', kind: 'playlist', title: 'Fréquence Synthétique', subtitle: 'Clara & Elio', hue: 265 },
	{ id: 'MPSP_demo_3', kind: 'playlist', title: 'Les Archives du Son', subtitle: 'Radio Horizon', hue: 35 },
	{ id: 'MPSP_demo_4', kind: 'playlist', title: 'Grand Format', subtitle: 'Quotidien Audio', hue: 145 }
];

export const demoApi: BaseSeaowApi = {
	async search(query, signal) {
		await wait(DEMO_LATENCY_MS, signal);
		const hits = suggest(query, 60);
		const of = (kind: Suggestion['kind']) => hits.filter((h) => h.kind === kind).map(suggestionTile);
		const q = query.trim().toLowerCase();
		const podcasts = demoPodcasts.filter((p) => p.title.toLowerCase().includes(q) || p.subtitle.toLowerCase().includes(q));
		return {
			top: hits[0] ? suggestionTile(hits[0]) : podcasts[0] ?? null,
			tracks: hits.flatMap((h) => (h.track ? [h.track] : [])),
			artists: of('artist'),
			albums: of('album'),
			playlists: of('playlist'),
			podcasts,
			episodes: []
		};
	},
	async suggest(query, signal) {
		await wait(120, signal);
		return [...new Set(suggest(query, 8).map((s) => s.title))];
	},
	async home(signal) {
		await wait(DEMO_LATENCY_MS, signal);
		return {
			tracks: [],
			shelves: [
				{ title: t('home.quick'), tiles: [], tracks: quickPicks },
				{ title: t('home.remixes'), tiles: [], tracks: remixes },
				...demoShelves.map((s) => ({ title: s.title, tiles: s.tiles, tracks: null }))
			],
			continuation: null
		};
	},
	async browse(section, signal) {
		await wait(DEMO_LATENCY_MS, signal);
		const shelves: ShelfView[] = demoShelves.map((s) => ({ title: s.title, tiles: s.tiles, tracks: null }));
		if (section === 'charts') return { tracks: [], shelves: [{ title: t('explore.charts'), tiles: [], tracks: quickPicks }], continuation: null };
		if (section === 'podcasts' || section === 'library_podcasts') {
			return {
				tracks: [],
				shelves: [
					{ title: t('search.tab.podcasts'), tiles: demoPodcasts, tracks: null },
					{ title: t('search.tab.episodes'), tiles: [], tracks: quickPicks.slice(0, 6) }
				],
				continuation: null
			};
		}
		if (section === 'library_artists' || section === 'library_profiles') {
			return {
				tracks: [],
				shelves: [
					{
						title: t('search.tab.artists'),
						tiles: ['Aster', 'Nova', 'Lune', 'Orion', 'Kalia', 'Mira', 'Sable', 'Elio'].map((name, i) => ({
							id: name.toLowerCase(),
							kind: 'artist' as const,
							title: name,
							subtitle: t('kind.artist'),
							hue: (i * 45 + 15) % 360
						})),
						tracks: null
					}
				],
				continuation: null
			};
		}
		return { tracks: [], shelves: section === 'new' ? shelves.slice(0, 1) : shelves, continuation: null };
	},
	async library() {
		return [];
	},
	async createPlaylist() {
		throw new Error('demo');
	},
	async deletePlaylist() {},
	async page(kind, id, signal) {
		await wait(DEMO_LATENCY_MS, signal);
		if (kind === 'profile') {
			return { id, kind, title: '', byline: '', stats: '', description: '', cover: null, hue: hueOf(id), tracks: [], shelves: [], continuation: null };
		}
		if (kind === 'artist') {
			const a = demoArtist(id);
			return {
				id,
				kind,
				title: a.name,
				byline: '',
				stats: '',
				description: '',
				cover: null,
				hue: a.hue,
				tracks: a.popular,
				shelves: [
					{ title: t('search.tab.albums'), tiles: a.albums, tracks: null },
					{ title: 'Singles', tiles: a.albums.slice(0, 2).map((x, i) => ({ ...x, id: `s-${x.id}`, title: ['Lueur', 'Marée'][i], subtitle: 'Single · 2023' })), tracks: null }
				],
				continuation: null
			};
		}
		const c = demoCollection(id);
		return {
			id,
			kind,
			title: c.title,
			byline: c.artist,
			bylineHref: kind === 'album' ? artistHref(c.artist) : undefined,
			stats: '',
			description: '',
			cover: c.cover ?? null,
			hue: c.hue,
			mosaic: c.mosaic,
			tracks: c.tracks,
			shelves: [],
			count: c.count,
			...(kind === 'playlist' ? { addedOrder: id.replace(/^VL/, '') === 'LM' ? ('newest-first' as const) : ('oldest-first' as const) } : {}),
			continuation: null
		};
	},
	async more() {
		return { tracks: [], shelves: [], continuation: null };
	},
	async history(signal) {
		await wait(DEMO_LATENCY_MS, signal);
		return [
			{ title: t('history.today'), tiles: [], tracks: quickPicks.slice(0, 5) },
			{ title: t('history.yesterday'), tiles: [], tracks: remixes.slice(0, 6) },
			{ title: t('history.thisWeek'), tiles: [], tracks: quickPicks.slice(5, 11) }
		];
	},
	async lyrics(_id, signal) {
		await wait(DEMO_LATENCY_MS, signal);
		return { lines: lyricsDemo.map((text, i) => ({ text, startMs: i * 6000 })), synced: true, source: null };
	},
	async playlistsFor() {
		return [];
	},
	async playlistIds() {
		return [];
	},
	async playlistTracks(playlist: string) {
		return [...demoCollection(playlist).tracks];
	},
	async editPlaylist() {},
	async addTracksToPlaylist(_playlist, ids) {
		return ids.length;
	},
	async updatePlaylist() {},
	async innertube() {
		return {};
	},
	async setPlaylistCover() {},
	async saveToLibrary() {},
	async toggleSubscribe() {}
};
