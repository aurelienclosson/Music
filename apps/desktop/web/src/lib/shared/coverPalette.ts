/**
 * Live cover artwork RGB palette extractor (`coverPalette.ts`).
 * Samples a lightweight low-res thumbnail (`24x24` offscreen canvas) to extract the cover's actual
 * top-edge atmosphere (`topRgb`), bottom-edge dissolve color (`bottomRgb`), vibrant accent (`vibrantRgb`),
 * and contrast-safe Nocturne (`darkCanvasRgb`) & Daylight (`lightCanvasRgb`) canvas anchors.
 * Gracefully falls back to hue-derived colors whenever an external image host omits CORS headers.
 */

import { hiResCover } from '#lib/shared/catalog.ts';

const isBrowser = typeof window !== 'undefined' && typeof document !== 'undefined';

export type RgbTuple = readonly [number, number, number];

export interface CoverPalette {
	readonly topRgb: RgbTuple;
	readonly bottomRgb: RgbTuple;
	readonly vibrantRgb: RgbTuple;
	readonly darkCanvasRgb: RgbTuple;
	readonly lightCanvasRgb: RgbTuple;
}

const MAX_CACHE_ENTRIES = 160;
const SAMPLE_SIZE = 24;
const paletteCache = new Map<string, CoverPalette>();
const inflight = new Map<string, Promise<CoverPalette>>();

function clampByte(n: number): number {
	return Math.max(0, Math.min(255, Math.round(n)));
}

function normHue(hue: number): number {
	const h = Number.isFinite(hue) ? hue % 360 : 235;
	return h < 0 ? h + 360 : h;
}

export function hslToRgb(h: number, sPct: number, lPct: number): RgbTuple {
	const hn = normHue(h) / 360;
	const s = Math.max(0, Math.min(1, sPct / 100));
	const l = Math.max(0, Math.min(1, lPct / 100));
	if (s === 0) {
		const v = clampByte(l * 255);
		return [v, v, v];
	}
	const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
	const p = 2 * l - q;
	const hue2rgb = (t: number) => {
		let tt = t;
		if (tt < 0) tt += 1;
		if (tt > 1) tt -= 1;
		if (tt < 1 / 6) return p + (q - p) * 6 * tt;
		if (tt < 1 / 2) return q;
		if (tt < 2 / 3) return p + (q - p) * (2 / 3 - tt) * 6;
		return p;
	};
	return [
		clampByte(hue2rgb(hn + 1 / 3) * 255),
		clampByte(hue2rgb(hn) * 255),
		clampByte(hue2rgb(hn - 1 / 3) * 255)
	];
}

export function rgbCss(rgb: RgbTuple, alpha = 1): string {
	if (alpha >= 0.999) return `rgb(${rgb[0]} ${rgb[1]} ${rgb[2]})`;
	return `rgb(${rgb[0]} ${rgb[1]} ${rgb[2]} / ${Number(alpha.toFixed(3))})`;
}

function mixRgb(a: RgbTuple, b: RgbTuple, t: number): RgbTuple {
	const k = Math.max(0, Math.min(1, t));
	return [
		clampByte(a[0] + (b[0] - a[0]) * k),
		clampByte(a[1] + (b[1] - a[1]) * k),
		clampByte(a[2] + (b[2] - a[2]) * k)
	];
}

function deriveCanvasAnchors(bottom: RgbTuple, vibrant: RgbTuple): {
	darkCanvasRgb: RgbTuple;
	lightCanvasRgb: RgbTuple;
} {
	const tintedBase = mixRgb(bottom, vibrant, 0.24);
	const lum = (0.2126 * tintedBase[0] + 0.7152 * tintedBase[1] + 0.0722 * tintedBase[2]) / 255;
	// Nocturne anchor: preserve rich chromatic undertone at ~7-11% luminance so white typography always pops.
	const targetDarkScale = lum > 0.01 ? Math.min(0.42, 0.11 / Math.max(0.14, lum)) : 0.25;
	const darkCanvasRgb: RgbTuple = [
		clampByte(Math.max(7, tintedBase[0] * targetDarkScale)),
		clampByte(Math.max(8, tintedBase[1] * targetDarkScale)),
		clampByte(Math.max(11, tintedBase[2] * targetDarkScale))
	];
	// Daylight anchor: luminous pastel tint (~94-97% luminance) so dark slate typography stays crisp.
	const lightCanvasRgb = mixRgb([247, 247, 250], mixRgb(vibrant, bottom, 0.4), 0.13);
	return { darkCanvasRgb, lightCanvasRgb };
}

export function fallbackCoverPalette(hue: number): CoverPalette {
	const h = normHue(hue);
	const topRgb = hslToRgb(h, 52, 26);
	const bottomRgb = hslToRgb((h + 18) % 360, 48, 16);
	const vibrantRgb = hslToRgb((h + 12) % 360, 74, 52);
	const { darkCanvasRgb, lightCanvasRgb } = deriveCanvasAnchors(bottomRgb, vibrantRgb);
	return { topRgb, bottomRgb, vibrantRgb, darkCanvasRgb, lightCanvasRgb };
}

function buildSamplerUrl(src: string): string {
	// Request a distinct 64px thumbnail on Google/YTM CDN URLs so CORS sampling never collides
	// with the non-CORS 1200x1200 hero image entry in Chromium's memory cache.
	if (/googleusercontent\.com|ggpht\.com/i.test(src)) {
		return hiResCover(src, 64) ?? src;
	}
	return src;
}

function averageBand(data: Uint8ClampedArray, width: number, yStart: number, yEnd: number): RgbTuple {
	let rSum = 0;
	let gSum = 0;
	let bSum = 0;
	let weightSum = 0;
	for (let y = yStart; y < yEnd; y++) {
		for (let x = 0; x < width; x++) {
			const idx = (y * width + x) * 4;
			const a = data[idx + 3] / 255;
			if (a < 0.15) continue;
			rSum += data[idx] * a;
			gSum += data[idx + 1] * a;
			bSum += data[idx + 2] * a;
			weightSum += a;
		}
	}
	if (weightSum <= 0) return [18, 18, 24];
	return [
		clampByte(rSum / weightSum),
		clampByte(gSum / weightSum),
		clampByte(bSum / weightSum)
	];
}

function extractVibrant(data: Uint8ClampedArray, fallback: RgbTuple): RgbTuple {
	let bestScore = -1;
	let best: RgbTuple = fallback;
	for (let i = 0; i < data.length; i += 4) {
		if (data[i + 3] < 128) continue;
		const r = data[i];
		const g = data[i + 1];
		const b = data[i + 2];
		const max = Math.max(r, g, b);
		const min = Math.min(r, g, b);
		const chroma = (max - min) / 255;
		const lum = (max + min) / 510;
		// Prefer saturated mid-tones, avoiding near-black and near-white pixels.
		const lumWeight = 1 - Math.min(1, Math.abs(lum - 0.5) * 1.75);
		const score = chroma * (0.45 + 0.55 * lumWeight);
		if (score > bestScore) {
			bestScore = score;
			best = [r, g, b];
		}
	}
	return bestScore > 0.08 ? best : fallback;
}

export function getCachedCoverPalette(src: string | null | undefined, fallbackHue: number): CoverPalette {
	if (!src) return fallbackCoverPalette(fallbackHue);
	return paletteCache.get(src) ?? fallbackCoverPalette(fallbackHue);
}

export function extractCoverPalette(
	src: string | null | undefined,
	fallbackHue: number
): Promise<CoverPalette> {
	const fallback = fallbackCoverPalette(fallbackHue);
	if (!isBrowser || !src || typeof Image === 'undefined') {
		return Promise.resolve(fallback);
	}
	const cached = paletteCache.get(src);
	if (cached) return Promise.resolve(cached);
	const pending = inflight.get(src);
	if (pending) return pending;

	const job = new Promise<CoverPalette>((resolve) => {
		const samplerUrl = buildSamplerUrl(src);
		const img = new Image();
		if (/^https?:/i.test(samplerUrl)) {
			img.crossOrigin = 'anonymous';
			img.referrerPolicy = 'no-referrer';
		}
		img.decoding = 'async';

		const finish = (palette: CoverPalette) => {
			inflight.delete(src);
			if (paletteCache.size >= MAX_CACHE_ENTRIES) {
				const firstKey = paletteCache.keys().next().value;
				if (firstKey !== undefined) paletteCache.delete(firstKey);
			}
			paletteCache.set(src, palette);
			resolve(palette);
		};

		img.onload = () => {
			try {
				const canvas = document.createElement('canvas');
				canvas.width = SAMPLE_SIZE;
				canvas.height = SAMPLE_SIZE;
				const ctx = canvas.getContext('2d', { willReadFrequently: true });
				if (!ctx) return finish(fallback);
				ctx.drawImage(img, 0, 0, SAMPLE_SIZE, SAMPLE_SIZE);
				const { data } = ctx.getImageData(0, 0, SAMPLE_SIZE, SAMPLE_SIZE);
				const topRgb = averageBand(data, SAMPLE_SIZE, 0, 5);
				const bottomRgb = averageBand(data, SAMPLE_SIZE, SAMPLE_SIZE - 6, SAMPLE_SIZE);
				const vibrantRgb = extractVibrant(data, fallback.vibrantRgb);
				const { darkCanvasRgb, lightCanvasRgb } = deriveCanvasAnchors(bottomRgb, vibrantRgb);
				finish({ topRgb, bottomRgb, vibrantRgb, darkCanvasRgb, lightCanvasRgb });
			} catch {
				finish(fallback);
			}
		};

		img.onerror = () => finish(fallback);
		img.src = samplerUrl;
	});

	inflight.set(src, job);
	return job;
}
