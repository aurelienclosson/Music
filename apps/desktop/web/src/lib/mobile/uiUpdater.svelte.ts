/**
 * Signed Minisign Android OTA UI updater (`lib/mobile/uiUpdater.svelte.ts`).
 * Checks every 5 minutes while visible and on throttled foreground wakeups, stages & verifies
 * signed UI bundles in the background without interrupting playback (`playbackBusy`), confirms
 * rendered document boot health via private nonce challenge, and prompts when ready while open.
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '#lib/shared/events.ts';
import { inTauri, isAndroid } from '#lib/shared/settings.ts';
import { player } from '#lib/shared/player.svelte.ts';
import { auth } from '#lib/shared/auth.svelte.ts';
import { mobileUpdater } from '#lib/mobile/updater.svelte.ts';

export const ANDROID_UI_DOCUMENT_RELEASE_ID = import.meta.env.VITE_SEAOW_ANDROID_UI_RELEASE_ID ?? 'embedded';
const DOCUMENT_UI_VERSION = import.meta.env.VITE_SEAOW_ANDROID_UI_VERSION ?? 'embedded';
const CHECK_INTERVAL = 5 * 60_000;
const FOREGROUND_THROTTLE_MS = 60_000;
export type UiUpdatePhase = 'idle' | 'checking' | 'available' | 'downloading' | 'ready' | 'applying' | 'error';
export interface UiRelease {
	version: string; releaseId: string; sequence: number; totalBytes: number; totalFiles: number;
}
export interface UiUpdateState {
	supported: boolean; revision: number; phase: UiUpdatePhase;
	currentUiVersion: string; currentReleaseId: string | null; nativeVersion: string; nativeVersionCode: number;
	available?: UiRelease | null;
	downloadedBytes: number; totalBytes: number; completedFiles: number; totalFiles: number;
	error?: string | null;
}
const count = (value: unknown): number => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : 0;
const text = (value: unknown, fallback = ''): string => typeof value === 'string' && value.length <= 200 ? value : fallback;
function initialDocumentToken(): string {
	if (!inTauri || !isAndroid || typeof window === 'undefined') return '';
	try { return new URL(window.location.href).searchParams.get('__ui_document') ?? ''; } catch { return ''; }
}
function errorCode(error: unknown, fallback = 'ui_update_failed'): string {
	const value = typeof error === 'string' ? error : error && typeof error === 'object' && 'message' in error ? error.message : '';
	return typeof value === 'string' && /^ui_[a-z0-9_]{1,96}$/.test(value) ? value : fallback;
}

export function getMobileUiUpdateCopy(locale: string) {
	return /^fr(?:-|$)/i.test(locale) ? {
		title: 'Mise à jour de Seaow Music', section: 'Mises à jour', nativeSection: 'Mises à jour',
		hint: 'Recherche et installation automatiques au démarrage.',
		current: 'Version actuelle', native: 'Application', embedded: '1.0.0',
		idle: 'Seaow Music est à jour (recherche automatique activée).', checking: 'Recherche d’une mise à jour…', available: 'Une nouvelle mise à jour est disponible.',
		downloading: 'Téléchargement de la mise à jour', verifying: 'Vérification des fichiers…',
		ready: 'Mise à jour prête', readyHint: 'La mise à jour est téléchargée et vérifiée. Relancez pour l’appliquer.',
		applying: 'Application de la mise à jour…', applyingHint: 'La file d’attente est sauvegardée et la lecture est mise en pause.',
		failed: 'La mise à jour n’a pas abouti.',
		check: 'Vérifier maintenant', download: 'Mettre à jour', activate: 'Relancer pour appliquer',
		cancel: 'Annuler la mise à jour', cancelling: 'Annulation…', retry: 'Réessayer', close: 'Fermer', show: 'Voir la mise à jour',
		restart: 'Fermez puis rouvrez Seaow Music pour continuer.',
		apkBusy: 'Terminez d’abord la mise à jour Android en cours.', accountBusy: 'Terminez d’abord la connexion ou le changement de compte.',
		errors: { network: 'Connexion indisponible. Vérifiez le réseau puis réessayez.', integrity: 'La signature ou les fichiers n’ont pas pu être vérifiés. La version actuelle est conservée.',
			incompatible: 'Cette mise à jour nécessite une autre version de l’application Android.', storage: 'Le stockage disponible ou les limites du téléchargement ne permettent pas cette mise à jour.',
			cancelled: 'La mise à jour a été annulée. Vous pourrez la relancer ici.', boot: 'Le nouveau chargement n’a pas pu être confirmé. La version de récupération reste disponible.', generic: 'Réessayez la vérification depuis cet écran.' },
		files: (got: number, total: number) => `${got} / ${total} fichiers`
	} : {
		title: 'Seaow Music update', section: 'Updates', nativeSection: 'Updates',
		hint: 'Automatic check and update on startup.',
		current: 'Current version', native: 'Application', embedded: '1.0.0',
		idle: 'Seaow Music is up to date (automatic checks enabled).', checking: 'Checking for updates…', available: 'A new update is available.',
		downloading: 'Downloading update', verifying: 'Verifying files…',
		ready: 'Update ready', readyHint: 'The update has been downloaded and verified. Reload to apply it.',
		applying: 'Applying update…', applyingHint: 'Your queue is saved and playback is paused.',
		failed: 'The update could not be completed.',
		check: 'Check now', download: 'Update now', activate: 'Reload to apply',
		cancel: 'Cancel update', cancelling: 'Cancelling…', retry: 'Retry', close: 'Close', show: 'View update',
		restart: 'Close and reopen Seaow Music to continue.',
		apkBusy: 'Finish the Android update currently in progress first.', accountBusy: 'Finish signing in or switching accounts first.',
		errors: { network: 'Connection unavailable. Check your network and retry.', integrity: 'The signature or files could not be verified. Your current version is kept.',
			incompatible: 'This update needs another version of the Android application.', storage: 'Available storage or download limits do not allow this update.',
			cancelled: 'The update was cancelled. You can start it again here.', boot: 'The new version could not be confirmed. The recovery version remains available.', generic: 'Try checking again from this screen.' },
		files: (got: number, total: number) => `${got} / ${total} files`
	};
}

export function mobileUiUpdateErrorMessage(code: string | null | undefined, locale: string): string {
	const copy = getMobileUiUpdateCopy(locale);
	const key = /signature|integrity|digest|hash|corrupt|authentic/.test(code ?? '') ? 'integrity'
		: /incompatible|compatibility|capability|unsupported|native_version|abi/.test(code ?? '') ? 'incompatible'
		: /storage|space|too_large|size_limit|quota/.test(code ?? '') ? 'storage'
		: /network|offline|http|fetch|download/.test(code ?? '') ? 'network'
		: /cancel/.test(code ?? '') ? 'cancelled' : /boot|document|health/.test(code ?? '') ? 'boot' : 'generic';
	return copy.errors[key];
}

class MobileUiUpdater {
	state = $state.raw<UiUpdateState>({ supported: false, revision: -1, phase: 'idle', currentUiVersion: DOCUMENT_UI_VERSION,
		currentReleaseId: null, nativeVersion: '', nativeVersionCode: 0, downloadedBytes: 0, totalBytes: 0, completedFiles: 0, totalFiles: 0 });
	dialogOpen = $state(false);
	checked = $state(false);
	// Capture before the layout mounts or a client-side route can replace the URL.
	private readonly documentToken = initialDocumentToken();
	private bootPending = $state(Boolean(this.documentToken));
	private action = $state<'check' | 'download' | 'cancel' | 'activate' | null>(null);
	private localError = $state<string | null>(null);
	private initialized = false;
	private lifecycle = 0;
	private request = 0;
	private lastRevision = -1;
	private lastAttempt: number | undefined;
	private stopListener: (() => void) | undefined;
	private stopEvents: (() => void) | undefined;
	private autoTimer: ReturnType<typeof setTimeout> | undefined;
	private bootTimer: ReturnType<typeof setTimeout> | undefined;
	private cancelBootWait: (() => void) | undefined;
	private setup: Promise<void> | undefined;
	private bootConfirmation: Promise<boolean> | undefined;
	private bootConfirmed = false;
	private activeCommand: Promise<boolean> | undefined;
	private beforeActivate: (() => void | Promise<void>) | undefined;
	private departing = $state(false);
	private startupAutoPending = false;
	private autoApplyWhenBootConfirmed = false;
	private userCancelledAuto = false;
	private autoFailedReleaseId: string | null = null;
	restartRequired = $state(false);

	get supported() { return this.state.supported; }
	get bootNavigationLocked() { return this.bootPending; }
	get phase(): UiUpdatePhase {
		if (this.restartRequired) return 'error';
		if (this.departing) return 'applying';
		if (this.state.phase === 'applying') return 'applying';
		if (this.localError) return 'error';
		if (this.action === 'check') return 'checking';
		if (this.action === 'download' && this.state.phase !== 'ready') return 'downloading';
		return this.state.phase;
	}
	get error() { return this.localError ?? this.state.error; }
	get cancelling() { return this.action === 'cancel'; }
	get activating() { return this.departing || this.action === 'activate' || this.state.phase === 'applying'; }
	get apkBusy() { return mobileUpdater.status === 'installing' || mobileUpdater.status === 'checking' || mobileUpdater.confirmingInstall || mobileUpdater.requestingConfirmation; }
	get accountBusy() { return auth.busy || auth.switching; }
	private get playbackBusy() { return Boolean(player.playing || player.loading || player.buffering); }
	get busy() { return ['checking', 'downloading', 'applying'].includes(this.phase) || this.cancelling || this.action === 'activate'; }
	get totalBytes() { return this.state.totalBytes || this.state.available?.totalBytes || 0; }
	get totalFiles() { return this.state.totalFiles || this.state.available?.totalFiles || 0; }
	get verifying() { return this.phase === 'downloading' && this.totalBytes > 0 && this.state.downloadedBytes >= this.totalBytes; }
	get percent() { return ['ready', 'applying'].includes(this.phase) ? 100 : this.totalBytes ? Math.min(99, Math.max(0, Math.round(this.state.downloadedBytes * 100 / this.totalBytes))) : 0; }

	private current(lifecycle: number, request?: number) { return this.initialized && this.lifecycle === lifecycle && (request === undefined || request === this.request); }
	private apply(value: unknown): boolean {
		if (!value || typeof value !== 'object') return false;
		const next = value as UiUpdateState;
		if (next.supported !== true || !Number.isSafeInteger(next.revision) || next.revision < 0 || next.revision < this.lastRevision
			|| !['idle', 'checking', 'available', 'downloading', 'ready', 'applying', 'error'].includes(next.phase)) return false;
		this.lastRevision = next.revision;
		const available = next.available && typeof next.available === 'object' ? {
			version: text(next.available.version), releaseId: text(next.available.releaseId), sequence: count(next.available.sequence),
			totalBytes: count(next.available.totalBytes), totalFiles: count(next.available.totalFiles)
		} : null;
		this.state = { supported: true, revision: next.revision, phase: next.phase, currentUiVersion: text(next.currentUiVersion, DOCUMENT_UI_VERSION),
			currentReleaseId: typeof next.currentReleaseId === 'string' ? text(next.currentReleaseId) : null,
			nativeVersion: text(next.nativeVersion), nativeVersionCode: count(next.nativeVersionCode), available,
			downloadedBytes: Math.min(count(next.downloadedBytes), count(next.totalBytes) || count(next.downloadedBytes)),
			totalBytes: count(next.totalBytes), completedFiles: Math.min(count(next.completedFiles), count(next.totalFiles)), totalFiles: count(next.totalFiles),
			error: next.phase === 'error' ? errorCode(next.error) : null };
		this.localError = null;
		return true;
	}

	init(): () => void {
		if (!inTauri || !isAndroid || this.initialized || typeof window === 'undefined') return () => {};
		this.initialized = true;
		const lifecycle = ++this.lifecycle;
		this.lastRevision = -1;
		this.bootConfirmed = false;
		this.bootPending = Boolean(this.documentToken);
		this.localError = null;
		this.departing = false;
		this.startupAutoPending = true;
		this.autoApplyWhenBootConfirmed = false;
		this.userCancelledAuto = false;
		this.autoFailedReleaseId = null;
		this.restartRequired = false;
		this.state = { ...this.state, supported: false };
		this.setup = (async () => {
			try {
				const stop = await listen<UiUpdateState>('seaow://ui-update', ({ payload }) => { if (this.current(lifecycle) && !this.departing) this.apply(payload); });
				if (!this.current(lifecycle) || this.departing) { await stop(); return; }
				this.stopListener = stop;
				await this.refresh(lifecycle);
				if (!this.current(lifecycle) || this.departing) return;
				if (!this.supported) { this.bootPending = false; return; }
				const check = () => {
					if (this.departing || document.visibilityState === 'hidden' || navigator.onLine === false) return;
					if (this.apkBusy || this.accountBusy || mobileUpdater.dialogOpen || mobileUpdater.overlayOpen) {
						this.scheduleCheck(lifecycle, 30000);
					} else if (this.lastAttempt === undefined || Date.now() - this.lastAttempt >= FOREGROUND_THROTTLE_MS) {
						void this.check(false, true);
						this.scheduleCheck(lifecycle, CHECK_INTERVAL);
					}
				};
				const onVisibility = () => {
					if (document.visibilityState === 'visible') check();
				};
				window.addEventListener('focus', check);
				window.addEventListener('online', check);
				document.addEventListener?.('visibilitychange', onVisibility);
				this.stopEvents = () => {
					window.removeEventListener('focus', check);
					window.removeEventListener('online', check);
					document.removeEventListener?.('visibilitychange', onVisibility);
				};
				// Startup automatic update: check right away (or apply immediately once boot is confirmed if already staged).
				if (this.state.phase === 'ready') {
					this.startupAutoPending = false;
					void this.maybeAutoActivate(lifecycle);
				}
				this.scheduleCheck(lifecycle, 800);
			} catch {
				if (this.current(lifecycle) && !this.supported) this.bootPending = false;
			}
		})();
		return () => { if (this.lifecycle === lifecycle) this.destroy(); };
	}
	private scheduleCheck(lifecycle: number, delay: number) {
		clearTimeout(this.autoTimer);
		if (this.departing) return;
		this.autoTimer = setTimeout(() => {
			if (!this.current(lifecycle) || this.departing) return;
			const blocked = this.apkBusy || this.accountBusy || mobileUpdater.dialogOpen || mobileUpdater.overlayOpen;
			const foreground = document.visibilityState !== 'hidden' && navigator.onLine !== false;
			if (!blocked && foreground) void this.check(false);
			const next = !foreground || this.busy || this.phase === 'ready' ? CHECK_INTERVAL : blocked ? 30000
				: this.lastAttempt === undefined ? CHECK_INTERVAL : Math.max(1000, CHECK_INTERVAL - (Date.now() - this.lastAttempt));
			this.scheduleCheck(lifecycle, next);
		}, delay);
	}
	destroy() {
		this.initialized = false; this.lifecycle++; this.request++;
		this.bootPending = false;
		this.startupAutoPending = false;
		this.autoApplyWhenBootConfirmed = false;
		void this.releaseSubscriptions().catch(() => undefined);
		this.bootConfirmation = undefined; this.activeCommand = undefined; this.action = null;
	}
	private async releaseSubscriptions(): Promise<void> {
		clearTimeout(this.autoTimer); clearTimeout(this.bootTimer);
		this.cancelBootWait?.(); this.cancelBootWait = undefined;
		const stopEvents = this.stopEvents, stopListener = this.stopListener;
		this.stopEvents = undefined; this.stopListener = undefined;
		const results = await Promise.allSettled([stopEvents, stopListener].map(async stop => { await stop?.(); }));
		if (results.some(result => result.status === 'rejected')) throw new Error('ui_document_cleanup');
	}
	/** The owner must release the old document without destroying this in-flight handoff. */
	setBeforeActivate(prepare: () => void | Promise<void>): () => void {
		this.beforeActivate = prepare;
		return () => { if (this.beforeActivate === prepare) this.beforeActivate = undefined; };
	}
	private async refresh(lifecycle: number) {
		const state = await invoke<unknown>('ui_update_state');
		if (this.current(lifecycle)) this.apply(state);
	}
	private command(name: string, action: 'check' | 'download' | 'cancel' | 'activate', show: boolean, options: { autoFlow?: boolean } = {}): Promise<boolean> {
		const lifecycle = this.lifecycle, request = ++this.request;
		this.action = action; this.localError = null;
		if (show) this.dialogOpen = true;
		const pending = (async () => {
			try {
				const result = await invoke<unknown>(name);
				if (!this.current(lifecycle, request)) return false;
				if (!this.apply(result)) await this.refresh(lifecycle);
				if (action === 'check') {
					this.checked = true;
					const isStartup = Boolean(options.autoFlow) && this.startupAutoPending;
					if (options.autoFlow) this.startupAutoPending = false;
					if (this.state.phase === 'available' && !mobileUpdater.dialogOpen && !mobileUpdater.overlayOpen) {
						if (options.autoFlow) {
							void this.runAutoUpdateFlow(lifecycle, isStartup);
						} else if (show) {
							this.dialogOpen = true;
						}
					} else if (this.state.phase === 'ready' && isStartup && !mobileUpdater.dialogOpen && !mobileUpdater.overlayOpen) {
						void this.maybeAutoActivate(lifecycle);
					}
				}
				return this.current(lifecycle, request);
			} catch (error) {
				if (!this.current(lifecycle, request)) return false;
				if (action !== 'activate' || this.state.phase !== 'applying') this.localError = errorCode(error);
				return false;
			} finally {
				if (this.current(lifecycle, request)) { this.action = null; this.activeCommand = undefined; }
			}
		})();
		this.activeCommand = pending;
		return pending;
	}
	private async maybeAutoActivate(lifecycle: number): Promise<boolean> {
		if (!this.current(lifecycle) || this.departing || this.userCancelledAuto) return false;
		if (this.phase !== 'ready' || this.apkBusy || this.accountBusy || this.playbackBusy || !this.beforeActivate) return false;
		if (this.bootPending) {
			this.autoApplyWhenBootConfirmed = true;
			return false;
		}
		this.autoApplyWhenBootConfirmed = false;
		const releaseId = this.state.available?.releaseId ?? null;
		if (releaseId && releaseId === this.autoFailedReleaseId) return false;
		const activated = await this.activate();
		if (!activated && releaseId) this.autoFailedReleaseId = releaseId;
		return activated;
	}
	private async runAutoUpdateFlow(lifecycle: number, autoApply: boolean): Promise<void> {
		if (!this.current(lifecycle) || this.departing || this.userCancelledAuto) return;
		if (this.apkBusy || this.accountBusy || mobileUpdater.dialogOpen || mobileUpdater.overlayOpen) return;
		if (this.state.phase !== 'available') return;
		const releaseId = this.state.available?.releaseId ?? null;
		if (releaseId && releaseId === this.autoFailedReleaseId) return;
		// Wait for the check command's finally block to clear activeCommand/action.
		await Promise.resolve();
		if (!this.current(lifecycle) || this.departing || this.userCancelledAuto || this.phase !== 'available') return;
		// Always download OTA UI updates silently in the background without popping up an interruptive dialog.
		const downloaded = await this.command('ui_update_download', 'download', false);
		if (!this.current(lifecycle) || this.departing || this.userCancelledAuto) return;
		if (!downloaded) {
			if (releaseId) this.autoFailedReleaseId = releaseId;
			return;
		}
		if (autoApply) {
			await this.maybeAutoActivate(lifecycle);
		} else if (!this.bootPending && (this.phase as UiUpdatePhase) === 'ready' && !mobileUpdater.dialogOpen && !mobileUpdater.overlayOpen) {
			this.dialogOpen = true;
		}
	}
	check(manual = false, foreground = false): Promise<boolean> {
		if (!this.initialized || !this.supported || this.departing || this.apkBusy || this.accountBusy || this.cancelling || this.action === 'activate' || ['downloading', 'ready', 'applying'].includes(this.phase)) return Promise.resolve(false);
		if (this.action === 'check' && this.activeCommand) { if (manual) this.dialogOpen = true; return this.activeCommand; }
		if (!manual && (mobileUpdater.dialogOpen || mobileUpdater.overlayOpen)) return Promise.resolve(false);
		const minGap = foreground ? FOREGROUND_THROTTLE_MS : CHECK_INTERVAL;
		if (!manual && this.lastAttempt !== undefined && Date.now() - this.lastAttempt < minGap) return Promise.resolve(false);
		this.lastAttempt = Date.now();
		return this.command('ui_update_check', 'check', manual, { autoFlow: !manual });
	}
	download(): Promise<boolean> {
		if (this.action === 'download' && this.activeCommand) return this.activeCommand;
		if (!this.initialized || !this.supported || this.departing || this.apkBusy || this.accountBusy || this.busy || this.phase !== 'available') return Promise.resolve(false);
		return this.command('ui_update_download', 'download', true);
	}
	async downloadAndApply(): Promise<boolean> {
		this.userCancelledAuto = false;
		this.autoFailedReleaseId = null;
		const downloaded = await this.download();
		if (!downloaded || this.userCancelledAuto || this.phase !== 'ready') return downloaded;
		return this.activate();
	}
	async checkAndApply(): Promise<'updated' | 'idle' | 'error'> {
		if (!this.initialized || !this.supported || this.departing || this.apkBusy || this.accountBusy) return 'idle';
		this.userCancelledAuto = false;
		this.autoFailedReleaseId = null;
		const initialPhase = this.phase;
		if (initialPhase === 'ready') return (await this.activate()) ? 'updated' : 'error';
		if (initialPhase === 'available') return (await this.downloadAndApply()) ? 'updated' : 'error';
		this.lastAttempt = Date.now();
		const ok = await this.command('ui_update_check', 'check', false, { autoFlow: false });
		if (!ok) return 'error';
		const afterPhase: UiUpdatePhase = this.phase;
		if (afterPhase === 'available') return (await this.downloadAndApply()) ? 'updated' : 'error';
		if (afterPhase === 'ready') return (await this.activate()) ? 'updated' : 'error';
		return 'idle';
	}
	cancel(): Promise<boolean> {
		if (this.cancelling && this.activeCommand) return this.activeCommand;
		if (!this.initialized || !this.supported || this.departing || !['checking', 'downloading', 'ready'].includes(this.phase) || this.action === 'activate') return Promise.resolve(false);
		this.userCancelledAuto = true;
		this.startupAutoPending = false;
		this.autoApplyWhenBootConfirmed = false;
		this.lastAttempt = Date.now();
		return this.command('ui_update_cancel', 'cancel', true);
	}
	async activate(): Promise<boolean> {
		if (!this.initialized || !this.supported || this.departing || this.apkBusy || this.accountBusy || this.busy || this.phase !== 'ready') return false;
		const prepare = this.beforeActivate;
		if (!prepare) { this.localError = 'ui_activation_unprepared'; return false; }
		const lifecycle = this.lifecycle, request = ++this.request;
		let nativeRequested = false;
		this.action = 'activate'; this.dialogOpen = true;
		try {
			await player.flushSave();
			if (!this.current(lifecycle, request) || this.apkBusy || this.accountBusy) return false;
			if (player.playing) player.toggle();
			this.departing = true;
			await prepare();
			await this.releaseSubscriptions();
			if (!this.current(lifecycle, request)) return false;
			if (this.apkBusy || this.accountBusy) throw new Error('ui_document_cleanup');
			nativeRequested = true;
			const reply = await invoke<unknown>('ui_update_activate');
			if (!this.current(lifecycle, request)) return false;
			if (!this.apply(reply)) await this.refresh(lifecycle);
			if (!this.current(lifecycle, request)) return false;
			if (this.state.phase === 'applying') return true;
			this.restartRequired = true; this.localError = 'ui_restart_required';
			return false;
		} catch (error) {
			if (!this.current(lifecycle, request)) return false;
			if (!this.departing) { this.localError = 'ui_activation_failed'; return false; }
			try { await this.releaseSubscriptions(); } catch { /* The stopped document must not resume. */ }
			if (nativeRequested && !errorCode(error, '')) {
				try { await this.refresh(lifecycle); } catch { return false; }
				if (!this.current(lifecycle, request)) return false;
				if (this.state.phase === 'applying') return true;
			}
			this.restartRequired = true; this.localError = 'ui_restart_required';
			return false;
		} finally { if (this.current(lifecycle, request)) this.action = null; }
	}
	open() { if (this.supported) this.dialogOpen = true; }
	close() { if (!this.departing && this.phase !== 'applying' && this.action !== 'activate') this.dialogOpen = false; }
	async retry() { if (await this.check(true)) { if (this.phase === 'available') await this.download(); } }

	/** Called by the actual layout only after ready, tick and a rendered frame. */
	confirmBootAfterRender(): Promise<boolean> {
		if (this.bootConfirmed) return Promise.resolve(true);
		if (this.bootConfirmation) return this.bootConfirmation;
		const lifecycle = this.lifecycle;
		this.bootConfirmation = (async () => {
			await this.setup;
			if (!this.current(lifecycle) || this.departing || !this.supported) return false;
			const documentToken = this.documentToken;
			if (!documentToken) return false;
			const deadline = Date.now() + 15000;
			while (this.current(lifecycle) && !this.departing && Date.now() <= deadline) {
				try {
					const info = await invoke<{ releaseId: string; bootToken: string | null } | null>('ui_update_boot_info', { releaseId: ANDROID_UI_DOCUMENT_RELEASE_ID, documentToken });
					if (!this.current(lifecycle) || this.departing || Date.now() > deadline || !info || info.releaseId !== ANDROID_UI_DOCUMENT_RELEASE_ID) return false;
					if (info.bootToken === null) {
						this.bootConfirmed = true; this.bootPending = false;
						if (this.state.phase === 'ready' && (this.startupAutoPending || this.autoApplyWhenBootConfirmed)) {
							this.startupAutoPending = false;
							this.autoApplyWhenBootConfirmed = false;
							void this.maybeAutoActivate(lifecycle);
						}
						return true;
					}
					if (typeof info.bootToken !== 'string' || !info.bootToken) return false;
					const confirmed = await invoke('ui_update_confirm_boot', { releaseId: ANDROID_UI_DOCUMENT_RELEASE_ID, bootToken: info.bootToken });
					if (confirmed === false) return false;
					if (!this.current(lifecycle) || this.departing) return false;
					this.bootConfirmed = true;
					this.bootPending = false;
					if (this.state.phase === 'ready' && (this.startupAutoPending || this.autoApplyWhenBootConfirmed)) {
						this.startupAutoPending = false;
						this.autoApplyWhenBootConfirmed = false;
						void this.maybeAutoActivate(lifecycle);
					}
					return true;
				} catch (error) {
					if (errorCode(error) !== 'ui_boot_document_pending' || Date.now() + 500 > deadline) return false;
					const waited = await new Promise<boolean>(resolve => {
						this.cancelBootWait = () => resolve(false);
						this.bootTimer = setTimeout(() => { this.cancelBootWait = undefined; resolve(true); }, 500);
					});
					if (!waited) return false;
				}
			}
			return false;
		})();
		return this.bootConfirmation;
	}
}

export const mobileUiUpdater = new MobileUiUpdater();
