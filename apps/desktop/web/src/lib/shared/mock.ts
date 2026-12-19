// Placeholder data until the YouTube Music client exists. Nothing here comes from the network.

import { inTauri } from '#lib/shared/settings.ts';

export type Kind = 'album' | 'playlist';

export interface Track {
	id: string;
	title: string;
	artist: string;
	album: string;
	/** Seconds. */
	duration: number;
	hue: number;
	explicit?: boolean;
	/** Artwork address; without it the cover is drawn from hue. */
	cover?: string;
	artistId?: string;
	/** Every credited artist, each with its own page (rtist is their names joined). */
	artists?: { name: string; id?: string }[];
	albumId?: string;
	/** Playlist-item identifier (`playlistSetVideoId`) used for reliable removal from user playlists. */
	setVideoId?: string;
}

export interface Collection {
	id: string;
	kind: Kind;
	title: string;
	artist: string;
	hue: number;
	tracks: Track[];
	/** Shown in the sidebar and library; independent from `tracks.length` for the demo. */
	count: number;
	/** Four hues drawn as a 2×2 mosaic, like a playlist built from several albums. */
	mosaic?: number[];
	/** Artwork address (playlists of the account); without it the cover is drawn from hue. */
	cover?: string;
	/** Replaces the track count in the sidebar when the count is not known (account playlists). */
	subtitle?: string;
}

/** What a tile opens: an album, playlist or artist page, or (track) plays right away. */
export type TileKind = Kind | 'artist' | 'track';

export interface Tile {
	id: string;
	kind: TileKind;
	title: string;
	subtitle: string;
	hue: number;
	mosaic?: number[];
	cover?: string;
	/** Set when the tile is a track. */
	track?: Track;
}

export interface Shelf {
	title: string;
	tiles: Tile[];
}

export type Plan = 'free' | 'premium' | 'ultra';

/** Demo account plan labels used when running outside the native Tauri shell. */
export const planLabel: Record<Plan, string | null> = { free: null, premium: 'Premium', ultra: 'ULTRA' };

/** Signed out in the app until sign-in exists; the demo account stands in for it in a browser. */
export const account: { name: string; plan: Plan } = inTauri ? { name: '', plan: 'free' } : { name: 'Aurélien', plan: 'premium' };

export const slug = (s: string) =>
	s
		.toLowerCase()
		.normalize('NFD')
		.replace(/[\u0300-\u036f]/g, '')
		.replace(/[^a-z0-9]+/g, '-')
		.replace(/^-|-$/g, '');

export function fmt(seconds: number): string {
	const s = Math.max(0, Math.floor(seconds));
	if (s >= 3600) {
		const h = Math.floor(s / 3600);
		const m = Math.floor((s % 3600) / 60);
		return `${h}:${String(m).padStart(2, '0')}:${String(s % 60).padStart(2, '0')}`;
	}
	return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

const registry = new Map<string, Collection>();

const words = [
	'Lueur', 'Dérive', 'Quartz', 'Minuit', 'Écho', 'Brume', 'Sillage', 'Cobalt',
	'Vertige', 'Aube', 'Mirage', 'Falaise', 'Néon', 'Orage', 'Satellite', 'Velours'
];
export const artists = ['Aster', 'Nova', 'Lune', 'Orion', 'Kalia', 'Mira', 'Sable', 'Elio', 'Noé', 'Ilya'];

function makeTracks(id: string, album: string, artist: string | null, hue: number, count: number): Track[] {
	return Array.from({ length: count }, (_, i) => {
		const seed = i * 7 + id.length * 13;
		return {
			id: `${id}_${i}`,
			title: `${words[seed % words.length]}${i % 3 === 0 ? '' : ` ${words[(seed + 5) % words.length].toLowerCase()}`}`,
			artist: artist ?? artists[seed % artists.length],
			album,
			duration: 150 + ((seed * 37) % 120),
			hue: (hue + i * 29) % 360,
			explicit: seed % 5 === 0
		};
	});
}

function register(c: Omit<Collection, 'tracks'> & { tracks?: Track[] }): Collection {
	const full: Collection = {
		...c,
		tracks:
			c.tracks ??
			makeTracks(c.id, c.title, c.kind === 'album' ? c.artist : null, c.hue, c.kind === 'album' ? 10 : 16)
	};
	registry.set(full.id, full);
	return full;
}

const mosaic = (h: number) => [h, (h + 70) % 360, (h + 160) % 360, (h + 230) % 360];

/** The user's playlists, as listed in the sidebar. */
const likedCollection = register({ id: 'liked', kind: 'playlist', title: 'Titres aimés', artist: account.name, hue: 260, count: 16, mosaic: mosaic(12) });
registry.set('LM', { ...likedCollection, id: 'LM' });

export const playlists: Collection[] = [
	register({ id: 'on-repeat', kind: 'playlist', title: 'En boucle', artist: account.name, hue: 345, count: 16, mosaic: mosaic(345) }),
	likedCollection,
	register({ id: 'pl-1', kind: 'playlist', title: 'Nuits blanches', artist: account.name, hue: 220, count: 16, mosaic: mosaic(200) }),
	register({ id: 'pl-2', kind: 'playlist', title: 'Route 66', artist: account.name, hue: 28, count: 16, mosaic: mosaic(30) }),
	register({ id: 'pl-3', kind: 'playlist', title: 'Focus profond', artist: account.name, hue: 160, count: 16, mosaic: mosaic(150) }),
	register({ id: 'pl-4', kind: 'playlist', title: 'Réveil doux', artist: account.name, hue: 190, count: 16, mosaic: mosaic(95) }),
	register({ id: 'pl-5', kind: 'playlist', title: 'Salle de sport', artist: account.name, hue: 0, count: 16, mosaic: mosaic(320) }),
	register({ id: 'pl-6', kind: 'playlist', title: 'Dimanche', artist: account.name, hue: 48, count: 16, mosaic: mosaic(55) })
];

export const moods = [
	'Tout', 'Podcasts', 'Détente', 'Sommeil', 'Triste', 'Énergie', 'Bonne humeur',
	'Fête', 'Pour la route', 'Romance', 'Concentration', 'Sport'
];

const albumSources: [string, string][] = [
	['Horizon', 'Aster'], ['Ciel de verre', 'Nova'], ['Marées', 'Lune'], ['Étincelles', 'Orion'],
	['Hautes eaux', 'Kalia'], ['Lignes de fuite', 'Mira'], ['Désert rouge', 'Sable'], ['Papier', 'Elio']
];

const newReleaseSources: [string, string][] = [
	['Nébuleuse', 'Noé'], ['Solstice d’hiver', 'Ilya'], ['Cristal noir', 'Aster'], ['Équinoxe', 'Lune'],
	['Aurore boréale', 'Nova'], ['Traversée', 'Kalia'], ['Poussière d’or', 'Orion'], ['Silhouettes', 'Mira']
];

// One of the demo songs is a duet, to exercise one link per artist.
export const quickPicks: Track[] = makeTracks('quick', 'Horizon', null, 12, 12).map((t, i) => {
	const album = albumSources[i % albumSources.length][0];
	return i === 1
		? { ...t, album, artist: `${t.artist}, Nova`, artists: [{ name: t.artist }, { name: 'Nova' }] }
		: { ...t, album };
});
export const remixes: Track[] = makeTracks('remix', 'Ciel de verre', null, 200, 12).map((t, i) => ({
	...t,
	album: albumSources[(i + 2) % albumSources.length][0],
	title: `${t.title} (${['Slowed', 'Remix', 'Sped Up', 'Live', 'Acoustique'][i % 5]})`
}));

function albumTiles(sources: [string, string][], offset: number): Tile[] {
	return sources.map(([title, artist], i) => {
		const id = `al-${offset}-${i}`;
		const hue = (offset * 47 + i * 41) % 360;
		register({ id, kind: 'album', title, artist, hue, count: 10 });
		return { id, kind: 'album', title, subtitle: `Album · ${artist}`, hue };
	});
}

export const shelves: Shelf[] = [
	{ title: 'Albums pour vous', tiles: albumTiles(albumSources, 2) },
	{ title: 'Nouveautés', tiles: albumTiles(newReleaseSources, 5) }
];

/** Adds a track to the end of a collection and returns the updated collection (a new object, so state notices). */
export function addToCollection(id: string, track: Track): Collection | undefined {
	const c = registry.get(id);
	if (!c) return undefined;
	const next: Collection = { ...c, tracks: [...c.tracks, track], count: c.count + 1 };
	registry.set(id, next);
	return next;
}

/** Takes a track out of a playlist (every copy of it). */
export function removeFromCollection(id: string, trackId: string): Collection | undefined {
	const c = registry.get(id);
	if (!c) return undefined;
	const tracks = c.tracks.filter((t) => t.id !== trackId);
	const next: Collection = { ...c, tracks, count: Math.max(0, c.count - (c.tracks.length - tracks.length)) };
	registry.set(id, next);
	return next;
}

/** The album page a track belongs to, when its album is one we know. */
export function albumIdOf(track: Track): string | undefined {
	for (const c of registry.values()) if (c.kind === 'album' && c.title === track.album) return c.id;
	return undefined;
}

export function collection(id: string): Collection {
	const norm = id.startsWith('VL') ? id.slice(2) : id;
	return registry.get(norm) ?? registry.get(id) ?? register({ id: norm, kind: 'playlist', title: 'Sans titre', artist: account.name, hue: 220, count: 16 });
}

/** An empty playlist owned by the user (demo: kept in memory only). */
export function newPlaylist(title: string): Collection {
	const id = `new-${Date.now().toString(36)}`;
	const hue = (registry.size * 67) % 360;
	return register({ id, kind: 'playlist', title, artist: account.name, hue, count: 0, tracks: [] });
}

export interface Artist {
	id: string;
	name: string;
	hue: number;
	popular: Track[];
	albums: Tile[];
}

export function artist(id: string): Artist {
	const known = artists.find((a) => slug(a) === id);
	const name = known ?? id.charAt(0).toUpperCase() + id.slice(1).replace(/-/g, ' ');
	const hue = (id.length * 53 + id.charCodeAt(0) * 3) % 360;
	const albums = ['Premier souffle', 'Aurores', 'Lignes de fuite', 'Haute mer', 'Territoires'].map((title, i) => {
		const aid = `a-${id}-${i}`;
		const ahue = (hue + i * 33) % 360;
		register({ id: aid, kind: 'album', title, artist: name, hue: ahue, count: 10 });
		return { id: aid, kind: 'album' as const, title, subtitle: `Album · ${2019 + i}`, hue: ahue };
	});
	const popular = albums.flatMap((a) => collection(a.id).tracks.slice(0, 2)).slice(0, 6);
	return { id, name, hue, popular, albums };
}

/** The queue the app starts with, so the player bar is never empty in the demo. */
export const demoQueue: Track[] = quickPicks;

export const lyricsDemo = [
	'Les lumières s’allument au loin',
	'Je cherche ton nom dans le bruit',
	'Chaque pas efface un chemin',
	'Mais la nuit me ramène ici',
	'',
	'On reste suspendus au refrain',
	'Entre deux silences qui brillent',
	'Rien ne bouge, rien ne retient',
	'Le temps coule sur nos mains',
	'',
	'Sous le verre des grands boulevards',
	'Les ombres dansent à contretemps',
	'Un écho traverse le brouillard',
	'Et dessine un horizon blanc',
	'',
	'On garde en mémoire les étincelles',
	'Qui s’élèvent au-dessus des toits',
	'Comme une promesse éternelle',
	'Qui ne s’éteint jamais tout bas'
];
