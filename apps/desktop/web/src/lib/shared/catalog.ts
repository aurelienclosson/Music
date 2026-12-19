/**
 * Catalog data models, high-DPI & 1200x1200 HD cover artwork resolution (`coverSrc`, `hiResCover`),
 * bounded speculative image preloading, and InnerTube-to-view mapping (`toTrack`, `toTile`).
 */

import type { Tile, TileKind, Track } from '#lib/shared/mock.ts';

export type EntryKind = 'track' | 'episode' | 'album' | 'playlist' | 'artist' | 'profile' | 'podcast' | 'other';

export interface Entry {
	kind: EntryKind;
	id: string;
	title: string;
	subtitle?: string;
	cover?: string | null;
	artist?: string;
	artistId?: string | null;
	artists?: { name: string; id: string }[];
	album?: string;
	albumId?: string | null;
	duration?: number;
	explicit?: boolean;
	setVideoId?: string | null;
}

export interface Header {
	title: string;
	subtitle?: string;
	description?: string;
	cover?: string | null;
	artist?: string;
	artistId?: string | null;
	stats?: string;
	order?: 'newest-first' | 'oldest-first' | null;
	audioPlaylistId?: string | null;
	inLibrary?: boolean | null;
	subscribed?: boolean | null;
}

export interface PageData {
	header?: Header | null;
	tracks?: Entry[];
	shelves?: { title: string; entries: Entry[] }[];
	continuation?: string | null;
	songsPlaylistId?: string | null;
}

export interface SearchData {
	top: Entry | null;
	entries: Entry[];
}

/** Shared resolution buckets keep components on the same browser/CDN cache entries. */
const BUCKETS = [48, 64, 96, 128, 160, 256, 384, 544, 640, 800, 1024];

/**
 * Snaps a requested pixel dimension to the nearest standard Google image bucket.
 * This prevents cache fragmentation where different components download separate sizes of the same image.
 */
export function snapSize(px: number): number {
	if (!Number.isFinite(px) || px <= 0) return 384;
	for (const b of BUCKETS) {
		if (px <= b) return b;
	}
	return 1024;
}

let cachedDpr = 1;

if (typeof window !== 'undefined') {
	const updateDpr = () => {
		const ratio = window.devicePixelRatio || 1;
		// Clamp between 1 and 2: high-DPI displays get 2x sharp assets, while 3x/4x screens
		// are capped to avoid excessive memory and network usage for negligible thumbnail gains.
		cachedDpr = Math.min(Math.max(ratio, 1), 2);
	};
	updateDpr();

	try {
		const mq = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
		const handleDprChange = () => {
			updateDpr();
		};
		mq.addEventListener?.('change', handleDprChange);
	} catch {
		// Ignore environments where matchMedia resolution query is unsupported
	}
}

/**
 * Returns the effective device pixel ratio (DPR), clamped between 1 and 2 to prevent over-fetching.
 */
export function getDpr(): number {
	if (typeof window === 'undefined') return 1;
	return cachedDpr;
}

/** A stable colour for artwork that has no picture (or has not loaded yet). */
export function hueOf(id: string): number {
	let h = 0;
	for (let i = 0; i < id.length; i++) h = (h * 31 + id.charCodeAt(i)) >>> 0;
	return h % 360;
}

/** A stable 4-hue mosaic for collections or playlists. */
export function mosaicOf(ids: string | string[]): number[] {
	if (Array.isArray(ids)) {
		if (ids.length >= 4) return ids.slice(0, 4).map(hueOf);
		if (ids.length > 0) {
			const base = ids.map(hueOf);
			while (base.length < 4) {
				base.push((base[base.length - 1] + 70) % 360);
			}
			return base;
		}
	}
	const h = typeof ids === 'string' ? hueOf(ids) : 0;
	return [h, (h + 70) % 360, (h + 160) % 360, (h + 230) % 360];
}

/**
 * Picture address at the size actually needed. Pictures from Google's image servers carry their
 * size in the address (`=w544-h544-…`), so a small avatar does not download a large cover.
 *
 * Scales the display dimension (`px`) by the device pixel ratio (DPR) so thumbnails render
 * crisp on high-DPI displays without over-fetching. For example, a 48px cover requests 96px on 2x DPR.
 * Snaps to standard buckets to ensure edge CDN and in-memory browser cache hits.
 *
 * @param url Source image URL
 * @param px Target display dimension in CSS pixels (e.g. 48 for a 48px cover)
 * @param dpr Optional explicit DPR override (defaults to getDpr())
 */
export function coverSrc(url: string | null | undefined, px: number, dpr?: number): string | undefined {
	if (!url) return undefined;
	if (
		url.startsWith('data:') ||
		url.startsWith('blob:') ||
		url.startsWith('asset:') ||
		url.startsWith('http://127.0.0.1:')
	) {
		return url;
	}
	const ratio = dpr ?? getDpr();
	const targetPx = Math.round(px * ratio);
	const size = snapSize(targetPx);
	if (/=w\d+-h\d+/.test(url)) {
		return url.replace(/=w\d+-h\d+/, `=w${size}-h${size}`);
	}
	if (/=s\d+(?=-|$)/.test(url)) {
		return url.replace(/=s\d+(?=-|$)/, `=s${size}`);
	}
	if (/=w\d+(?=-|$)/.test(url)) {
		return url.replace(/=w\d+(?=-|$)/, `=w${size}-h${size}`);
	}
	if ((url.includes('googleusercontent.com') || url.includes('ggpht.com')) && !url.includes('=')) {
		return `${url}=w${size}-h${size}`;
	}
	return url;
}

/**
 * Upgrades Google (`googleusercontent.com`, `ggpht.com`) and YouTube (`i.ytimg.com`) artwork URLs
 * to crisp high-resolution (`1200x1200` bounding box by default, preserving natural aspect ratio)
 * without triggering 404s on video thumbnails or altering `data:`, `blob:`, `asset:`, or custom URLs.
 */
export function hiResCover(url: string | null | undefined, size = 1200): string | undefined {
	if (!url) return undefined;
	const trimmed = url.trim();
	if (!trimmed) return undefined;
	if (
		trimmed.startsWith('data:') ||
		trimmed.startsWith('blob:') ||
		trimmed.startsWith('asset:') ||
		trimmed.startsWith('http://127.0.0.1:')
	) {
		return trimmed;
	}
	const dim = Number.isFinite(size) && size > 0 ? Math.round(size) : 1200;
	try {
		const parsed = new URL(trimmed);
		if (/(^|\.)(googleusercontent\.com|ggpht\.com)$/i.test(parsed.hostname)) {
			const suffix = `=w${dim}-h${dim}-l92-rj`;
			if (/=(?:w\d+(?:-h\d+)?|s\d+)(?:-[^/?#]*)?$/i.test(parsed.pathname)) {
				parsed.pathname = parsed.pathname.replace(/=(?:w\d+(?:-h\d+)?|s\d+)(?:-[^/?#]*)?$/i, suffix);
				return parsed.href;
			}
			if (!parsed.pathname.includes('=')) {
				parsed.pathname = `${parsed.pathname}${suffix}`;
				return parsed.href;
			}
			return parsed.href;
		}
		if (/(^|\.)ytimg\.com$/i.test(parsed.hostname)) {
			const ytMatch = parsed.pathname.match(/^\/(vi|vi_webp)\/([^/]+)\/(default|mqdefault)\.(jpg|webp)$/i);
			if (ytMatch) {
				parsed.pathname = `/${ytMatch[1]}/${ytMatch[2]}/hqdefault.${ytMatch[4]}`;
				parsed.search = '';
				return parsed.href;
			}
			return trimmed;
		}
	} catch {
		// Non-URL strings remain untouched
	}
	return trimmed;
}

const loadedImages = new Set<string>();
const loadedVariants = new Map<string, Map<string, number>>();
const pendingImages = new Map<string, HTMLImageElement>();
const queuedImages = new Set<string>();
const decodedImages = new Map<string, { image: HTMLImageElement; pixels: number }>();
const MAX_PRELOADS = 6;
const MAX_QUEUED_PRELOADS = 96;
const MAX_DECODED_PIXELS = 8_000_000;
let decodedPixels = 0;

function imageVariant(url: string): { key: string; size: number } {
	// Only Google's size suffix identifies interchangeable representations. Custom artwork,
	// signed URLs and local/private assets must keep their exact address and identity.
	try {
		const parsed = new URL(url);
		if (!/(^|\.)(googleusercontent\.com|ggpht\.com)$/.test(parsed.hostname)) return { key: url, size: 0 };
		const match = parsed.pathname.match(/=(?:w(\d+)(?:-h\d+)?|s(\d+))(?=-|$)/);
		if (match) {
			parsed.pathname = parsed.pathname.replace(match[0], '=SIZE');
			return { key: parsed.href, size: Number(match[1] || match[2]) };
		}
	} catch { /* Non-HTTP/local artwork retains its original address. */ }
	return { key: url, size: 0 };
}

/** Reuse already loaded artwork while a different display-size representation is fetched. */
export function loadedCoverSrc(url: string | null | undefined, px: number): string | undefined {
	const target = coverSrc(url, px);
	if (!target) return undefined;
	if (loadedImages.has(target)) return target;
	const variants = loadedVariants.get(imageVariant(target).key);
	if (!variants?.size) return undefined;
	const wanted = imageVariant(target).size;
	let larger: { url: string; size: number } | undefined;
	let smaller: { url: string; size: number } | undefined;
	for (const [candidate, size] of variants) {
		if (size >= wanted && (!larger || size < larger.size)) larger = { url: candidate, size };
		if (!smaller || size > smaller.size) smaller = { url: candidate, size };
	}
	return larger?.url ?? smaller?.url;
}

export function isImageLoaded(url: string | null | undefined): boolean {
	return Boolean(url && loadedImages.has(url));
}

export function markImageLoaded(url: string | null | undefined): void {
	if (!url || url.length > 16_384) return;
	if (loadedImages.has(url)) return;
	loadedImages.add(url);
	const variant = imageVariant(url);
	let variants = loadedVariants.get(variant.key);
	if (!variants) loadedVariants.set(variant.key, variants = new Map());
	variants.set(url, variant.size);
	if (loadedImages.size > 1500) {
		const first = loadedImages.values().next().value;
		if (first) {
			loadedImages.delete(first);
			const key = imageVariant(first).key;
			const previous = loadedVariants.get(key);
			previous?.delete(first);
			if (!previous?.size) loadedVariants.delete(key);
		}
	}
}


function retainDecodedImage(url: string, image: HTMLImageElement) {
	const pixels = image.naturalWidth * image.naturalHeight;
	if (!pixels || pixels > MAX_DECODED_PIXELS) return;
	decodedImages.set(url, { image, pixels });
	decodedPixels += pixels;
	while (decodedPixels > MAX_DECODED_PIXELS || decodedImages.size > 96) {
		const first = decodedImages.keys().next().value;
		if (!first) break;
		decodedPixels -= decodedImages.get(first)!.pixels;
		decodedImages.delete(first);
	}
}

function drainPreloads() {
	while (pendingImages.size < MAX_PRELOADS && queuedImages.size) {
		const url = queuedImages.values().next().value!;
		queuedImages.delete(url);
		if (loadedImages.has(url)) continue;
		const image = new Image();
		pendingImages.set(url, image);
		image.decoding = 'async';
		image.fetchPriority = 'low';
		let finishing = false;
		const finish = async (success: boolean) => {
			if (finishing) return;
			finishing = true;
			if (success) {
				// Decode while the page is still being prepared, rather than on its first paint.
				try { await image.decode?.(); } catch { /* A loaded image can still be displayed. */ }
				markImageLoaded(url);
				retainDecodedImage(url, image);
			}
			image.onload = image.onerror = null;
			pendingImages.delete(url);
			drainPreloads();
		};
		image.onload = () => { void finish(true); };
		image.onerror = () => { void finish(false); };
		image.src = url;
		if (image.complete && image.naturalWidth > 0) void finish(true);
	}
}

/** Bounded, low-priority speculative loading leaves bandwidth for visible artwork and audio. */
export function preloadImage(url: string | null | undefined): void {
	if (!url || typeof window === 'undefined' || typeof Image === 'undefined' ||
		url.startsWith('data:') || url.startsWith('blob:') ||
		loadedImages.has(url) || pendingImages.has(url) || queuedImages.has(url) ||
		queuedImages.size >= MAX_QUEUED_PRELOADS) return;
	queuedImages.add(url);
	drainPreloads();
}

/**
 * Preload artwork for tracks (e.g. next tracks in queue) at player resolutions.
 * Defaults to compact player bar (56px display) and full-bleed expanded player (544px).
 */
export function preloadTrackArtwork(
	tracks: (Track | { cover?: string | null })[],
	sizes: number[] = [56, 544]
): void {
	for (const track of tracks) {
		if (!track?.cover) continue;
		for (const px of sizes) {
			const src = coverSrc(track.cover, px);
			if (src) preloadImage(src);
		}
	}
}

/**
 * Proactively preloads cover thumbnails for a batch of tracks or tiles at a given display pixel size.
 */
export function preloadCovers(
	items: ({ cover?: string | null } | null | undefined)[],
	px = 220,
	limit = 24
): void {
	if (typeof window === 'undefined') return;
	let count = 0;
	for (const item of items) {
		if (!item?.cover) continue;
		const src = coverSrc(item.cover, px);
		if (src) {
			preloadImage(src);
			if (++count >= limit) break;
		}
	}
}

export const fixComma = (s: string | null | undefined): string => (s || '').replace(/,(\S)/g, (match, next: string, offset: number, source: string) =>
	/\d/.test(source[offset - 1] ?? '') && /\d/.test(next) ? match : `, ${next}`);

const STAT_SCALE = /^(?:k|m|b|t|mn|md|mio|mrd|mil)\.?$/i;
const STAT_METRIC = /^(?:d['’])?(?:plays?|views?|streams?|lectures?|vues?|abonnés?|subscribers?|listeners?|auditeurs?|audience|reproducción|reproducciones|visualización|visualizaciones|visualização|visualizações|aufrufe?|wiedergaben?|visualizzazione|visualizzazioni|riproduzione|riproduzioni)$/i;

function isStatMetadata(segment: string): boolean {
	const raw = segment.trim().split(/\s+/).filter(Boolean);
	if (raw.length < 2) return false;
	const words = raw[0] === '<' ? raw.slice(1) : raw;
	if (words.length < 2) return false;
	const isPlainNum = (word: string) => {
		const w = word.replace(/^</, '').replace(/\+$/, '');
		return /\d/.test(w) && /^[\d.,]+$/.test(w);
	};
	const compactMatch = words[0].replace(/^</, '').replace(/\+$/, '').match(/^([\d.,]+)([a-z]+\.?)$/i);
	if (compactMatch && /\d/.test(compactMatch[1]) && STAT_SCALE.test(compactMatch[2])) {
		return words.slice(1).some((w) => STAT_METRIC.test(w));
	}
	if (isPlainNum(words[0]) && STAT_SCALE.test(words[1])) {
		return true;
	}
	return words.slice(0, -1).every(isPlainNum) && STAT_METRIC.test(words.at(-1)!);
}

/** Only metadata segments are interpreted here; an explicit credit is never split or stripped. */
function metadataArtist(e: Entry): string {
	// Episode subtitles also contain publication dates. Their actual show/creator comes from
	// structured credits, so a date or an episode title must never become an artist name.
	if (e.kind === 'episode') return '';
	const first = (e.subtitle ?? '').split('•', 1)[0].trim();
	const releaseYear = e.kind === 'album' && (e.subtitle ?? '').trim() === first && /^\d{4}$/.test(first);
	if (!first || releaseYear || /^(?:\d{1,2}:){1,2}\d{2}$/.test(first) || isStatMetadata(first)) return '';
	return first;
}

function metadataDuration(e: Entry): number {
	if (Number.isFinite(e.duration) && (e.duration ?? 0) > 0) return e.duration!;
	for (const segment of (e.subtitle ?? '').split('•')) {
		const value = segment.trim();
		if (!/^(?:\d{1,2}:){1,2}\d{2}$/.test(value)) continue;
		const parts = value.split(':').map(Number);
		if (parts.slice(1).some((part) => part >= 60)) continue;
		return parts.reduce((total, part) => total * 60 + part, 0);
	}
	return 0;
}

export const toTrack = (e: Entry): Track => {
	const artist = e.artist?.trim() || e.artists?.map((credit) => credit.name.trim()).filter(Boolean).join(', ') || metadataArtist(e);
	return {
		id: e.id,
		title: e.title,
		artist: fixComma(artist),
		album: e.album ?? '',
		duration: metadataDuration(e),
		hue: hueOf(e.id),
		explicit: e.explicit || undefined,
		cover: e.cover ?? undefined,
		artistId: e.artistId || undefined,
		artists: e.artists?.length ? e.artists.map((a) => ({ ...a, name: fixComma(a.name) })) : undefined,
		albumId: e.albumId ?? undefined,
		setVideoId: e.setVideoId ?? undefined
	};
};

const tileKinds: Partial<Record<EntryKind, TileKind>> = {
	track: 'track',
	episode: 'track',
	album: 'album',
	playlist: 'playlist',
	podcast: 'playlist',
	artist: 'artist',
	profile: 'artist'
};

/** Entries that open something Seaow Music has a page for (or play a track); `null` for the rest. */
export function toTile(e: Entry): Tile | null {
	const kind = tileKinds[e.kind];
	if (!kind) return null;
	return {
		id: e.id,
		kind,
		title: e.title,
		subtitle: fixComma(e.subtitle || e.artist),
		hue: hueOf(e.id),
		cover: e.cover ?? undefined,
		track: kind === 'track' ? toTrack(e) : undefined
	};
}

export const tilesOf = (entries: Entry[]): Tile[] => entries.flatMap((e) => toTile(e) ?? []);
