/**
 * Dynamic immersive full-bleed color-melt gradients and HD artwork helpers for Mobile
 * Daylight & Nocturne views (Now Playing, Lyrics, Queue, Playlist, Artist, Album).
 * Preserves 100% uncropped top hero visibility while dissolving the bottom edge seamlessly
 * into a living blurred cover-tinted atmospheric canvas.
 */

function normHue(hue: number): number {
	const h = Number.isFinite(hue) ? hue % 360 : 240;
	return h < 0 ? h + 360 : h;
}

export interface ImmersiveColors {
	base: string;
	playerScrim: string;
	lyricsScrim: string;
	queueScrim: string;
	collectionScrim: string;
	collectionBg: string;
	fallbackArtBg: string;
}

export function immersiveColors(hue: number, dark: boolean): ImmersiveColors {
	const h1 = normHue(hue);
	const h2 = normHue(h1 + 28);

	if (dark) {
		const top = `hsl(${h1} 36% 10% / 0.42)`;
		const topClear = `hsl(${h1} 36% 10% / 0)`;
		const midClear = `hsl(${h2} 34% 12% / 0)`;
		const mid = `hsl(${h2} 34% 13% / 0.68)`;
		const deep = `hsl(${h1} 30% 10% / 0.92)`;
		const deeper = `hsl(${h1} 26% 9% / 0.97)`;
		const solid = `hsl(${h1} 26% 8% / 1)`;
		const colBase = `hsl(${h1} 26% 9%)`;

		return {
			base: solid,
			collectionBg: colBase,
			fallbackArtBg: `linear-gradient(155deg, hsl(${h1} 58% 36%), hsl(${h2} 48% 22%))`,
			playerScrim: `linear-gradient(180deg, ${top} 0%, ${topClear} 16%, ${midClear} 46%, ${mid} 60%, ${deep} 72%, ${deeper} 86%, ${solid} 100%)`,
			lyricsScrim: `linear-gradient(180deg, hsl(${h1} 36% 16% / 0.56) 0%, hsl(${h2} 30% 16% / 0.62) 38%, hsl(${h1} 28% 11% / 0.84) 74%, hsl(${h1} 26% 8% / 0.94) 100%)`,
			queueScrim: `linear-gradient(180deg, hsl(${h1} 34% 15% / 0.64) 0%, hsl(${h2} 30% 14% / 0.72) 36%, hsl(${h1} 26% 10% / 0.88) 72%, hsl(${h1} 24% 8% / 0.95) 100%)`,
			collectionScrim: `linear-gradient(180deg, hsl(${h1} 34% 10% / 0.34) 0%, ${topClear} 18%, ${midClear} 76%, hsl(${h2} 30% 11% / 0.46) 90%, hsl(${h1} 26% 9% / 0.86) 100%)`
		};
	}

	// Daylight: luminous pastel cover-tinted atmospheric melt into crisp light canvas
	const top = `hsl(${h1} 42% 97% / 0.52)`;
	const topClear = `hsl(${h1} 42% 97% / 0)`;
	const midClear = `hsl(${h2} 40% 96% / 0)`;
	const mid = `hsl(${h2} 42% 95% / 0.74)`;
	const soft = `hsl(${h1} 38% 96% / 0.94)`;
	const softer = `hsl(${h1} 32% 97% / 0.98)`;
	const solid = `hsl(${h1} 28% 98% / 1)`;
	const colBase = `hsl(${h1} 36% 97%)`;

	return {
		base: solid,
		collectionBg: colBase,
		fallbackArtBg: `linear-gradient(155deg, hsl(${h1} 65% 74%), hsl(${h2} 55% 62%))`,
		playerScrim: `linear-gradient(180deg, ${top} 0%, ${topClear} 16%, ${midClear} 46%, ${mid} 59%, ${soft} 71%, ${softer} 86%, ${solid} 100%)`,
		lyricsScrim: `linear-gradient(180deg, hsl(${h1} 52% 94% / 0.68) 0%, hsl(${h2} 52% 95% / 0.72) 38%, hsl(${h1} 42% 96% / 0.86) 74%, hsl(${h1} 32% 98% / 0.94) 100%)`,
		queueScrim: `linear-gradient(180deg, hsl(${h1} 48% 94% / 0.74) 0%, hsl(${h2} 46% 95% / 0.78) 36%, hsl(${h1} 38% 96% / 0.90) 72%, hsl(${h1} 30% 98% / 0.96) 100%)`,
		collectionScrim: `linear-gradient(180deg, hsl(${h1} 44% 96% / 0.44) 0%, ${topClear} 18%, ${midClear} 76%, hsl(${h2} 38% 96% / 0.52) 90%, hsl(${h1} 34% 97% / 0.88) 100%)`
	};
}

export function mosaicField(h: number): string {
	const safeH = Number.isFinite(h) ? Math.round(h) : 220;
	return `radial-gradient(circle at 28% 22%, hsl(${safeH} 58% 54% / 0.8), transparent 62%), linear-gradient(155deg, hsl(${safeH} 48% 36%), hsl(${(safeH + 42) % 360} 42% 24%))`;
}
