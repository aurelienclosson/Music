import jsQR from 'jsqr';

export interface BarcodeDetectorLike {
	detect(source: ImageBitmapSource): Promise<Array<{ rawValue?: string }>>;
}

interface BarcodeDetectorCtor {
	new (options?: { formats?: string[] }): BarcodeDetectorLike;
}

export function createNativeBarcodeDetector(): BarcodeDetectorLike | null {
	if (typeof window === 'undefined') return null;
	const Ctor = (window as unknown as { BarcodeDetector?: BarcodeDetectorCtor }).BarcodeDetector;
	if (typeof Ctor !== 'function') return null;
	try {
		return new Ctor({ formats: ['qr_code'] });
	} catch {
		return null;
	}
}

/**
 * Decodes a QR code string from a live HTMLVideoElement frame.
 * Uses hardware-accelerated BarcodeDetector when available and always falls back to
 * offline pure-JS `jsQR` (with normal + inverted luminance attempts) so scanning
 * works identically on every Android device without external services.
 */
export async function decodeQrFromVideo(
	video: HTMLVideoElement,
	canvas: HTMLCanvasElement,
	nativeDetector: BarcodeDetectorLike | null
): Promise<string | null> {
	const vw = video.videoWidth;
	const vh = video.videoHeight;
	if (!vw || !vh || video.readyState < 2) return null;

	if (nativeDetector) {
		try {
			const hits = await nativeDetector.detect(video);
			for (const hit of hits) {
				if (hit.rawValue && hit.rawValue.trim()) {
					return hit.rawValue.trim();
				}
			}
		} catch {
			// Fall through to pure-JS decoder.
		}
	}

	// Downsample wide camera frames to at most 640px on the longest edge (~12ms decode time on mobile)
	const maxSide = 640;
	const scale = Math.min(1, maxSide / Math.max(vw, vh));
	const cw = Math.max(160, Math.round(vw * scale));
	const ch = Math.max(160, Math.round(vh * scale));
	if (canvas.width !== cw || canvas.height !== ch) {
		canvas.width = cw;
		canvas.height = ch;
	}
	const ctx = canvas.getContext('2d', { willReadFrequently: true });
	if (!ctx) return null;
	ctx.drawImage(video, 0, 0, cw, ch);
	const frame = ctx.getImageData(0, 0, cw, ch);
	const result = jsQR(frame.data, cw, ch, { inversionAttempts: 'attemptBoth' });
	return result?.data?.trim() || null;
}
