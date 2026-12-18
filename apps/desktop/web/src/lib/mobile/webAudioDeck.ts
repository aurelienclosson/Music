/**
 * HTMLAudio deck lifecycle, DOM event binding, and playback status reporting helpers
 * for the dual-deck WebAudio engine (`webAudioEngine.ts`).
 */

import { invoke } from '@tauri-apps/api/core';
import type { WebAudioDspController } from './webAudioDsp.ts';
import { isNearEof, linearVolume, type Deck } from './webAudioTypes.ts';
import { pauseWebVideoIfActive, playWebVideoIfActive, syncActiveWebVideoPosition } from './webAudioVideo.ts';

export type WebAudioReportKind = 'loading' | 'loaded' | 'position' | 'paused' | 'buffering' | 'ended' | 'error';

export function reportWebAudio(
	kind: WebAudioReportKind,
	extra: {
		id?: string | null;
		position?: number;
		duration?: number;
		paused?: boolean;
		buffering?: boolean;
		reason?: string;
	} = {}
): void {
	void invoke('player_web_report', {
		kind,
		id: extra.id ?? null,
		position: extra.position ?? null,
		duration: extra.duration ?? null,
		paused: extra.paused ?? null,
		buffering: extra.buffering ?? null,
		message: extra.reason ?? null,
		reason: extra.reason ?? null
	}).catch(() => {});
}

export function clearStallWatchdog(deck: Deck): void {
	if (deck.stallTimer !== null) {
		clearTimeout(deck.stallTimer);
		deck.stallTimer = null;
	}
}

export function clearAdvanceCheck(deck: Deck): void {
	if (deck.advanceCheckTimer) {
		clearTimeout(deck.advanceCheckTimer);
		deck.advanceCheckTimer = null;
	}
}

export function ensureLoadedReported(deck: Deck): void {
	if (deck.loadedReported || !deck.trackId) return;
	deck.loadedReported = true;
	const duration = Number.isFinite(deck.audio.duration) ? deck.audio.duration : 0;
	reportWebAudio('loaded', { id: deck.trackId, duration });
}

export function releaseDeck(deck: Deck): void {
	clearStallWatchdog(deck);
	clearAdvanceCheck(deck);
	deck.playRequest++;
	deck.swapping = true;
	deck.recovering = false;
	deck.stallRecoveries = 0;
	deck.pausedAtMs = 0;
	deck.loadedReported = false;
	deck.endedReported = false;
	deck.trackId = null;
	deck.title = null;
	deck.pendingStart = null;
	deck.audio.pause();
	deck.audio.removeAttribute('src');
	deck.audio.load();
	deck.swapping = false;
	if (deck.gain) deck.gain.gain.value = 0;
}

export interface DeckEventHost {
	readonly dsp: WebAudioDspController;
	isActiveSlot(slot: number): boolean;
	clearTransitionPending(): void;
	armStallWatchdog(deck: Deck, reason: string): void;
	notifyPlaybackActive(active: boolean, immediate?: boolean): void;
	emitNaturalEnded(deck: Deck): void;
	failPlayback(deck: Deck, reason: string): void;
}

export function createAudioDeck(slot: number, host: DeckEventHost): Deck {
	const audio = new Audio();
	audio.crossOrigin = 'anonymous';
	audio.preload = 'auto';

	const deck: Deck = {
		slot,
		audio,
		source: null,
		gain: null,
		trackId: null,
		title: null,
		loadedReported: false,
		endedReported: false,
		lastPositionReport: 0,
		lastAdvancedPosition: 0,
		recoveryStartPosition: 0,
		playRequest: 0,
		pendingStart: null,
		swapping: false,
		stallTimer: null,
		advanceCheckTimer: null,
		pausedAtMs: 0,
		stallRecoveries: 0,
		recovering: false
	};

	audio.addEventListener('canplay', () => {
		if (!host.isActiveSlot(slot) || !deck.trackId) return;
		if (audio.readyState >= 3) clearStallWatchdog(deck);
		ensureLoadedReported(deck);
		reportWebAudio('buffering', { id: deck.trackId, buffering: false });
	});

	audio.addEventListener('loadedmetadata', () => {
		deck.swapping = false;
		if (!host.isActiveSlot(slot) || !deck.trackId) return;
		if (deck.pendingStart !== null) {
			try {
				audio.currentTime = Number.isFinite(audio.duration) ? Math.min(deck.pendingStart, audio.duration) : deck.pendingStart;
			} catch {}
			deck.pendingStart = null;
		}
		const duration = Number.isFinite(audio.duration) ? audio.duration : 0;
		if (duration > 0) ensureLoadedReported(deck);
	});

	audio.addEventListener('waiting', () => {
		clearAdvanceCheck(deck);
		if (!host.isActiveSlot(slot) || !deck.trackId) return;
		reportWebAudio('buffering', { id: deck.trackId, buffering: true });
		if (!audio.paused && !audio.ended) host.armStallWatchdog(deck, 'waiting_timeout');
	});

	audio.addEventListener('stalled', () => {
		clearAdvanceCheck(deck);
		if (!host.isActiveSlot(slot) || !deck.trackId || audio.paused || audio.ended) return;
		reportWebAudio('buffering', { id: deck.trackId, buffering: true, reason: 'stalled' });
		host.armStallWatchdog(deck, 'stalled');
	});

	audio.addEventListener('playing', () => {
		deck.swapping = false;
		deck.recovering = false;
		clearStallWatchdog(deck);
		if (!host.isActiveSlot(slot) || !deck.trackId || audio.paused) return;
		host.clearTransitionPending();
		ensureLoadedReported(deck);
		if (host.dsp.isAudioContextSuspended()) host.dsp.scheduleResume();
		reportWebAudio('buffering', { id: deck.trackId, buffering: false });
		reportWebAudio('paused', { id: deck.trackId, paused: false });
		playWebVideoIfActive();
		host.notifyPlaybackActive(true);
	});

	audio.addEventListener('pause', () => {
		if (deck.swapping || !host.isActiveSlot(slot) || !deck.trackId || !audio.paused) return;
		clearStallWatchdog(deck);
		clearAdvanceCheck(deck);
		deck.pausedAtMs = Date.now();
		pauseWebVideoIfActive();
		if (!audio.ended && !deck.endedReported) {
			reportWebAudio('paused', { id: deck.trackId, paused: true });
		}
		host.notifyPlaybackActive(false, false);
	});

	// Guard against external OS/WebView call ducking zeroing `<audio>` volume or setting muted=true.
	audio.addEventListener('volumechange', () => {
		if (deck.swapping || !host.isActiveSlot(slot) || !deck.trackId) return;
		if (!host.dsp.baseMuted && host.dsp.baseVolume > 0) {
			if (audio.muted) audio.muted = false;
			if (!host.dsp.hasMasterGain && audio.volume === 0) {
				audio.volume = linearVolume(host.dsp.baseVolume, false);
			}
		}
	});

	audio.addEventListener('timeupdate', () => {
		if (!host.isActiveSlot(slot) || !deck.trackId) return;
		ensureLoadedReported(deck);
		const pos = Number.isFinite(audio.currentTime) ? audio.currentTime : 0;
		if (Math.abs(pos - deck.lastAdvancedPosition) > 0.05) {
			deck.lastAdvancedPosition = pos;
			clearStallWatchdog(deck);
			if (deck.stallRecoveries > 0 && pos - deck.recoveryStartPosition >= 3.0) {
				deck.stallRecoveries = 0;
			}
		}
		if (host.dsp.isAudioContextSuspended() && !audio.paused && !audio.ended) host.dsp.scheduleResume();
		const now = performance.now();
		if (now - deck.lastPositionReport < 180) return;
		deck.lastPositionReport = now;
		const dur = Number.isFinite(audio.duration) ? audio.duration : 0;
		syncActiveWebVideoPosition(!audio.paused, pos);
		reportWebAudio('position', { id: deck.trackId, position: pos, duration: dur });
	});

	audio.addEventListener('ended', () => {
		clearAdvanceCheck(deck);
		host.emitNaturalEnded(deck);
	});

	audio.addEventListener('error', () => {
		clearStallWatchdog(deck);
		clearAdvanceCheck(deck);
		deck.swapping = false;
		deck.recovering = false;
		if (!host.isActiveSlot(slot) || !deck.trackId || !audio.error) return;
		if (isNearEof(audio)) {
			host.emitNaturalEnded(deck);
			return;
		}
		const detail = audio.error.message ? ` (${audio.error.message})` : '';
		host.failPlayback(deck, `media_error_${audio.error.code}${detail}`);
	});

	return deck;
}
