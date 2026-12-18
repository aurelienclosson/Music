import { audioDefaults, BANDS, CROSSFADE_MAX, CROSSFADE_MIN, flat, MAX_GAIN, QUALITIES, readAudio, type AudioSettings, type Quality } from '#lib/shared/audio.ts';
import { inMini, inTauri, inVideo, settings, type Settings } from '#lib/shared/settings.ts';

const SAVE_AFTER_MS = 500;
/** While a slider moves, the engine hears about it at most this often. */
const LIVE_EVERY_MS = 80;

/**
 * The user's sound settings. A change is heard at once (the engine is told, audio.rs), and written to the
 * settings file once things settle. The engine also applies the saved settings by itself when Seaow Music starts.
 */
class Audio {
	/** Gain of each band in dB (always one per band; flat is all zeros). */
	bands = $state<number[]>(flat());
	crossfade = $state(audioDefaults.crossfade);
	crossfadeSeconds = $state(audioDefaults.crossfadeSeconds);
	quality = $state<Quality>(audioDefaults.quality);
	normalize = $state(audioDefaults.normalize);

	private saveTimer: ReturnType<typeof setTimeout> | undefined;
	private liveTimer: ReturnType<typeof setTimeout> | undefined;
	private liveAt = 0;

	/** Every band at 0 dB. */
	isFlat = $derived(this.bands.every((g) => g === 0));

	init(saved: Settings) {
		this.read(readAudio(saved.audio));
		this.live();
	}

	private read(a: AudioSettings) {
		this.bands = a.bands.length === BANDS.length ? [...a.bands] : flat();
		this.crossfade = a.crossfade;
		this.crossfadeSeconds = a.crossfadeSeconds;
		this.quality = a.quality;
		this.normalize = a.normalize;
	}

	/** What is saved: a flat equalizer is written as an empty list. */
	private value(): AudioSettings {
		return {
			bands: this.isFlat ? [] : [...this.bands],
			crossfade: this.crossfade,
			crossfadeSeconds: this.crossfadeSeconds,
			quality: this.quality,
			normalize: this.normalize
		};
	}

	setBand(index: number, gain: number) {
		if (!Number.isInteger(index) || index < 0 || index >= BANDS.length) return;
		const safe = Number.isFinite(gain) ? gain : 0;
		const next = [...this.bands];
		next[index] = Math.min(MAX_GAIN, Math.max(-MAX_GAIN, Math.round(safe * 2) / 2));
		this.bands = next;
		this.changed();
	}

	setBands(gains: number[]) {
		this.bands = BANDS.map((_, i) => {
			const g = gains[i];
			const safe = typeof g === 'number' && Number.isFinite(g) ? g : 0;
			return Math.min(MAX_GAIN, Math.max(-MAX_GAIN, safe));
		});
		this.changed();
	}

	setCrossfade(on: boolean) {
		this.crossfade = on;
		this.changed();
	}

	setCrossfadeSeconds(seconds: number) {
		const safe = Number.isFinite(seconds) ? Math.round(seconds) : audioDefaults.crossfadeSeconds;
		this.crossfadeSeconds = Math.min(CROSSFADE_MAX, Math.max(CROSSFADE_MIN, safe));
		this.changed();
	}

	setQuality(quality: Quality) {
		if (!QUALITIES.includes(quality)) return;
		this.quality = quality;
		this.changed();
	}

	setNormalize(on: boolean) {
		this.normalize = on;
		this.changed();
	}

	private changed() {
		this.live();
		clearTimeout(this.saveTimer);
		this.saveTimer = setTimeout(() => void settings.save({ audio: this.value() }), SAVE_AFTER_MS);
	}

	/** Tells the engine now, but not more than a dozen times a second while a slider moves. */
	private live() {
		if (!inTauri || inMini || inVideo) return;
		const wait = this.liveAt + LIVE_EVERY_MS - Date.now();
		clearTimeout(this.liveTimer);
		if (wait > 0) {
			this.liveTimer = setTimeout(() => this.live(), wait);
			return;
		}
		this.liveAt = Date.now();
		const audio = this.value();
		void import('@tauri-apps/api/core').then(({ invoke }) => invoke('audio_apply', { audio })).catch(() => undefined);
	}
}

export const audio = new Audio();