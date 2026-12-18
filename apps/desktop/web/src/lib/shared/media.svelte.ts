import { untrack } from 'svelte';
import { coverSrc } from '#lib/shared/catalog.ts';
import type { Track } from '#lib/shared/mock.ts';
import { offline } from '#lib/shared/offline.svelte.ts';
import { player } from '#lib/shared/player.svelte.ts';
import { inTauri, isAndroid } from '#lib/shared/settings.ts';

async function loadAndroidCatalogDeps() {
	const [apiMod, authMod, libraryMod] = await Promise.all([
		import('#lib/shared/api.ts'),
		import('#lib/shared/auth.svelte.ts'),
		import('#lib/shared/library.svelte.ts')
	]);
	return { api: apiMod.api, auth: authMod.auth, library: libraryMod.library };
}

let cachedAutoLiked: Track[] = [];
let cachedAutoRecent: Track[] = [];

const ACTION_DEDUPE_MS = 300;
const lastActionAt = new Map<string, number>();

function hasNativeAndroidMediaBridge(): boolean {
	return typeof window !== 'undefined' && typeof window.__SEAOW_ANDROID__?.updateMedia === 'function';
}

function shouldSkipDuplicateAction(action: string): boolean {
	const now = typeof performance !== 'undefined' && typeof performance.now === 'function' ? performance.now() : Date.now();
	const prev = lastActionAt.get(action);
	if (prev !== undefined && now - prev < ACTION_DEDUPE_MS) {
		return true;
	}
	lastActionAt.set(action, now);
	return false;
}

async function handlePlayFromMediaId(mediaId: string) {
	if (!mediaId) return;
	if (mediaId.startsWith('queue:')) {
		const idx = Number.parseInt(mediaId.slice('queue:'.length), 10);
		if (Number.isInteger(idx) && idx >= 0 && idx < player.queue.length) {
			player.jump(idx);
		}
		return;
	}
	if (mediaId.startsWith('offline:')) {
		const trackId = mediaId.slice('offline:'.length);
		const all = offline.tracks.map((item) => item.track);
		const idx = all.findIndex((t) => t.id === trackId);
		if (idx >= 0) player.play(all, idx);
		else if (all.length > 0) player.play(all, 0);
		return;
	}
	const { api, library } = await loadAndroidCatalogDeps();
	if (mediaId.startsWith('playlist:')) {
		const playlistId = mediaId.slice('playlist:'.length);
		try {
			const page = await api.page('playlist', playlistId);
			if (page.tracks.length > 0) {
				player.play(page.tracks, 0);
			}
		} catch {}
		return;
	}
	if (mediaId.startsWith('track:')) {
		const trackId = mediaId.slice('track:'.length);
		const fromOffline = offline.getTrack(trackId);
		if (fromOffline) {
			player.play([fromOffline], 0);
			return;
		}
		const fromQueue = player.queue.findIndex((t) => t.id === trackId);
		if (fromQueue >= 0) {
			player.jump(fromQueue);
			return;
		}
		const fromLiked = cachedAutoLiked.findIndex((t) => t.id === trackId);
		if (fromLiked >= 0) {
			player.play(cachedAutoLiked, fromLiked);
			return;
		}
		const fromRecent = cachedAutoRecent.findIndex((t) => t.id === trackId);
		if (fromRecent >= 0) {
			player.play(cachedAutoRecent, fromRecent);
			return;
		}
		for (const pl of library.playlists) {
			const idx = pl.tracks.findIndex((t) => t.id === trackId);
			if (idx >= 0) {
				player.play(pl.tracks, idx);
				return;
			}
		}
	}
}

async function handlePlayFromSearch(query: string) {
	const q = query.trim();
	if (!q) {
		if (player.current) player.resumePlayback();
		return;
	}
	try {
		const { api } = await loadAndroidCatalogDeps();
		const res = await api.search(q);
		if (res.tracks.length > 0) {
			player.play(res.tracks, 0);
			return;
		}
		if (res.top?.track) {
			player.play([res.top.track], 0);
			return;
		}
		const firstCol = res.albums[0] ?? res.playlists[0];
		if (firstCol) {
			const page = await api.page(firstCol.kind === 'playlist' ? 'playlist' : 'album', firstCol.id);
			if (page.tracks.length > 0) player.play(page.tracks, 0);
		}
	} catch {}
}

function dispatchMediaAction(action: string, arg?: number | string) {
	if (
		action === 'play' ||
		action === 'pause' ||
		action === 'toggle' ||
		action === 'previous' ||
		action === 'next'
	) {
		if (shouldSkipDuplicateAction(action)) return;
	}
	switch (action) {
		case 'play':
			if (!player.current) {
				if (typeof window !== 'undefined') window.__SEAOW_ANDROID__?.setPlaybackActive?.(false);
				return;
			}
			player.resumePlayback();
			break;
		case 'pause':
			if (player.playing) player.toggle();
			break;
		case 'toggle':
			if (!player.current) {
				if (typeof window !== 'undefined') window.__SEAOW_ANDROID__?.setPlaybackActive?.(false);
				return;
			}
			player.toggle();
			break;
		case 'previous':
			player.prev();
			break;
		case 'next':
			player.next();
			break;
		case 'seek':
			if (typeof arg === 'number' && Number.isFinite(arg)) {
				player.seek(Math.max(0, arg));
			}
			break;
		case 'play_media_id':
			if (typeof arg === 'string') {
				void handlePlayFromMediaId(arg);
			}
			break;
		case 'play_search':
			if (typeof arg === 'string') {
				void handlePlayFromSearch(arg);
			}
			break;
		case 'queue_index': {
			const idx = typeof arg === 'number' ? arg : Number.parseInt(String(arg ?? ''), 10);
			if (Number.isInteger(idx) && idx >= 0 && idx < player.queue.length) {
				player.jump(idx);
			}
			break;
		}
		case 'stop':
			if (player.playing) player.toggle();
			else if (!player.current && typeof window !== 'undefined') {
				window.__SEAOW_ANDROID__?.setPlaybackActive?.(false);
			}
			break;
	}
}

function syncWebMediaSession(state: {
	title: string;
	artist: string;
	album: string;
	cover: string | null;
	duration: number;
	position: number;
	playing: boolean;
}) {
	if (typeof navigator === 'undefined' || !('mediaSession' in navigator)) return;
	const ms = navigator.mediaSession;
	try {
		if (isAndroid && hasNativeAndroidMediaBridge()) {
			// On Android, SeaowMediaService owns the OS media notification/metadata/position.
			// Mirror ONLY playbackState so Chromium's WebView MediaSession never spawns a duplicate notification.
			ms.playbackState = state.title ? (state.playing ? 'playing' : 'paused') : 'none';
			return;
		}
		if (!state.title) {
			ms.metadata = null;
			ms.playbackState = 'none';
			return;
		}
		ms.metadata = new MediaMetadata({
			title: state.title,
			artist: state.artist,
			album: state.album,
			artwork: state.cover
				? [
						{ src: state.cover, sizes: '512x512', type: 'image/jpeg' },
						{ src: state.cover, sizes: '256x256', type: 'image/jpeg' }
					]
				: []
		});
		ms.playbackState = state.playing ? 'playing' : 'paused';
		if (typeof ms.setPositionState === 'function' && state.duration > 0) {
			const safeDuration = Math.max(0, state.duration);
			const safePosition = Math.min(safeDuration, Math.max(0, state.position));
			ms.setPositionState({
				duration: safeDuration,
				playbackRate: 1,
				position: safePosition
			});
		}
	} catch {
		// Ignore unsupported MediaSession edge cases on older WebViews
	}
}

function registerMediaActionHandlers() {
	lastActionAt.clear();
	if (typeof window !== 'undefined') {
		window.__SEAOW_MEDIA_ACTION__ = (action: string, arg?: number | string) => {
			dispatchMediaAction(action, arg);
		};
	}

	if (typeof navigator === 'undefined' || !('mediaSession' in navigator)) return;
	const ms = navigator.mediaSession;
	const safeSet = (action: MediaSessionAction, handler: MediaSessionActionHandler | null) => {
		try {
			ms.setActionHandler(action, handler);
		} catch {
			// Ignore unsupported action types
		}
	};

	safeSet('play', () => {
		dispatchMediaAction('play');
	});
	safeSet('pause', () => {
		dispatchMediaAction('pause');
	});
	safeSet('previoustrack', () => {
		dispatchMediaAction('previous');
	});
	safeSet('nexttrack', () => {
		dispatchMediaAction('next');
	});
	safeSet('seekto', (details) => {
		if (typeof details.seekTime === 'number' && Number.isFinite(details.seekTime)) {
			dispatchMediaAction('seek', details.seekTime);
		}
	});
	safeSet('seekbackward', (details) => {
		const offset = details.seekOffset || 10;
		player.seek(Math.max(0, player.elapsed - offset));
	});
	safeSet('seekforward', (details) => {
		const offset = details.seekOffset || 10;
		player.seek(Math.min(player.length || Infinity, player.elapsed + offset));
	});
	safeSet('stop', () => {
		dispatchMediaAction('stop');
	});
}

/**
 * Tells Windows, Linux (MPRIS), Android (Foreground SeaowMediaService) and Web MediaSession
 * what plays, with title, artist, cover and transport controls (lock screen, notification shade,
 * Bluetooth headsets, Android Auto, volume flyout).
 * Call once; returns a cleanup handle.
 */
export function startMediaSync(): () => void {
	registerMediaActionHandlers();
	if (!inTauri) return () => {};

	let disposed = false;
	let updateSeq = 0;
	let unlistenAndroid: (() => void) | undefined;
	let invokePromise: Promise<typeof import('@tauri-apps/api/core')['invoke']> | undefined;
	const getInvoke = () => (invokePromise ??= import('@tauri-apps/api/core').then((m) => m.invoke));

	if (!hasNativeAndroidMediaBridge()) {
		void import('#lib/shared/events.ts')
			.then(({ listen }) =>
				listen('seaow://android-media', (event) => {
					if (event.payload === undefined) return;
					try {
						window.__SEAOW_ANDROID__?.updateMedia?.(JSON.stringify(event.payload));
					} catch {
						// Ignore bridge errors
					}
				})
			)
			.then((stop) => {
				if (disposed) stop();
				else unlistenAndroid = stop;
			})
			.catch(() => undefined);
	}

	// A queue restored at launch was never played: OS media panels hear about it once something plays.
	let played = false;
	let catalogSyncTimer: ReturnType<typeof setTimeout> | undefined;
	let lastCatalogJson = '';
	const stopEffect = $effect.root(() => {
		$effect(() => {
			// When acting as a Seaow Connect remote controller, do not claim local OS media focus or foreground playback service.
			const isRemote = player.isRemote;
			const track = isRemote ? undefined : player.current;
			const playing = isRemote ? false : player.playing;
			const buffering = isRemote ? false : Boolean(player.loading || player.buffering);
			void player.epoch;
			if (playing || buffering) played = true;
			// The clock ticking every second must not trigger an update, but duration changes from mpv/WebAudio should.
			const rawPosition = untrack(() => player.elapsed);
			const rawLength = player.length || track?.duration || 0;
			const duration = Number.isFinite(rawLength) && rawLength > 0 ? rawLength : 0;
			const safePos = Number.isFinite(rawPosition) && rawPosition > 0 ? rawPosition : 0;
			const position = duration > 0 ? Math.min(safePos, duration) : safePos;
			const rawCover = track ? (offline.getTrack(track.id)?.cover ?? track.cover) : undefined;
			const state =
				track && (playing || buffering || played)
					? {
							title: track.title ?? '',
							artist: track.artist ?? '',
							album: track.album ?? '',
							cover: coverSrc(rawCover, 544) ?? null,
							duration,
							position,
							playing,
							buffering
						}
					: { title: '', artist: '', album: '', cover: null, duration: 0, position: 0, playing: false, buffering: false };
			if (isAndroid && hasNativeAndroidMediaBridge()) {
				try {
					window.__SEAOW_ANDROID__!.updateMedia!(JSON.stringify(state));
				} catch {
					// Ignore bridge errors
				}
				syncWebMediaSession(state);
			} else {
				syncWebMediaSession(state);
				const seq = ++updateSeq;
				void getInvoke()
					.then((invoke) => {
						if (disposed || seq !== updateSeq) return;
						return invoke('media_update', { state });
					})
					.catch(() => undefined);
			}
		});

		// Sync compact Android Auto / MediaBrowserService browse tree when playlists, liked songs, history, offline library, or queue change.
		if (isAndroid && typeof window !== 'undefined' && typeof window.__SEAOW_ANDROID__?.updateMediaCatalog === 'function') {
			let catalogDeps = $state.raw<Awaited<ReturnType<typeof loadAndroidCatalogDeps>> | null>(null);
			let autoLikedTracks = $state.raw<Track[]>([]);
			let autoRecentTracks = $state.raw<Track[]>([]);
			let fetchedEpoch = -1;

			void loadAndroidCatalogDeps()
				.then((deps) => {
					if (!disposed) catalogDeps = deps;
				})
				.catch(() => {});

			$effect(() => {
				if (!catalogDeps) return;
				const { api, auth } = catalogDeps;
				const epoch = auth.epoch;
				if (!auth.signedIn) {
					fetchedEpoch = epoch;
					autoLikedTracks = [];
					autoRecentTracks = [];
					cachedAutoLiked = [];
					cachedAutoRecent = [];
					return;
				}
				if (fetchedEpoch === epoch) return;
				fetchedEpoch = epoch;
				void Promise.allSettled([api.page('playlist', 'LM'), api.history()]).then(([likedRes, histRes]) => {
					if (disposed || auth.epoch !== epoch) return;
					if (likedRes.status === 'fulfilled') {
						const list = likedRes.value.tracks.slice(0, 50);
						autoLikedTracks = list;
						cachedAutoLiked = list;
					}
					if (histRes.status === 'fulfilled') {
						const histTracks = histRes.value.flatMap((s) => s.tracks ?? []).slice(0, 30);
						autoRecentTracks = histTracks;
						cachedAutoRecent = histTracks;
					}
				});
			});

			$effect(() => {
				if (!catalogDeps) return;
				const { library } = catalogDeps;
				// Subscribe to reactive sources cleanly, then debounce serialization off critical interaction frames.
				const plList = library.playlists;
				const offTracks = offline.tracks;
				const qTracks = player.queue;
				const likedAuto = autoLikedTracks;
				const recentAuto = autoRecentTracks;
				if (catalogSyncTimer !== undefined && typeof clearTimeout === 'function') {
					clearTimeout(catalogSyncTimer);
				}
				const schedule = typeof setTimeout === 'function' ? setTimeout : (fn: () => void, _ms?: number) => { fn(); return undefined; };
				catalogSyncTimer = schedule(() => {
					if (disposed) return;
					const playlists = plList.slice(0, 40).map((pl) => ({
						mediaId: `playlist:${pl.id.replace(/^VL/, '')}`,
						title: pl.title,
						subtitle: pl.subtitle || pl.artist || '',
						cover: coverSrc(pl.cover, 256) ?? null,
						browsable: false
					}));
					const downloads = offTracks.slice(0, 60).map(({ track: tr }) => ({
						mediaId: `offline:${tr.id}`,
						title: tr.title,
						subtitle: tr.artist,
						cover: coverSrc(tr.cover, 256) ?? null,
						browsable: false
					}));
					const queue = qTracks.slice(0, 40).map((tr, i) => ({
						mediaId: `queue:${i}`,
						title: tr.title,
						subtitle: tr.artist,
						cover: coverSrc(tr.cover, 256) ?? null,
						browsable: false
					}));
					const likedPl = plList.find((p) => p.id === 'LM' || p.id === 'VLLM' || p.id === 'liked');
					const likedSource = likedAuto.length > 0 ? likedAuto : (likedPl?.tracks ?? []);
					const liked = likedSource.slice(0, 50).map((tr) => ({
						mediaId: `track:${tr.id}`,
						title: tr.title,
						subtitle: tr.artist,
						cover: coverSrc(tr.cover, 256) ?? null,
						browsable: false
					}));
					const recent = (recentAuto.length > 0 ? recentAuto : qTracks).slice(0, 25).map((tr) => ({
						mediaId: `track:${tr.id}`,
						title: tr.title,
						subtitle: tr.artist,
						cover: coverSrc(tr.cover, 256) ?? null,
						browsable: false
					}));
					try {
						const serialized = JSON.stringify({ liked, playlists, downloads, recent, queue });
						if (serialized !== lastCatalogJson) {
							lastCatalogJson = serialized;
							window.__SEAOW_ANDROID__!.updateMediaCatalog!(serialized);
						}
					} catch {}
				}, 450);
			});
		}
	});

	return () => {
		disposed = true;
		if (catalogSyncTimer !== undefined && typeof clearTimeout === 'function') {
			clearTimeout(catalogSyncTimer);
		}
		stopEffect();
		unlistenAndroid?.();
	};
}
