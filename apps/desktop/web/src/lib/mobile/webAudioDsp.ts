/**
 * Lazy WebAudio 10-band peaking equalizer, loudness normalization compressor,
 * brickwall anti-clipping limiter, and AudioContext resume scheduler.
 * Flat/non-normalized playback stays on the direct native HTMLAudio pipeline until EQ
 * or normalization is enabled, ensuring a suspended AudioContext never mutes default playback.
 */

import {
	AUDIOCONTEXT_RESUME_DELAYS_MS,
	EQ_FREQUENCIES,
	hasAndroidHardwareVolume,
	linearVolume,
	type Deck
} from './webAudioTypes.ts';

export class WebAudioDspController {
	private audioCtx: AudioContext | null = null;
	private eqNodes: BiquadFilterNode[] = [];
	private compressorNode: DynamicsCompressorNode | null = null;
	private makeupGainNode: GainNode | null = null;
	private masterGainNode: GainNode | null = null;
	private audioCtxResumeTimer: ReturnType<typeof setTimeout> | null = null;
	private audioCtxResumeAttempts = 0;

	currentBands: number[] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
	currentNormalize = false;
	baseVolume = hasAndroidHardwareVolume() ? 100 : 70;
	baseMuted = false;

	constructor(
		private readonly getDecks: () => readonly Deck[],
		private readonly isActiveDeckPlaying: () => boolean
	) {}

	get context(): AudioContext | null {
		return this.audioCtx;
	}

	get hasMasterGain(): boolean {
		return this.masterGainNode !== null;
	}

	isAudioContextSuspended(ctx: AudioContext | null = this.audioCtx): boolean {
		if (!ctx) return false;
		const state = ctx.state as string;
		return state === 'suspended' || state === 'interrupted';
	}

	clearResumeTimer(): void {
		if (this.audioCtxResumeTimer) {
			clearTimeout(this.audioCtxResumeTimer);
			this.audioCtxResumeTimer = null;
		}
	}

	resetResumeBackoff(): void {
		this.audioCtxResumeAttempts = 0;
		this.clearResumeTimer();
	}

	scheduleResume(ctx: AudioContext | null = this.audioCtx): void {
		if (!ctx) return;
		if (!this.isAudioContextSuspended(ctx)) {
			this.resetResumeBackoff();
			return;
		}
		void ctx.resume().catch(() => {});
		if (!this.isActiveDeckPlaying()) return;
		if (this.audioCtxResumeTimer || this.audioCtxResumeAttempts >= AUDIOCONTEXT_RESUME_DELAYS_MS.length) return;
		if (typeof setTimeout !== 'function') return;
		const delay = AUDIOCONTEXT_RESUME_DELAYS_MS[this.audioCtxResumeAttempts++];
		this.audioCtxResumeTimer = setTimeout(() => {
			this.audioCtxResumeTimer = null;
			if (!this.audioCtx || !this.isAudioContextSuspended(this.audioCtx)) {
				this.audioCtxResumeAttempts = 0;
				return;
			}
			if (this.isActiveDeckPlaying()) {
				this.scheduleResume(this.audioCtx);
			}
		}, delay);
	}

	async resumeBounded(timeoutMs = 250): Promise<void> {
		if (!this.audioCtx || !this.isAudioContextSuspended(this.audioCtx)) return;
		this.scheduleResume(this.audioCtx);
		await Promise.race([
			this.audioCtx.resume().catch(() => undefined),
			new Promise<void>((done) => setTimeout(done, timeoutMs))
		]);
	}

	hasActiveDsp(bands: number[] = this.currentBands, normalize: boolean = this.currentNormalize): boolean {
		return normalize || bands.some((g) => Math.abs(Number(g) || 0) >= 0.05);
	}

	ensureAudioGraph(force = false): AudioContext | null {
		if (typeof window === 'undefined') return null;
		if (!this.audioCtx && !force && !this.hasActiveDsp()) return null;
		if (!this.audioCtx) {
			const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
			if (!Ctx) return null;
			this.audioCtx = new Ctx({ latencyHint: 'playback' });
			this.audioCtx.onstatechange = () => {
				if (!this.audioCtx) return;
				if (!this.isAudioContextSuspended(this.audioCtx)) {
					this.resetResumeBackoff();
					return;
				}
				if (this.isActiveDeckPlaying()) {
					this.scheduleResume(this.audioCtx);
				}
			};

			this.eqNodes = EQ_FREQUENCIES.map((freq, idx) => {
				const filter = this.audioCtx!.createBiquadFilter();
				filter.type = 'peaking';
				filter.frequency.value = freq;
				filter.Q.value = 1.41;
				filter.gain.value = this.currentBands[idx] ?? 0;
				return filter;
			});

			this.compressorNode = this.audioCtx.createDynamicsCompressor();
			this.makeupGainNode = this.audioCtx.createGain();
			this.masterGainNode = this.audioCtx.createGain();
			this.masterGainNode.gain.value = linearVolume(this.baseVolume, this.baseMuted);

			// Chain EQ filters -> Compressor -> Makeup Gain -> Master Gain -> Destination
			for (let i = 0; i < this.eqNodes.length - 1; i++) {
				this.eqNodes[i].connect(this.eqNodes[i + 1]);
			}
			const lastEq = this.eqNodes[this.eqNodes.length - 1];
			lastEq.connect(this.compressorNode);
			this.compressorNode.connect(this.makeupGainNode);
			this.makeupGainNode.connect(this.masterGainNode);
			this.masterGainNode.connect(this.audioCtx.destination);

			this.applyDspChain(this.currentBands, this.currentNormalize);

			for (const deck of this.getDecks()) {
				if (!deck.source) {
					// The graph now owns the volume; do not attenuate it a second time in <audio>.
					deck.audio.volume = 1;
					deck.source = this.audioCtx.createMediaElementSource(deck.audio);
					deck.gain = this.audioCtx.createGain();
					deck.gain.gain.value = 1;
					deck.source.connect(deck.gain);
					deck.gain.connect(this.eqNodes[0]);
				}
			}
		}
		if (this.isAudioContextSuspended(this.audioCtx)) {
			this.scheduleResume(this.audioCtx);
		}
		return this.audioCtx;
	}

	applyDspChain(bands: number[], normalize: boolean): void {
		this.currentBands = bands.slice(0, 10);
		while (this.currentBands.length < 10) this.currentBands.push(0);
		this.currentNormalize = normalize;

		if (!this.audioCtx && this.hasActiveDsp(this.currentBands, this.currentNormalize)) {
			this.ensureAudioGraph(true);
		}
		if (!this.audioCtx) return;
		const now = this.audioCtx.currentTime;
		for (let i = 0; i < this.eqNodes.length; i++) {
			const gainDb = Math.max(-12, Math.min(12, Number(this.currentBands[i]) || 0));
			this.eqNodes[i].gain.setTargetAtTime(gainDb, now, 0.015);
		}
		if (this.compressorNode && this.makeupGainNode) {
			const hasPositiveGain = this.currentBands.some((g) => (Number(g) || 0) >= 0.05);
			if (normalize) {
				this.compressorNode.threshold.setTargetAtTime(-24, now, 0.02);
				this.compressorNode.knee.setTargetAtTime(18, now, 0.02);
				this.compressorNode.ratio.setTargetAtTime(4, now, 0.02);
				this.compressorNode.attack.setTargetAtTime(0.005, now, 0.02);
				this.compressorNode.release.setTargetAtTime(0.25, now, 0.02);
				// +3.5 dB makeup gain (~1.496x)
				this.makeupGainNode.gain.setTargetAtTime(1.496, now, 0.02);
			} else if (hasPositiveGain) {
				// Brickwall anti-clipping limiter matching audio.rs alimiter=limit=0.97 (~ -0.3 dB)
				this.compressorNode.threshold.setTargetAtTime(-0.3, now, 0.01);
				this.compressorNode.knee.setTargetAtTime(0, now, 0.01);
				this.compressorNode.ratio.setTargetAtTime(20, now, 0.01);
				this.compressorNode.attack.setTargetAtTime(0.002, now, 0.01);
				this.compressorNode.release.setTargetAtTime(0.08, now, 0.01);
				this.makeupGainNode.gain.setTargetAtTime(1.0, now, 0.01);
			} else {
				this.compressorNode.threshold.setTargetAtTime(0, now, 0.02);
				this.compressorNode.knee.setTargetAtTime(0, now, 0.02);
				this.compressorNode.ratio.setTargetAtTime(1, now, 0.02);
				this.compressorNode.attack.setTargetAtTime(0.003, now, 0.02);
				this.compressorNode.release.setTargetAtTime(0.25, now, 0.02);
				this.makeupGainNode.gain.setTargetAtTime(1.0, now, 0.02);
			}
		}
	}

	updateMasterVolume(volume: number, muted: boolean): void {
		// On Android native builds, keep internal digital gain at unity (100) unless muted; Android STREAM_MUSIC is the single volume control.
		const effectiveVolume = hasAndroidHardwareVolume() ? 100 : volume;
		this.baseVolume = effectiveVolume;
		this.baseMuted = muted;
		const linear = linearVolume(effectiveVolume, muted);
		const decks = this.getDecks();
		if (this.masterGainNode && this.audioCtx) {
			this.masterGainNode.gain.setTargetAtTime(linear, this.audioCtx.currentTime, 0.015);
			for (const deck of decks) {
				deck.audio.muted = muted;
				deck.audio.volume = 1;
			}
		} else {
			for (const deck of decks) {
				deck.audio.muted = muted;
				deck.audio.volume = linear;
			}
		}
	}
}
