/**
 * Reactive Seaow Connect & Local Audio Output store.
 * Coordinates local Android/Desktop output routing (`SORTIE AUDIO`), QR/6-char device pairing,
 * authenticated WebSocket state sync (`connectSocket.ts`), and Spotify-Connect-style handoff.
 */

import { t } from '#lib/shared/i18n.svelte.ts';
import type { Track } from '#lib/shared/mock.ts';
import { compactTracksWindow, player } from '#lib/shared/player.svelte.ts';
import { isAndroid } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import {
	deleteGroupDevice,
	fetchGroupDevices,
	loadStoredConnectCreds,
	postPairClaim,
	postPairCreate,
	saveStoredConnectCreds
} from './connectHttp.ts';
import {
	applyConnectCommand,
	buildRemoteSession,
	detectPlatform,
	extractPairCode,
	formatPairCode,
	generateLocalDeviceId,
	hashHue,
	isGenericDeviceName,
	parseIncomingTracks,
	sanitizeDeviceName,
	SEAOW_API_ORIGIN,
	type AudioOutputDevice,
	type ConnectCommand,
	type LinkedDevice,
	type LinkedDevicePlayback,
	type LinkedDeviceTrack
} from './connectProtocol.ts';
import { ConnectSocketClient } from './connectSocket.ts';

export {
	extractPairCode,
	SEAOW_API_ORIGIN,
	type AudioOutputDevice,
	type ConnectCommand,
	type LinkedDevice,
	type LinkedDevicePlayback,
	type LinkedDeviceTrack
};

const PAIR_REFRESH_MARGIN_MS = 15_000;
const AUTO_CREATE_ERROR_COOLDOWN_MS = 8_000;

function detectDeviceName(): string {
	if (isAndroid && typeof window !== 'undefined' && typeof window.__SEAOW_ANDROID__?.getAppBuildInfo === 'function') {
		try {
			const info = JSON.parse(window.__SEAOW_ANDROID__.getAppBuildInfo()) as {
				deviceName?: string;
				deviceManufacturer?: string;
				deviceModel?: string;
			};
			if (info.deviceName && info.deviceName.trim()) {
				return info.deviceName.trim();
			}
			if (info.deviceModel) {
				const model = info.deviceModel.trim();
				const mfg = (info.deviceManufacturer ?? '').trim();
				if (mfg && !model.toLowerCase().startsWith(mfg.toLowerCase())) {
					return `${mfg[0].toUpperCase()}${mfg.slice(1)} ${model}`;
				}
				return model;
			}
		} catch {}
	}
	const plat = detectPlatform(isAndroid);
	if (plat === 'android') return 'Android';
	if (plat === 'windows') return 'PC Windows';
	if (plat === 'macos') return 'Mac';
	if (plat === 'linux') return 'PC Linux';
	return 'Seaow Web';
}

class SeaowConnectStore {
	outputs = $state.raw<AudioOutputDevice[]>([
		{ id: 'local-speaker', name: 'Haut-parleur', kind: 'speaker', active: true }
	]);
	systemVolume = $state(100);
	switchingOutputId = $state<string | null>(null);

	groupId = $state<string>('');
	deviceId = $state<string>('');
	deviceName = $state<string>('');
	private deviceToken = '';
	linkedDevices = $state.raw<LinkedDevice[]>([]);
	activeDeviceId = $state<string | null>(null);
	connected = $state(false);
	busy = $state(false);
	error = $state<string | null>(null);

	pairCode = $state<string>('');
	pairQrUri = $state<string>('');
	pairExpiresAt = $state<number>(0);

	private pairCreateInFlight: Promise<void> | null = null;
	private lastCreateErrorAt = 0;
	private serverClockOffsetMs = 0;
	private initialized = false;

	private readonly socket = new ConnectSocketClient({
		getCredentials: () => ({
			groupId: this.groupId,
			deviceId: this.deviceId,
			deviceToken: this.deviceToken,
			deviceName: this.deviceName
		}),
		onConnectedChange: (v) => { this.connected = v; },
		onWelcome: (msg) => {
			if (Array.isArray(msg.devices)) this.applyGroupState(msg.devices, msg.activeDeviceId ?? null, msg.serverTime);
			if (player.localIsPlaying) this.publishPlaybackState({ claimActive: true });
			else if (!this.activeDeviceId && player.localCurrent) this.publishPlaybackState({ claimActive: false });
		},
		onDevicesUpdated: (msg) => {
			if (Array.isArray(msg.devices)) this.applyGroupState(msg.devices, msg.activeDeviceId, msg.serverTime);
		},
		onCommand: (command, payload) => {
			applyConnectCommand(
				{
					isAndroid,
					player,
					markLocalActive: () => { this.activeDeviceId = this.deviceId; },
					publishPlaybackState: (opts) => this.publishPlaybackState(opts),
					setOutputVolume: (percent) => this.setOutputVolume(percent)
				},
				command,
				payload
			);
		},
		onAuthRejected: () => this.clearGroupCredentials(),
		onDisconnected: () => player.setConnectSession(null, null),
		onDriftSyncTick: () => {
			if (!player.isRemote && player.localIsPlaying && player.localCurrent) {
				this.publishPlaybackState({ claimActive: true });
			}
		}
	});

	activeOutput = $derived(this.outputs.find((o) => o.active) ?? this.outputs[0]);
	bluetoothOutputs = $derived(this.outputs.filter((o) => o.kind === 'bluetooth' || o.kind === 'wired'));
	speakerOutput = $derived(
		this.outputs.find((o) => o.kind === 'speaker') ?? {
			id: 'local-speaker',
			name: this.deviceName || t('mobile.devices.thisPhone'),
			kind: 'speaker' as const,
			active: this.bluetoothOutputs.length === 0
		}
	);
	remoteDevices = $derived(this.linkedDevices.filter((d) => d.deviceId !== this.deviceId));
	activeDevice = $derived(
		this.activeDeviceId
			? (this.linkedDevices.find((d) => d.deviceId === this.activeDeviceId && d.online) ?? null)
			: null
	);
	remoteActiveDevice = $derived(
		this.activeDevice && this.activeDevice.deviceId !== this.deviceId ? this.activeDevice : null
	);
	isRemoteMode = $derived(this.remoteActiveDevice !== null);

	localOutputLabel = $derived.by(() => {
		const out = this.activeOutput;
		if (!out) return this.deviceName || t('mobile.devices.thisPhone');
		if (out.kind === 'speaker') {
			const label = out.name?.trim();
			if (label && label !== t('mobile.devices.speaker') && label !== 'Haut-parleur') return label;
			return this.deviceName || t('mobile.devices.thisPhone');
		}
		return out.name;
	});

	activeOutputLabel = $derived.by(() => (this.remoteActiveDevice ? this.remoteActiveDevice.deviceName : this.localOutputLabel));

	activeOutputIcon = $derived.by<'headphones-bold' | 'bluetooth-bold' | 'laptop-fill' | 'device-mobile-fill'>(() => {
		if (this.remoteActiveDevice) {
			return this.remoteActiveDevice.platform === 'android' ? 'device-mobile-fill' : 'laptop-fill';
		}
		return this.activeOutput?.kind === 'bluetooth' ? 'headphones-bold' : 'headphones-bold';
	});

	formattedPairCode = $derived(formatPairCode(this.pairCode));

	init() {
		if (this.initialized || typeof window === 'undefined') return;
		this.initialized = true;
		this.deviceName = detectDeviceName();
		this.loadCreds();
		if (!this.deviceId) {
			this.deviceId = generateLocalDeviceId();
			this.saveCreds();
		}
		this.refreshAudioOutputs();
		void this.resolveDesktopHostname();
		window.__SEAOW_ON_ANDROID_AUDIO_DEVICES__ = () => {
			this.switchingOutputId = null;
			this.refreshAudioOutputs();
		};
		window.__SEAOW_ON_ANDROID_DEEP_LINK__ = (uri: string) => {
			void this.handleDeepLink(uri);
		};
		const onResume = () => {
			this.switchingOutputId = null;
			this.refreshAudioOutputs();
			this.ensureSocketAlive();
		};
		if (typeof document !== 'undefined') {
			document.addEventListener('visibilitychange', () => {
				if (document.visibilityState === 'visible') onResume();
			});
		}
		window.addEventListener('focus', onResume);
		window.addEventListener('online', () => this.ensureSocketAlive());
		if (this.groupId && this.deviceToken) {
			this.socket.connect();
			void this.refreshLinkedDevices();
		}
		if (isAndroid && typeof window.__SEAOW_ANDROID__?.consumePendingDeepLink === 'function') {
			try {
				const pendingUri = window.__SEAOW_ANDROID__.consumePendingDeepLink();
				if (pendingUri && pendingUri.trim()) void this.handleDeepLink(pendingUri);
			} catch {}
		}
	}

	private loadCreds() {
		const parsed = loadStoredConnectCreds();
		if (!parsed) return;
		if (parsed.deviceId) this.deviceId = parsed.deviceId;
		if (parsed.groupId) this.groupId = parsed.groupId;
		if (parsed.deviceToken) this.deviceToken = parsed.deviceToken;
		const savedName = sanitizeDeviceName(parsed.deviceName);
		if (savedName && !isGenericDeviceName(savedName) && isGenericDeviceName(this.deviceName)) {
			this.deviceName = savedName;
		}
	}

	private async resolveDesktopHostname(): Promise<void> {
		if (
			isAndroid ||
			typeof window === 'undefined' ||
			!('__TAURI_INTERNALS__' in window) ||
			'__SEAOW_PREVIEW__' in window
		) {
			return;
		}
		try {
			const { invoke } = await import('@tauri-apps/api/core');
			const raw = await invoke<string>('device_hostname');
			const host = sanitizeDeviceName(raw);
			if (!host || (isGenericDeviceName(host) && !isGenericDeviceName(this.deviceName))) return;
			const changed = host !== this.deviceName;
			this.deviceName = host;
			this.saveCreds();
			this.refreshAudioOutputs();
			if (this.linkedDevices.length > 0) {
				this.linkedDevices = this.linkedDevices.map((d) =>
					d.deviceId === this.deviceId ? { ...d, deviceName: host } : d
				);
			}
			if (this.groupId && this.deviceToken) {
				if (this.socket.isOpen()) {
					this.publishPlaybackState({ claimActive: !player.isRemote && player.localIsPlaying });
					if (changed) this.socket.syncDeviceName(host);
				} else if (changed) {
					this.socket.ensureAlive();
				}
			}
		} catch {
			// Keep fallback platform name when Tauri command is unavailable
		}
	}

	private saveCreds() {
		saveStoredConnectCreds({
			groupId: this.groupId,
			deviceId: this.deviceId,
			deviceName: this.deviceName,
			deviceToken: this.deviceToken
		});
	}

	private applyGroupState(devices: LinkedDevice[], activeDeviceId?: string | null, serverTime?: number) {
		if (typeof serverTime === 'number' && Number.isFinite(serverTime) && serverTime > 0) {
			this.serverClockOffsetMs = serverTime - Date.now();
		}
		const ownName = sanitizeDeviceName(this.deviceName);
		this.linkedDevices =
			ownName && !isGenericDeviceName(ownName)
				? devices.map((d) => (d.deviceId === this.deviceId && isGenericDeviceName(d.deviceName) ? { ...d, deviceName: ownName } : d))
				: devices;
		if (activeDeviceId !== undefined) this.activeDeviceId = activeDeviceId;
		this.syncRemoteSession();
	}

	private syncRemoteSession() {
		const active = this.activeDeviceId
			? (this.linkedDevices.find((d) => d.deviceId === this.activeDeviceId && d.online) ?? null)
			: null;
		if (!active || active.deviceId === this.deviceId) {
			player.setConnectSession(null, null);
			return;
		}
		const session = buildRemoteSession(active, this.serverClockOffsetMs);
		if (!session) {
			player.setConnectSession(null, null);
			return;
		}
		player.setConnectSession(session, {
			send: (command, payload) => this.sendCommand(active.deviceId, command as ConnectCommand, payload ?? {})
		});
	}

	private clearGroupCredentials() {
		this.groupId = '';
		this.deviceToken = '';
		this.pairCode = '';
		this.pairQrUri = '';
		this.pairExpiresAt = 0;
		this.activeDeviceId = null;
		this.socket.disconnect();
		this.linkedDevices = [
			{
				deviceId: this.deviceId,
				deviceName: this.deviceName || t('mobile.linked.thisDevice'),
				platform: detectPlatform(isAndroid),
				online: true
			}
		];
		player.setConnectSession(null, null);
		this.saveCreds();
	}

	private ensureSocketAlive() {
		if (this.socket.ensureAlive()) void this.refreshLinkedDevices();
	}

	isPairCodeValid(marginMs = PAIR_REFRESH_MARGIN_MS): boolean {
		return Boolean(this.pairCode && this.pairExpiresAt > Date.now() + marginMs);
	}

	async ensureValidPairingCode(force = false): Promise<void> {
		this.init();
		if (!force && this.isPairCodeValid()) return;
		if (!force && this.lastCreateErrorAt > 0 && Date.now() - this.lastCreateErrorAt < AUTO_CREATE_ERROR_COOLDOWN_MS) return;
		await this.createPairingCode();
	}

	refreshAudioOutputs() {
		if (typeof window === 'undefined') return;
		if (isAndroid && typeof window.__SEAOW_ANDROID__?.getAudioOutputs === 'function') {
			try {
				const parsed = JSON.parse(window.__SEAOW_ANDROID__.getAudioOutputs()) as {
					volumePercent?: number;
					outputs?: AudioOutputDevice[];
				};
				this.systemVolume = 100;
				if (Array.isArray(parsed.outputs) && parsed.outputs.length > 0) {
					this.outputs = parsed.outputs;
					return;
				}
			} catch {}
		}
		this.systemVolume = isAndroid ? 100 : Math.round(player.volume);
		this.outputs = [{ id: 'local-speaker', name: this.deviceName || t('mobile.devices.thisPhone'), kind: 'speaker', active: true }];
	}

	selectAudioOutput(outputId: string) {
		if (!outputId || typeof window === 'undefined') return;
		this.switchingOutputId = outputId;
		if (isAndroid && typeof window.__SEAOW_ANDROID__?.selectAudioOutput === 'function') {
			try { window.__SEAOW_ANDROID__.selectAudioOutput(outputId); } catch {}
			setTimeout(() => { this.switchingOutputId = null; this.refreshAudioOutputs(); }, 300);
			setTimeout(() => this.refreshAudioOutputs(), 900);
			return;
		}
		this.outputs = this.outputs.map((o) => ({ ...o, active: o.id === outputId }));
		setTimeout(() => { this.switchingOutputId = null; }, 180);
	}

	selectLocalOutput(outputId: string) {
		this.selectAudioOutput(outputId);
		if (this.isRemoteMode) this.takePlaybackHere();
	}

	setOutputVolume(percent: number) {
		if (isAndroid) {
			this.systemVolume = 100;
			player.volume = 100;
			player.muted = false;
			return;
		}
		const clamped = Math.max(0, Math.min(100, Math.round(percent)));
		this.systemVolume = clamped;
		player.volume = clamped;
		if (clamped > 0 && player.muted) player.muted = false;
	}

	async createPairingCode(): Promise<void> {
		this.init();
		if (this.pairCreateInFlight) return this.pairCreateInFlight;
		const run = this.createPairingCodeInternal(false).finally(() => { this.pairCreateInFlight = null; });
		this.pairCreateInFlight = run;
		return run;
	}

	private async createPairingCodeInternal(retriedAfter401: boolean): Promise<void> {
		this.busy = true;
		this.error = null;
		try {
			const hadGroupCreds = Boolean(this.groupId && this.deviceToken);
			const res = await postPairCreate({
				deviceId: this.deviceId,
				deviceName: this.deviceName,
				platform: detectPlatform(isAndroid),
				...(hadGroupCreds ? { groupId: this.groupId, deviceToken: this.deviceToken } : {})
			});
			if (res.status === 401 && hadGroupCreds && !retriedAfter401) {
				this.clearGroupCredentials();
				await this.createPairingCodeInternal(true);
				return;
			}
			const data = res.data;
			if (res.status === 429) {
				this.lastCreateErrorAt = Date.now() + 10_000;
				throw new Error('rate_limited');
			}
			if (!res.ok || !data.code) throw new Error(data.error || 'pair_create_failed');
			const previousGroup = this.groupId;
			if (data.groupId) this.groupId = data.groupId;
			if (data.deviceToken) this.deviceToken = data.deviceToken;
			this.pairCode = data.code;
			this.pairQrUri = data.qrUri || `seaow://connect/pair?code=${data.code}`;
			this.pairExpiresAt = data.expiresAt || Date.now() + 5 * 60_000;
			this.lastCreateErrorAt = 0;
			if (Array.isArray(data.devices)) this.applyGroupState(data.devices, data.activeDeviceId, data.serverTime);
			this.saveCreds();
			if (previousGroup !== this.groupId || !this.socket.isOpenForGroup(this.groupId)) this.socket.connect();
		} catch (e) {
			this.lastCreateErrorAt = Math.max(this.lastCreateErrorAt, Date.now());
			this.error = e instanceof Error ? e.message : 'connect_offline';
			if (!this.isPairCodeValid(0)) { this.pairCode = ''; this.pairQrUri = ''; this.pairExpiresAt = 0; }
		} finally {
			this.busy = false;
		}
	}

	async claimPairingCode(rawInput: string): Promise<boolean> {
		this.init();
		const code = extractPairCode(rawInput);
		if (!code) { this.error = 'invalid_code'; return false; }
		this.busy = true;
		this.error = null;
		try {
			const res = await postPairClaim({ code, deviceId: this.deviceId, deviceName: this.deviceName, platform: detectPlatform(isAndroid) });
			const data = res.data;
			if (res.status === 429) throw new Error('rate_limited');
			if (!res.ok || !data.groupId || !data.deviceToken) throw new Error(data.error || 'claim_failed');
			this.groupId = data.groupId;
			this.deviceToken = data.deviceToken;
			this.pairCode = '';
			this.pairQrUri = '';
			this.pairExpiresAt = 0;
			this.lastCreateErrorAt = 0;
			if (Array.isArray(data.devices)) this.applyGroupState(data.devices, data.activeDeviceId, data.serverTime);
			this.saveCreds();
			this.socket.connect();
			return true;
		} catch (e) {
			this.error = e instanceof Error ? e.message : 'claim_failed';
			return false;
		} finally {
			this.busy = false;
		}
	}

	async handleDeepLink(uri: string): Promise<boolean> {
		const code = extractPairCode(uri);
		if (!code) return false;
		const ok = await this.claimPairingCode(code);
		toast.show(ok ? t('mobile.linked.linkedSuccess') : this.error === 'rate_limited' ? t('mobile.linked.rateLimited') : t('mobile.linked.invalidCode'));
		return ok;
	}

	async refreshLinkedDevices(): Promise<void> {
		if (!this.groupId || !this.deviceToken) {
			this.linkedDevices = [{ deviceId: this.deviceId, deviceName: this.deviceName || t('mobile.linked.thisDevice'), platform: detectPlatform(isAndroid), online: true }];
			this.activeDeviceId = null;
			player.setConnectSession(null, null);
			return;
		}
		try {
			const res = await fetchGroupDevices({ groupId: this.groupId, deviceId: this.deviceId, deviceToken: this.deviceToken });
			if (res.status === 401) { this.clearGroupCredentials(); return; }
			if (res.ok && Array.isArray(res.data?.devices)) this.applyGroupState(res.data.devices, res.data.activeDeviceId, res.data.serverTime);
		} catch {}
	}

	async unlinkDevice(targetDeviceId: string): Promise<void> {
		if (!this.groupId || !this.deviceToken) return;
		this.busy = true;
		try {
			const res = await deleteGroupDevice({ groupId: this.groupId, targetDeviceId, deviceId: this.deviceId, deviceToken: this.deviceToken });
			if (res.status === 401) { this.clearGroupCredentials(); return; }
			if (res.ok) {
				if (Array.isArray(res.data?.devices)) this.applyGroupState(res.data.devices, res.data.activeDeviceId, res.data.serverTime);
				if (targetDeviceId === this.deviceId) this.clearGroupCredentials();
			}
		} catch {} finally {
			this.busy = false;
		}
	}

	sendCommand(targetDeviceId: string, command: ConnectCommand, payload: Record<string, unknown> = {}): boolean {
		return this.socket.sendCommand(targetDeviceId, command, payload);
	}

	selectRemoteDevice(dev: LinkedDevice): boolean {
		if (!dev.online) return false;
		if (dev.deviceId === this.activeDeviceId) return true;
		const cur = player.current;
		if (cur?.id) {
			const packed = compactTracksWindow(player.queue, player.index, 25);
			const prevRemote = this.remoteActiveDevice;
			const sent = this.sendCommand(dev.deviceId, 'transfer', {
				tracks: packed.tracks, index: packed.index, track: packed.tracks[packed.index],
				position: Math.max(0, player.elapsed), playing: true,
				shuffleMode: player.shuffleMode, repeat: player.repeat
			});
			if (sent) {
				if (!player.isRemote && player.localIsPlaying) player.pauseLocalOnly();
				if (prevRemote && prevRemote.deviceId !== dev.deviceId) this.sendCommand(prevRemote.deviceId, 'pause', { reason: 'superseded' });
				toast.show(t('connect.transferSent', { name: dev.deviceName }));
				return true;
			}
			return false;
		}
		if (dev.playback?.trackId) {
			if (this.sendCommand(dev.deviceId, 'activate', {})) {
				toast.show(t('connect.transferSent', { name: dev.deviceName }));
				return true;
			}
			return false;
		}
		toast.show(t('connect.transferNothing'));
		return false;
	}

	takePlaybackHere(): boolean {
		const remoteDev = this.remoteActiveDevice;
		const rs = player.remoteSession;
		if (!remoteDev || !rs || rs.queue.length === 0) return false;
		const exactPos = Math.max(0, player.elapsed);
		const tracks = [...rs.queue];
		const idx = Math.max(0, Math.min(rs.index, tracks.length - 1));
		player.setConnectSession(null, null);
		player.applyRemoteQueue(tracks, idx, true, exactPos);
		player.setRepeatMode(rs.repeat);
		this.sendCommand(remoteDev.deviceId, 'pause', { reason: 'superseded' });
		this.activeDeviceId = this.deviceId;
		this.publishPlaybackState({ claimActive: true });
		toast.show(t('connect.transferPulled', { name: remoteDev.deviceName }));
		return true;
	}

	transferPlayback(dev: LinkedDevice): 'sent' | 'pulled' | false {
		if (!dev.online) return false;
		if (player.current?.id) return this.selectRemoteDevice(dev) ? 'sent' : false;
		const pbTrackId = dev.playback?.trackId;
		if (dev.playback && pbTrackId) {
			const pb = dev.playback;
			const parsedQueue = parseIncomingTracks(pb.queue);
			const tracks: Track[] = parsedQueue.length > 0 ? parsedQueue : [{
				id: pbTrackId, title: pb.title || pbTrackId, artist: pb.artist || '', album: pb.album || '',
				duration: typeof pb.duration === 'number' && pb.duration > 0 ? pb.duration : 0,
				hue: typeof pb.hue === 'number' ? pb.hue : hashHue(pbTrackId), cover: pb.cover ?? undefined
			}];
			const idx = typeof pb.queueIndex === 'number' && pb.queueIndex >= 0 && pb.queueIndex < tracks.length ? pb.queueIndex : 0;
			player.applyRemoteQueue(tracks, idx, true, typeof pb.position === 'number' ? pb.position : 0);
			this.sendCommand(dev.deviceId, 'pause', { reason: 'superseded' });
			this.activeDeviceId = this.deviceId;
			this.publishPlaybackState({ claimActive: true });
			toast.show(t('connect.transferPulled', { name: dev.deviceName }));
			return 'pulled';
		}
		toast.show(t('connect.transferNothing'));
		return false;
	}

	publishPlaybackState(opts: { claimActive?: boolean } = {}) {
		if (!this.socket.isOpen()) return;
		if (player.isRemote && !opts.claimActive) return;
		const snap = player.localSnapshot();
		const cur = snap.current;
		this.socket.sendJson({
			type: 'state',
			deviceName: this.deviceName,
			claimActive: Boolean(opts.claimActive || snap.playing),
			playback: {
				trackId: cur?.id ?? null, title: cur?.title ?? '', artist: cur?.artist ?? '', album: cur?.album ?? '',
				cover: cur?.cover ?? null, hue: cur?.hue ?? 0, playing: snap.playing, position: snap.position,
				duration: snap.duration, volume: isAndroid ? 100 : Math.round(player.volume),
				shuffleMode: snap.shuffleMode, repeat: snap.repeat, outputName: this.localOutputLabel,
				queue: snap.queue, queueIndex: snap.queueIndex, priorityCount: snap.priorityCount
			}
		});
	}
}

export const connect = new SeaowConnectStore();
