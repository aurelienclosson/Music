import { slug, type Tile } from '#lib/shared/mock.ts';

/**
 * Sharing links always target YouTube Music, never youtube.com (see docs/architecture.md).
 * These are the web URLs of the real service, used by "copy link" and "open in browser".
 */
export const YTM_ORIGIN = 'https://music.youtube.com';

/** Public pages of the real service. Ids are placeholders until the YouTube Music client provides real ones. */
export const trackUrl = (id: string) => `${YTM_ORIGIN}/watch?v=${encodeURIComponent(id)}`;
export const collectionUrl = (id: string) => {
	if (id.startsWith('MPREb_') || id.startsWith('MPSP')) return `${YTM_ORIGIN}/browse/${encodeURIComponent(id)}`;
	if (id.startsWith('UC')) return `${YTM_ORIGIN}/channel/${encodeURIComponent(id)}`;
	return `${YTM_ORIGIN}/playlist?list=${encodeURIComponent(id.startsWith('VL') ? id.slice(2) : id)}`;
};

/** An artist's page: by id when the service gave one, otherwise by name (demo data). */
export const artistHref = (name: string, id?: string) => (id ? `/artist/${encodeURIComponent(id)}` : `/artist/${slug(name)}`);

/** The page a tile opens; none for a track tile, which plays instead. */
export const tileHref = (tile: Tile) => (tile.kind === 'track' ? undefined : `/${tile.kind}/${encodeURIComponent(tile.id)}`);
