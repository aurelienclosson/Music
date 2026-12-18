/**
 * Shared types, Android WebView bridge declarations, timing constants, and pure helpers
 * for the Seaow Music dual-deck WebAudio engine (`apps/desktop/web/src/lib/mobile/`).
 */

export const EQ_FREQUENCIES = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;

/**
 * Grace window (ms) before releasing Android WakeLock / WifiLock on track end or pause,
 * preventing screen-off stalls while resolving and starting the next queued track.
 */
export const PLAYBACK_IDLE_GRACE_MS = 3500;
export const BUFFER_STALL_TIMEOUT_MS = 4500;
export const PROLONGED_PAUSE_MS = 45_000;
export const MAX_STALL_RECOVERIES = 2;
export const AUDIOCONTEXT_RESUME_DELAYS_MS = [150, 350, 800, 1500] as const;

declare global {
	interface Window {
		__SEAOW_ANDROID__?: {
			openAuth?: (url: string) => void;
			setLocale?: (locale: string) => void;
			clearCookies?: () => void;
			refreshYoutubeCookies?: (requestId: string) => void;
			updateMedia?: (payloadJson: string) => void;
			updateMediaCatalog?: (catalogJson: string) => void;
			setPlaybackActive?: (active: boolean) => void;
			setCarMode?: (enabled: boolean) => void;
			setFocusMode?: (enabled: boolean) => void;
			setCarModeAutoOffBluetooth?: (enabled: boolean) => void;
			setClipMode?: (enabled: boolean) => void;
			setVideoFullscreen?: (enabled: boolean) => void;
			getAudioOutputs?: () => string;
			selectAudioOutput?: (outputId: string) => boolean;
			setStreamVolume?: (percent: number) => void;
			openExternalUrl?: (url: string) => void;
			openStoreListing?: () => boolean;
			getAppBuildInfo?: () => string;
			downloadAndInstallUpdate?: (apkUrl: string, expectedSha256: string) => void;
			installPreparedUpdate?: () => void;
			retryUpdateConfirmation?: () => void;
			cancelUpdate?: () => void;
			dismissUpdateResult?: () => void;
			getUpdateState?: () => string;
			getUpdateDiagnostics?: () => string;
			consumePendingDeepLink?: () => string;
		};
		__SEAOW_ON_ANDROID_COOKIES__?: (cookieHeader: string, authuser?: string, pageId?: string, cookieScopeVersion?: number) => void;
		__SEAOW_ON_ANDROID_COOKIE_REFRESH__?: (requestId: string, cookieHeader: string, cookieScopeVersion: number) => void;
		__SEAOW_ON_ANDROID_AUTH_CANCELLED__?: () => void;
		__SEAOW_ON_ANDROID_AUTH_FAILED__?: (payload?: string | { cancelled?: boolean; reason?: string; message?: string }) => void;
		__SEAOW_MEDIA_ACTION__?: (action: string, arg?: number | string) => void;
		__SEAOW_ON_ANDROID_BACK__?: () => string;
		__SEAOW_ON_ANDROID_BT_DISCONNECT__?: () => void;
		__SEAOW_ON_ANDROID_AUDIO_ROUTE_RESTORED__?: (shouldResume?: boolean) => void;
		__SEAOW_ON_ANDROID_AUDIO_DEVICES__?: () => void;
		__SEAOW_ON_ANDROID_DEEP_LINK__?: (uri: string) => void;
		__SEAOW_ON_ANDROID_UPDATE__?: (payload: {
			type: string;
			stage?: string;
			got?: number;
			total?: number;
			percent?: number;
			reason?: string;
			message?: string;
			installerStatus?: number;
			installerLegacyStatus?: number;
			installerSessionId?: number;
			developerVerificationReason?: number;
			versionName?: string;
			sha256?: string;
			canCancel?: boolean;
		}) => void;
	}
}

export interface WebEngineCommand {
	op: 'loading' | 'load' | 'load_clip' | 'crossfade' | 'pause' | 'seek' | 'volume' | 'stop' | 'audio';
	id?: string;
	url?: string;
	videoUrl?: string;
	audioUrl?: string | null;
	start?: number | null;
	seconds?: number;
	paused?: boolean;
	volume?: number;
	muted?: boolean;
	title?: string | null;
	bands?: number[];
	normalize?: boolean;
}

export interface SolverMessage {
	op?: 'load' | 'solve';
	player?: string;
	code?: string;
	sig?: string[];
	n?: string[];
}

export interface SolverRequestPayload {
	id: number;
	message?: SolverMessage;
	player?: string;
	requests?: unknown[];
}

export interface Deck {
	slot: number;
	audio: HTMLAudioElement;
	source: MediaElementAudioSourceNode | null;
	gain: GainNode | null;
	trackId: string | null;
	title: string | null;
	loadedReported: boolean;
	endedReported: boolean;
	lastPositionReport: number;
	lastAdvancedPosition: number;
	recoveryStartPosition: number;
	playRequest: number;
	pendingStart: number | null;
	swapping: boolean;
	stallTimer: ReturnType<typeof setTimeout> | null;
	advanceCheckTimer: ReturnType<typeof setTimeout> | null;
	pausedAtMs: number;
	stallRecoveries: number;
	recovering: boolean;
}

/** On Android native builds with hardware STREAM_MUSIC control, keep WebAudio at unity (100%) so audio is never silently halved. */
export function hasAndroidHardwareVolume(): boolean {
	return typeof window !== 'undefined' && typeof window.__SEAOW_ANDROID__?.setStreamVolume === 'function';
}

export function linearVolume(volume: number, muted: boolean): number {
	if (muted) return 0;
	const clamped = Math.max(0, Math.min(100, Number.isFinite(volume) ? volume : 70)) / 100;
	return clamped * clamped;
}

export function isNearEof(audio: HTMLAudioElement): boolean {
	return (
		Number.isFinite(audio.duration) &&
		audio.duration > 10 &&
		Number.isFinite(audio.currentTime) &&
		audio.currentTime >= audio.duration - 2.5
	);
}

export function isTransientPlayError(err: unknown): boolean {
	const name = typeof err === 'object' && err !== null && 'name' in err ? String((err as { name: unknown }).name) : '';
	if (name === 'AbortError' || name === 'NotAllowedError') return true;
	return /\b(?:AbortError|NotAllowedError)\b/i.test(String(err));
}
