/**
 * Reactive Seaow Music player store facade.
 * Manages local playback state (libmpv on Desktop, lazy WebAudio on Android), priority queue,
 * crossfade handoff, Android document-reload resume, Listen Together sync, and Seaow Connect
 * remote-control mirroring while delegating pure helpers to `playerQueue.ts`, `playerShuffle.ts`,
 * `playerRemote.ts`, and `playerEvents.ts`.
 */

import { audio } from '#lib/shared/audio.svelte.ts';
import { auth } from '#lib/shared/auth.svelte.ts';
import { demoQueue, type Track } from '#lib/shared/mock.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import { preloadTrackArtwork } from '#lib/shared/catalog.ts';
import { inMini, inTauri, inVideo, isAndroid } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import { initWebAudioEngine, webAudioHasTrack } from '#lib/mobile/webAudioEngine.ts';
import {
	bindPlayerEvents, classifyPlaybackRefusal, persistAndSendVideoQuality, queryTrackHasClip,
	resolveEngineErrorAction, sendVideoWindowCommand, shouldAcceptEndedEvent
} from './playerEvents.ts';
import { applyClearUpcoming, applyJump, applyMove, applyRemove, applyShuffleMode, computeFollowingTracks, persistPlayerState, readRestoredPlayerState, readSavedPlayerPrefs } from './playerQueue.ts';
import {
	buildLocalPlayerSnapshot, dispatchRemoteJump, dispatchRemotePlay, dispatchRemotePlayShuffled,
	dispatchRemoteRepeat, dispatchRemoteResume, dispatchRemoteSeek, dispatchRemoteShuffle,
	dispatchRemoteToggle, estimateRemoteElapsed, insertEnqueue, insertPlayNext,
	invokePlayerEngine as engine, isMatchingReloadResume, parseSnapshotRestore,
	pickShuffledStartIndex, resolveCrossfadeTarget, shouldBumpRemoteEpoch, StreamPrefetchThrottler
} from './playerRemote.ts';
import { randomInt, shuffle, shuffled, shuffleFrom, smartShuffle, smartShuffleFrom } from './playerShuffle.ts';
import { compactTrackForConnect, compactTracksWindow, type ConnectRemoteBridge, type ConnectRemoteSession, type EngineSnapshot, type ReloadResumeState, type RepeatMode, type ShuffleMode, type VideoQuality } from './playerTypes.ts';

export { compactTrackForConnect, compactTracksWindow, shuffle, shuffled, smartShuffle, type ConnectRemoteBridge, type ConnectRemoteSession, type EngineSnapshot, type RepeatMode, type ShuffleMode };

const initialPrefs = readSavedPlayerPrefs(isAndroid);

class Player {
	private localQueue = $state.raw<Track[]>(inTauri ? [] : demoQueue);
	private localIndex = $state(0);
	private localPlaying = $state(false);
	private localElapsed = $state(0);
	private localDuration = $state(0);
	private localLoading = $state(false);
	private localBuffering = $state(false);
	epoch = $state(0);
	volume = $state(initialPrefs.volume);
	muted = $state(initialPrefs.muted);
	private localShuffle = $state(initialPrefs.shuffle);
	private localShuffleMode = $state<ShuffleMode>(initialPrefs.shuffleMode);
	private localRepeat = $state<RepeatMode>(initialPrefs.repeat);
	private localPriorityCount = $state(0);

	remoteSession = $state.raw<ConnectRemoteSession | null>(null);
	private remoteTickNow = $state(Date.now());
	private remoteTickTimer: ReturnType<typeof setInterval> | null = null;
	private remoteBridge: ConnectRemoteBridge | null = null;

	sync: ((kind: 'queue' | 'transport' | 'seek') => void) | null = null;
	video = $state(false);
	videoShown = $state(false);
	videoUrl = $state<string | null>(null);
	videoFloating = $state(false);
	videoFullscreen = $state(false);
	videoQuality = $state<VideoQuality>(initialPrefs.videoQuality);
	hasClip = $state(false);

	get isRemote(): boolean { return this.remoteSession !== null; }
	get queue(): Track[] { return this.remoteSession ? this.remoteSession.queue : this.localQueue; }
	set queue(tracks: Track[]) { this.localQueue = tracks; }
	get index(): number { return this.remoteSession ? this.remoteSession.index : this.localIndex; }
	set index(value: number) { this.localIndex = value; }
	get playing(): boolean { return this.remoteSession ? this.remoteSession.playing : this.localPlaying; }
	set playing(value: boolean) { this.localPlaying = value; }
	get paused(): boolean { return !this.playing; }
	get elapsed(): number { return this.remoteSession ? estimateRemoteElapsed(this.remoteSession, this.remoteTickNow) : this.localElapsed; }
	set elapsed(value: number) { this.localElapsed = value; }
	get duration(): number { return this.remoteSession ? this.remoteSession.duration : this.localDuration; }
	set duration(value: number) { this.localDuration = value; }
	get loading(): boolean { return this.remoteSession ? false : this.localLoading; }
	set loading(value: boolean) { this.localLoading = value; }
	get buffering(): boolean { return this.remoteSession ? false : this.localBuffering; }
	set buffering(value: boolean) { this.localBuffering = value; }
	get shuffle(): boolean { return this.remoteSession ? this.remoteSession.shuffleMode !== 'off' : this.localShuffle; }
	set shuffle(on: boolean) {
		const nextMode: ShuffleMode = on ? (this.shuffleMode === 'smart' ? 'smart' : 'shuffle') : 'off';
		if (this.remoteSession && this.remoteBridge) {
			this.remoteSession = dispatchRemoteShuffle(this.remoteSession, this.remoteBridge, nextMode);
			return;
		}
		this.localShuffle = on;
		this.localShuffleMode = nextMode;
	}
	get shuffleMode(): ShuffleMode { return this.remoteSession ? this.remoteSession.shuffleMode : this.localShuffleMode; }
	set shuffleMode(mode: ShuffleMode) { this.localShuffleMode = mode; this.localShuffle = mode !== 'off'; }
	get repeat(): RepeatMode { return this.remoteSession ? this.remoteSession.repeat : this.localRepeat; }
	set repeat(mode: RepeatMode) { this.localRepeat = mode; }
	get priorityCount(): number { return this.remoteSession ? this.remoteSession.priorityCount : this.localPriorityCount; }
	set priorityCount(value: number) { this.localPriorityCount = value; }

	get localCurrent(): Track | undefined { return this.localQueue[this.localIndex]; }
	get localIsPlaying(): boolean { return this.localPlaying; }
	get localPosition(): number { return this.localElapsed; }
	get localLength(): number { return this.localDuration || this.localCurrent?.duration || 0; }

	localSnapshot() {
		return buildLocalPlayerSnapshot({
			queue: this.localQueue, index: this.localIndex, current: this.localCurrent,
			playing: this.localPlaying, elapsed: this.localElapsed, length: this.localLength,
			shuffleMode: this.localShuffleMode, repeat: this.localRepeat, priorityCount: this.localPriorityCount
		});
	}

	current = $derived<Track | undefined>(this.queue[this.index]);
	upNext = $derived(this.queue.slice(this.index + 1));
	length = $derived(this.duration || this.current?.duration || 0);

	private timer: ReturnType<typeof setInterval> | undefined;
	private saveTimer: ReturnType<typeof setTimeout> | undefined;
	private readonly prefetcher = new StreamPrefetchThrottler();
	get warmed() { return this.prefetcher.warmed; }
	private idle = true;
	private crossing = false;
	private remote = false;
	private pendingSeek: number | null = null;
	private pendingPause = false;
	private original: Track[] = [];
	queueVersion = 0;
	private loadVersion = 0;
	private reloadResume: ReloadResumeState | null = null;
	private midTrackRetryUsed = false;
	private currentPlayed = false;

	constructor() {
		if (!inTauri || inMini || inVideo) return;
		initWebAudioEngine();
		this.restore();
		void this.listen();
		$effect.root(() => {
			$effect(() => {
				void engine('player_volume', { volume: isAndroid ? 100 : this.volume, muted: isAndroid ? false : this.muted }).catch(() => undefined);
			});
			$effect(() => {
				const _ = { q: this.localQueue, i: this.localIndex, p: this.localPriorityCount, s: this.localShuffle, sm: this.localShuffleMode, r: this.localRepeat, v: this.volume, m: this.muted };
				this.scheduleSave();
			});
			$effect(() => { this.preloadArtwork(); });
		});
		if (typeof window !== 'undefined') {
			window.addEventListener('beforeunload', () => { void this.flushSave().catch(() => undefined); });
		}
	}

	scheduleSave(delay = 400) {
		clearTimeout(this.saveTimer);
		this.saveTimer = setTimeout(() => { this.saveTimer = undefined; void this.save().catch(() => undefined); }, delay);
	}

	flushSave(): Promise<void> {
		clearTimeout(this.saveTimer);
		this.saveTimer = undefined;
		const pending = this.save();
		void pending.catch(() => undefined);
		return pending;
	}

	private setRemoteTicking(active: boolean) {
		if (active) {
			if (this.remoteTickTimer === null && typeof setInterval === 'function') {
				this.remoteTickTimer = setInterval(() => { this.remoteTickNow = Date.now(); }, 250);
			}
		} else if (this.remoteTickTimer !== null) {
			clearInterval(this.remoteTickTimer);
			this.remoteTickTimer = null;
		}
	}

	setConnectSession(session: ConnectRemoteSession | null, bridge: ConnectRemoteBridge | null) {
		const prev = this.remoteSession;
		if (session) {
			if (this.localPlaying) this.pauseLocalOnly();
			const prevPos = prev ? this.elapsed : 0;
			this.remoteSession = session; this.remoteBridge = bridge; this.remoteTickNow = Date.now();
			this.setRemoteTicking(session.playing);
			if (shouldBumpRemoteEpoch(prev, session, prevPos)) this.epoch += 1;
		} else {
			this.setRemoteTicking(false);
			this.remoteSession = null; this.remoteBridge = null;
			if (prev !== null) this.epoch += 1;
		}
	}

	private withRemote(fn: () => void) {
		this.remote = true;
		try { fn(); } finally { this.remote = false; }
	}

	pauseLocalOnly() {
		if (!this.localPlaying && this.idle) return;
		this.withRemote(() => this.setPlaying(false));
	}

	private persistenceState() {
		return {
			queue: this.localQueue, original: this.original, index: this.localIndex, priorityCount: this.localPriorityCount,
			shuffle: this.localShuffle, shuffleMode: this.localShuffleMode, repeat: this.localRepeat, volume: this.volume, muted: this.muted
		};
	}

	private save(): Promise<void> { return persistPlayerState(this.persistenceState()); }

	private restore() {
		const restored = readRestoredPlayerState(isAndroid, this.persistenceState());
		this.localQueue = restored.queue; this.original = restored.original; this.localIndex = restored.index;
		this.localPriorityCount = restored.priorityCount; this.localShuffle = restored.shuffle;
		this.localShuffleMode = restored.shuffleMode; this.localRepeat = restored.repeat;
		this.volume = restored.volume; this.muted = restored.muted;
		if (!this.localCurrent) return;
		const [restoredId, restoredQueue, restoredLoad, restoredAccount] = [this.localCurrent.id, this.queueVersion, this.loadVersion, auth.epoch];
		void this.checkClip(restoredId);
		engine('player_snapshot').then((snap) => {
			const s = snap as EngineSnapshot;
			if (!s.active || s.id !== this.localCurrent?.id) return;
			if (this.localCurrent.id !== restoredId || this.queueVersion !== restoredQueue || this.loadVersion !== restoredLoad || auth.epoch !== restoredAccount) return;
			const parsed = parseSnapshotRestore(s, restoredId, isAndroid, webAudioHasTrack(restoredId), {
				queueVersion: restoredQueue, loadVersion: restoredLoad, accountEpoch: restoredAccount
			});
			this.idle = parsed.idle; this.localPlaying = parsed.playing; this.localElapsed = parsed.elapsed;
			this.localDuration = parsed.duration; this.reloadResume = parsed.reloadResume;
			if (parsed.videoQuality) this.videoQuality = parsed.videoQuality;
			if (parsed.videoShown && parsed.videoUrl) { this.video = true; this.videoShown = true; this.videoUrl = parsed.videoUrl; this.hasClip = true; }
			this.epoch += 1;
		}).catch(() => undefined);
	}

	private commitRemote(res: { session: ConnectRemoteSession; now: number }, bumpEpoch = true, ticking?: boolean) {
		this.remoteSession = res.session;
		this.remoteTickNow = res.now;
		if (ticking !== undefined) this.setRemoteTicking(ticking);
		if (bumpEpoch) this.epoch += 1;
	}

	private prefetchFollowing() {
		if (!isAndroid || !this.localLoading) this.prefetch(this.followingTracks(isAndroid ? 2 : 4));
	}

	private applyInsert(tracks: Track[], mode: 'play_next' | 'enqueue') {
		if (tracks.length === 0) return;
		if (this.remoteSession && this.remoteBridge) { this.remoteBridge.send(mode, { tracks: tracks.slice(0, 10).map(compactTrackForConnect) }); return; }
		if (this.localQueue.length === 0) return this.play(tracks);
		this.queueVersion += 1;
		const next = (mode === 'play_next' ? insertPlayNext : insertEnqueue)(this.localQueue, this.original, this.localIndex, this.localPriorityCount, tracks);
		this.localQueue = next.queue; this.original = next.original; this.localPriorityCount = next.priorityCount;
		this.announce('queue');
		this.prefetchFollowing();
	}

	play(tracks: Track[], from = 0) {
		if (tracks.length === 0) return;
		from = Number.isInteger(from) ? Math.max(0, Math.min(from, tracks.length - 1)) : 0;
		if (this.remoteSession && this.remoteBridge) {
			this.commitRemote(dispatchRemotePlay(this.remoteSession, this.remoteBridge, tracks, from));
			return;
		}
		this.queueVersion += 1; this.localPriorityCount = 0; this.original = [...tracks];
		if (this.localShuffle) {
			this.localQueue = this.localShuffleMode === 'smart' ? smartShuffleFrom(tracks, from) : shuffleFrom(tracks, from);
			this.localIndex = 0;
		} else {
			this.localQueue = [...tracks]; this.localIndex = from;
		}
		this.begin(); this.announce('queue');
		if (!isAndroid) this.prefetch(this.followingTracks(4));
	}

	setOriginalQueue(tracks: Track[]) { this.original = [...tracks]; }

	setQueue(tracks: Track[], index = 0) {
		if (tracks.length === 0) return this.clear();
		this.queueVersion += 1; this.localQueue = [...tracks];
		this.localIndex = Number.isInteger(index) ? Math.max(0, Math.min(index, tracks.length - 1)) : 0;
		this.localPriorityCount = Math.min(this.localPriorityCount, Math.max(0, this.localQueue.length - 1 - this.localIndex));
		this.announce('queue');
	}

	playNext(tracks: Track[]) { this.applyInsert(tracks, 'play_next'); }
	enqueue(tracks: Track[]) { this.applyInsert(tracks, 'enqueue'); }

	jump(i: number) {
		if (this.remoteSession && this.remoteBridge) {
			const res = dispatchRemoteJump(this.remoteSession, this.remoteBridge, i);
			if (res) this.commitRemote(res);
			return;
		}
		if (!Number.isInteger(i) || i < 0 || i >= this.localQueue.length) return;
		if (i === this.localIndex) { if (!this.localPlaying) this.toggle(); return; }
		const next = applyJump(this.localQueue, this.localIndex, this.localPriorityCount, i);
		this.localQueue = next.queue; this.localIndex = next.index; this.localPriorityCount = next.priorityCount;
		this.begin(); this.announce('queue');
	}

	move(from: number, to: number, announce = true) {
		if (this.remoteSession) return;
		const last = this.localQueue.length - 1;
		if (!Number.isInteger(from) || !Number.isInteger(to) || from === to || from < 0 || to < 0 || from > last || to > last) return;
		this.queueVersion += 1;
		const next = applyMove(this.localQueue, this.localIndex, this.localPriorityCount, from, to);
		this.localQueue = next.queue; this.localIndex = next.index; this.localPriorityCount = next.priorityCount;
		if (!this.localShuffle && this.localPriorityCount === 0) this.original = [...next.queue];
		if (announce) this.announce('queue');
	}

	announceQueue() { this.announce('queue'); }

	remove(i: number) {
		if (this.remoteSession && this.remoteBridge) {
			if (!Number.isInteger(i) || i < 0 || i >= this.remoteSession.queue.length) return;
			this.remoteBridge.send('queue_remove', { index: i, trackId: this.remoteSession.queue[i]?.id ?? null });
			return;
		}
		if (!Number.isInteger(i) || i < 0 || i >= this.localQueue.length) return;
		this.queueVersion += 1;
		const next = applyRemove(this.localQueue, this.original, this.localIndex, this.localPriorityCount, i);
		if (next.cleared) { this.clear(); return; }
		this.localQueue = next.queue; this.original = next.original; this.localIndex = next.index; this.localPriorityCount = next.priorityCount;
		if (next.reload) this.begin();
		this.announce('queue');
	}

	clearUpcoming() {
		if (this.remoteSession && this.remoteBridge) {
			const rs = this.remoteSession;
			this.remoteSession = { ...rs, queue: rs.queue.slice(0, rs.index + 1), priorityCount: 0 };
			this.remoteBridge.send('queue_clear', {});
			return;
		}
		if (this.localQueue.length <= this.localIndex + 1) return;
		this.queueVersion += 1;
		this.localPriorityCount = 0;
		const next = applyClearUpcoming(this.localQueue, this.original, this.localIndex);
		this.localQueue = next.queue; this.original = next.original;
		this.announce('queue');
	}

	clear() {
		this.queueVersion += 1;
		this.localQueue = []; this.localIndex = 0; this.localPriorityCount = 0; this.original = [];
		this.finish();
		this.announce('queue');
	}

	toggle() {
		if (this.remoteSession && this.remoteBridge) {
			const res = dispatchRemoteToggle(this.remoteSession, this.remoteBridge, this.elapsed);
			this.commitRemote(res, false, res.nextPlaying);
			return;
		}
		this.setPlaying(!this.localPlaying); this.announce('transport');
	}

	resumePlayback() {
		if (this.remoteSession && this.remoteBridge) {
			this.commitRemote(dispatchRemoteResume(this.remoteSession, this.remoteBridge, this.elapsed), false, true);
			return;
		}
		if (!this.localCurrent) return;
		if (this.idle) { this.setPlaying(true); this.announce('transport'); return; }
		if (this.localLoading && this.localPlaying) return;
		const wasPlaying = this.localPlaying;
		this.setPlaying(true);
		if (!wasPlaying) this.announce('transport');
	}

	next(auto = false) {
		if (this.remoteSession && this.remoteBridge) { if (!auto) this.remoteBridge.send('next', {}); return; }
		if (this.localQueue.length === 0) return this.finish();
		if (auto && this.localRepeat === 'one') return this.begin();
		if (this.localIndex < this.localQueue.length - 1) {
			this.localIndex += 1;
			if (this.localPriorityCount > 0) this.localPriorityCount -= 1;
			this.begin();
			if (!auto) this.announce('queue');
		} else if (this.localRepeat === 'all') {
			this.localIndex = 0; this.localPriorityCount = 0;
			this.begin();
			if (!auto) this.announce('queue');
		} else {
			this.finish();
		}
	}

	prev() {
		if (this.remoteSession && this.remoteBridge) { this.remoteBridge.send('prev', {}); return; }
		if (!this.localCurrent) return;
		if (this.localElapsed > 3 || this.localIndex === 0) this.seek(0);
		else {
			const next = applyJump(this.localQueue, this.localIndex, this.localPriorityCount, this.localIndex - 1);
			this.localQueue = next.queue; this.localIndex = next.index; this.localPriorityCount = next.priorityCount;
			this.begin();
			this.announce('queue');
		}
	}

	seek(seconds: number) {
		if (!Number.isFinite(seconds)) return;
		seconds = Math.max(0, this.length > 0 ? Math.min(seconds, this.length) : seconds);
		if (this.remoteSession && this.remoteBridge) {
			this.commitRemote(dispatchRemoteSeek(this.remoteSession, this.remoteBridge, seconds));
			return;
		}
		if (isAndroid && this.idle && isMatchingReloadResume(this.reloadResume, this.localCurrent?.id, this.queueVersion, this.loadVersion, auth.epoch)) {
			this.reloadResume.position = seconds; this.localElapsed = seconds; this.epoch += 1; this.announce('seek');
			return;
		}
		if (inTauri && this.idle) return seconds === 0 ? this.begin() : undefined;
		this.crossing = false; this.localElapsed = seconds; this.epoch += 1;
		if (inTauri) void engine('player_seek', { seconds }).catch(() => undefined);
		this.announce('seek');
	}

	playShuffled(tracks: Track[], from?: number) {
		if (tracks.length === 0) return;
		if (this.remoteSession && this.remoteBridge) {
			this.commitRemote(dispatchRemotePlayShuffled(this.remoteSession, this.remoteBridge, tracks, from));
			return;
		}
		if (this.localShuffleMode === 'off') this.localShuffleMode = 'shuffle';
		this.localShuffle = true;
		this.play(tracks, pickShuffledStartIndex(tracks, from, this.localCurrent?.id, randomInt));
	}

	cycleShuffle() { this.setShuffleMode(this.shuffleMode === 'off' ? 'shuffle' : this.shuffleMode === 'shuffle' ? 'smart' : 'off'); }
	toggleShuffle() { this.setShuffleMode(this.shuffle ? 'off' : 'shuffle'); }

	setShuffleMode(mode: ShuffleMode) {
		if (this.remoteSession && this.remoteBridge) {
			this.remoteSession = dispatchRemoteShuffle(this.remoteSession, this.remoteBridge, mode);
			return;
		}
		this.queueVersion += 1;
		const next = applyShuffleMode(
			{ queue: this.localQueue, original: this.original, index: this.localIndex, priorityCount: this.localPriorityCount, shuffle: this.localShuffle, shuffleMode: this.localShuffleMode },
			mode
		);
		this.localQueue = next.queue; this.original = next.original; this.localIndex = next.index;
		this.localPriorityCount = next.priorityCount; this.localShuffle = next.shuffle; this.localShuffleMode = next.shuffleMode;
		if (!this.localCurrent) return;
		this.announce('queue');
		this.prefetchFollowing();
	}

	warm() { if (inTauri && auth.allowed) void Promise.resolve(initWebAudioEngine()).catch(() => undefined).then(() => engine('player_warm').catch(() => undefined)); }
	prefetch(tracks: Track[]) { if (inTauri && auth.allowed) this.prefetcher.prefetch(tracks, `${auth.epoch}:${audio.quality}`); }

	setRepeatMode(mode: RepeatMode) {
		if (this.remoteSession && this.remoteBridge) {
			this.remoteSession = dispatchRemoteRepeat(this.remoteSession, this.remoteBridge, mode);
			return;
		}
		this.localRepeat = mode;
	}

	cycleRepeat() { this.setRepeatMode(this.repeat === 'off' ? 'all' : this.repeat === 'all' ? 'one' : 'off'); }
	followingTracks(count = 2): Track[] { return computeFollowingTracks(this.queue, this.index, this.repeat, count); }

	preloadArtwork() {
		const next = [...(this.current ? [this.current] : []), ...this.followingTracks(4)];
		if (next.length > 0) preloadTrackArtwork(next);
	}

	private maybeCrossfade(position: number, duration: number) {
		const target = resolveCrossfadeTarget({
			enabled: audio.crossfade, rawSeconds: Number(audio.crossfadeSeconds), crossing: this.crossing,
			idle: this.idle, playing: this.localPlaying, loading: this.localLoading, video: this.video,
			videoShown: this.videoShown, position, duration, queue: this.localQueue, index: this.localIndex, repeat: this.localRepeat
		});
		if (!target) return;
		this.crossing = true;
		const version = ++this.loadVersion;
		const prevIdx = this.localIndex;
		this.localIndex = target.nextIndex;
		if (target.nextIndex === prevIdx + 1 && this.localPriorityCount > 0) this.localPriorityCount -= 1;
		else if (target.nextIndex === 0) this.localPriorityCount = 0;
		this.localElapsed = 0; this.localDuration = 0; this.epoch += 1;
		this.localLoading = true; this.localBuffering = false; this.midTrackRetryUsed = false; this.currentPlayed = false; this.hasClip = false;
		void this.checkClip(target.nextTrack.id);
		engine('player_crossfade', { id: target.nextTrack.id, title: target.nextTrack.title, seconds: target.seconds }).catch(() => {
			if (version === this.loadVersion) { this.crossing = false; this.begin(); }
		});
	}

	private announce(kind: 'queue' | 'transport' | 'seek') { if (!this.remote) this.sync?.(kind); }

	applyRemoteQueue(tracks: Track[], index: number, playing: boolean, position: number) {
		if (!tracks[index]) return;
		if (this.remoteSession) this.setConnectSession(null, null);
		this.queueVersion += 1;
		this.withRemote(() => {
			const same = this.localCurrent?.id === tracks[index].id && !this.idle;
			this.localQueue = [...tracks]; this.original = [...tracks]; this.localIndex = index; this.localPriorityCount = 0;
			if (same) {
				if (Math.abs(this.localElapsed - position) > 2) this.seek(position);
				this.setPlaying(playing);
			} else {
				this.pendingSeek = position > 2 ? position : null; this.pendingPause = !playing; this.begin();
			}
		});
	}

	applyRemoteTransport(playing: boolean, position: number) {
		this.withRemote(() => {
			this.setPlaying(playing);
			if (Math.abs(this.localElapsed - position) > 1.5) this.seek(position);
		});
	}

	applyRemoteSeek(position: number) { this.withRemote(() => this.seek(position)); }

	private begin(start?: number, resumeClip = false, isRetry = false) {
		this.reloadResume = null;
		if (!isRetry) this.midTrackRetryUsed = false;
		this.currentPlayed = false;
		const resumeAt = isAndroid && typeof start === 'number' && Number.isFinite(start) ? Math.max(0, start) : undefined;
		const version = ++this.loadVersion;
		if (!this.remote) { this.pendingSeek = null; this.pendingPause = false; }
		this.crossing = false;
		this.localElapsed = resumeAt ?? 0;
		if (resumeAt === undefined) this.localDuration = 0;
		this.epoch += 1;
		const track = this.localCurrent;
		if (!track) return this.finish();
		this.localPlaying = true;
		if (!inTauri) {
			if (this.pendingSeek !== null) this.localElapsed = this.pendingSeek;
			this.pendingSeek = null;
			if (this.pendingPause) this.localPlaying = false;
			this.pendingPause = false;
			return this.runClock(this.localPlaying);
		}
		this.idle = false; this.localLoading = true; this.localBuffering = false; this.hasClip = false;
		void this.checkClip(track.id);
		let loaded = engine('player_load', { id: track.id, title: track.title, ...(resumeAt === undefined ? {} : { start: resumeAt }) });
		if (isAndroid && resumeClip) {
			const account = auth.epoch; const queue = this.queueVersion;
			loaded = loaded.then(() => {
				if (version === this.loadVersion && account === auth.epoch && queue === this.queueVersion) return engine('player_pause', { paused: false });
			});
		}
		void loaded.catch((e: unknown) => { if (version === this.loadVersion) this.refused(e); });
	}

	setVideo(on: boolean) {
		if (this.video === on && this.videoShown === on) return;
		this.video = on;
		if (!inTauri) { this.videoShown = on; if (!on) this.videoFloating = this.videoFullscreen = false; return; }
		if (this.idle && !on) {
			this.videoShown = false; this.videoUrl = null; this.videoFloating = this.videoFullscreen = false;
			if (this.reloadResume) this.reloadResume.video = false;
		}
		engine('player_video_mode', { on }).then(() => this.resume()).catch(() => undefined);
	}

	private resume() {
		const track = this.localCurrent;
		if (!track || this.idle) return;
		const version = ++this.loadVersion;
		this.crossing = false; this.localLoading = true; this.localBuffering = false;
		engine('player_load', { id: track.id, title: track.title, start: this.localElapsed }).catch((e: unknown) => {
			if (version === this.loadVersion) this.refused(e);
		});
	}

	floatVideo(on: boolean) {
		if (!inTauri) { this.videoFloating = on; return; }
		sendVideoWindowCommand('video_float', on);
	}

	fullscreenVideo(on: boolean) {
		if (!inTauri) { this.videoFullscreen = on; return; }
		if (isAndroid) this.videoFullscreen = on;
		sendVideoWindowCommand('video_fullscreen', on);
	}

	async checkClip(id: string) {
		const has = await queryTrackHasClip(id);
		if (!id || !inTauri || this.current?.id === id) this.hasClip = has;
	}

	togglePlay() { this.toggle(); }

	setVideoQuality(quality: VideoQuality) {
		this.videoQuality = quality;
		persistAndSendVideoQuality(quality);
	}

	private resetTransportToIdle() {
		this.loadVersion += 1; this.reloadResume = null; this.midTrackRetryUsed = false;
		this.currentPlayed = false; this.crossing = false; this.idle = true;
		this.localLoading = false; this.localBuffering = false; this.localPlaying = false;
	}

	private stopAndReset() {
		this.resetTransportToIdle();
		if (inTauri) void engine('player_stop').catch(() => undefined);
	}

	private finish() {
		this.stopAndReset();
		this.pendingSeek = null; this.pendingPause = false; this.localDuration = 0; this.hasClip = false; this.localElapsed = 0; this.epoch += 1;
		this.runClock(false);
	}

	retry() { if (this.localCurrent) this.begin(); }

	private refused(e: unknown) {
		const gate = classifyPlaybackRefusal(e);
		if (gate) { this.stopAndReset(); auth.gate = gate; }
		else this.fail();
	}

	private fail() { this.stopAndReset(); toast.show(t('toast.playbackFailed'), 4200); }

	private setPlaying(on: boolean) {
		if (on && !this.localCurrent) return;
		if (!inTauri) { this.localPlaying = on; return this.runClock(on); }
		if (on && this.reloadResume) {
			const resume = this.reloadResume;
			this.reloadResume = null;
			if (isAndroid && isMatchingReloadResume(resume, this.localCurrent?.id, this.queueVersion, this.loadVersion, auth.epoch)) {
				if (!webAudioHasTrack(resume.id)) return this.begin(resume.position, resume.video);
				this.idle = false;
			}
		}
		if (on && this.idle) return this.localCurrent ? this.begin() : undefined;
		this.localPlaying = on;
		const version = this.loadVersion;
		void engine('player_pause', { paused: !on }).catch(() => {
			if (on && version === this.loadVersion && !this.idle) this.localPlaying = false;
		});
	}

	private runClock(on: boolean) {
		clearInterval(this.timer);
		if (on && !inTauri) this.timer = setInterval(() => this.tick(), 1000);
	}

	private tick() {
		this.localElapsed += 1;
		if (this.localCurrent && this.localElapsed >= this.localCurrent.duration) this.next(true);
	}

	private catchUp() {
		if (this.pendingSeek === null && !this.pendingPause) return;
		const [seconds, pause] = [this.pendingSeek, this.pendingPause];
		this.pendingSeek = null; this.pendingPause = false;
		this.withRemote(() => {
			if (seconds !== null) this.seek(seconds);
			if (pause) this.setPlaying(false);
		});
	}

	private async listen() {
		await bindPlayerEvents(this, {
			isCrossing: () => this.crossing,
			onEngineLoading: () => { if (!this.idle) this.localLoading = true; },
			onEngineLoaded: () => {
				this.localLoading = false; this.localBuffering = false; this.crossing = false; this.currentPlayed = true;
				this.prefetch(this.followingTracks(isAndroid ? 2 : 4)); this.preloadArtwork(); this.catchUp();
			},
			onEnginePosition: (position, duration, eventId) => {
				if (Number.isFinite(position)) {
					this.localElapsed = Math.max(0, position);
					if (position > 0 && (!eventId || eventId === this.localCurrent?.id)) this.currentPlayed = true;
				}
				if (Number.isFinite(duration) && duration > 0 && (this.localDuration === 0 || Math.abs(this.localDuration - duration) > 0.5)) this.localDuration = duration;
				this.maybeCrossfade(this.localElapsed, this.localDuration);
			},
			onEnginePaused: (paused) => { if (!this.idle) this.localPlaying = !paused; },
			onEngineBuffering: (buffering) => { if (!this.idle) this.localBuffering = buffering; },
			onEngineEnded: (eventId) => {
				if (shouldAcceptEndedEvent(this.crossing, this.idle, this.localLoading, eventId, this.localCurrent?.id, this.currentPlayed)) {
					this.localLoading = false; this.localBuffering = false; this.next(true);
				}
			},
			onEngineHalted: () => { this.resetTransportToIdle(); this.localElapsed = 0; this.epoch += 1; },
			onEngineError: () => {
				const action = resolveEngineErrorAction({
					wasCrossing: this.crossing, idle: this.idle, playing: this.localPlaying,
					hasCurrent: Boolean(this.localCurrent), midTrackRetryUsed: this.midTrackRetryUsed,
					localLength: this.localLength, localElapsed: this.localElapsed
				});
				this.crossing = false;
				if (action === 'advance') { this.localLoading = false; this.localBuffering = false; this.next(true); }
				else if (action === 'retry') { this.midTrackRetryUsed = true; this.begin(this.localElapsed > 0.5 ? this.localElapsed : undefined, this.video, true); }
				else this.fail();
			}
		});
	}
}

export const player = new Player();
