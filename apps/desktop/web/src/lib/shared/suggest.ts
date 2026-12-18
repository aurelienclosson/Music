// Suggestions shown under the search field while typing. For now they come from the demo catalogue;
// the real implementation will call the YouTube Music suggestions endpoint through the Rust side,
// keeping this same `Suggestion` shape.

import { artists, playlists, quickPicks, remixes, shelves, slug, type Track } from '#lib/shared/mock.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import { fold } from '#lib/shared/search.svelte.ts';

export type SuggestionKind = 'track' | 'artist' | 'album' | 'playlist';

export interface Suggestion {
	kind: SuggestionKind;
	title: string;
	subtitle: string;
	hue: number;
	mosaic?: number[];
	/** Where picking the suggestion goes. Tracks have none: they start playing instead. */
	href?: string;
	track?: Track;
}

const kindKeys = { track: 'kind.track', artist: 'kind.artist', album: 'kind.album', playlist: 'kind.playlist' } as const;

export const kindLabel = (kind: SuggestionKind) => t(kindKeys[kind]);

let catalogue: Suggestion[] | undefined;

function build(): Suggestion[] {
	const out: Suggestion[] = [];
	const seen = new Set<string>();
	const add = (s: Suggestion) => {
		const key = `${s.kind}|${fold(s.title)}|${fold(s.subtitle)}`;
		if (seen.has(key)) return;
		seen.add(key);
		out.push(s);
	};

	artists.forEach((name, i) => add({ kind: 'artist', title: name, subtitle: '', hue: (i * 37 + 20) % 360, href: `/artist/${slug(name)}` }));
	for (const pl of playlists) {
		add({ kind: 'playlist', title: pl.title, subtitle: pl.artist, hue: pl.hue, mosaic: pl.mosaic, href: `/playlist/${pl.id}` });
	}
	for (const shelf of shelves) {
		for (const t of shelf.tiles) add({ kind: 'album', title: t.title, subtitle: t.subtitle.replace(/^Album · /, ''), hue: t.hue, href: `/album/${t.id}` });
	}
	for (const t of [...quickPicks, ...remixes, ...playlists.flatMap((p) => p.tracks)]) {
		add({ kind: 'track', title: t.title, subtitle: t.artist, hue: t.hue, track: t });
	}
	return out;
}

/** Edit distance, capped: only used on short words, so the plain DP is plenty. */
function distance(a: string, b: string): number {
	const prev = Array.from({ length: b.length + 1 }, (_, j) => j);
	for (let i = 1; i <= a.length; i++) {
		let diag = prev[0];
		prev[0] = i;
		for (let j = 1; j <= b.length; j++) {
			const up = prev[j];
			prev[j] = Math.min(prev[j] + 1, prev[j - 1] + 1, diag + (a[i - 1] === b[j - 1] ? 0 : 1));
			diag = up;
		}
	}
	return prev[b.length];
}

/** How well one typed word matches the words of a text: 0 = no match. */
function wordScore(word: string, parts: string[]): number {
	let best = 0;
	for (const p of parts) {
		if (p === word) best = Math.max(best, 5);
		else if (p.startsWith(word)) best = Math.max(best, 4);
		else if (p.includes(word)) best = Math.max(best, 2);
		else if (word.length >= 4) {
			// Typo tolerance on the start of the word: "mirage" ~ "mirrage", "lunne" ~ "lune".
			const allowed = word.length >= 7 ? 2 : 1;
			const d = Math.min(distance(word, p), distance(word, p.slice(0, word.length)));
			if (d <= allowed) best = Math.max(best, 3 - d);
		}
	}
	return best;
}

function score(query: string[], s: Suggestion): number {
	const parts = fold(s.title).split(/[^a-z0-9]+/).filter(Boolean);
	const extra = fold(s.subtitle).split(/[^a-z0-9]+/).filter(Boolean);
	let total = 0;
	for (const w of query) {
		const inTitle = wordScore(w, parts);
		const sc = inTitle || Math.min(wordScore(w, extra), 1);
		if (!sc) return 0;
		total += sc;
	}
	// A title that starts with what was typed comes first.
	if (fold(s.title).startsWith(query.join(' '))) total += 4;
	return total;
}

const order: Record<SuggestionKind, number> = { artist: 0, album: 1, playlist: 2, track: 3 };

const memo = new Map<string, Suggestion[]>();
const MEMO_MAX = 100;

/** Best matches for `query`, at most `limit`, tolerant to small typos. */
export function suggest(query: string, limit = 8): Suggestion[] {
	const words = fold(query).split(/\s+/).filter(Boolean);
	if (!words.length) return [];
	const key = `${limit}:${words.join(' ')}`;
	const cached = memo.get(key);
	if (cached) return cached;

	catalogue ??= build();
	const res = catalogue
		.map((s, i) => ({ s, i, sc: score(words, s) }))
		.filter((r) => r.sc > 0)
		.sort((a, b) => b.sc - a.sc || order[a.s.kind] - order[b.s.kind] || a.i - b.i)
		.slice(0, limit)
		.map((r) => r.s);

	if (memo.size >= MEMO_MAX) {
		const oldest = memo.keys().next().value;
		if (oldest !== undefined) memo.delete(oldest);
	}
	memo.set(key, res);
	return res;
}
