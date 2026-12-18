import { goto } from '$app/navigation';
import { ArrowDown, CircleCheck, Disc3, Eye, EyeOff, Heart, Link, ListEnd, ListPlus, ListStart, Pencil, Trash2, User } from '#lib/icons/index.ts';
import { api } from '#lib/shared/api.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import { library } from '#lib/shared/library.svelte.ts';
import { YTM_ORIGIN, collectionUrl, artistHref, trackUrl } from '#lib/shared/links.ts';
import { membership } from '#lib/shared/membership.svelte.ts';
import type { MenuItem } from '#lib/shared/menu.svelte.ts';
import { albumIdOf, type Collection, type Tile, type Track } from '#lib/shared/mock.ts';
import { offline } from '#lib/shared/offline.svelte.ts';
import { collectionPlaylistPicker, playlistPicker } from '#lib/shared/picker.svelte.ts';
import { player } from '#lib/shared/player.svelte.ts';
import { inTauri } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import { ui } from '#lib/shared/ui.svelte.ts';

// What each "…" button and right click offers. Items are rebuilt every time a menu opens, so they
// always reflect the current state (liked or not, available playlists…).

async function copy(url: string) {
	try {
		await navigator.clipboard.writeText(url);
		toast.show(t('toast.linkCopied'));
	} catch {
		toast.show(t('toast.copyFailed'));
	}
}

/** The "add to playlist" button of the player: the tick boxes, straight away. */
export function playlistMenu(track: Track): () => MenuItem[] {
	const picker = playlistPicker(track);
	picker.onopen?.();
	return picker.submenu as () => MenuItem[];
}

export function trackMenu(track: Track): MenuItem[] {
	const liked = ui.isLiked(track.id);
	const downloaded = offline.isDownloaded(track.id);
	const isOff = downloaded || offline.isDownloading(track.id);
	const albumId = track.albumId?.trim() || (!inTauri ? albumIdOf(track) : undefined);
	const artistId = track.artistId?.trim() || track.artists?.find((credit) => credit.id?.trim())?.id?.trim();
	const items: MenuItem[] = [
		{
			label: t('menu.playNext'),
			icon: ListStart,
			onselect: () => {
				player.playNext([track]);
				toast.show(t('toast.playNext'));
			}
		},
		{
			label: t('menu.addToQueue'),
			icon: ListEnd,
			onselect: () => {
				player.enqueue([track]);
				toast.show(t('toast.addedToQueue'));
			}
		},
		{ label: t('menu.addToPlaylist'), icon: ListPlus, ...playlistPicker(track) },
		{
			label: liked ? t('common.unlike') : t('common.like'),
			icon: Heart,
			onselect: () => ui.toggleLike(track)
		},
		{
			label: isOff ? t('offline.remove') : t('offline.download'),
			icon: downloaded ? CircleCheck : isOff ? Trash2 : ArrowDown,
			onselect: () => void offline.toggleTrack(track)
		}
	];
	if (!ui.carMode) {
		if (artistId || (!inTauri && track.artist.trim())) {
			items.push({ label: t('menu.goToArtist'), icon: User, onselect: () => goto(artistHref(track.artist, artistId)) });
		}
		if (albumId) {
			const isPodcastShow = albumId.startsWith('MPSP') || albumId.startsWith('VLMPSP');
			const targetHref = isPodcastShow
				? `/playlist/${encodeURIComponent(albumId.replace(/^VL/, ''))}`
				: `/album/${encodeURIComponent(albumId)}`;
			items.push({ label: t('menu.goToAlbum'), icon: Disc3, onselect: () => goto(targetHref) });
		}
	}
	items.push({ label: t('menu.copyLink'), icon: Link, onselect: () => copy(trackUrl(track.id)) });
	return items;
}

export function tileMenu(tile: Tile): MenuItem[] {
	if (tile.kind === 'track') {
		const track: Track = tile.track ?? {
			id: tile.id,
			title: tile.title,
			artist: tile.subtitle.split('•')[0]?.trim() || tile.subtitle,
			album: '',
			duration: 0,
			hue: tile.hue,
			cover: tile.cover
		};
		return trackMenu(track);
	}
	if (tile.kind === 'artist') {
		return [
			{
				label: t('menu.playNext'),
				icon: ListStart,
				onselect: () => {
					api.page('artist', tile.id)
						.then((v) => {
							const tracks = v.tracks.length > 0 ? v.tracks : v.shelves.flatMap((s) => s.tracks ?? []);
							if (tracks.length === 0) toast.show(t('toast.nothingToPlay'));
							else {
								player.playNext(tracks);
								toast.show(t('toast.playNext'));
							}
						})
						.catch(() => toast.show(t('toast.loadFailed')));
				}
			},
			{
				label: t('menu.addToQueue'),
				icon: ListEnd,
				onselect: () => {
					api.page('artist', tile.id)
						.then((v) => {
							const tracks = v.tracks.length > 0 ? v.tracks : v.shelves.flatMap((s) => s.tracks ?? []);
							if (tracks.length === 0) toast.show(t('toast.nothingToPlay'));
							else {
								player.enqueue(tracks);
								toast.show(t('toast.addedToQueue'));
							}
						})
						.catch(() => toast.show(t('toast.loadFailed')));
				}
			},
			{
				label: t('menu.goToArtist'),
				icon: User,
				onselect: () => goto(artistHref(tile.title, tile.id))
			},
			{
				label: t('menu.copyLink'),
				icon: Link,
				onselect: () => copy(`${YTM_ORIGIN}/channel/${encodeURIComponent(tile.id)}`)
			}
		];
	}
	const kind = tile.kind === 'playlist' ? 'playlist' : 'album';
	const orderTileTracks = (v: { tracks: Track[]; addedOrder?: 'newest-first' | 'oldest-first' }) => {
		if (kind !== 'playlist') return v.tracks;
		const rec = membership.reconcile(tile.id, v.tracks, v.addedOrder);
		return v.addedOrder === 'oldest-first' ? [...rec].reverse() : rec;
	};
	const items: MenuItem[] = [
		{
			label: t('menu.playNext'),
			icon: ListStart,
			onselect: () => {
				api.page(kind, tile.id)
					.then((v) => {
						const tracks = orderTileTracks(v);
						if (tracks.length === 0) toast.show(t('toast.nothingToPlay'));
						else {
							player.playNext(tracks);
							toast.show(t('toast.playNext'));
						}
					})
					.catch(() => toast.show(t('toast.loadFailed')));
			}
		},
		{
			label: t('menu.addToQueue'),
			icon: ListEnd,
			onselect: () => {
				api.page(kind, tile.id)
					.then((v) => {
						const tracks = orderTileTracks(v);
						if (tracks.length === 0) toast.show(t('toast.nothingToPlay'));
						else {
							player.enqueue(tracks);
							toast.show(t('toast.addedToQueue'));
						}
					})
					.catch(() => toast.show(t('toast.loadFailed')));
			}
		}
	];
	if (kind === 'album') {
		items.push({
			label: t('menu.goToAlbum'),
			icon: Disc3,
			onselect: () => goto(`/album/${encodeURIComponent(tile.id)}`)
		});
	}
	const tileStatus = offline.collectionStatus(tile.id);
	const tileIsOff = tileStatus.state === 'downloaded' || tileStatus.state === 'downloading' || tileStatus.syncing;
	items.push({
		label: tileIsOff ? t('offline.remove') : t('offline.download'),
		icon: tileStatus.state === 'downloaded' ? CircleCheck : tileIsOff ? Trash2 : ArrowDown,
		onselect: () =>
			void offline.toggleCollection({
				kind,
				id: tile.id,
				title: tile.title,
				subtitle: tile.subtitle,
				cover: tile.cover
			})
	});
	if (tileStatus.registered && !tileIsOff) {
		items.push({ label: t('offline.remove'), icon: Trash2, onselect: () => void offline.removeCollection(tile.id) });
	}
	items.push({ label: t('menu.copyLink'), icon: Link, onselect: () => copy(collectionUrl(tile.id)) });
	const tileNorm = tile.id.startsWith('VL') ? tile.id.slice(2) : tile.id;
	if (kind === 'playlist' && !tileNorm.startsWith('MPSP') && library.playlists.some((p) => library.normId(p.id) === library.normId(tile.id))) {
		const hidden = library.isHidden(tile.id);
		items.push({
			label: hidden ? t('library.unhide') : t('library.hide'),
			icon: hidden ? Eye : EyeOff,
			onselect: () => library.setHidden(tile.id, !hidden)
		});
		if (tileNorm !== 'LM' && tileNorm !== 'SE' && !tileNorm.startsWith('RD')) {
			items.push({
				label: t('library.editPlaylist'),
				icon: Pencil,
				onselect: () => {
					const pl = library.playlists.find((p) => library.normId(p.id) === library.normId(tile.id));
					const initialTracks = pl?.tracks ?? [];
					ui.openCoverDialog(tile.id, pl?.title ?? tile.title, initialTracks);
					void api
						.page('playlist', tile.id)
						.then((v) => {
							if (ui.coverDialog.open && library.normId(ui.coverDialog.playlistId) === library.normId(tile.id)) {
								ui.coverDialog = {
									...ui.coverDialog,
									playlistDescription: ui.coverDialog.playlistDescription ?? v.description ?? '',
									tracks: ui.coverDialog.tracks.length > 0 ? ui.coverDialog.tracks : orderTileTracks(v)
								};
							}
						})
						.catch(() => {});
				}
			});
			items.push({
				label: t('library.deletePlaylist'),
				icon: Trash2,
				onselect: () => ui.openDeleteDialog(tile.id, tile.title)
			});
		}
	}
	return items;
}

export function queueTrackMenu(track: Track, index: number): MenuItem[] {
	const items = trackMenu(track);
	items.unshift({
		label: t('queue.remove'),
		icon: Trash2,
		onselect: () => {
			player.remove(index);
			toast.show(t('toast.removedFromQueue'));
		}
	});
	return items;
}

export function collectionMenu(
	c: Pick<Collection, 'id' | 'tracks'> & {
		title?: string;
		subtitle?: string;
		description?: string;
		hue?: number;
		kind?: string;
		cover?: string | null;
	}
): MenuItem[] {
	const kind = c.kind === 'album' ? 'album' : 'playlist';
	const colStatus = offline.collectionStatus(c.id, c.tracks);
	const colIsOff = colStatus.state === 'downloaded' || colStatus.state === 'downloading' || colStatus.syncing;
	const orderCollectionTracks = (v: { tracks: Track[]; addedOrder?: 'newest-first' | 'oldest-first' }) => {
		if (kind !== 'playlist') return v.tracks;
		const rec = membership.reconcile(c.id, v.tracks, v.addedOrder);
		return v.addedOrder === 'oldest-first' ? [...rec].reverse() : rec;
	};
	const items: MenuItem[] = [
		{
			label: t('menu.playNext'),
			icon: ListStart,
			onselect: () => {
				if (c.tracks.length > 0) {
					player.playNext(c.tracks);
					toast.show(t('toast.playNext'));
					return;
				}
				api.page(kind, c.id)
					.then((v) => {
						const tracks = orderCollectionTracks(v);
						if (tracks.length === 0) toast.show(t('toast.nothingToPlay'));
						else {
							player.playNext(tracks);
							toast.show(t('toast.playNext'));
						}
					})
					.catch(() => toast.show(t('toast.loadFailed')));
			}
		},
		{
			label: t('menu.addToQueue'),
			icon: ListEnd,
			onselect: () => {
				if (c.tracks.length > 0) {
					player.enqueue(c.tracks);
					toast.show(t('toast.addedToQueue'));
					return;
				}
				api.page(kind, c.id)
					.then((v) => {
						const tracks = orderCollectionTracks(v);
						if (tracks.length === 0) toast.show(t('toast.nothingToPlay'));
						else {
							player.enqueue(tracks);
							toast.show(t('toast.addedToQueue'));
						}
					})
					.catch(() => toast.show(t('toast.loadFailed')));
			}
		},
		{ label: t('menu.addToPlaylist'), icon: ListPlus, ...collectionPlaylistPicker(c.tracks, c.id) },
		{
			label: colIsOff ? t('offline.remove') : t('offline.download'),
			icon: colStatus.state === 'downloaded' ? CircleCheck : colIsOff ? Trash2 : ArrowDown,
			onselect: () =>
				void offline.toggleCollection({
					kind: c.kind === 'podcast' ? 'podcast' : kind,
					id: c.id,
					title: c.title,
					subtitle: c.subtitle,
					hue: c.hue,
					cover: c.cover,
					tracks: c.tracks.length > 0 ? c.tracks : undefined
				})
		},
		{ label: t('menu.copyLink'), icon: Link, onselect: () => copy(collectionUrl(c.id)) }
	];
	if (colStatus.registered && !colIsOff) {
		items.push({ label: t('offline.remove'), icon: Trash2, onselect: () => void offline.removeCollection(c.id) });
	}
	// User playlists: allow hiding, changing cover, and deleting (only for playlists in the user's library, never podcast shows or system playlists)
	const norm = c.id.startsWith('VL') ? c.id.slice(2) : c.id;
	if (
		(c.kind === 'playlist' || c.kind === undefined) &&
		!norm.startsWith('MPSP') &&
		library.playlists.some((p) => library.normId(p.id) === library.normId(c.id))
	) {
		const hidden = library.isHidden(c.id);
		items.push({
			label: hidden ? t('library.unhide') : t('library.hide'),
			icon: hidden ? Eye : EyeOff,
			onselect: () => library.setHidden(c.id, !hidden)
		});
		if (norm !== 'LM' && norm !== 'SE' && !norm.startsWith('RD')) {
			items.push({
				label: t('library.editPlaylist'),
				icon: Pencil,
				onselect: () => {
					const pl = library.playlists.find((p) => library.normId(p.id) === library.normId(c.id));
					const initialTracks = c.tracks.length > 0 ? c.tracks : (pl?.tracks ?? []);
					ui.openCoverDialog(c.id, c.title ?? pl?.title ?? '', initialTracks, c.description);
					if (initialTracks.length === 0 || c.description === undefined) {
						void api
							.page('playlist', c.id)
							.then((v) => {
								if (ui.coverDialog.open && library.normId(ui.coverDialog.playlistId) === library.normId(c.id)) {
									ui.coverDialog = {
										...ui.coverDialog,
										playlistDescription: ui.coverDialog.playlistDescription ?? v.description ?? '',
										tracks: ui.coverDialog.tracks.length > 0 ? ui.coverDialog.tracks : orderCollectionTracks(v)
									};
								}
							})
							.catch(() => {});
					}
				}
			});
			items.push({
				label: t('library.deletePlaylist'),
				icon: Trash2,
				onselect: () => ui.openDeleteDialog(c.id, c.title ?? '')
			});
		}
	}
	return items;
}
