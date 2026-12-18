import { Plus } from '#lib/icons/index.ts';
import { api } from '#lib/shared/api.ts';
import { auth } from '#lib/shared/auth.svelte.ts';
import { duplicatePrompt } from '#lib/shared/duplicate.svelte.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import { library } from '#lib/shared/library.svelte.ts';
import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
import { menu, type MenuItem } from '#lib/shared/menu.svelte.ts';
import type { Track } from '#lib/shared/mock.ts';
import { inTauri } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import { ui } from '#lib/shared/ui.svelte.ts';

/** The account's playlists as the last menu got them: the next menu shows them at once, then refreshes them. */
let known = $state.raw<{ id: string; title: string }[] | null>(null);
let pickerEpoch = 0;
const inFlightEdits = new Set<string>();

export function clearPickerCache() {
	pickerEpoch += 1;
	known = null;
	inFlightEdits.clear();
}

/**
 * The "Add to playlist" level of a track's menu: one tick box per playlist, ticked when the track is
 * already in it. Ticking adds, unticking removes, and the menu stays open so the track can go to
 * several playlists in a row. In the app, what each playlist holds comes from `membership` (read in
 * the background, so the ticks are there when the level opens); in a browser the playlists are the
 * demo ones. Every change is announced so that an open playlist page follows it.
 */
/** Shared helper to check whether a track is in a given playlist across Tauri and demo mode. */
export function isTrackInPlaylist(playlistId: string, trackId: string): boolean {
	return inTauri
		? membership.has(playlistId, trackId)
		: !!library.playlists.find((p) => playlistKey(p.id) === playlistKey(playlistId))?.tracks.some((x) => x.id === trackId);
}

/** Shared helper to check whether a track belongs to any user playlist (excluding Liked Songs) across Tauri and demo mode. */
export function isTrackInAnyPlaylist(trackId: string): boolean {
	if (inTauri) return membership.isInAnyPlaylist(trackId);
	return library.playlists.some((p) => {
		const k = playlistKey(p.id);
		if (k === 'LM' || k === 'liked' || k === 'on-repeat' || k === 'SE') return false;
		return p.tracks.some((x) => x.id === trackId);
	});
}

/** Shared helper to toggle (add or remove) a track in a playlist with optimistic updates & reliable `setVideoId` removal. */
export function toggleTrackInPlaylist(
	playlistId: string,
	playlistTitle: string,
	track: Track,
	forceAdd?: boolean
): void {
	const add = forceAdd ?? !isTrackInPlaylist(playlistId, track.id);
	if (!inTauri) {
		if (add) library.add(playlistId, track);
		else library.remove(playlistId, track.id);
		membership.set(playlistId, track.id, add);
		membership.announce(playlistId, track, add);
		return;
	}
	const editKey = `${playlistKey(playlistId)}:${track.id}`;
	if (inFlightEdits.has(editKey)) return;
	inFlightEdits.add(editKey);
	const accountEpoch = auth.epoch;
	membership.set(playlistId, track.id, add);
	membership.announce(playlistId, track, add);
	const editCall = !add && track.setVideoId
		? api.editPlaylist(playlistId, track.id, add, undefined, track.setVideoId)
		: api.editPlaylist(playlistId, track.id, add);
	editCall
		.catch(async (e: unknown) => {
			if (accountEpoch !== auth.epoch) return;
			// The service refuses a song the playlist already holds: say so, and let the user decide.
			if (add && e === 'duplicate') {
				membership.set(playlistId, track.id, true);
				menu.close();
				if (await duplicatePrompt.ask(track.title, playlistTitle)) {
					if (accountEpoch !== auth.epoch) return;
					await api
						.editPlaylist(playlistId, track.id, true, true)
						.then(() => {
							if (accountEpoch === auth.epoch) membership.announce(playlistId, track, true);
						})
						.catch(() => {
							if (accountEpoch === auth.epoch) toast.show(t('toast.playlistEditFailed', { name: playlistTitle }));
						});
				}
				return;
			}
			membership.set(playlistId, track.id, !add);
			membership.announce(playlistId, track, !add);
			toast.show(t('toast.playlistEditFailed', { name: playlistTitle }));
		})
		.finally(() => {
			inFlightEdits.delete(editKey);
		});
}

export function playlistPicker(track: Track): Pick<MenuItem, 'submenu' | 'onopen'> {
	let failed = $state(false);
	let askedEpoch = -1;

	function load() {
		if (!inTauri || askedEpoch === pickerEpoch) return;
		const epoch = pickerEpoch;
		askedEpoch = epoch;
		failed = false;
		api
			.playlistsFor(track.id)
			.then((list) => {
				if (epoch !== pickerEpoch) return;
				known = list.map(({ id, title }) => ({ id, title }));
				for (const c of list) {
					if (c.contains) {
						if (typeof membership.seed === 'function') membership.seed(c.id, [track.id]);
						else membership.set(c.id, track.id, true);
					}
					void membership.read(c.id);
				}
			})
			.catch(() => {
				if (epoch !== pickerEpoch) return;
				failed = !known;
				if (askedEpoch === epoch) askedEpoch = -1; // opening the level again tries again
			});
	}

	const isIn = (id: string) => isTrackInPlaylist(id, track.id);

	function toggle(id: string, title: string) {
		toggleTrackInPlaylist(id, title, track);
	}

	const row = (id: string, title: string): MenuItem => ({ label: title, keepOpen: true, checked: () => isIn(id), onselect: () => toggle(id, title) });

	function rows(): MenuItem[] {
		const head: MenuItem = { label: t('menu.newPlaylist'), icon: Plus, onselect: () => {
			ui.newPlaylistTrack = track;
			ui.newPlaylistOpen = true;
		}
	};
		if (!inTauri) {
			const own = library.playlists.filter((p) => p.id !== 'liked' && p.id !== 'on-repeat' && p.id !== 'LM');
			return [head, ...own.map((p) => row(p.id, p.title))];
		}
		if (known) {
			const rank = new Map(library.playlists.map((p, i) => [playlistKey(p.id), i]));
			const place = (id: string) => rank.get(playlistKey(id)) ?? Number.MAX_SAFE_INTEGER;
			return [head, ...[...known].sort((a, b) => place(a.id) - place(b.id)).map((c) => row(c.id, c.title))];
		}
		if (failed) return [head, { label: t('toast.playlistsFailed'), keepOpen: true }];
		return [head, { label: `${t('common.loading')}…`, keepOpen: true }];
	}

	return { submenu: rows, onopen: load };
}

/**
 * The "Add to playlist" submenu for a whole collection/playlist of tracks.
 * Lists the user's playlists. Selecting one adds all tracks to that playlist.
 */
export function collectionPlaylistPicker(tracks: Track[], sourceId?: string): Pick<MenuItem, 'submenu'> {
	async function addAllTo(targetId: string, title: string) {
		menu.close();
		const accountEpoch = auth.epoch;
		let ids: string[] = [];
		if (sourceId && inTauri) {
			try {
				ids = await api.playlistIds(sourceId);
			} catch {
				ids = [];
			}
			if (accountEpoch !== auth.epoch) return;
		}
		if (ids.length === 0) {
			ids = tracks.map((tr) => tr.id);
		}
		if (ids.length === 0) {
			toast.show(t('toast.noTracksToAdd'));
			return;
		}

		toast.show(t('toast.addingTracksToPlaylist', { name: title }));

		if (!inTauri) {
			for (const tr of tracks) {
				library.add(targetId, tr);
				membership.announce(targetId, tr, true);
			}
			toast.show(t('toast.tracksAddedToPlaylist', { name: title }));
			return;
		}

		try {
			await api.addTracksToPlaylist(targetId, ids);
			if (accountEpoch !== auth.epoch) return;
			const byId = new Map(tracks.map((tr) => [tr.id, tr]));
			for (const id of ids) {
				membership.set(targetId, id, true);
				const trackObj = byId.get(id);
				if (trackObj) membership.announce(targetId, trackObj, true);
			}
			toast.show(t('toast.tracksAddedToPlaylist', { name: title }));
		} catch (e) {
			if (accountEpoch !== auth.epoch) return;
			console.warn('Failed to add tracks to playlist:', e);
			toast.show(t('toast.playlistEditFailed', { name: title }));
		}
	}

	function rows(): MenuItem[] {
		const head: MenuItem = {
			label: t('menu.newPlaylist'),
			icon: Plus,
			onselect: () => {
				ui.newPlaylistTrack = tracks[0] ?? null;
				ui.newPlaylistOpen = true;
			}
		};
		const userPlaylists = library.playlists.filter((p) => p.id !== 'LM' && p.id !== 'liked');
		return [
			head,
			...userPlaylists.map((p) => ({
				label: p.title,
				onselect: () => void addAllTo(p.id, p.title)
			}))
		];
	}

	return { submenu: rows };
}
