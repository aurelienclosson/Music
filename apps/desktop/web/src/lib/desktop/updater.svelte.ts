/**
 * Desktop Shadow Updater store (`lib/desktop/updater.svelte.ts`).
 * Polls for signed Minisign Desktop releases at launch (3s), every 5 minutes while open,
 * and on throttled foreground/network wakeups (`focus`, `online`, `visibilitychange`),
 * automatically surfacing the update modal unless explicitly postponed for that version.
 */

import { inTauri, isAndroid } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import { t } from '#lib/shared/i18n.svelte.ts';

export type PostponeDelay = '1h' | '4h' | '8h' | '24h' | 'never';
export type UpdateStatus = 'idle' | 'checking' | 'none' | 'available' | 'installing' | 'failed';
export type UpdateStage = 'preparing' | 'downloading' | 'installing';

interface PostponeConfig {
	version: string;
	until: number;
	autoInstall: boolean;
	delay: PostponeDelay;
}

const STORAGE_KEY = 'seaow:update_postpone';
const LAUNCH_CHECK_DELAY_MS = 3_000;
const PERIODIC_CHECK_INTERVAL_MS = 5 * 60_000;
const FOREGROUND_CHECK_THROTTLE_MS = 60_000;
const POSTPONE_DURATIONS_MS: Record<PostponeDelay, number> = {
	'1h': 1 * 3600 * 1000,
	'4h': 4 * 3600 * 1000,
	'8h': 8 * 3600 * 1000,
	'24h': 24 * 3600 * 1000,
	never: -1
};

class Updater {
	status = $state<UpdateStatus>('idle');
	stage = $state<UpdateStage>('preparing');
	newVersion = $state<string>('');
	releaseNotes = $state<string | null>(null);
	dialogOpen = $state<boolean>(false);
	downloadPercent = $state<number>(0);

	selectedDelay = $state<PostponeDelay>('4h');
	autoInstallOnDue = $state<boolean>(true);

	private postponeTimer: ReturnType<typeof setTimeout> | null = null;
	private unlisten: (() => void) | null = null;
	private initialized = false;
	private lastCheckAt = 0;

	init() {
		if (!inTauri || isAndroid || this.initialized) return;
		this.initialized = true;

		void this.setupEventListener();

		// Prompt launch check 3 seconds after startup
		setTimeout(() => {
			void this.check(false);
		}, LAUNCH_CHECK_DELAY_MS);

		// Live background polling every 5 minutes while the app stays open
		setInterval(() => {
			if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
			void this.check(false);
		}, PERIODIC_CHECK_INTERVAL_MS);

		const maybeCheckForeground = () => {
			if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
			if (typeof navigator !== 'undefined' && navigator.onLine === false) return;
			if (this.lastCheckAt > 0 && Date.now() - this.lastCheckAt >= FOREGROUND_CHECK_THROTTLE_MS) {
				void this.check(false);
			}
		};

		if (typeof window !== 'undefined') {
			window.addEventListener?.('focus', maybeCheckForeground);
			window.addEventListener?.('online', maybeCheckForeground);
		}
		if (typeof document !== 'undefined') {
			document.addEventListener?.('visibilitychange', () => {
				if (document.visibilityState === 'visible') maybeCheckForeground();
			});
		}
	}

	private async setupEventListener() {
		try {
			const { listen } = await import('#lib/shared/events.ts');
			const un = await listen<{ type: string; stage?: UpdateStage; got?: number; total?: number; percent?: number }>('seaow://update', (event) => {
				const p = event.payload;
				if (!p) return;
				if (p.type === 'stage' && p.stage) {
					this.stage = p.stage;
					if (p.stage === 'installing') this.downloadPercent = 100;
				} else if (p.type === 'progress') {
					this.stage = 'downloading';
					if (typeof p.percent === 'number') {
						this.downloadPercent = Math.min(100, Math.max(0, Math.round(p.percent)));
					} else if (p.total && p.total > 0 && typeof p.got === 'number') {
						this.downloadPercent = Math.min(100, Math.round((p.got / p.total) * 100));
					}
				}
			});
			this.unlisten = un;
		} catch (e) {
			console.warn('Failed to listen to seaow://update events:', e);
		}
	}

	private getPostponeConfig(): PostponeConfig | null {
		try {
			const raw = localStorage.getItem(STORAGE_KEY);
			if (!raw) return null;
			return JSON.parse(raw);
		} catch {
			return null;
		}
	}

	private savePostponeConfig(cfg: PostponeConfig | null) {
		try {
			if (cfg) localStorage.setItem(STORAGE_KEY, JSON.stringify(cfg));
			else localStorage.removeItem(STORAGE_KEY);
		} catch {}
	}

	async check(manual = false): Promise<boolean> {
		if (!inTauri) {
			if (manual) {
				this.status = 'none';
				toast.show(t('settings.upToDate'));
			}
			return false;
		}
		if (this.status === 'checking' || this.status === 'installing') return false;

		this.lastCheckAt = Date.now();
		this.status = 'checking';
		try {
			const { invoke } = await import('@tauri-apps/api/core');
			const found = await invoke<{ version: string; notes?: string } | null>('update_check');

			if (found && found.version) {
				this.newVersion = found.version;
				this.releaseNotes = found.notes ?? null;
				this.status = 'available';

				if (manual) {
					this.dialogOpen = true;
					return true;
				}

				const cfg = this.getPostponeConfig();
				const now = Date.now();

				if (cfg && cfg.version === found.version) {
					if (cfg.delay === 'never') {
						return false;
					}
					if (typeof cfg.until === 'number' && now < cfg.until) {
						this.schedulePostponeTimer(cfg.until - now, cfg.autoInstall);
						return false;
					}
					this.savePostponeConfig(null);
					if (cfg.autoInstall) {
						void this.install();
						return true;
					}
				} else if (cfg) {
					this.savePostponeConfig(null);
				}

				this.dialogOpen = true;
				return true;
			}

			this.status = 'none';
			if (manual) {
				toast.show(t('settings.upToDate'));
			}
			return false;
		} catch (e) {
			console.warn('Update check failed:', e);
			this.status = 'failed';
			if (manual) {
				toast.show(t('settings.updateFailed'));
			}
			return false;
		}
	}

	async install() {
		if (!inTauri || this.status === 'installing') return;
		if (this.postponeTimer) {
			clearTimeout(this.postponeTimer);
			this.postponeTimer = null;
		}
		this.status = 'installing';
		this.stage = 'preparing';
		this.downloadPercent = 0;
		this.dialogOpen = false;

		try {
			const { invoke } = await import('@tauri-apps/api/core');
			await invoke('update_install');
		} catch (e) {
			console.error('Update install failed:', e);
			this.status = 'failed';
			toast.show(t('settings.updateFailed'));
		}
	}

	postpone(delay: PostponeDelay, autoInstall: boolean) {
		if (this.postponeTimer) {
			clearTimeout(this.postponeTimer);
			this.postponeTimer = null;
		}

		const durationMs = POSTPONE_DURATIONS_MS[delay] ?? 0;
		const until = durationMs < 0 ? -1 : Date.now() + durationMs;
		const effectiveAuto = delay === 'never' ? false : autoInstall;
		this.savePostponeConfig({
			version: this.newVersion,
			until,
			autoInstall: effectiveAuto,
			delay
		});
		this.dialogOpen = false;

		if (durationMs > 0) {
			this.schedulePostponeTimer(durationMs, effectiveAuto);
		}
	}

	private schedulePostponeTimer(ms: number, autoInstall: boolean) {
		if (this.postponeTimer) clearTimeout(this.postponeTimer);
		const safeDelay = Math.min(ms, 2147483647);
		this.postponeTimer = setTimeout(() => {
			if (autoInstall) {
				void this.install();
			} else {
				this.dialogOpen = true;
			}
		}, safeDelay);
	}
}

export const updater = new Updater();
