import { inTauri, isAndroid } from '#lib/shared/settings.ts';
import { player } from '#lib/shared/player.svelte.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import { sanitizeUpdateMessage } from '#lib/mobile/updateDiagnostics.ts';

export type MobilePostponeDelay = '1h' | '4h' | '8h' | '24h' | 'never';
export type MobileUpdateStatus = 'idle' | 'checking' | 'none' | 'available' | 'installing' | 'failed';
export type MobileUpdateStage = 'preparing' | 'downloading' | 'ready' | 'permission' | 'installing' | 'confirmation' | 'completed' | 'cancelled' | 'error';

interface AndroidUpdatePayload {
	type: string;
	stage?: string;
	got?: number;
	total?: number;
	percent?: number;
	canCancel?: boolean;
	reason?: string;
	message?: string;
	installerStatus?: number;
	installerLegacyStatus?: number;
	versionName?: string;
	sha256?: string;
}

interface MobileUpdateInfo {
	version: string;
	notes?: string | null;
	downloadUrl: string;
	sha256?: string | null;
	pubDate?: string | null;
	size?: number | null;
}

interface AndroidBuildInfo {
	versionName?: string;
	versionCode?: number;
	lastUpdateTime?: number;
	apkSha256?: string;
	distributionFlavor?: string;
	isStoreManaged?: boolean;
	allowsApkSideload?: boolean;
	storeKind?: string;
	storeName?: string;
}

interface PostponeConfig {
	buildKey: string;
	until: number;
	autoInstall: boolean;
	delay: MobilePostponeDelay;
}

const STORAGE_KEY = 'seaow:mobile_update_postpone';

class MobileUpdater {
	status = $state<MobileUpdateStatus>('idle');
	stage = $state<MobileUpdateStage>('preparing');
	newVersion = $state<string>('');
	releaseNotes = $state<string | null>(null);
	downloadUrl = $state<string>('');
	expectedSha256 = $state<string | null>(null);
	dialogOpen = $state<boolean>(false);
	downloadPercent = $state<number>(0);
	downloadBytes = $state<number>(0);
	downloadTotal = $state<number | null>(null);
	installationPercent = $state<number | null>(null);
	overlayOpen = $state(false);
	canCancel = $state(false);
	errorReason = $state<string | null>(null);
	errorMessage = $state<string | null>(null);
	installerStatus = $state<number | null>(null);
	installerLegacyStatus = $state<number | null>(null);
	confirmingInstall = $state(false);
	requestingConfirmation = $state(false);
	isStoreManaged = $state(false);
	allowsApkSideload = $state(true);
	storeKind = $state<string>('direct');
	storeName = $state<string>('Samsung Galaxy Store / Google Play');

	selectedDelay = $state<MobilePostponeDelay>('4h');
	autoInstallOnDue = $state<boolean>(true);

	private postponeTimer: ReturnType<typeof setTimeout> | null = null;
	private confirmationTimer: ReturnType<typeof setTimeout> | null = null;
	private launchTimer: ReturnType<typeof setTimeout> | null = null;
	private periodicTimer: ReturnType<typeof setInterval> | null = null;
	private stopDomListeners: (() => void) | undefined;
	private updateListener: ((payload: AndroidUpdatePayload) => void) | undefined;
	private documentStopped = false;
	private initialized = false;
	private nativeStarted = false;
	private commitRequested = false;
	private cancelRequested = false;
	private requestGeneration = 0;
	private lastPayloadKey = '';
	private ignoreNativeState = false;
	private lastCheckAt = 0;

	get supportsPreparedInstall(): boolean {
		return !this.isStoreManaged && this.allowsApkSideload && typeof window !== 'undefined' && typeof window.__SEAOW_ANDROID__?.installPreparedUpdate === 'function';
	}

	private syncDistributionInfo() {
		const info = this.readBuildInfo();
		if (typeof info.isStoreManaged === 'boolean') {
			this.isStoreManaged = info.isStoreManaged;
		} else if (info.distributionFlavor === 'store') {
			this.isStoreManaged = true;
		}
		if (typeof info.allowsApkSideload === 'boolean') {
			this.allowsApkSideload = info.allowsApkSideload;
		} else {
			this.allowsApkSideload = !this.isStoreManaged;
		}
		if (typeof info.storeKind === 'string' && info.storeKind) {
			this.storeKind = info.storeKind;
		}
		if (typeof info.storeName === 'string' && info.storeName) {
			this.storeName = info.storeName;
		}
	}

	openStoreListing(): boolean {
		if (this.documentStopped || typeof window === 'undefined') return false;
		try {
			const opened = window.__SEAOW_ANDROID__?.openStoreListing?.();
			if (opened) {
				this.dialogOpen = false;
				this.overlayOpen = false;
				return true;
			}
		} catch {
			// Fall through to web store link
		}
		return false;
	}

	init() {
		if (!inTauri || !isAndroid || this.initialized || this.documentStopped) return;
		this.initialized = true;

		this.syncDistributionInfo();
		this.setupBridgeListener();
		this.syncNativeState();
		const focus = () => {
			this.syncDistributionInfo();
			this.syncNativeState();
		};
		const visibility = () => {
			if (document.visibilityState === 'visible') {
				this.syncDistributionInfo();
				this.syncNativeState();
				const cooldownMs = this.status === 'failed' ? 30_000 : 5 * 60 * 1000;
				if (this.lastCheckAt > 0 && Date.now() - this.lastCheckAt >= cooldownMs) {
					void this.check(false);
				}
			}
		};
		window.addEventListener('focus', focus);
		document.addEventListener('visibilitychange', visibility);
		this.stopDomListeners = () => { window.removeEventListener('focus', focus); document.removeEventListener('visibilitychange', visibility); };

		// Check shortly after launch so mandatory native updates surface promptly.
		this.launchTimer = setTimeout(() => {
			if (this.documentStopped) return;
			this.launchTimer = null;
			void this.check(false);
		}, 3000);

		// Periodic background check every 30 minutes
		this.periodicTimer = setInterval(() => {
			if (this.documentStopped) return;
			void this.check(false);
		}, 30 * 60 * 1000);
	}

	/** Terminal for this JS document; native jobs and persisted reminders are kept. */
	suspendForDocumentReload() {
		if (this.documentStopped) return;
		this.documentStopped = true;
		this.requestGeneration++;
		if (this.launchTimer !== null) clearTimeout(this.launchTimer);
		if (this.periodicTimer !== null) clearInterval(this.periodicTimer);
		this.launchTimer = null; this.periodicTimer = null;
		this.clearPostponeTimer(); this.clearConfirmationRequest();
		this.stopDomListeners?.(); this.stopDomListeners = undefined;
		if (typeof window !== 'undefined' && this.updateListener && window.__SEAOW_ON_ANDROID_UPDATE__ === this.updateListener) {
			delete window.__SEAOW_ON_ANDROID_UPDATE__;
		}
		this.updateListener = undefined;
	}

	private setupBridgeListener() {
		if (typeof window === 'undefined' || this.documentStopped) return;
		const listener = (p: AndroidUpdatePayload) => {
			if (this.documentStopped || this.ignoreNativeState || (this.status === 'installing' && !this.nativeStarted)) return;
			// Native persists the snapshot before notifying JS. Reading it also rejects delayed events
			// from an earlier download/session after its result was dismissed or a new attempt began.
			const snapshot = this.readNativeState();
			if (snapshot !== undefined) {
				if (snapshot) this.applyNativeState(snapshot, true);
				else this.clearNativeWorkflow();
			} else if (p) this.applyNativeState(p, false);
		};
		this.updateListener = listener;
		window.__SEAOW_ON_ANDROID_UPDATE__ = listener;
	}

	private readNativeState(): AndroidUpdatePayload | null | undefined {
		if (this.documentStopped) return undefined;
		try {
			const bridge = window.__SEAOW_ANDROID__;
			if (!bridge?.getUpdateState) return undefined;
			const state: unknown = JSON.parse(bridge.getUpdateState());
			if (!state || typeof state !== 'object' || !('type' in state)) return null;
			if ('stage' in state && state.stage === 'idle') return null;
			return state as AndroidUpdatePayload;
		} catch {
			return undefined;
		}
	}

	syncNativeState() {
		if (this.documentStopped || this.ignoreNativeState || (this.status === 'installing' && !this.nativeStarted)) return;
		const snapshot = this.readNativeState();
		if (snapshot) this.applyNativeState(snapshot, true);
		else if (snapshot === null) this.clearNativeWorkflow();
	}

	private clearNativeWorkflow() {
		if (!this.nativeStarted) return;
		this.requestGeneration++;
		this.nativeStarted = false;
		this.commitRequested = false;
		this.confirmingInstall = false;
		this.clearConfirmationRequest();
		this.clearDiagnostics();
		this.canCancel = false;
		this.overlayOpen = false;
		this.stage = 'preparing';
		this.status = this.newVersion ? 'available' : 'idle';
	}

	private applyNativeState(p: AndroidUpdatePayload, authoritative: boolean) {
		if (this.documentStopped) return;
		if (!authoritative && !this.nativeStarted) return;
		if (p.type === 'installer_closed') {
			this.nativeStarted = false;
			this.status = this.newVersion ? 'available' : 'idle';
			this.stage = 'cancelled';
			this.canCancel = false;
			this.overlayOpen = false;
			return;
		}
		const stage = p.type === 'progress' ? 'downloading' : p.type === 'error' ? 'error' : p.stage;
		if (!stage || !['preparing', 'downloading', 'ready', 'permission', 'installing', 'confirmation', 'completed', 'cancelled', 'error'].includes(stage)) return;
		const terminal = stage === 'completed' || stage === 'cancelled' || stage === 'error';
		if (this.cancelRequested && !terminal) return;
		if (!authoritative && stage === 'downloading' && !['preparing', 'downloading'].includes(this.stage)) return;
		const key = JSON.stringify(p);
		if (key === this.lastPayloadKey) return;
		this.lastPayloadKey = key;
		const wasActive = this.nativeStarted;
		const previousStage = this.stage;
		this.stage = stage as MobileUpdateStage;
		this.dialogOpen = false;
		if (typeof p.versionName === 'string' && p.versionName) this.newVersion = p.versionName;
		if (typeof p.sha256 === 'string' && /^[a-f\d]{64}$/i.test(p.sha256)) this.expectedSha256 = p.sha256.toLowerCase();
		if (typeof p.got === 'number' && Number.isFinite(p.got) && p.got >= 0) this.downloadBytes = p.got;
		if (typeof p.total === 'number' && Number.isFinite(p.total)) this.downloadTotal = p.total > 0 ? p.total : null;
		if (stage === 'downloading' || stage === 'preparing') {
			const percent = this.downloadTotal ? (this.downloadBytes / this.downloadTotal) * 100 : p.percent;
			if (typeof percent === 'number' && Number.isFinite(percent)) this.downloadPercent = Math.max(0, Math.min(100, Math.round(percent)));
		} else if (stage !== 'error' && stage !== 'cancelled') {
			this.downloadPercent = 100;
		}
		this.canCancel = !terminal && (typeof p.canCancel === 'boolean' ? p.canCancel : this.supportsPreparedInstall && ['preparing', 'downloading', 'ready', 'permission'].includes(stage));
		this.clearDiagnostics();
		if (stage === 'error' || stage === 'cancelled') {
			this.errorReason = typeof p.reason === 'string' && /^[a-z0-9_-]{1,80}$/i.test(p.reason) ? p.reason : null;
			this.errorMessage = sanitizeUpdateMessage(p.message) || null;
			this.installerStatus = typeof p.installerStatus === 'number' && Number.isSafeInteger(p.installerStatus) ? p.installerStatus : null;
			this.installerLegacyStatus = typeof p.installerLegacyStatus === 'number' && Number.isSafeInteger(p.installerLegacyStatus) ? p.installerLegacyStatus : null;
		}
		if (stage !== 'permission' && stage !== 'confirmation') this.clearConfirmationRequest();
		if (stage === 'permission' || (stage === 'ready' && previousStage !== 'ready')) {
			this.commitRequested = false;
			this.confirmingInstall = false;
		}
		if (stage === 'installing') {
			this.installationPercent = typeof p.percent === 'number' && Number.isFinite(p.percent) ? Math.max(0, Math.min(99, Math.round(p.percent))) : null;
			this.commitRequested = true;
			if (!this.supportsPreparedInstall && previousStage !== 'installing' && player.playing) player.toggle();
		} else if (stage === 'completed') {
			this.installationPercent = 100;
		}
		if (terminal) {
			this.requestGeneration++;
			this.nativeStarted = false;
			this.commitRequested = false;
			this.confirmingInstall = false;
			if (stage === 'completed') this.clearAvailableUpdate();
			else this.status = stage === 'error' ? 'failed' : this.newVersion ? 'available' : 'idle';
			this.overlayOpen = true;
			if (stage === 'error' && this.errorReason !== 'store_managed_update') toast.show(t('settings.updateFailed'));
		} else {
			if (!wasActive) this.requestGeneration++;
			this.nativeStarted = true;
			this.status = 'installing';
			if (!wasActive) this.overlayOpen = true;
		}
	}

	private readBuildInfo(): AndroidBuildInfo {
		if (this.documentStopped) return {};
		try {
			const raw = window.__SEAOW_ANDROID__?.getAppBuildInfo?.();
			if (!raw) return {};
			return JSON.parse(raw) as AndroidBuildInfo;
		} catch {
			return {};
		}
	}

	private getPostponeConfig(): PostponeConfig | null {
		try {
			const raw = localStorage.getItem(STORAGE_KEY);
			if (!raw) return null;
			const cfg = JSON.parse(raw) as Partial<PostponeConfig> | null;
			if (
				!cfg || typeof cfg.buildKey !== 'string' || !cfg.buildKey ||
				typeof cfg.until !== 'number' || !Number.isFinite(cfg.until) ||
				typeof cfg.autoInstall !== 'boolean' ||
				!['1h', '4h', '8h', '24h', 'never'].includes(cfg.delay ?? '')
			) return null;
			return cfg as PostponeConfig;
		} catch {
			return null;
		}
	}

	private savePostponeConfig(cfg: PostponeConfig | null) {
		if (this.documentStopped) return;
		try {
			if (cfg) {
				localStorage.setItem(STORAGE_KEY, JSON.stringify(cfg));
			} else {
				localStorage.removeItem(STORAGE_KEY);
			}
		} catch {
			// Ignore storage errors
		}
	}

	private get currentBuildKey(): string {
		return this.expectedSha256 ? `${this.newVersion}:${this.expectedSha256.toLowerCase()}` : this.newVersion;
	}

	private clearPostponeTimer() {
		if (this.postponeTimer) clearTimeout(this.postponeTimer);
		this.postponeTimer = null;
	}

	private clearAvailableUpdate() {
		this.clearPostponeTimer();
		this.savePostponeConfig(null);
		this.newVersion = '';
		this.releaseNotes = null;
		this.downloadUrl = '';
		this.expectedSha256 = null;
		this.dialogOpen = false;
		this.overlayOpen = false;
		this.canCancel = false;
		this.confirmingInstall = false;
		this.clearConfirmationRequest();
		this.clearDiagnostics();
		this.status = 'none';
	}

	private clearDiagnostics() {
		this.errorReason = null;
		this.errorMessage = null;
		this.installerStatus = null;
		this.installerLegacyStatus = null;
	}

	private clearConfirmationRequest() {
		if (this.confirmationTimer) clearTimeout(this.confirmationTimer);
		this.confirmationTimer = null;
		this.requestingConfirmation = false;
	}

	async check(manual = false): Promise<boolean> {
		if (this.documentStopped) return false;
		if (!inTauri || !isAndroid) {
			if (manual) this.status = 'none';
			return false;
		}
		if (this.status === 'checking' || this.status === 'installing' || this.nativeStarted) return false;
		// A completed-install marker from a previous update must never block checking for a newer release.
		if (this.overlayOpen && this.stage === 'completed') {
			this.dismissResult();
		}
		if (this.overlayOpen && ['cancelled', 'error'].includes(this.stage)) return false;

		this.syncDistributionInfo();
		const request = ++this.requestGeneration;
		this.lastCheckAt = Date.now();
		this.clearPostponeTimer();
		this.status = 'checking';
		try {
			const buildInfo = this.readBuildInfo();
			const { invoke } = await import('@tauri-apps/api/core');
			if (this.documentStopped || request !== this.requestGeneration) return false;
			const found = await invoke<MobileUpdateInfo | null>('mobile_update_check', {
				currentVersion: buildInfo.versionName || null,
				installedSha256: buildInfo.apkSha256 || null
			});
			if (this.documentStopped || request !== this.requestGeneration) return false;

			if (found && found.version && found.downloadUrl) {
				this.newVersion = found.version;
				this.releaseNotes = found.notes ?? null;
				this.downloadUrl = found.downloadUrl;
				this.expectedSha256 = found.sha256 ?? null;
				this.stage = 'preparing';
				this.clearDiagnostics();
				this.status = 'available';

				if (manual) {
					this.dialogOpen = true;
					return true;
				}

				const cfg = this.getPostponeConfig();
				const now = Date.now();
				const key = this.currentBuildKey;

				if (cfg && cfg.buildKey === key) {
					if (cfg.delay === 'never') {
						return false;
					}
					if (typeof cfg.until === 'number' && now < cfg.until) {
						this.schedulePostponeTimer(cfg.until - now);
						return false;
					} else if (cfg.autoInstall && !this.isStoreManaged) {
						void this.install();
						return true;
					}
				} else if (cfg) {
					this.savePostponeConfig(null);
				}

				this.dialogOpen = true;
				return true;
			} else {
				this.clearAvailableUpdate();
				return false;
			}
		} catch (e) {
			if (this.documentStopped || request !== this.requestGeneration) return false;
			console.warn('Mobile update check failed:', e);
			this.status = 'failed';
			return false;
		}
	}

	async install() {
		if (this.documentStopped || !inTauri || !isAndroid || this.status === 'checking') return;
		this.syncDistributionInfo();

		// Store-managed builds (Samsung Galaxy Store / Google Play) NEVER sideload APKs:
		// open the authorized store listing directly so Auto Blocker remains active with zero friction.
		if (this.isStoreManaged || !this.allowsApkSideload) {
			if (!this.openStoreListing()) {
				this.applyNativeState({ type: 'error', reason: 'store_managed_update' }, true);
			}
			return;
		}

		if (this.nativeStarted || this.status === 'installing') {
			this.openProgress();
			return;
		}

		const request = ++this.requestGeneration;
		const requestedBuildKey = this.currentBuildKey;
		this.clearPostponeTimer();
		this.savePostponeConfig(null);
		this.status = 'installing';
		this.stage = 'preparing';
		this.downloadPercent = 0;
		this.downloadBytes = 0;
		this.downloadTotal = null;
		this.installationPercent = null;
		this.overlayOpen = true;
		this.canCancel = this.supportsPreparedInstall;
		this.commitRequested = false;
		this.confirmingInstall = false;
		this.cancelRequested = false;
		this.clearConfirmationRequest();
		this.clearDiagnostics();
		this.lastPayloadKey = '';
		this.dialogOpen = false;

		try {
			window.__SEAOW_ANDROID__?.dismissUpdateResult?.();
			const buildInfo = this.readBuildInfo();
			const { invoke } = await import('@tauri-apps/api/core');
			if (this.documentStopped || request !== this.requestGeneration) return;
			const fresh = await invoke<MobileUpdateInfo | null>('mobile_update_check', {
				currentVersion: buildInfo.versionName || null,
				installedSha256: buildInfo.apkSha256 || null
			});
			if (this.documentStopped || request !== this.requestGeneration) return;

			if (!fresh) {
				this.clearAvailableUpdate();
				return;
			}

			if (fresh.version && fresh.downloadUrl) {
				this.newVersion = fresh.version;
				this.releaseNotes = fresh.notes ?? null;
				this.downloadUrl = fresh.downloadUrl;
				this.expectedSha256 = fresh.sha256 ?? null;
			} else {
				throw new Error('Invalid Android update manifest');
			}

			if (requestedBuildKey && requestedBuildKey !== this.currentBuildKey) {
				this.status = 'available';
				this.dialogOpen = true;
				this.overlayOpen = false;
				this.canCancel = false;
				return;
			}

			if (window.__SEAOW_ANDROID__?.downloadAndInstallUpdate) {
				this.nativeStarted = true;
				this.ignoreNativeState = false;
				window.__SEAOW_ANDROID__.downloadAndInstallUpdate(
					this.downloadUrl,
					this.expectedSha256 ?? ''
				);
			} else {
				throw new Error('Android update bridge unavailable');
			}
		} catch (e) {
			if (this.documentStopped || request !== this.requestGeneration) return;
			console.error('Mobile update install failed:', e);
			this.applyNativeState({ type: 'error', reason: 'download_start_failed' }, true);
		}
	}

	async confirmInstall() {
		if (this.documentStopped || !this.supportsPreparedInstall || !this.nativeStarted || this.stage !== 'ready' || this.commitRequested) return;
		this.commitRequested = true;
		this.confirmingInstall = true;
		this.clearDiagnostics();
		const request = ++this.requestGeneration;
		const preparedKey = this.currentBuildKey;
		try {
			const buildInfo = this.readBuildInfo();
			const { invoke } = await import('@tauri-apps/api/core');
			if (this.documentStopped || request !== this.requestGeneration) return;
			const fresh = await invoke<MobileUpdateInfo | null>('mobile_update_check', {
				currentVersion: buildInfo.versionName || null,
				installedSha256: buildInfo.apkSha256 || null
			});
			if (this.documentStopped || request !== this.requestGeneration || !this.nativeStarted || this.stage !== 'ready') return;
			if (fresh && (!fresh.version || !fresh.downloadUrl || !fresh.sha256)) throw new Error('Invalid Android update manifest');
			const freshKey = fresh?.sha256 ? `${fresh.version}:${fresh.sha256.toLowerCase()}` : fresh?.version;
			if (!fresh || freshKey !== preparedKey) {
				this.ignoreNativeState = true;
				window.__SEAOW_ANDROID__?.cancelUpdate?.();
				this.nativeStarted = false;
				this.commitRequested = false;
				this.confirmingInstall = false;
				this.canCancel = false;
				this.requestGeneration++;
				if (!fresh) this.clearAvailableUpdate();
				else {
					this.newVersion = fresh.version;
					this.releaseNotes = fresh.notes ?? null;
					this.downloadUrl = fresh.downloadUrl;
					this.expectedSha256 = fresh.sha256 ?? null;
					this.status = 'available';
					this.dialogOpen = true;
					this.overlayOpen = false;
				}
				return;
			}
			this.confirmingInstall = false;
			this.stage = 'installing';
			this.installationPercent = 0;
			this.canCancel = false;
			if (player.playing) player.toggle();
			if (this.documentStopped || request !== this.requestGeneration) return;
			window.__SEAOW_ANDROID__!.installPreparedUpdate!();
		} catch {
			if (this.documentStopped || request !== this.requestGeneration) return;
			this.commitRequested = false;
			this.confirmingInstall = false;
			if (this.stage === 'ready') {
				this.errorReason = 'revalidation_failed';
				toast.show(t('settings.updateFailed'));
			} else this.applyNativeState({ type: 'error', reason: 'install_start_failed' }, true);
		}
	}

	retryConfirmation() {
		if (this.documentStopped || !this.nativeStarted || this.requestingConfirmation || !['permission', 'confirmation'].includes(this.stage)) return;
		this.requestingConfirmation = true;
		this.confirmationTimer = setTimeout(() => this.clearConfirmationRequest(), 1000);
		try {
			const retry = window.__SEAOW_ANDROID__?.retryUpdateConfirmation;
			if (!retry) throw new Error('Android confirmation bridge unavailable');
			if (player.playing) player.toggle();
			if (this.documentStopped) return;
			window.__SEAOW_ANDROID__!.retryUpdateConfirmation!();
		} catch {
			this.applyNativeState({ type: 'error', reason: 'confirmation_failed' }, true);
		}
	}

	cancelUpdate() {
		if (this.documentStopped || !this.canCancel) return;
		const wasNativeStarted = this.nativeStarted;
		this.cancelRequested = true;
		this.requestGeneration++;
		try {
			window.__SEAOW_ANDROID__?.cancelUpdate?.();
			const snapshot = this.readNativeState();
			if (wasNativeStarted && snapshot) {
				this.cancelRequested = false;
				this.applyNativeState(snapshot, true);
				return;
			}
		} catch {
			this.applyNativeState({ type: 'error', reason: 'cancel_failed' }, true);
			return;
		}
		this.nativeStarted = false;
		this.commitRequested = false;
		this.confirmingInstall = false;
		this.canCancel = false;
		this.stage = 'cancelled';
		this.status = this.newVersion ? 'available' : 'idle';
		this.overlayOpen = true;
	}

	openProgress() {
		if (this.documentStopped) return;
		this.overlayOpen = true;
		this.syncNativeState();
	}

	dismissResult() {
		if (this.documentStopped) return;
		if (!['completed', 'cancelled', 'error'].includes(this.stage)) {
			this.cancelInstallOverlay();
			return;
		}
		try {
			window.__SEAOW_ANDROID__?.dismissUpdateResult?.();
		} catch {
			// The local screen remains dismissible if the native activity is being recreated.
		}
		this.requestGeneration++;
		this.overlayOpen = false;
	}

	cancelInstallOverlay() {
		if (this.documentStopped) return;
		if (['completed', 'cancelled', 'error'].includes(this.stage)) {
			this.dismissResult();
			return;
		}
		this.overlayOpen = false;
		if (!this.supportsPreparedInstall && this.status === 'installing') {
			this.status = this.newVersion ? 'available' : 'idle';
			this.stage = 'preparing';
			this.nativeStarted = false;
		}
	}

	postpone(delay: MobilePostponeDelay, autoInstall: boolean) {
		if (this.documentStopped) return;
		this.clearPostponeTimer();

		let durationMs = 0;
		switch (delay) {
			case '1h':
				durationMs = 1 * 3600 * 1000;
				break;
			case '4h':
				durationMs = 4 * 3600 * 1000;
				break;
			case '8h':
				durationMs = 8 * 3600 * 1000;
				break;
			case '24h':
				durationMs = 24 * 3600 * 1000;
				break;
			case 'never':
				durationMs = -1;
				break;
		}

		const until = durationMs < 0 ? -1 : Date.now() + durationMs;
		const effectiveAuto = delay === 'never' || this.isStoreManaged ? false : autoInstall;
		const cfg: PostponeConfig = {
			buildKey: this.currentBuildKey,
			until,
			autoInstall: effectiveAuto,
			delay
		};
		this.savePostponeConfig(cfg);
		this.dialogOpen = false;

		if (durationMs > 0) {
			this.schedulePostponeTimer(durationMs);
		}
	}

	private schedulePostponeTimer(ms: number) {
		if (this.documentStopped) return;
		this.clearPostponeTimer();
		const buildKey = this.currentBuildKey;
		const safeDelay = Math.max(0, Math.min(ms, 2147483647));
		this.postponeTimer = setTimeout(() => {
			if (this.documentStopped) return;
			this.postponeTimer = null;
			if (buildKey !== this.currentBuildKey) return;
			void this.check(false);
		}, safeDelay);
	}
}

export const mobileUpdater = new MobileUpdater();
