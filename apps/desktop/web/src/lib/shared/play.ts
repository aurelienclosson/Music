// Playing what a card or a header stands for: a track plays alone, anything else plays its tracks shuffled.

import { api } from '#lib/shared/api.ts';
import { auth } from '#lib/shared/auth.svelte.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
import type { Tile } from '#lib/shared/mock.ts';
import { player, shuffle } from '#lib/shared/player.svelte.ts';
import { toast } from '#lib/shared/toast.svelte.ts';

let playRequest = 0;

export async function playTile(tile: Tile) {
	const request = ++playRequest;
	const initialVersion = player.queueVersion;
	const initialAccount = auth.epoch;
	const stillRequested = () =>
		request === playRequest && initialVersion === player.queueVersion && initialAccount === auth.epoch;
	if (tile.track) return player.play([tile.track]);
	if (tile.kind === 'track') return;
	try {
		const view = await api.page(tile.kind, tile.id);
		if (!stillRequested()) return;
		const raw = tile.kind === 'playlist' ? membership.reconcile(tile.id, view.tracks, view.addedOrder) : view.tracks;
		let tracks = tile.kind === 'playlist' && view.addedOrder === 'oldest-first' ? [...raw].reverse() : raw;
		if (tracks.length === 0 && tile.kind === 'artist') {
			const shelfTracks = view.shelves.flatMap((s) => s.tracks ?? []);
			if (shelfTracks.length > 0) {
				tracks = shelfTracks;
			} else {
				const firstCollection = view.shelves
					.flatMap((s) => s.tiles)
					.find((tl) => tl.kind === 'album' || tl.kind === 'playlist');
				if (firstCollection) {
					const subView = await api.page(firstCollection.kind === 'playlist' ? 'playlist' : 'album', firstCollection.id);
					if (!stillRequested()) return;
					const subRaw =
						firstCollection.kind === 'playlist'
							? membership.reconcile(firstCollection.id, subView.tracks, subView.addedOrder)
							: subView.tracks;
					tracks = firstCollection.kind === 'playlist' && subView.addedOrder === 'oldest-first' ? [...subRaw].reverse() : subRaw;
				}
			}
		}
		if (tracks.length === 0) {
			toast.show(t('toast.nothingToPlay'));
			return;
		}
		player.playShuffled(tracks);
		const queueVersion = player.queueVersion;
		const fullPlaylistId =
			tile.kind === 'playlist' && view.continuation
				? playlistKey(tile.id)
				: tile.kind === 'artist' && view.continuation && view.songsPlaylistId
					? playlistKey(view.songsPlaylistId)
					: null;
		if (fullPlaylistId) {
			void api
				.playlistTracks(fullPlaylistId)
				.then((fullRaw) => {
					if (auth.epoch !== initialAccount) return;
					const fullRec = tile.kind === 'playlist' ? membership.reconcile(fullPlaylistId, fullRaw, view.addedOrder) : fullRaw;
					if (fullRec.length > view.tracks.length) {
						api.setCached(`page:${tile.kind}:${tile.id}`, { ...view, tracks: fullRec, continuation: null });
					}
					const full = tile.kind === 'playlist' && view.addedOrder === 'oldest-first' ? [...fullRec].reverse() : fullRec;
					if (player.queueVersion === queueVersion && full.length > tracks.length && player.current) {
						player.setOriginalQueue(full);
						if (player.shuffle) {
							const curId = player.current.id;
							const curIdx = full.findIndex((tr) => tr.id === curId);
							const rest = curIdx >= 0 ? full.filter((_, i) => i !== curIdx) : full.filter((tr) => tr.id !== curId);
							player.setQueue([player.current, ...shuffle(rest)], 0);
						} else {
							const curIdx = full.findIndex((tr) => tr.id === player.current?.id);
							player.setQueue(full, curIdx >= 0 ? curIdx : player.index);
						}
					}
				})
				.catch(() => undefined);
		}
	} catch {
		if (stillRequested()) toast.show(t('toast.loadFailed'));
	}
}
