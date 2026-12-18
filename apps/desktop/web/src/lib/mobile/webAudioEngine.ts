/**
 * Dual-deck HTMLAudio + lazy WebAudio engine for Seaow Music (Android primary engine &
 * Desktop fallback). Coordinates dual-deck crossfade, screen-off WakeLock grace windows,
 * stall/advance recovery, and Tauri IPC command dispatch while delegating deck wiring
 * (`webAudioDeck.ts`), DSP (`webAudioDsp.ts`), video (`webAudioVideo.ts`), and auth/solver
 * bridges (`webAudioBridge.ts`).
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '#lib/shared/events.ts';
import {
	challengeSolver,
	handleSolverRequest,
	installAndroidAuthCallbacks,
	refreshAndroidAuthCookies
} from './webAudioBridge.ts';
import {
	clearAdvanceCheck,
	clearStallWatchdog,
	createAudioDeck,
	ensureLoadedReported,
	releaseDeck,
	reportWebAudio as report
} from './webAudioDeck.ts';
import { WebAudioDspController } from './webAudioDsp.ts';
import {
	BUFFER_STALL_TIMEOUT_MS,
	hasAndroidHardwareVolume,
	isNearEof,
	isTransientPlayError,
	linearVolume,
	MAX_STALL_RECOVERIES,
	PLAYBACK_IDLE_GRACE_MS,
	PROLONGED_PAUSE_MS,
	type Deck,
	type SolverRequestPayload,
	type WebEngineCommand
} from './webAudioTypes.ts';
import {
	mountWebVideo,
	pauseWebVideoIfActive,
	playWebVideoIfActive,
	seekWebVideo,
	stopWebVideo,
	syncWebVideo
} from './webAudioVideo.ts';

export { mountWebVideo, refreshAndroidAuthCookies, syncWebVideo };

let initialized = false;
let initPromise: Promise<void> | null = null;
let webEngineRegistered = false;
let solverRequestRegistered = false;
let mobileAuthRegistered = false;
let mobileAuthClearRegistered = false;

let activeSlot = 0;
let fading = false;
let fadeTimer: ReturnType<typeof setInterval> | null = null;
let fadeGeneration = 0;
let playbackIdleTimer: ReturnType<typeof setTimeout> | null = null;
let transitionPending = false;
let pendingRecoveryTrackId: string | null = null;

const decks: Deck[] = [];

const dsp = new WebAudioDspController(
	() => decks,
	() => {
		const active = decks[activeSlot];
		return Boolean(active?.trackId && !active.audio.paused && !active.audio.ended);
	}
);

function updateMasterVolume(volume: number, muted: boolean) {
	// Keep Android internal digital gain at unity (100) so hardware STREAM_MUSIC is the single volume control.
	const effectiveVolume = hasAndroidHardwareVolume() ? 100 : volume;
	dsp.updateMasterVolume(effectiveVolume, muted);
}

function cancelPlaybackIdleTimer() {
	if (playbackIdleTimer) {
		clearTimeout(playbackIdleTimer);
		playbackIdleTimer = null;
	}
}

function notifyPlaybackActive(active: boolean, immediate = false) {
	cancelPlaybackIdleTimer();
	if (active) {
		window.__SEAOW_ANDROID__?.setPlaybackActive?.(true);
		return;
	}
	if (immediate) {
		if (!transitionPending) window.__SEAOW_ANDROID__?.setPlaybackActive?.(false);
		return;
	}
	if (transitionPending) return;
	playbackIdleTimer = setTimeout(() => {
		playbackIdleTimer = null;
		if (transitionPending) return;
		const activeDeck = decks[activeSlot];
		if (!activeDeck || activeDeck.audio.paused || activeDeck.audio.ended || !activeDeck.trackId) {
			window.__SEAOW_ANDROID__?.setPlaybackActive?.(false);
		}
	}, PLAYBACK_IDLE_GRACE_MS);
}

/** A native snapshot may outlive this document, but its media elements cannot. */
export function webAudioHasTrack(id: string): boolean {
	const deck = decks[activeSlot];
	return Boolean(initialized && id && deck?.trackId === id && deck.audio.src);
}

function emitNaturalEnded(deck: Deck) {
	clearStallWatchdog(deck);
	deck.recovering = false;
	if (deck.slot !== activeSlot || !deck.trackId || deck.endedReported) return;
	const id = deck.trackId;
	deck.endedReported = true;
	ensureLoadedReported(deck);
	if (!deck.audio.paused) {
		deck.swapping = true;
		deck.audio.pause();
		deck.swapping = false;
	}
	pauseWebVideoIfActive();
	report('ended', { id });
	// Keep Android locks alive across the brief transition while the next queued track loads.
	notifyPlaybackActive(false, false);
}

function armStallWatchdog(deck: Deck, reason: string) {
	if (
		deck.slot !== activeSlot || !deck.trackId || deck.audio.paused || deck.audio.ended ||
		deck.recovering || deck.stallTimer !== null || typeof setTimeout !== 'function'
	) return;
	deck.stallTimer = setTimeout(() => {
		deck.stallTimer = null;
		void recoverStalledDeck(deck, reason);
	}, BUFFER_STALL_TIMEOUT_MS);
}

async function recoverStalledDeck(deck: Deck, reason: string, allowPaused = false, expectedPlayRequest?: number) {
	if (
		deck.slot !== activeSlot || !deck.trackId || (!allowPaused && deck.audio.paused) ||
		deck.audio.ended || deck.recovering ||
		(expectedPlayRequest !== undefined && deck.playRequest !== expectedPlayRequest)
	) return;

	if (dsp.isAudioContextSuspended()) {
		await dsp.resumeBounded(250);
		if (
			deck.slot !== activeSlot || !deck.trackId || (!allowPaused && deck.audio.paused) ||
			deck.audio.ended || (expectedPlayRequest !== undefined && deck.playRequest !== expectedPlayRequest)
		) return;
		if (!deck.audio.paused && deck.audio.readyState >= 3 && !dsp.isAudioContextSuspended()) {
			report('buffering', { id: deck.trackId, buffering: false });
			return;
		}
	}

	if (deck.stallRecoveries >= MAX_STALL_RECOVERIES) {
		if (isNearEof(deck.audio)) emitNaturalEnded(deck);
		else failPlayback(deck, `stream_${reason}`);
		return;
	}

	const id = deck.trackId;
	const title = deck.title;
	const pos = Number.isFinite(deck.audio.currentTime) ? Math.max(0, deck.audio.currentTime) : 0;
	deck.stallRecoveries++;
	deck.recovering = true;
	pendingRecoveryTrackId = id;

	void invoke('diag_log', {
		level: 'warn',
		message: `[web-audio] stream ${reason} at ${pos.toFixed(1)}s; recovering (${deck.stallRecoveries}/${MAX_STALL_RECOVERIES})`
	}).catch(() => {});

	await invoke('player_web_report', {
		kind: 'stalled', id, position: pos, duration: null, paused: null, buffering: true, message: reason, reason
	}).catch(() => {});

	if (
		deck.slot !== activeSlot || deck.trackId !== id || (!allowPaused && deck.audio.paused) ||
		deck.audio.ended || (expectedPlayRequest !== undefined && deck.playRequest !== expectedPlayRequest)
	) {
		if (pendingRecoveryTrackId === id) pendingRecoveryTrackId = null;
		deck.recovering = false;
		return;
	}

	try {
		await invoke('player_load', { id, title, start: pos });
	} catch {
		if (pendingRecoveryTrackId === id) pendingRecoveryTrackId = null;
		if (deck.slot === activeSlot && deck.trackId === id) {
			deck.recovering = false;
			if (isNearEof(deck.audio)) emitNaturalEnded(deck);
			else failPlayback(deck, `stream_${reason}_reload_failed`);
		}
	}
}

function armPlaybackAdvanceCheck(deck: Deck, reason: string) {
	clearAdvanceCheck(deck);
	const expectedId = deck.trackId;
	const expectedRequest = deck.playRequest;
	const startPos = Number.isFinite(deck.audio.currentTime) ? deck.audio.currentTime : 0;
	if (!expectedId) return;
	deck.advanceCheckTimer = setTimeout(() => {
		deck.advanceCheckTimer = null;
		if (
			deck.slot !== activeSlot || deck.trackId !== expectedId || deck.playRequest !== expectedRequest ||
			deck.stallTimer !== null || deck.recovering || deck.audio.paused || deck.audio.ended || deck.endedReported
		) return;
		const curPos = Number.isFinite(deck.audio.currentTime) ? deck.audio.currentTime : 0;
		if (Math.abs(curPos - startPos) > 0.08) return;
		updateMasterVolume(dsp.baseVolume, dsp.baseMuted);
		if (dsp.isAudioContextSuspended()) void dsp.context?.resume().catch(() => undefined);
		void invoke('diag_log', {
			level: 'warn',
			message: `[web-audio] playback clock stuck after ${reason} at ${curPos.toFixed(2)}s; nudging audio sink`
		}).catch(() => {});
		deck.swapping = true;
		try { deck.audio.pause(); } catch {}
		deck.swapping = false;
		void deck.audio.play().catch(() => {
			if (deck.slot === activeSlot && deck.trackId === expectedId && !deck.recovering) armStallWatchdog(deck, reason);
		});
		armStallWatchdog(deck, reason);
	}, 2600);
}

function cancelCrossfade() {
	fadeGeneration++;
	if (fadeTimer) { clearInterval(fadeTimer); fadeTimer = null; }
	if (fading) {
		fading = false;
		const inactive = decks[1 - activeSlot];
		if (inactive) releaseDeck(inactive);
		const active = decks[activeSlot];
		if (active?.gain) active.gain.gain.value = 1;
		else if (active) active.audio.volume = linearVolume(dsp.baseVolume, dsp.baseMuted);
	}
}

function failPlayback(deck: Deck, reason: string) {
	const id = deck.trackId;
	if (!id || deck !== decks[activeSlot]) return;
	transitionPending = false;
	cancelCrossfade();
	releaseDeck(deck);
	stopWebVideo();
	notifyPlaybackActive(false, true);
	void invoke('diag_log', { level: 'warn', message: `[web-audio] playback failed: ${reason}` }).catch(() => {});
	report('error', { id, reason });
}

async function playDeck(deck: Deck, fromResume = false): Promise<boolean> {
	const request = ++deck.playRequest;
	dsp.resetResumeBackoff();
	deck.audio.muted = dsp.baseMuted;
	updateMasterVolume(dsp.baseVolume, dsp.baseMuted);
	if (dsp.isAudioContextSuspended()) {
		await dsp.resumeBounded(250);
		if (request !== deck.playRequest || !deck.trackId) return false;
		if (dsp.isAudioContextSuspended()) dsp.scheduleResume();
	}
	try {
		await deck.audio.play();
		const active = request === deck.playRequest && !deck.audio.paused;
		if (active) {
			deck.pausedAtMs = 0;
			deck.audio.muted = dsp.baseMuted;
			updateMasterVolume(dsp.baseVolume, dsp.baseMuted);
			if (deck.audio.readyState < 3 && !deck.audio.ended) {
				armStallWatchdog(deck, fromResume ? 'resume_timeout' : 'startup_timeout');
			} else if (!deck.audio.ended) {
				armPlaybackAdvanceCheck(deck, fromResume ? 'resume_advance' : 'track_change_advance');
			}
		}
		return active;
	} catch (err) {
		if (request !== deck.playRequest || !deck.trackId) return false;
		const isResume = fromResume || deck.loadedReported || (Number.isFinite(deck.audio.currentTime) && deck.audio.currentTime > 0);
		if (isTransientPlayError(err) || isResume) {
			await new Promise<void>((done) => setTimeout(done, 150));
			if (request !== deck.playRequest || !deck.trackId || deck.slot !== activeSlot) return false;
			if (dsp.isAudioContextSuspended()) {
				dsp.resetResumeBackoff();
				await dsp.resumeBounded(250);
				if (request !== deck.playRequest || !deck.trackId || deck.slot !== activeSlot) return false;
			}
			try {
				await deck.audio.play();
				const active = request === deck.playRequest && !deck.audio.paused;
				if (active && deck.audio.readyState < 3 && !deck.audio.ended) armStallWatchdog(deck, 'startup_timeout');
				return active;
			} catch (retryErr) {
				if (request !== deck.playRequest || !deck.trackId || deck.slot !== activeSlot) return false;
				if (isResume) { await recoverStalledDeck(deck, 'resume_error', true, request); return false; }
				failPlayback(deck, String(retryErr));
				return false;
			}
		}
		failPlayback(deck, String(err));
		return false;
	}
}

async function handleLoad(cmd: WebEngineCommand) {
	const url = cmd.url || cmd.audioUrl || cmd.videoUrl;
	if (!url || !cmd.id) return;
	if (Array.isArray(cmd.bands) || typeof cmd.normalize === 'boolean') {
		dsp.applyDspChain(cmd.bands ?? dsp.currentBands, cmd.normalize ?? dsp.currentNormalize);
	}
	dsp.resetResumeBackoff();
	dsp.ensureAudioGraph();
	cancelCrossfade();
	if (!cmd.paused) notifyPlaybackActive(true, true);
	if (typeof cmd.volume === 'number' && typeof cmd.muted === 'boolean') updateMasterVolume(cmd.volume, cmd.muted);
	if (cmd.op === 'load_clip' && cmd.videoUrl) syncWebVideo(cmd.videoUrl, true, !cmd.paused, cmd.start ?? 0);
	else stopWebVideo();

	const deck = decks[activeSlot];
	const isRecovery = pendingRecoveryTrackId === cmd.id && deck.trackId === cmd.id;
	pendingRecoveryTrackId = null;

	clearStallWatchdog(deck);
	clearAdvanceCheck(deck);
	deck.playRequest++;
	deck.swapping = true; deck.recovering = false; deck.pausedAtMs = 0;
	if (!isRecovery) deck.stallRecoveries = 0;
	deck.trackId = cmd.id; deck.title = cmd.title ?? null;
	deck.pendingStart = typeof cmd.start === 'number' && Number.isFinite(cmd.start) ? Math.max(0, cmd.start) : null;
	deck.lastAdvancedPosition = deck.pendingStart ?? 0;
	deck.recoveryStartPosition = deck.pendingStart ?? 0;
	deck.loadedReported = false; deck.endedReported = false; deck.lastPositionReport = 0;
	if (deck.gain) deck.gain.gain.value = 1;
	deck.audio.muted = dsp.baseMuted;
	if (!dsp.hasMasterGain) deck.audio.volume = linearVolume(dsp.baseVolume, dsp.baseMuted);

	deck.audio.src = url;
	deck.audio.load();

	if (!cmd.paused) await playDeck(deck);
	else { transitionPending = false; deck.swapping = false; notifyPlaybackActive(false, false); }
}

async function handleCrossfade(cmd: WebEngineCommand) {
	if (!cmd.url || !cmd.id) return;
	if (Array.isArray(cmd.bands) || typeof cmd.normalize === 'boolean') {
		dsp.applyDspChain(cmd.bands ?? dsp.currentBands, cmd.normalize ?? dsp.currentNormalize);
	}
	stopWebVideo();
	dsp.resetResumeBackoff();
	dsp.ensureAudioGraph();
	cancelCrossfade();
	notifyPlaybackActive(true, true);
	if (typeof cmd.volume === 'number' && typeof cmd.muted === 'boolean') updateMasterVolume(cmd.volume, cmd.muted);

	const oldDeck = decks[activeSlot];
	const toSlot = 1 - activeSlot;
	const newDeck = decks[toSlot];
	const seconds = Math.max(1, Math.min(12, Number(cmd.seconds) || 5));
	const gen = ++fadeGeneration;
	fading = true;
	activeSlot = toSlot;

	clearStallWatchdog(newDeck);
	newDeck.trackId = cmd.id; newDeck.title = cmd.title ?? null; newDeck.playRequest++;
	newDeck.swapping = true; newDeck.recovering = false; newDeck.stallRecoveries = 0;
	newDeck.pendingStart = null; newDeck.lastAdvancedPosition = 0; newDeck.recoveryStartPosition = 0;
	newDeck.loadedReported = false; newDeck.endedReported = false; newDeck.lastPositionReport = 0;
	if (newDeck.gain) newDeck.gain.gain.value = 0; else newDeck.audio.volume = 0;

	newDeck.audio.src = cmd.url;
	newDeck.audio.load();

	await playDeck(newDeck);
	if (gen !== fadeGeneration) return;

	fadeTimer = setInterval(() => {
		if (gen !== fadeGeneration) return;
		if (newDeck.audio.paused && !newDeck.audio.ended) return;
		const shortDone = newDeck.audio.ended || (Number.isFinite(newDeck.audio.duration) && newDeck.audio.duration > 0 && newDeck.audio.currentTime >= newDeck.audio.duration - 0.1);
		const progress = shortDone ? 1 : Math.min(1, Math.max(0, newDeck.audio.currentTime) / seconds);
		const angle = progress * (Math.PI / 2);
		const inGain = Math.sin(angle);
		const outGain = Math.cos(angle);
		if (newDeck.gain && oldDeck.gain) {
			newDeck.gain.gain.value = inGain;
			oldDeck.gain.gain.value = outGain;
		} else {
			const base = linearVolume(dsp.baseVolume, dsp.baseMuted);
			newDeck.audio.volume = base * inGain;
			oldDeck.audio.volume = base * outGain;
		}
		if (progress >= 1) {
			if (fadeTimer) { clearInterval(fadeTimer); fadeTimer = null; }
			fading = false;
			releaseDeck(oldDeck);
			if (newDeck.gain) newDeck.gain.gain.value = 1;
		}
	}, 40);
}

function handleWebEngineCommand(cmd: WebEngineCommand) {
	switch (cmd.op) {
		case 'loading':
			transitionPending = true;
			notifyPlaybackActive(true, true);
			break;
		case 'load':
		case 'load_clip':
			void handleLoad(cmd).catch((err) => { void invoke('diag_log', { level: 'warn', message: `[web-audio] load exception: ${String(err)}` }).catch(() => {}); });
			break;
		case 'crossfade':
			void handleCrossfade(cmd).catch((err) => { void invoke('diag_log', { level: 'warn', message: `[web-audio] crossfade exception: ${String(err)}` }).catch(() => {}); });
			break;
		case 'pause': {
			if (cmd.paused) transitionPending = false;
			const deck = decks[activeSlot];
			if (!deck?.trackId) { if (cmd.paused) notifyPlaybackActive(false, false); break; }
			if (cmd.paused) {
				deck.playRequest++; deck.pausedAtMs = Date.now(); clearAdvanceCheck(deck); deck.audio.pause();
				if (fading) { const previous = decks[1 - activeSlot]; previous.playRequest++; previous.audio.pause(); }
				pauseWebVideoIfActive();
				notifyPlaybackActive(false, false);
			} else {
				const wasProlongedPause = deck.pausedAtMs > 0 && Date.now() - deck.pausedAtMs >= PROLONGED_PAUSE_MS;
				dsp.resetResumeBackoff(); dsp.ensureAudioGraph(); cancelPlaybackIdleTimer(); notifyPlaybackActive(true, true);
				void playDeck(deck, true).then((ok) => {
					if (!ok && deck.slot === activeSlot && deck.trackId) armStallWatchdog(deck, 'prolonged_pause_resume');
					else if (ok && wasProlongedPause && deck.slot === activeSlot && deck.trackId) armPlaybackAdvanceCheck(deck, 'prolonged_pause_resume');
				});
				if (fading) void playDeck(decks[1 - activeSlot], true);
				playWebVideoIfActive();
			}
			break;
		}
		case 'seek': {
			cancelCrossfade();
			const deck = decks[activeSlot];
			if (deck && typeof cmd.seconds === 'number' && Number.isFinite(cmd.seconds)) {
				const target = Math.max(0, cmd.seconds);
				if (deck.audio.readyState < 1) deck.pendingStart = target;
				else { try { deck.audio.currentTime = Number.isFinite(deck.audio.duration) ? Math.min(target, deck.audio.duration) : target; } catch {} }
				seekWebVideo(target);
			}
			break;
		}
		case 'volume':
			if (typeof cmd.volume === 'number' && typeof cmd.muted === 'boolean') updateMasterVolume(cmd.volume, cmd.muted);
			break;
		case 'stop':
			transitionPending = false; cancelCrossfade(); stopWebVideo();
			for (const deck of decks) releaseDeck(deck);
			notifyPlaybackActive(false, true);
			break;
		case 'audio':
			dsp.applyDspChain(cmd.bands ?? dsp.currentBands, cmd.normalize ?? dsp.currentNormalize);
			break;
	}
}

export function initWebAudioEngine(): Promise<void> {
	if (typeof window === 'undefined') return Promise.resolve();
	if (!initialized) {
		initialized = true;
		const resumeSuspendedAudio = () => { if (dsp.isAudioContextSuspended()) dsp.scheduleResume(); };
		window.addEventListener('pagehide', () => challengeSolver.reset());
		window.addEventListener('pointerdown', resumeSuspendedAudio, { capture: true, passive: true });
		window.addEventListener('keydown', resumeSuspendedAudio, { capture: true, passive: true });
		if (typeof document !== 'undefined' && typeof document.addEventListener === 'function') {
			document.addEventListener('visibilitychange', () => {
				if (document.visibilityState === 'visible') {
					dsp.resetResumeBackoff(); challengeSolver.sweepExpired?.(); resumeSuspendedAudio();
				}
			});
		}

		const deckHost = {
			dsp,
			isActiveSlot: (slot: number) => slot === activeSlot,
			clearTransitionPending: () => { transitionPending = false; },
			armStallWatchdog, notifyPlaybackActive, emitNaturalEnded, failPlayback
		};
		decks.push(createAudioDeck(0, deckHost), createAudioDeck(1, deckHost));
		installAndroidAuthCallbacks();

		window.__SEAOW_ON_ANDROID_AUDIO_ROUTE_RESTORED__ = (shouldResume?: boolean) => {
			if (!dsp.baseMuted && dsp.baseVolume <= 0) dsp.baseVolume = 70;
			updateMasterVolume(dsp.baseVolume, dsp.baseMuted);
			if (dsp.isAudioContextSuspended()) { dsp.resetResumeBackoff(); dsp.scheduleResume(); }
			const active = decks[activeSlot];
			if (shouldResume && active?.trackId && active.audio.paused && !active.audio.ended) {
				notifyPlaybackActive(true, true);
				void playDeck(active, true);
			}
		};
	}

	if (initPromise) return initPromise;
	const registrations: Promise<unknown>[] = [];

	if (!webEngineRegistered) {
		registrations.push(listen<WebEngineCommand>('seaow://web-engine', (event) => { if (event.payload?.op) handleWebEngineCommand(event.payload); }).then(() => { webEngineRegistered = true; }));
	}
	if (!solverRequestRegistered) {
		registrations.push(listen<SolverRequestPayload>('seaow://solver-request', (event) => { if (event.payload) void handleSolverRequest(event.payload); }).then(() => { solverRequestRegistered = true; }));
	}
	if (!mobileAuthRegistered) {
		registrations.push(listen<{ url?: string }>('seaow://mobile-auth', (event) => {
			const url = event.payload?.url;
			if (!url) return;
			if (window.__SEAOW_ANDROID__?.openAuth) {
				const locale = typeof document !== 'undefined' ? document.documentElement?.lang : '';
				if (locale) window.__SEAOW_ANDROID__?.setLocale?.(locale);
				window.__SEAOW_ANDROID__.openAuth(url);
			} else window.open(url, '_blank', 'noopener,noreferrer');
		}).then(() => { mobileAuthRegistered = true; }));
	}
	if (!mobileAuthClearRegistered) {
		registrations.push(listen('seaow://mobile-auth-clear', () => { window.__SEAOW_ANDROID__?.clearCookies?.(); }).then(() => { mobileAuthClearRegistered = true; }));
	}

	initPromise = Promise.all(registrations).then(() => undefined, (err) => { initPromise = null; throw err; });
	void initPromise.catch(() => undefined);
	return initPromise;
}
