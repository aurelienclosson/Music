import type { Tile } from '#lib/shared/mock.ts';
import { ui } from '#lib/shared/ui.svelte.ts';

/** Opens the appropriate mobile bottom sheet for a tile instead of the desktop ContextMenu. */
export function openMobileTileActions(tile: Tile, e?: MouseEvent) {
	e?.preventDefault();
	if (tile.track) {
		ui.openMobileTrackActions(tile.track);
		return;
	}
	if (tile.kind === 'album' || tile.kind === 'playlist' || tile.kind === 'artist') {
		ui.openMobileCollectionActions({
			kind: tile.kind === 'playlist' && tile.id.startsWith('MPSP') ? 'podcast' : tile.kind,
			id: tile.id,
			title: tile.title,
			subtitle: tile.subtitle,
			hue: tile.hue,
			mosaic: tile.mosaic,
			cover: tile.cover ?? null
		});
	}
}
