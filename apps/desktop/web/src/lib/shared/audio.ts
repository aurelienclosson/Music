// The sound settings: the equalizer, the volume normalization, the crossfade and the quality of the
// stream. They are kept with the other settings (settings.rs, audio.rs holds the same limits).

/** Centre of each equalizer band, in Hz. */
export const BANDS = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/** The most a band may be raised or lowered, in dB. */
export const MAX_GAIN = 12;
export const CROSSFADE_MIN = 1;
export const CROSSFADE_MAX = 12;

export type Quality = 'low' | 'normal' | 'high';
export const QUALITIES: Quality[] = ['low', 'normal', 'high'];

export interface AudioSettings {
	/** Gain of each band, in dB; empty is flat. */
	bands: number[];
	crossfade: boolean;
	crossfadeSeconds: number;
	quality: Quality;
	normalize: boolean;
}

export const audioDefaults: AudioSettings = { bands: [], crossfade: false, crossfadeSeconds: 5, quality: 'high', normalize: false };

export const flat = (): number[] => BANDS.map(() => 0);

/** Ready-made equalizer curves (dB per band). */
export const PRESETS: { id: 'flat' | 'bass' | 'treble' | 'vocal'; bands: number[] }[] = [
	{ id: 'flat', bands: flat() },
	{ id: 'bass', bands: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0] },
	{ id: 'treble', bands: [0, 0, 0, 0, 0, 1, 2, 4, 5, 6] },
	{ id: 'vocal', bands: [-2, -2, -1, 1, 3, 4, 3, 1, 0, -1] }
];

/** What the settings file holds, checked: anything wrong becomes the default. */
export function readAudio(raw: unknown): AudioSettings {
	const a = (raw && typeof raw === 'object' ? raw : {}) as Partial<Record<keyof AudioSettings, unknown>>;
	const bands =
		Array.isArray(a.bands) && a.bands.length === BANDS.length && a.bands.every((g) => typeof g === 'number' && Number.isFinite(g))
			? (a.bands as number[]).map((g) => Math.min(MAX_GAIN, Math.max(-MAX_GAIN, g)))
			: [];
	const seconds =
		typeof a.crossfadeSeconds === 'number' && Number.isFinite(a.crossfadeSeconds)
			? Math.round(a.crossfadeSeconds)
			: audioDefaults.crossfadeSeconds;
	return {
		bands,
		crossfade: a.crossfade === true,
		crossfadeSeconds: Math.min(CROSSFADE_MAX, Math.max(CROSSFADE_MIN, seconds)),
		quality: QUALITIES.includes(a.quality as Quality) ? (a.quality as Quality) : audioDefaults.quality,
		normalize: a.normalize === true
	};
}

/** "31 Hz", "1 kHz", "16 kHz". */
export function hz(value: number): string {
	return value >= 1000 ? `${value / 1000} kHz` : `${value} Hz`;
}

/** "+3 dB", "-2.5 dB", "0 dB". */
export function db(value: number): string {
	if (!Number.isFinite(value)) return '0 dB';
	const v = Math.round(value * 10) / 10;
	return `${v > 0 ? '+' : ''}${v} dB`;
}