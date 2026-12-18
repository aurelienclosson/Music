// Dynamic immersive full-bleed color melt gradients for Mobile Daylight & Nocturne views
// (05 Now Playing, 07 Paroles, 08 File d'attente, 12 Playlist, 13 Artiste, 14 Album).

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
		const top = `hsl(${h1} 38% 12% / 0.54)`;
		const topClear = `hsl(${h1} 38% 12% / 0)`;
		const midClear = `hsl(${h2} 34% 14% / 0)`;
		const mid = `hsl(${h2} 34% 14% / 0.74)`;
		const deep = `hsl(${h1} 30% 11% / 0.95)`;
		const deeper = `hsl(${h1} 26% 9% / 0.98)`;
		const solid = `hsl(${h1} 26% 8% / 1)`;
		const colBase = `hsl(${h1} 26% 9%)`;

		return {
			base: solid,
			collectionBg: colBase,
			fallbackArtBg: `linear-gradient(155deg, hsl(${h1} 58% 36%), hsl(${h2} 48% 22%))`,
			playerScrim: `linear-gradient(180deg, ${top} 0%, ${topClear} 16%, ${midClear} 42%, ${mid} 56%, ${deep} 68%, ${deeper} 85%, ${solid} 100%)`,
			lyricsScrim: `linear-gradient(180deg, hsl(${h1} 36% 16% / 0.56) 0%, hsl(${h2} 30% 16% / 0.62) 38%, hsl(${h1} 28% 11% / 0.84) 74%, hsl(${h1} 26% 8% / 0.94) 100%)`,
			queueScrim: `linear-gradient(180deg, hsl(${h1} 34% 15% / 0.64) 0%, hsl(${h2} 30% 14% / 0.72) 36%, hsl(${h1} 26% 10% / 0.88) 72%, hsl(${h1} 24% 8% / 0.95) 100%)`,
			collectionScrim: `linear-gradient(180deg, hsl(${h1} 36% 12% / 0.48) 0%, ${topClear} 14%, ${midClear} 24%, hsl(${h2} 30% 12% / 0.78) 38%, hsl(${h1} 26% 9% / 0.98) 49%, #0b0b0f 100%)`
		};
	}

	// Daylight: luminous pastel cover-tinted atmospheric melt into pure white canvas
	const top = `hsl(${h1} 45% 96% / 0.84)`;
	const topClear = `hsl(${h1} 45% 96% / 0)`;
	const midClear = `hsl(${h2} 42% 95% / 0)`;
	const mid = `hsl(${h2} 42% 95% / 0.78)`;
	const soft = `hsl(${h1} 38% 96% / 0.96)`;
	const softer = `hsl(${h1} 32% 97% / 0.99)`;
	const solid = `hsl(${h1} 28% 98% / 1)`;
	const colBase = `hsl(${h1} 36% 97%)`;

	return {
		base: solid,
		collectionBg: colBase,
		fallbackArtBg: `linear-gradient(155deg, hsl(${h1} 65% 74%), hsl(${h2} 55% 62%))`,
		playerScrim: `linear-gradient(180deg, ${top} 0%, ${topClear} 16%, ${midClear} 42%, ${mid} 55%, ${soft} 67%, ${softer} 85%, ${solid} 100%)`,
		lyricsScrim: `linear-gradient(180deg, hsl(${h1} 52% 94% / 0.68) 0%, hsl(${h2} 52% 95% / 0.72) 38%, hsl(${h1} 42% 96% / 0.86) 74%, hsl(${h1} 32% 98% / 0.94) 100%)`,
		queueScrim: `linear-gradient(180deg, hsl(${h1} 48% 94% / 0.74) 0%, hsl(${h2} 46% 95% / 0.78) 36%, hsl(${h1} 38% 96% / 0.90) 72%, hsl(${h1} 30% 98% / 0.96) 100%)`,
		collectionScrim: `linear-gradient(180deg, hsl(${h1} 46% 95% / 0.80) 0%, ${topClear} 14%, ${midClear} 24%, hsl(${h2} 40% 95% / 0.82) 38%, hsl(${h1} 34% 97% / 0.98) 49%, #ffffff 100%)`
	};
}
