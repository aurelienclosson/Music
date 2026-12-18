/**
 * Penpot-faithful collection metadata formatting for Mobile (D12/N12 Playlist,
 * D14/N14 Album, D15/N15 Titres aimés).
 *
 * Guarantees stable, flicker-free metadata across offline -> cached -> live transitions:
 * - Playlist: `Par {auteur} · {N titres} · {durée}` (FR) / `By {author} · {N songs} · {duration}` (EN)
 * - Liked Songs (`LM`): `{N titres} · {durée}` (no author prefix, matching D15/N15)
 * - Album: `{Artiste} · {Année} · {N titres}` (+ optional duration when compact)
 */

const GENERIC_AUTHOR_LABELS = new Set([
	'playlist',
	'privée',
	'privee',
	'publique',
	'non répertoriée',
	'non repertoriee',
	'private',
	'public',
	'unlisted',
	'album',
	'single',
	'ep',
	'podcast',
	'émission',
	'emission',
	'show'
]);

const COUNT_SEGMENT_RE =
	/^\s*\d[\d\s.,\u00a0\u202f]*\s*(?:titres?|morceaux?|chansons?|songs?|tracks?|épisodes?|episodes?|vidéos?|videos?)\s*$/i;

const DURATION_SEGMENT_RE =
	/(?:^|\b)(?:plus\s+de\s+|more\s+than\s+|over\s+|environ\s+|about\s+)?\d+\s*(?:h(?:eures?|rs?|ours?)?|min(?:utes?)?|m|s(?:ec(?:ondes?|onds?)?)?)\b/i;

const YEAR_SEGMENT_RE = /\b((?:19|20)\d{2})\b/;

/** Formats total seconds into Penpot compact duration: `1 h 18`, `8 h 42`, `2 h`, `42 min` (FR) or `1h 18m`, `2h`, `42 min` (EN). */
export function formatCompactDuration(totalSeconds: number, locale: string): string {
	if (!Number.isFinite(totalSeconds) || totalSeconds <= 0) return '';
	const mins = Math.max(1, Math.round(totalSeconds / 60));
	if (mins >= 60) {
		const h = Math.floor(mins / 60);
		const m = mins % 60;
		if (locale === 'fr') {
			return m === 0 ? `${h} h` : `${h} h ${String(m).padStart(2, '0')}`;
		}
		return m === 0 ? `${h}h` : `${h}h ${m}m`;
	}
	return `${mins} min`;
}

/** Extracts the numeric track count from a localized stats string like `"205 titres • 11 heures"` or `"1,234 songs"`. */
export function extractStatsTrackCount(stats: string | null | undefined): number | null {
	if (!stats) return null;
	for (const raw of stats.split(/[•·]/)) {
		const seg = raw.trim();
		if (!COUNT_SEGMENT_RE.test(seg)) continue;
		const digits = seg.match(/\d[\d\s.,\u00a0\u202f]*/)?.[0]?.replace(/[^\d]/g, '');
		if (digits) {
			const parsed = Number.parseInt(digits, 10);
			if (Number.isFinite(parsed) && parsed > 0) return parsed;
		}
	}
	return null;
}

/** Extracts an existing duration segment from a stats string (e.g. `"plus de 10 heures"` or `"1 h 18"`) as a fallback when tracks are not yet fully loaded. */
export function extractStatsDuration(stats: string | null | undefined): string {
	if (!stats) return '';
	for (const raw of stats.split(/[•·]/)) {
		const seg = raw.trim();
		if (!seg || COUNT_SEGMENT_RE.test(seg) || /^\d{4}$/.test(seg)) continue;
		if (DURATION_SEGMENT_RE.test(seg)) {
			return seg;
		}
	}
	return '';
}

/** Extracts a 4-digit release year from album subtitle/stats (e.g. `"Album • 2025"` -> `"2025"`). */
export function extractAlbumYear(
	subtitle: string | null | undefined,
	stats: string | null | undefined
): string {
	for (const source of [subtitle, stats]) {
		if (!source) continue;
		for (const raw of source.split(/[•·]/)) {
			const seg = raw.trim();
			if (/^(?:19|20)\d{2}$/.test(seg)) return seg;
		}
		const match = source.match(YEAR_SEGMENT_RE);
		if (match) return match[1];
	}
	return '';
}

/** Cleans raw author/byline text, dropping generic YTM metadata labels like `"Playlist • Privée"` or `"205 titres"`. */
export function cleanAuthor(raw: string | null | undefined): string {
	if (!raw) return '';
	const parts = raw
		.split(/[•·]/)
		.map((s) => s.trim())
		.filter((seg) => {
			if (!seg) return false;
			const lower = seg.toLowerCase();
			if (GENERIC_AUTHOR_LABELS.has(lower)) return false;
			if (COUNT_SEGMENT_RE.test(seg)) return false;
			if (/^\d+$/.test(seg)) return false;
			return true;
		});
	return parts[0] ?? '';
}

export interface PlaylistMetaInput {
	byline?: string | null;
	fallbackAuthor?: string | null;
	isLiked?: boolean;
	stats?: string | null;
	count?: number;
	loadedTrackCount: number;
	totalSeconds: number;
	hasMore?: boolean;
	locale: string;
	formatTrackCount: (n: number) => string;
}

/** Builds Penpot D12/N12 & D15/N15 playlist meta line: `[Par Auteur · ]{N titres}[ · {durée}]`. */
export function buildPlaylistMeta(input: PlaylistMetaInput): string {
	const parts: string[] = [];

	if (!input.isLiked) {
		const author = cleanAuthor(input.byline) || cleanAuthor(input.fallbackAuthor);
		if (author) {
			const prefixed =
				input.locale === 'fr'
					? /^par\s/i.test(author)
						? author
						: `Par ${author}`
					: /^by\s/i.test(author)
						? author
						: `By ${author}`;
			parts.push(prefixed);
		}
	}

	const statsCount = extractStatsTrackCount(input.stats);
	const resolvedCount =
		input.count !== undefined
			? input.count
			: input.hasMore && statsCount !== null
				? Math.max(statsCount, input.loadedTrackCount)
				: input.loadedTrackCount > 0
					? input.loadedTrackCount
					: (statsCount ?? 0);

	if (resolvedCount > 0) {
		parts.push(input.formatTrackCount(resolvedCount));
	}

	const computedDuration = formatCompactDuration(input.totalSeconds, input.locale);
	const statsDuration = extractStatsDuration(input.stats);
	const duration = !input.hasMore
		? computedDuration || statsDuration
		: statsDuration || computedDuration;

	if (duration) {
		parts.push(duration);
	}

	return parts.join(' · ');
}

export interface AlbumMetaInput {
	subtitle?: string | null;
	stats?: string | null;
	count?: number;
	loadedTrackCount: number;
	totalSeconds: number;
	locale: string;
	formatTrackCount: (n: number) => string;
}

/** Builds Penpot D14/N14 album suffix (after artist): `[2025 · ]{12 titres}[ · {42 min}]`. */
export function buildAlbumMetaSuffix(input: AlbumMetaInput): string {
	const parts: string[] = [];
	const year = extractAlbumYear(input.subtitle, input.stats);
	if (year) parts.push(year);

	const statsCount = extractStatsTrackCount(input.stats);
	const resolvedCount =
		input.count !== undefined
			? input.count
			: input.loadedTrackCount > 0
				? input.loadedTrackCount
				: (statsCount ?? 0);

	if (resolvedCount > 0) {
		parts.push(input.formatTrackCount(resolvedCount));
	}

	const duration = formatCompactDuration(input.totalSeconds, input.locale) || extractStatsDuration(input.stats);
	if (duration) {
		parts.push(duration);
	}

	return parts.join(' · ');
}
