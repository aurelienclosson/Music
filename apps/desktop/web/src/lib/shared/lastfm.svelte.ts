import { md5 } from '#lib/shared/md5.ts';
import { player } from '#lib/shared/player.svelte.ts';
import { inTauri, settings, type Settings } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import { t } from '#lib/shared/i18n.svelte.ts';

const API_ROOT = 'https://ws.audioscrobbler.com/2.0/';

const ENV_LASTFM_API_KEY = (import.meta.env?.VITE_SEAOW_LASTFM_API_KEY ?? '').trim();
const ENV_LASTFM_API_SECRET = (import.meta.env?.VITE_SEAOW_LASTFM_API_SECRET ?? '').trim();

export interface LastfmConfig {
	enabled: boolean;
	username: string;
	sessionKey: string;
	apiKey: string;
	apiSecret: string;
	nowPlaying: boolean;
}

export const lastfmDefaults: LastfmConfig = {
	enabled: false,
	username: '',
	sessionKey: '',
	apiKey: '',
	apiSecret: '',
	nowPlaying: true
};

function signParams(params: Record<string, string>, secret: string): string {
	const keys = Object.keys(params)
		.filter((k) => k !== 'format' && k !== 'callback' && k !== 'api_sig')
		.sort();
	let s = '';
	for (const k of keys) {
		s += k + params[k];
	}
	s += secret;
	return md5(s);
}

const MAX_PENDING_SCROBBLES = 50;
const MAX_FIELD_LEN = 512;
const TRANSIENT_LASTFM_CODES = new Set([8, 11, 16, 29]);

class LastfmApiError extends Error {
	code: number;
	constructor(message: string, code: number) {
		super(message);
		this.code = code;
	}
}

function clampField(value: string): string {
	return value.length > MAX_FIELD_LEN ? value.slice(0, MAX_FIELD_LEN) : value;
}

function isTransientScrobbleError(err: unknown): boolean {
	if (err instanceof LastfmApiError) {
		return TRANSIENT_LASTFM_CODES.has(err.code);
	}
	return true;
}

async function callLastfm(method: string, params: Record<string, string>, secret?: string): Promise<Record<string, unknown>> {
	const query: Record<string, string> = { method, ...params };
	if (secret) {
		query.api_sig = signParams(query, secret);
	}
	query.format = 'json';

	let data: Record<string, unknown>;
	if (inTauri) {
		const { invoke } = await import('@tauri-apps/api/core');
		const raw = await invoke<string>('lastfm_post', { params: query });
		try {
			data = JSON.parse(raw) as Record<string, unknown>;
		} catch {
			throw new Error(raw);
		}
	} else {
		const form = new URLSearchParams(query);
		const res = await fetch(API_ROOT, {
			method: 'POST',
			headers: {
				'Content-Type': 'application/x-www-form-urlencoded'
			},
			body: form.toString()
		});

		if (!res.ok) {
			throw new Error(`HTTP ${res.status}`);
		}
		data = (await res.json()) as Record<string, unknown>;
	}

	if (data.error) {
		const code = Number(data.error);
		throw new LastfmApiError(
			typeof data.message === 'string' && data.message ? data.message : `Last.fm error ${String(data.error)}`,
			Number.isFinite(code) ? code : 0
		);
	}
	return data;
}

class LastfmService {
	enabled = $state(false);
	username = $state('');
	sessionKey = $state('');
	apiKey = $state(ENV_LASTFM_API_KEY);
	apiSecret = $state(ENV_LASTFM_API_SECRET);
	nowPlaying = $state(true);
	connecting = $state(false);
	private pendingScrobbles: { track: { title: string; artist: string; album?: string; duration?: number }; timestampSec: number }[] = [];
	private flushing = false;

	get hasEnvCredentials(): boolean {
		return Boolean(ENV_LASTFM_API_KEY && ENV_LASTFM_API_SECRET);
	}

	get connected(): boolean {
		return Boolean(this.username && this.sessionKey && this.apiKey && this.apiSecret);
	}

	init(saved: Settings) {
		const cfg = saved.lastfm ?? lastfmDefaults;
		this.enabled = cfg.enabled;
		this.username = cfg.username || '';
		this.sessionKey = cfg.sessionKey || '';
		this.apiKey = cfg.apiKey?.trim() || ENV_LASTFM_API_KEY;
		this.apiSecret = cfg.apiSecret?.trim() || ENV_LASTFM_API_SECRET;
		this.nowPlaying = cfg.nowPlaying ?? true;
	}

	private save() {
		void settings.save({
			lastfm: {
				enabled: this.enabled,
				username: this.username,
				sessionKey: this.sessionKey,
				apiKey: this.apiKey,
				apiSecret: this.apiSecret,
				nowPlaying: this.nowPlaying
			}
		});
	}

	setEnabled(val: boolean) {
		this.enabled = val;
		this.save();
	}

	setNowPlaying(val: boolean) {
		this.nowPlaying = val;
		this.save();
	}

	async connectWithCredentials(
		username: string,
		pass: string,
		apiKey = '',
		apiSecret = ''
	): Promise<boolean> {
		const finalKey = apiKey.trim() || this.apiKey.trim() || ENV_LASTFM_API_KEY;
		const finalSecret = apiSecret.trim() || this.apiSecret.trim() || ENV_LASTFM_API_SECRET;
		if (!finalKey || !finalSecret) {
			toast.show(t('lastfm.apiKeyRequired'));
			return false;
		}
		this.connecting = true;
		try {
			const res = await callLastfm(
				'auth.getMobileSession',
				{
					username: username.trim(),
					password: pass,
					api_key: finalKey
				},
				finalSecret
			);

			const session = res.session as { key?: string; name?: string } | undefined;
			if (session?.key) {
				this.username = session.name || username.trim();
				this.sessionKey = session.key;
				this.apiKey = finalKey;
				this.apiSecret = finalSecret;
				this.enabled = true;
				this.save();
				toast.show(t('lastfm.connectedAs', { user: this.username }));
				return true;
			}
			throw new Error(t('lastfm.connectFailed'));
		} catch (err: unknown) {
			const msg = err instanceof Error && err.message ? err.message : t('lastfm.connectFailed');
			toast.show(msg);
			return false;
		} finally {
			this.connecting = false;
		}
	}

	connectWithSession(
		username: string,
		sessionKey: string,
		apiKey = '',
		apiSecret = ''
	): boolean {
		const finalKey = apiKey.trim() || this.apiKey.trim() || ENV_LASTFM_API_KEY;
		const finalSecret = apiSecret.trim() || this.apiSecret.trim() || ENV_LASTFM_API_SECRET;
		if (!finalKey || !finalSecret) {
			toast.show(t('lastfm.apiKeyRequired'));
			return false;
		}
		this.username = username.trim();
		this.sessionKey = sessionKey.trim();
		this.apiKey = finalKey;
		this.apiSecret = finalSecret;
		this.enabled = true;
		this.save();
		toast.show(t('lastfm.connectedAs', { user: this.username }));
		return true;
	}

	disconnect() {
		this.pendingScrobbles = [];
		this.username = '';
		this.sessionKey = '';
		this.apiKey = ENV_LASTFM_API_KEY;
		this.apiSecret = ENV_LASTFM_API_SECRET;
		this.enabled = false;
		this.save();
		toast.show(t('lastfm.disconnected'));
	}

	private buildTrackParams(track: { title: string; artist: string; album?: string; duration?: number }): Record<string, string> {
		const params: Record<string, string> = {
			artist: clampField(track.artist),
			track: clampField(track.title),
			sk: this.sessionKey,
			api_key: this.apiKey
		};
		if (track.album) params.album = clampField(track.album);
		if (typeof track.duration === 'number' && Number.isFinite(track.duration) && track.duration > 0) {
			params.duration = Math.round(track.duration).toString();
		}
		return params;
	}

	private queueScrobble(track: { title: string; artist: string; album?: string; duration?: number }, timestampSec: number) {
		if (!this.enabled || !this.connected) return;
		if (this.pendingScrobbles.length >= MAX_PENDING_SCROBBLES) {
			this.pendingScrobbles.shift();
		}
		this.pendingScrobbles.push({
			track: { title: track.title, artist: track.artist, album: track.album, duration: track.duration },
			timestampSec
		});
	}

	async flushPendingScrobbles(): Promise<void> {
		if (this.flushing || !this.enabled || !this.connected || !this.apiSecret || this.pendingScrobbles.length === 0) return;
		this.flushing = true;
		try {
			while (this.pendingScrobbles.length > 0 && this.enabled && this.connected && this.apiSecret) {
				const item = this.pendingScrobbles[0];
				try {
					const params = {
						...this.buildTrackParams(item.track),
						timestamp: item.timestampSec.toString()
					};
					await callLastfm('track.scrobble', params, this.apiSecret);
					const idx = this.pendingScrobbles.indexOf(item);
					if (idx !== -1) this.pendingScrobbles.splice(idx, 1);
				} catch (e) {
					if (isTransientScrobbleError(e)) break;
					const idx = this.pendingScrobbles.indexOf(item);
					if (idx !== -1) this.pendingScrobbles.splice(idx, 1);
				}
			}
		} finally {
			this.flushing = false;
		}
	}

	get pendingCount(): number {
		return this.pendingScrobbles.length;
	}

	async updateNowPlaying(track: { title: string; artist: string; album?: string; duration?: number }) {
		if (!this.enabled || !this.connected || !this.nowPlaying || !this.apiSecret) return;
		if (this.pendingScrobbles.length > 0) {
			void this.flushPendingScrobbles();
		}
		try {
			await callLastfm('track.updateNowPlaying', this.buildTrackParams(track), this.apiSecret);
		} catch (e) {
			console.warn('[Last.fm] Now Playing error:', e);
		}
	}

	async scrobble(track: { title: string; artist: string; album?: string; duration?: number }, timestampSec: number) {
		if (!this.enabled || !this.connected || !this.apiSecret) return;
		if (!track.title?.trim() || !track.artist?.trim()) return;
		try {
			const params = {
				...this.buildTrackParams(track),
				timestamp: Math.floor(timestampSec).toString()
			};
			await callLastfm('track.scrobble', params, this.apiSecret);
			if (this.pendingScrobbles.length > 0) {
				void this.flushPendingScrobbles();
			}
		} catch (e) {
			if (this.enabled && this.connected && isTransientScrobbleError(e)) {
				this.queueScrobble(track, Math.floor(timestampSec));
			}
			console.warn('[Last.fm] Scrobble error:', e);
		}
	}
}

export const lastfm = new LastfmService();

/**
 * Syncs playback events to Last.fm for Now Playing updates and scrobbles.
 * Handles delayed playback start (after buffering) and Repeat-One loop restarts.
 */
export function startLastFmSync(): () => void {
	if (!inTauri) return () => {};
	let currentId = '';
	let startTimestamp = 0;
	let scrobbled = false;
	let nowPlayingSent = false;
	let listenedSec = 0;
	let lastElapsed = 0;

	const onOnline = () => {
		void lastfm.flushPendingScrobbles();
	};
	if (typeof window !== 'undefined') {
		window.addEventListener('online', onOnline);
	}

	const stopEffect = $effect.root(() => {
		$effect(() => {
			const track = player.current;
			const playing = player.playing;
			const buffering = player.buffering;
			const elapsed = player.elapsed;

			// Never double-scrobble from a device acting purely as a Seaow Connect remote controller.
			if (player.isRemote || !track || !lastfm.enabled || !lastfm.connected) {
				currentId = '';
				nowPlayingSent = false;
				return;
			}

			// Track changed
			if (track.id !== currentId) {
				currentId = track.id;
				startTimestamp = Math.floor(Date.now() / 1000);
				scrobbled = false;
				nowPlayingSent = false;
				listenedSec = 0;
				lastElapsed = elapsed;
			} else if (scrobbled && lastElapsed > elapsed + 10 && elapsed < 15) {
				// Repeat-One restart: treat the looped play as a new scrobble cycle.
				startTimestamp = Math.floor(Date.now() / 1000);
				scrobbled = false;
				nowPlayingSent = false;
				listenedSec = 0;
				lastElapsed = elapsed;
			}

			if (playing && !buffering && !nowPlayingSent) {
				nowPlayingSent = true;
				void lastfm.updateNowPlaying({ ...track, duration: player.length || track.duration });
			}

			// Scrobble threshold: at least 30 seconds AND either 50% of duration or 4 minutes
			if (!scrobbled && playing && !buffering && track.id === currentId) {
				const delta = elapsed - lastElapsed;
				lastElapsed = elapsed;
				if (delta > 0 && delta <= 5) {
					listenedSec += delta;
				}
				const duration = player.length || track.duration || 180;
				const threshold = Math.min(Math.max(duration * 0.5, 30), 240);
				if (listenedSec >= threshold) {
					scrobbled = true;
					void lastfm.scrobble({ ...track, duration }, startTimestamp);
				}
			} else {
				lastElapsed = elapsed;
			}
		});
	});
	return () => {
		if (typeof window !== 'undefined') {
			window.removeEventListener('online', onOnline);
		}
		stopEffect();
	};
}
