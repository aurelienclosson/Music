import { api } from '#lib/shared/api.ts';
import type { Track } from '#lib/shared/mock.ts';
import { inTauri } from '#lib/shared/settings.ts';

/** Library pages name a playlist `VL<id>`; the edit calls want the bare id. */
export const playlistKey = (id: string) => id.replace(/^VL/, '');

/** A playlist read less than this long ago is not read again when a menu opens. */
const FRESH_MS = 4 * 60_000;
/** How long optimistic track additions/removals are reconciled onto freshly loaded playlist pages. */
const RECENT_EDIT_TTL_MS = 180_000;

/** One change made from Seaow Music to a playlist, for the pages that show it. */
export interface PlaylistEdit {
	seq: number;
	playlist: string;
	add: boolean;
	track: Track;
}

/**
 * What the playlists of the account hold. The service does not say which playlists hold a song, so
 * each playlist is read once (in the background, as soon as the library is known), then kept up to
 * date by Seaow Music's own edits and read again when it gets old. That makes the tick boxes of "Add to
 * playlist" instant, and lets the page of a playlist follow an edit as it happens.
 */
class Membership {
	/** The ids of the songs each playlist holds. */
	held = $state.raw<Record<string, Set<string>>>({});

	/** The last edit made from Seaow Music; open pages watch it. */
	last = $state.raw<PlaylistEdit | null>(null);

	private readAt = new Map<string, number>();
	private reading = new Map<string, Promise<void>>();
	/** Edits made while a playlist was being read: they go on top of what the read finds. */
	private meanwhile = new Map<string, Map<string, boolean>>();
	/** Recent full-track edits so navigating to a playlist immediately after editing reflects the change even if YouTube's browse cache is lagging. */
	private recentEdits = new Map<string, Map<string, { add: boolean; track: Track; at: number }>>();
	/** Known server-side track order per playlist ('newest-first' or 'oldest-first'). */
	private orderByPlaylist = new Map<string, 'newest-first' | 'oldest-first'>();
	private seq = 0;
	private generation = 0;

	has(playlist: string, id: string): boolean {
		return this.held[playlistKey(playlist)]?.has(id) ?? false;
	}

	/** Returns true if the song belongs to at least one user playlist (excluding Liked Songs `LM` / `liked`). */
	isInAnyPlaylist(id: string): boolean {
		for (const [k, ids] of Object.entries(this.held)) {
			if (k === 'LM' || k === 'liked' || k === 'on-repeat' || k === 'SE') continue;
			if (ids.has(id)) return true;
		}
		return false;
	}

	/** Returns how many user playlists currently hold this song (excluding Liked Songs `LM` / `liked`). */
	playlistCountFor(id: string): number {
		let count = 0;
		for (const [k, ids] of Object.entries(this.held)) {
			if (k === 'LM' || k === 'liked' || k === 'on-repeat' || k === 'SE') continue;
			if (ids.has(id)) count += 1;
		}
		return count;
	}

	/** Returns the known server-side track order for a playlist, updating it if `order` is provided. */
	orderOf(playlist: string, order?: 'newest-first' | 'oldest-first'): 'newest-first' | 'oldest-first' {
		const k = playlistKey(playlist);
		if (k === 'LM') return 'newest-first';
		if (order) {
			this.orderByPlaylist.set(k, order);
			return order;
		}
		return this.orderByPlaylist.get(k) ?? 'newest-first';
	}

	/** Remembers that a playlist holds a song or not (no page hears of it: see `announce`). */
	set(playlist: string, id: string, holds: boolean) {
		const k = playlistKey(playlist);
		const next = new Set(this.held[k] ?? []);
		if (holds) next.add(id);
		else next.delete(id);
		this.held = { ...this.held, [k]: next };
		this.meanwhile.get(k)?.set(id, holds);
		const edits = this.recentEdits.get(k);
		if (edits) {
			const existing = edits.get(id);
			if (existing && existing.add !== holds) {
				edits.delete(id);
			}
		}
	}

	/** Seeds known track IDs from a loaded playlist page into `held`, respecting recent session edits. */
	seed(playlist: string, ids: Iterable<string>) {
		const k = playlistKey(playlist);
		const existing = this.held[k];
		const next = new Set(existing ?? []);
		const edits = this.recentEdits.get(k);
		const meanwhile = this.meanwhile.get(k);
		const now = Date.now();
		let changed = !existing;
		for (const id of ids) {
			if (meanwhile?.get(id) === false) continue;
			const edit = edits?.get(id);
			if (edit) {
				if (now - edit.at > RECENT_EDIT_TTL_MS) {
					edits?.delete(id);
				} else if (edit.add === false) {
					continue;
				}
			}
			if (!next.has(id)) {
				next.add(id);
				changed = true;
			}
		}
		if (changed) {
			this.held = { ...this.held, [k]: next };
		}
	}

	/** Tells the open pages that a song went into a playlist or out of it. */
	announce(playlist: string, track: Track, add: boolean) {
		const k = playlistKey(playlist);
		let edits = this.recentEdits.get(k);
		if (!edits) {
			edits = new Map();
			this.recentEdits.set(k, edits);
		}
		edits.delete(track.id);
		edits.set(track.id, { add, track, at: Date.now() });
		this.last = { seq: ++this.seq, playlist: k, add, track };
	}

	/** Applies any recent edits made in this session that YouTube's browse endpoint may not yet reflect. */
	reconcile(playlist: string, tracks: Track[], order?: 'newest-first' | 'oldest-first'): Track[] {
		const k = playlistKey(playlist);
		const isNewestFirst = this.orderOf(k, order) === 'newest-first';
		const edits = this.recentEdits.get(k);
		if (!edits || edits.size === 0) return tracks;
		const now = Date.now();
		let out = tracks;
		for (const [trackId, edit] of edits) {
			if (now - edit.at > RECENT_EDIT_TTL_MS) {
				edits.delete(trackId);
				continue;
			}
			if (edit.add) {
				if (!out.some((x) => x.id === trackId)) {
					out = isNewestFirst ? [edit.track, ...out] : [...out, edit.track];
				}
			} else {
				if (out.some((x) => x.id === trackId)) {
					out = out.filter((x) => x.id !== trackId);
				}
			}
		}
		return out;
	}

	/** Reads a playlist's songs unless it was read lately. What is already known stays in place meanwhile. */
	read(playlist: string): Promise<void> {
		if (!inTauri) return Promise.resolve();
		const k = playlistKey(playlist);
		if (Date.now() - (this.readAt.get(k) ?? 0) < FRESH_MS) return Promise.resolve();
		const running = this.reading.get(k);
		if (running) return running;
		const generation = this.generation;
		this.meanwhile.set(k, new Map());
		const job = api
			.playlistIds(k)
			.then((ids) => {
				if (generation !== this.generation) return;
				const set = new Set(ids);
				const now = Date.now();
				const recent = this.recentEdits.get(k);
				if (recent) {
					for (const [trackId, edit] of recent) {
						if (now - edit.at > RECENT_EDIT_TTL_MS) {
							recent.delete(trackId);
							continue;
						}
						if (edit.add) set.add(trackId);
						else set.delete(trackId);
					}
				}
				for (const [id, holds] of this.meanwhile.get(k) ?? []) {
					if (holds) set.add(id);
					else set.delete(id);
				}
				this.held = { ...this.held, [k]: set };
				this.readAt.set(k, Date.now());
			})
			.catch(() => {})
			.finally(() => {
				if (generation !== this.generation) return;
				this.reading.delete(k);
				this.meanwhile.delete(k);
			});
		this.reading.set(k, job);
		return job;
	}

	/** Reads the playlists one after the other, quietly, so that the first menu already knows them. */
	async warm(playlists: string[]) {
		const generation = this.generation;
		for (const id of playlists) {
			if (generation !== this.generation) return;
			await this.read(id);
		}
	}

	/** Signed out: forget everything. */
	clear() {
		this.generation += 1;
		this.held = {};
		this.last = null;
		this.readAt.clear();
		this.reading.clear();
		this.meanwhile.clear();
		this.recentEdits.clear();
		this.orderByPlaylist.clear();
	}
}

export const membership = new Membership();
