/**
 * Shared artwork aspect-ratio classification, HD cover re-export, and editorial greeting helpers
 * for Desktop & Mobile immersive views. Enforces zero-cropping high-resolution (`1200x1200`)
 * cover upgrades via `hiResCover` and natural aspect-ratio preservation across `1:1` and `16:9` media.
 */

import { hiResCover } from '#lib/shared/catalog.ts';

export { hiResCover };
export type ArtworkShape = 'square' | 'wide' | 'portrait';

/**
 * Classifies an image's natural aspect ratio (`naturalWidth / naturalHeight`) so square
 * album/playlist covers (`ratio <= 1.2`) and wide artist banners (`ratio > 1.2`) each render
 * at 100% uncropped fidelity.
 */
export function classifyArtworkRatio(naturalWidth: number, naturalHeight: number): {
	ratio: number;
	shape: ArtworkShape;
} {
	if (
		!Number.isFinite(naturalWidth) ||
		!Number.isFinite(naturalHeight) ||
		naturalWidth <= 0 ||
		naturalHeight <= 0
	) {
		return { ratio: 1, shape: 'square' };
	}
	const ratio = naturalWidth / naturalHeight;
	if (ratio > 1.2) return { ratio, shape: 'wide' };
	if (ratio < 0.88) return { ratio, shape: 'portrait' };
	return { ratio, shape: 'square' };
}

/**
 * Extracts a clean user first name from a Google Account full name (`"Aurélien Closson"` -> `"Aurélien"`),
 * preserving hyphenated given names (`"Jean-Luc"`) and stripping leading `@` handles or email domains.
 */
export function extractFirstName(rawName: string | null | undefined): string {
	const cleaned = (rawName ?? '').trim().replace(/^@+/, '');
	if (!cleaned) return '';
	const withoutDomain = cleaned.includes('@') ? cleaned.split('@', 1)[0].trim() : cleaned;
	if (!withoutDomain) return '';
	return withoutDomain.split(/\s+/)[0] ?? '';
}
