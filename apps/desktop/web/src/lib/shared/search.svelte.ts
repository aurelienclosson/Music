// A page (playlist, album, artist) registers itself as a filter scope; whatever is typed in the
// top-bar search field then also filters and ranks that page live. The field itself stays the
// regular global search (Enter goes to /search).

import { untrack } from 'svelte';
import { api, raceAbort, type SearchResults } from '#lib/shared/api.ts';
import { settings, type Settings } from '#lib/shared/settings.ts';
import { ui } from '#lib/shared/ui.svelte.ts';
import { menu } from '#lib/shared/menu.svelte.ts';

class PageSearch {
	scope = $state<{ key: string; label: string } | null>(null);
	query = $state('');
	suggestionsBottom = $state(0);

	/** Registers a scope and returns the cleanup, meant to be returned from an `$effect`. */
	use(key: string, label: string): () => void {
		untrack(() => {
			if (this.scope?.key !== key) {
				this.query = '';
			}
			this.scope = { key, label };
		});
		return () => {
			untrack(() => {
				if (this.scope?.key === key) {
					this.scope = null;
					this.query = '';
				}
			});
		};
	}
}

export const pageSearch = new PageSearch();

export const fold = (s: string) =>
	s
		.normalize('NFD')
		.replace(/[\u0300-\u036f]/g, '')
		.toLowerCase();

const RECENT_MAX = 8;

/** Searches the user ran or picked, most recent first, kept on this device. */
class RecentSearches {
	items = $state<string[]>([]);

	init(saved: Settings) {
		this.items = saved.recentSearches.slice(0, RECENT_MAX);
	}

	add(query: string) {
		const q = query.trim();
		if (!q) return;
		this.items = [q, ...this.items.filter((i) => fold(i) !== fold(q))].slice(0, RECENT_MAX);
		this.save();
	}

	remove(query: string) {
		this.items = this.items.filter((i) => i !== query);
		this.save();
	}

	clear() {
		this.items = [];
		this.save();
	}

	private save() {
		void settings.save({ recentSearches: this.items });
	}
}

export const recentSearches = new RecentSearches();

/** Splits `text` so the parts matching a word of `query` (case and accent insensitive) can be emphasised. */
export function highlight(text: string, query: string): { text: string; hit: boolean }[] {
	const words = fold(query).split(/\s+/).filter(Boolean);
	const folded = fold(text);
	if (!words.length || folded.length !== text.length) return [{ text, hit: false }];
	const hit = new Array<boolean>(text.length).fill(false);
	for (const w of words) {
		for (let at = folded.indexOf(w); at !== -1; at = folded.indexOf(w, at + w.length)) hit.fill(true, at, at + w.length);
	}
	const parts: { text: string; hit: boolean }[] = [];
	for (let i = 0; i < text.length; i++) {
		const last = parts[parts.length - 1];
		if (last && last.hit === hit[i]) last.text += text[i];
		else parts.push({ text: text[i], hit: hit[i] });
	}
	return parts;
}
/**
 * Keeps the items matching every word of `query` (case and accent insensitive) and sorts them by
 * relevance: a title starting with the word beats a title containing it, which beats a match in
 * another field. Ties keep the original order. `fields` returns the title first, then the rest.
 */
export function filterRank<T>(items: T[], query: string, fields: (item: T) => string[]): T[] {
	const words = fold(query).split(/\s+/).filter(Boolean);
	if (!words.length) return items;
	const ranked: { item: T; score: number; index: number }[] = [];
	items.forEach((item, index) => {
		const [title = '', ...rest] = fields(item).map(fold);
		let score = 0;
		for (const w of words) {
			const s = title.startsWith(w) || title.includes(` ${w}`) ? 3 : title.includes(w) ? 2 : rest.some((f) => f.includes(w)) ? 1 : 0;
			if (!s) return;
			score += s;
		}
		ranked.push({ item, score, index });
	});
	return ranked.sort((a, b) => b.score - a.score || a.index - b.index).map((r) => r.item);
}

export const SEARCH_DEBOUNCE_MS = 150;

const SUGGEST_CACHE_MAX = 200;

/** Cache for search suggestions (autocomplete queries), mapping normalized query prefixes to suggestion lists. */
class SuggestionCache {
	private cache = new Map<string, string[]>();
	private inFlight = new Map<string, Promise<string[]>>();
	private generation = 0;

	has(query: string): boolean {
		const key = fold(query.trim());
		return this.cache.has(key);
	}

	/** Returns true if exact or prefix-matched cached suggestions exist for query. */
	hasPrefix(query: string): boolean {
		const key = fold(query.trim());
		if (!key) return false;
		if (this.cache.has(key)) return true;
		for (const [cachedKey, suggestions] of this.cache.entries()) {
			if (cachedKey.startsWith(key) || key.startsWith(cachedKey)) {
				for (const s of suggestions) {
					if (fold(s.trim()).startsWith(key)) return true;
				}
			}
		}
		return false;
	}

	/**
	 * Returns exact cached suggestions for the query, if previously fetched.
	 */
	get(query: string): string[] | undefined {
		const key = fold(query.trim());
		if (!key) return undefined;
		const val = this.cache.get(key);
		if (val) {
			// Refresh LRU position in Map
			this.cache.delete(key);
			this.cache.set(key, val);
			return val;
		}
		return undefined;
	}

	/**
	 * Returns cached suggestions matching the given query prefix with 0ms latency.
	 * If exact matches exist, returns them immediately.
	 * Otherwise, checks cached query results (such as longer queries like "queen" when
	 * backspacing to "que") and extracts suggestions starting with or matching the prefix.
	 */
	getPrefix(query: string, limit = 8): string[] | undefined {
		const text = query.trim();
		const key = fold(text);
		if (!key) return undefined;

		// 1. Exact match hit: return immediately
		const exact = this.get(key);
		if (exact && exact.length > 0) {
			return exact;
		}

		// 2. Prefix matching from existing cache entries
		// E.g. user typed "queen" (cached), now deleted to "que" or "qu":
		// Find entries whose key starts with the prefix or suggestions that match.
		const seen = new Set<string>();
		const startsWithMatches: string[] = [];
		const wordMatches: string[] = [];

		const addMatch = (suggestion: string) => {
			const sFold = fold(suggestion.trim());
			if (!sFold || seen.has(sFold)) return;
			seen.add(sFold);

			if (sFold.startsWith(key)) {
				startsWithMatches.push(suggestion);
			} else if (sFold.includes(' ' + key)) {
				wordMatches.push(suggestion);
			}
		};

		// First priority: check cache entries whose key starts with this prefix (e.g. key "queen" for prefix "que")
		for (const [cachedKey, suggestions] of this.cache.entries()) {
			if (cachedKey.startsWith(key)) {
				for (const s of suggestions) {
					addMatch(s);
				}
			}
		}

		// Second priority: check cache entries that are prefixes of this query (e.g. key "qu" for query "que")
		for (const [cachedKey, suggestions] of this.cache.entries()) {
			if (key.startsWith(cachedKey)) {
				for (const s of suggestions) {
					addMatch(s);
				}
			}
		}

		// Third priority: any suggestion in the entire cache that starts with or includes the prefix
		if (startsWithMatches.length + wordMatches.length < limit) {
			for (const suggestions of this.cache.values()) {
				for (const s of suggestions) {
					addMatch(s);
					if (startsWithMatches.length >= limit) break;
				}
				if (startsWithMatches.length >= limit) break;
			}
		}

		const combined = [...startsWithMatches, ...wordMatches].slice(0, limit);
		return combined.length > 0 ? combined : undefined;
	}

	set(query: string, suggestions: string[]): void {
		const key = fold(query.trim());
		if (!key) return;
		if (this.cache.has(key)) {
			this.cache.delete(key);
		} else if (this.cache.size >= SUGGEST_CACHE_MAX) {
			const oldest = this.cache.keys().next().value;
			if (oldest !== undefined) this.cache.delete(oldest);
		}
		this.cache.set(key, suggestions);
	}

	clear(): void {
		this.generation += 1;
		this.cache.clear();
		this.inFlight.clear();
	}

	/** Fetches suggestions from API or cache, deduplicating identical in-flight requests. */
	async fetch(query: string, signal?: AbortSignal): Promise<string[]> {
		if (signal?.aborted) throw new DOMException('Aborted', 'AbortError');
		const text = query.trim();
		const key = fold(text);
		if (!key) return [];

		const cached = this.get(key);
		if (cached) return cached;

		const existing = this.inFlight.get(key);
		if (existing) return raceAbort(existing, signal);

		const generation = this.generation;
		const promise = (async () => {
			try {
				const results = await api.suggest(text);
				if (generation === this.generation) this.set(key, results);
				return results;
			} finally {
				if (generation === this.generation) this.inFlight.delete(key);
			}
		})();

		this.inFlight.set(key, promise);
		return raceAbort(promise, signal);
	}
}

export const suggestionCache = new SuggestionCache();

const SEARCH_CACHE_MAX = 50;

/** Cache for full search results on /search?q=..., avoiding re-queries on back/forward or identical terms. */
class SearchResultsCache {
	private cache = new Map<string, SearchResults>();

	has(query: string): boolean {
		const key = fold(query.trim());
		return this.cache.has(key);
	}

	get(query: string): SearchResults | undefined {
		const key = fold(query.trim());
		const val = this.cache.get(key);
		if (val) {
			this.cache.delete(key);
			this.cache.set(key, val);
		}
		return val;
	}

	set(query: string, results: SearchResults): void {
		const key = fold(query.trim());
		if (!key) return;
		if (this.cache.has(key)) {
			this.cache.delete(key);
		} else if (this.cache.size >= SEARCH_CACHE_MAX) {
			const oldest = this.cache.keys().next().value;
			if (oldest !== undefined) this.cache.delete(oldest);
		}
		this.cache.set(key, results);
	}

	delete(query: string): void {
		this.cache.delete(fold(query.trim()));
	}

	clear(): void {
		this.cache.clear();
	}
}

export const searchResultsCache = new SearchResultsCache();

const searchInputs = new Set<HTMLInputElement>();

/** Registers a search input element so global shortcuts can focus the active visible bar. */
export function registerSearchInput(el: HTMLInputElement | null): () => void {
	if (!el) return () => {};
	searchInputs.add(el);
	return () => {
		searchInputs.delete(el);
	};
}

/**
 * Detects whether the current operating system is macOS/iOS.
 */
export const isMac =
	typeof navigator !== 'undefined' &&
	/(Mac|iPhone|iPod|iPad)/i.test(navigator.userAgent || navigator.platform || '');

/**
 * Display label for the global search shortcut ('⌘K' on macOS, 'Ctrl K' on Windows/Linux).
 */
export const searchShortcutLabel = isMac ? '⌘K' : 'Ctrl K';

/**
 * Checks if a keyboard event matches the global search shortcut
 * (Cmd+K on macOS, Ctrl+K on Windows/Linux) cleanly across platforms,
 * ignoring Alt/Shift and handling international keyboard layouts (code === 'KeyK').
 */
export function isSearchShortcut(e: KeyboardEvent): boolean {
	if (e.isComposing) return false;
	const modifier = isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
	if (!modifier || e.altKey || e.shiftKey) return false;
	return e.key === 'k' || e.key === 'K' || e.code === 'KeyK';
}

/**
 * Immediately focuses the visible search bar from anywhere in the app, collapsing overlays if necessary.
 */
export function focusSearch(): void {
	// A global shortcut must respect an in-flight dialog just like its close button.
	const pendingDialog = [...document.querySelectorAll<HTMLElement>('[role="dialog"][aria-busy="true"]')]
		.some((dialog) => !dialog.closest('[inert]') && dialog.getClientRects().length > 0);
	if (pendingDialog) return;
	menu.close();
	if (ui.expanded) {
		ui.expanded = false;
	}
	ui.overPage = true;
	ui.settingsOpen = false;
	ui.soundOpen = false;
	ui.discordOpen = false;
	ui.cssOpen = false;
	ui.newPlaylistOpen = false;
	ui.libraryOpen = false;
	ui.coverDialog = { open: false, playlistId: '', playlistTitle: '', playlistDescription: undefined, tracks: [] };
	ui.deleteDialog = { open: false, playlistId: '', playlistTitle: '' };

	const focus = () => {
		for (const candidate of searchInputs) {
			if (document.body.contains(candidate) && candidate.getClientRects().length > 0) {
				candidate.focus();
				candidate.select();
				return;
			}
		}
		const nodes = document.querySelectorAll<HTMLInputElement>(
			'header[data-topbar] input[type="search"], form[role="search"] input[type="search"], input[type="search"]'
		);
		for (const el of nodes) {
			if (el.getClientRects().length > 0) {
				el.focus();
				el.select();
				return;
			}
		}
		const fallback = nodes[0];
		if (fallback) {
			fallback.focus();
			fallback.select();
		}
	};

	focus();
	if (typeof requestAnimationFrame !== 'undefined') {
		requestAnimationFrame(focus);
	}
}

/**
 * Handles the global search shortcut, preventing browser/Electron defaults
 * and focusing the search bar. Returns true if handled.
 */
export function handleSearchShortcut(e: KeyboardEvent): boolean {
	if (isSearchShortcut(e)) {
		e.preventDefault();
		e.stopPropagation();
		if (typeof e.stopImmediatePropagation === 'function') {
			e.stopImmediatePropagation();
		}
		focusSearch();
		return true;
	}
	return false;
}

/**
 * Attaches a global capture-phase keyboard listener for the search shortcut.
 * Using capture ensures the shortcut intercepts before any browser/Electron default handlers
 * and before child components can swallow the keydown.
 */
export function setupSearchShortcutListener(): () => void {
	if (typeof window === 'undefined') return () => {};
	const onKeyDown = (e: KeyboardEvent) => {
		handleSearchShortcut(e);
	};
	window.addEventListener('keydown', onKeyDown, { capture: true });
	return () => {
		window.removeEventListener('keydown', onKeyDown, { capture: true });
	};
}

