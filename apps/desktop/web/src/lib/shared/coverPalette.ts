/**
 * Live cover artwork RGB palette, WCAG 2.1 zone luminance, and pre-blurred 64x64 aura extractor (`coverPalette.ts`).
 * Samples a lightweight `32x32` offscreen canvas once per track/collection cover to extract:
 * - Zone RGB anchors (`topRgb`, `rightRgb`, `bottomRgb`, `vibrantRgb`, `darkCanvasRgb`, `lightCanvasRgb`)
 * - WCAG 2.1 linearized relative luminance (`[0..1]`) across top 25%, right 50%, bottom 35%, and full cover
 * - Adaptive contrast flags (`isLightTop`, `isLightRight`, `isLightBottom`) for bright / silver / misty covers
 * - A pre-blurred `64x64` JPEG data URL (`auraDataUrl`, ~3-6 KB) generated via 3-pass separable Gaussian-approx
 *   box blur so atmospheric backdrops render via hardware bilinear texture filtering with zero GPU `filter: blur()` FBOs.
 */

import { hiResCover } from '#lib/shared/catalog.ts';

const isBrowser = typeof window !== 'undefined' && typeof document !== 'undefined';

export type RgbTuple = readonly [number, number, number];

export interface CoverPalette {
	readonly topRgb: RgbTuple;
	readonly rightRgb: RgbTuple;
	readonly bottomRgb: RgbTuple;
	readonly vibrantRgb: RgbTuple;
	readonly darkCanvasRgb: RgbTuple;
	readonly lightCanvasRgb: RgbTuple;
	readonly topLuminance: number;
	readonly rightLuminance: number;
	readonly bottomLuminance: number;
	readonly overallLuminance: number;
	readonly isLightTop: boolean;
	readonly isLightRight: boolean;
	readonly isLightBottom: boolean;
	readonly auraDataUrl?: string | null;
}

const MAX_CACHE_ENTRIES = 160;
const SAMPLE_SIZE = 32;
const AURA_SIZE = 64;
/** WCAG relative luminance threshold above which white/translucent Nocturne chrome loses >= 4.5:1 contrast. */
export const LIGHT_ZONE_LUMINANCE = 0.28;

const paletteCache = new Map<string, CoverPalette>();
const inflight = new Map<string, Promise<CoverPalette>>();

function clampByte(n: number): number {
	return Math.max(0, Math.min(255, Math.round(n)));
}

function normHue(hue: number): number {
	const h = Number.isFinite(hue) ? hue % 360 : 235;
	return h < 0 ? h + 360 : h;
}

/** Converts an 8-bit sRGB channel `[0..255]` to linear-light `[0..1]` per WCAG 2.1. */
export function srgbChannelToLinear(channel: number): number {
	const v = Math.max(0, Math.min(255, channel)) / 255;
	return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
}

/** Computes WCAG 2.1 relative luminance `[0..1]` (`0.2126*R + 0.7152*G + 0.0722*B` in linear sRGB). */
export function relativeLuminance(rgb: RgbTuple): number {
	return (
		0.2126 * srgbChannelToLinear(rgb[0]) +
		0.7152 * srgbChannelToLinear(rgb[1]) +
		0.0722 * srgbChannelToLinear(rgb[2])
	);
}

/** Computes WCAG 2.1 contrast ratio `[1..21]` between two relative luminances `[0..1]`. */
export function contrastRatio(lumA: number, lumB: number): number {
	const hi = Math.max(lumA, lumB);
	const lo = Math.min(lumA, lumB);
	return (hi + 0.05) / (lo + 0.05);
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
	const rightRgb = hslToRgb((h + 10) % 360, 50, 21);
	const bottomRgb = hslToRgb((h + 18) % 360, 48, 16);
	const vibrantRgb = hslToRgb((h + 12) % 360, 74, 52);
	const { darkCanvasRgb, lightCanvasRgb } = deriveCanvasAnchors(bottomRgb, vibrantRgb);
	const topLuminance = relativeLuminance(topRgb);
	const rightLuminance = relativeLuminance(rightRgb);
	const bottomLuminance = relativeLuminance(bottomRgb);
	const overallLuminance = (topLuminance + rightLuminance + bottomLuminance) / 3;
	return {
		topRgb,
		rightRgb,
		bottomRgb,
		vibrantRgb,
		darkCanvasRgb,
		lightCanvasRgb,
		topLuminance,
		rightLuminance,
		bottomLuminance,
		overallLuminance,
		isLightTop: topLuminance >= LIGHT_ZONE_LUMINANCE,
		isLightRight: rightLuminance >= LIGHT_ZONE_LUMINANCE,
		isLightBottom: bottomLuminance >= LIGHT_ZONE_LUMINANCE,
		auraDataUrl: null
	};
}

function buildSamplerUrl(src: string): string {
	// Request a distinct 64px thumbnail on Google/YTM CDN URLs so CORS sampling never collides
	// with the non-CORS 1200x1200 hero image entry in Chromium's memory cache.
	if (/googleusercontent\.com|ggpht\.com/i.test(src)) {
		return hiResCover(src, 64) ?? src;
	}
	return src;
}

function sampleRegion(
	data: Uint8ClampedArray,
	width: number,
	xStart: number,
	xEnd: number,
	yStart: number,
	yEnd: number
): { rgb: RgbTuple; luminance: number } {
	let rSum = 0;
	let gSum = 0;
	let bSum = 0;
	let lumSum = 0;
	let weightSum = 0;
	for (let y = yStart; y < yEnd; y++) {
		for (let x = xStart; x < xEnd; x++) {
			const idx = (y * width + x) * 4;
			const a = data[idx + 3] / 255;
			if (a < 0.15) continue;
			const r = data[idx];
			const g = data[idx + 1];
			const b = data[idx + 2];
			rSum += r * a;
			gSum += g * a;
			bSum += b * a;
			lumSum += relativeLuminance([r, g, b]) * a;
			weightSum += a;
		}
	}
	if (weightSum <= 0) {
		const fallbackRgb: RgbTuple = [18, 18, 24];
		return { rgb: fallbackRgb, luminance: relativeLuminance(fallbackRgb) };
	}
	const rgb: RgbTuple = [
		clampByte(rSum / weightSum),
		clampByte(gSum / weightSum),
		clampByte(bSum / weightSum)
	];
	return { rgb, luminance: Math.max(0, Math.min(1, lumSum / weightSum)) };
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

/**
 * Pure 3-pass separable clamped box blur (piecewise quadratic B-spline Gaussian approximation)
 * with subtle chroma saturation boost so the pre-blurred 64x64 aura needs zero CSS `filter: blur()`.
 */
export function blurRgbaGrid(
	src: Uint8ClampedArray,
	width: number,
	height: number,
	radius = 5,
	saturation = 1.36
): Uint8ClampedArray {
	const r = Math.max(1, Math.round(radius));
	const diam = r * 2 + 1;
	let cur = new Float32Array(width * height * 3);
	let tmp = new Float32Array(width * height * 3);

	for (let i = 0, p = 0; i < src.length; i += 4, p += 3) {
		const cr = src[i];
		const cg = src[i + 1];
		const cb = src[i + 2];
		const luma = 0.2126 * cr + 0.7152 * cg + 0.0722 * cb;
		cur[p] = Math.max(0, Math.min(255, luma + (cr - luma) * saturation));
		cur[p + 1] = Math.max(0, Math.min(255, luma + (cg - luma) * saturation));
		cur[p + 2] = Math.max(0, Math.min(255, luma + (cb - luma) * saturation));
	}

	for (let pass = 0; pass < 3; pass++) {
		// Horizontal pass with clamped border pixels
		for (let y = 0; y < height; y++) {
			const rowOffset = y * width;
			for (let x = 0; x < width; x++) {
				let sr = 0;
				let sg = 0;
				let sb = 0;
				for (let dx = -r; dx <= r; dx++) {
					const sx = Math.max(0, Math.min(width - 1, x + dx));
					const sp = (rowOffset + sx) * 3;
					sr += cur[sp];
					sg += cur[sp + 1];
					sb += cur[sp + 2];
				}
				const dp = (rowOffset + x) * 3;
				tmp[dp] = sr / diam;
				tmp[dp + 1] = sg / diam;
				tmp[dp + 2] = sb / diam;
			}
		}
		// Vertical pass with clamped border pixels
		for (let x = 0; x < width; x++) {
			for (let y = 0; y < height; y++) {
				let sr = 0;
				let sg = 0;
				let sb = 0;
				for (let dy = -r; dy <= r; dy++) {
					const sy = Math.max(0, Math.min(height - 1, y + dy));
					const sp = (sy * width + x) * 3;
					sr += tmp[sp];
					sg += tmp[sp + 1];
					sb += tmp[sp + 2];
				}
				const dp = (y * width + x) * 3;
				cur[dp] = sr / diam;
				cur[dp + 1] = sg / diam;
				cur[dp + 2] = sb / diam;
			}
		}
	}

	const out = new Uint8ClampedArray(width * height * 4);
	for (let i = 0, p = 0; i < out.length; i += 4, p += 3) {
		out[i] = clampByte(cur[p]);
		out[i + 1] = clampByte(cur[p + 1]);
		out[i + 2] = clampByte(cur[p + 2]);
		out[i + 3] = 255;
	}
	return out;
}

/**
 * Analyzes an RGBA pixel buffer (`width x height`) to compute zone RGBs, WCAG relative luminances,
 * and contrast flags (`isLightTop`, `isLightRight`, `isLightBottom`).
 */
export function analyzeCoverPixels(
	data: Uint8ClampedArray,
	width: number,
	height: number,
	fallbackHue: number,
	auraDataUrl: string | null = null
): CoverPalette {
	const fallback = fallbackCoverPalette(fallbackHue);
	if (width <= 0 || height <= 0 || data.length < width * height * 4) {
		return fallback;
	}
	const topBandEnd = Math.max(1, Math.round(height * 0.25));
	const rightBandStart = Math.floor(width * 0.5);
	const bottomBandStart = Math.min(height - 1, Math.floor(height * 0.65));

	const topZone = sampleRegion(data, width, 0, width, 0, topBandEnd);
	const rightZone = sampleRegion(data, width, rightBandStart, width, 0, height);
	const bottomZone = sampleRegion(data, width, 0, width, bottomBandStart, height);
	const overallZone = sampleRegion(data, width, 0, width, 0, height);

	const vibrantRgb = extractVibrant(data, fallback.vibrantRgb);
	const { darkCanvasRgb, lightCanvasRgb } = deriveCanvasAnchors(bottomZone.rgb, vibrantRgb);

	const topLuminance = topZone.luminance;
	const rightLuminance = rightZone.luminance;
	const bottomLuminance = bottomZone.luminance;
	const overallLuminance = overallZone.luminance;

	return {
		topRgb: topZone.rgb,
		rightRgb: rightZone.rgb,
		bottomRgb: bottomZone.rgb,
		vibrantRgb,
		darkCanvasRgb,
		lightCanvasRgb,
		topLuminance,
		rightLuminance,
		bottomLuminance,
		overallLuminance,
		isLightTop: topLuminance >= LIGHT_ZONE_LUMINANCE,
		isLightRight:
			rightLuminance >= LIGHT_ZONE_LUMINANCE ||
			(overallLuminance >= 0.34 && rightLuminance >= 0.22),
		isLightBottom: bottomLuminance >= LIGHT_ZONE_LUMINANCE,
		auraDataUrl
	};
}

function buildPreBlurredAuraDataUrl(
	sampleCanvas: HTMLCanvasElement,
	sampleCtx: CanvasRenderingContext2D,
	blurredPixels: Uint8ClampedArray
): string | null {
	try {
		const blurredImageData = sampleCtx.createImageData(SAMPLE_SIZE, SAMPLE_SIZE);
		blurredImageData.data.set(blurredPixels);
		sampleCtx.putImageData(blurredImageData, 0, 0);

		const auraCanvas = document.createElement('canvas');
		auraCanvas.width = AURA_SIZE;
		auraCanvas.height = AURA_SIZE;
		const auraCtx = auraCanvas.getContext('2d');
		if (!auraCtx) return null;
		auraCtx.imageSmoothingEnabled = true;
		auraCtx.imageSmoothingQuality = 'high';
		auraCtx.drawImage(sampleCanvas, 0, 0, AURA_SIZE, AURA_SIZE);
		const url = auraCanvas.toDataURL('image/jpeg', 0.84);
		return url && url.startsWith('data:image/') ? url : null;
	} catch {
		return null;
	}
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
				const rawCopy = new Uint8ClampedArray(data);
				const blurred = blurRgbaGrid(rawCopy, SAMPLE_SIZE, SAMPLE_SIZE, 5, 1.36);
				const auraDataUrl = buildPreBlurredAuraDataUrl(canvas, ctx, blurred);
				finish(analyzeCoverPixels(rawCopy, SAMPLE_SIZE, SAMPLE_SIZE, fallbackHue, auraDataUrl));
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
