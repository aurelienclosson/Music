/**
 * Tauri IPC playback & video event wiring for the Seaow Music player store.
 * Bridges `seaow://playback`, `seaow://video`, `seaow://video-action`, and `seaow://video-quality`
 * into the Player host while preserving Android mid-track recovery and stale-event guards.
 */

import { t } from '#lib/shared/i18n.svelte.ts';
import type { Track } from '#lib/shared/mock.ts';
import { inTauri, isAndroid } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import { ui } from '#lib/shared/ui.svelte.ts';
import { VIDEO_QUALITY_KEY } from './playerQueue.ts';
import { invokePlayerEngine as engine } from './playerRemote.ts';
import type { EngineEvent, VideoEvent, VideoQuality } from './playerTypes.ts';

export interface PlayerEventHost {
	readonly isRemote: boolean;
	readonly localCurrent: Track | undefined;
	video: boolean;
	videoShown: boolean;
	videoUrl: string | null;
	videoFloating: boolean;
	videoFullscreen: boolean;
	videoQuality: VideoQuality;
	hasClip: boolean;
	volume: number;
	muted: boolean;
	toggle(): void;
	prev(): void;
	next(auto?: boolean): void;
	seek(seconds: number): void;
	setVideo(on: boolean): void;
	floatVideo(on: boolean): void;
	fullscreenVideo(on: boolean): void;
}

export interface PlayerEngineCallbacks {
	isCrossing(): boolean;
	onEngineLoading(): void;
	onEngineLoaded(): void;
	onEnginePosition(position: number, duration: number, eventId?: string | null): void;
	onEnginePaused(paused: boolean): void;
	onEngineBuffering(buffering: boolean): void;
	onEngineEnded(eventId?: string | null): void;
	onEngineHalted(): void;
	onEngineError(): void;
}

export async function bindPlayerEvents(host: PlayerEventHost, cb: PlayerEngineCallbacks): Promise<void> {
	const { listen } = await import('#lib/shared/events.ts');
	await listen<VideoEvent>('seaow://video', ({ payload: e }) => {
		switch (e.type) {
			case 'showing':
				host.videoShown = e.on;
				host.videoUrl = e.on ? (e.videoUrl ?? null) : null;
				if (e.on) {
					host.video = true;
					host.hasClip = true;
				} else {
					host.videoFloating = host.videoFullscreen = false;
					if (e.reason === 'none') {
						host.hasClip = false;
					}
				}
				if (!e.on && e.reason === 'failed') toast.show(t('video.failed'), 4200);
				break;
			case 'floating': {
				const wasFloating = host.videoFloating;
				host.videoFloating = e.on;
				if (wasFloating && !e.on && !ui.expanded && (host.video || host.videoShown)) {
					host.setVideo(false);
				}
				break;
			}
			case 'fullscreen':
				host.videoFullscreen = e.on;
				break;
		}
	});
	await listen<{ action: string; seconds?: number; volume?: number }>('seaow://video-action', ({ payload: e }) => {
		if (e.action === 'toggle_pause') {
			host.toggle();
		} else if (e.action === 'prev') {
			host.prev();
		} else if (e.action === 'next') {
			host.next();
		} else if (e.action === 'seek' && typeof e.seconds === 'number') {
			host.seek(e.seconds);
		} else if (e.action === 'volume' && typeof e.volume === 'number') {
			host.volume = e.volume;
			host.muted = e.volume === 0;
		} else if (e.action === 'mute') {
			if (host.muted && host.volume === 0) host.volume = 50;
			host.muted = !host.muted;
		} else if (e.action === 'toggle_fullscreen') {
			host.fullscreenVideo(!host.videoFullscreen);
		} else if (e.action === 'dock') {
			ui.expanded = true;
			host.floatVideo(false);
		} else if (e.action === 'stop_video') {
			host.setVideo(false);
		}
	});
	await listen<{ quality: string }>('seaow://video-quality', ({ payload: e }) => {
		if (e.quality && (e.quality === 'auto' || e.quality === '1080' || e.quality === '720' || e.quality === '480' || e.quality === '360')) {
			host.videoQuality = e.quality as VideoQuality;
			try {
				localStorage.setItem(VIDEO_QUALITY_KEY, e.quality);
			} catch {}
		}
	});
	await listen<EngineEvent>('seaow://playback', ({ payload: e }) => {
		switch (e.type) {
			case 'loading':
				cb.onEngineLoading();
				break;
			case 'loaded':
				if (e.id && host.localCurrent && e.id !== host.localCurrent.id) break;
				cb.onEngineLoaded();
				break;
			case 'position':
				if (cb.isCrossing()) break;
				if (e.id && host.localCurrent && e.id !== host.localCurrent.id) break;
				cb.onEnginePosition(e.position, e.duration, e.id);
				break;
			case 'paused':
				cb.onEnginePaused(e.paused);
				break;
			case 'buffering':
				cb.onEngineBuffering(e.buffering);
				break;
			case 'ended':
				if (host.isRemote) break;
				if (e.id && host.localCurrent && e.id !== host.localCurrent.id) break;
				cb.onEngineEnded(e.id);
				break;
			case 'halted':
				cb.onEngineHalted();
				break;
			case 'error':
				if (e.id && host.localCurrent && e.id !== host.localCurrent.id) break;
				cb.onEngineError();
				break;
		}
	});
}

export function isEndOfTrackAndroidError(idle: boolean, localLength: number, localElapsed: number): boolean {
	return isAndroid && !idle && localLength > 10 && localElapsed >= localLength - 2.5;
}

export function classifyPlaybackRefusal(error: unknown): 'signin' | 'premium' | null {
	const why = error instanceof Error ? error.message : String(error);
	if (why === 'premium_required') return 'premium';
	if (why === 'signin_required') return 'signin';
	return null;
}

export function shouldAcceptEndedEvent(
	crossing: boolean,
	idle: boolean,
	localLoading: boolean,
	eventId: string | null | undefined,
	currentId: string | undefined,
	currentPlayed: boolean
): boolean {
	return !crossing && !idle && (!localLoading || (Boolean(eventId) && eventId === currentId && currentPlayed));
}

export function resolveEngineErrorAction(opts: {
	wasCrossing: boolean;
	idle: boolean;
	playing: boolean;
	hasCurrent: boolean;
	midTrackRetryUsed: boolean;
	localLength: number;
	localElapsed: number;
}): 'advance' | 'retry' | 'fail' {
	if (isEndOfTrackAndroidError(opts.idle, opts.localLength, opts.localElapsed)) return 'advance';
	if (isAndroid && !opts.wasCrossing && !opts.idle && opts.playing && opts.hasCurrent && !opts.midTrackRetryUsed) {
		return 'retry';
	}
	return 'fail';
}

export function persistAndSendVideoQuality(quality: VideoQuality): void {
	try { localStorage.setItem(VIDEO_QUALITY_KEY, quality); } catch {}
	if (inTauri) void engine('player_video_quality', { quality }).catch(() => undefined);
}

export function sendVideoWindowCommand(command: 'video_float' | 'video_fullscreen', on: boolean): void {
	engine(command, { on }).catch(() => toast.show(t('video.failed'), 4200));
}

export async function queryTrackHasClip(id: string): Promise<boolean> {
	if (!id || !inTauri) return false;
	try {
		return Boolean(await engine('player_has_clip', { id }));
	} catch {
		return false;
	}
}
