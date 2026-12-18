import { inTauri, isAndroid } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import { t } from '#lib/shared/i18n.svelte.ts';

export type PostponeDelay = '1h' | '4h' | '8h' | '24h' | 'never';
export type UpdateStatus = 'idle' | 'checking' | 'none' | 'available' | 'installing' | 'failed';
export type UpdateStage = 'preparing' | 'downloading' | 'installing';

interface PostponeConfig {
	version: string;
	until: number; // timestamp in ms (Infinity for manual)
	autoInstall: boolean;
	delay: PostponeDelay;
}

const STORAGE_KEY = 'seaow:update_postpone';

class Updater {
	status = $state<UpdateStatus>('idle');
	stage = $state<UpdateStage>('preparing');
	newVersion = $state<string>('');
	releaseNotes = $state<string | null>(null);
	dialogOpen = $state<boolean>(false);
	downloadPercent = $state<number>(0);

	// Delay dropdown selection in dialog
	selectedDelay = $state<PostponeDelay>('4h');
	autoInstallOnDue = $state<boolean>(true);

	private postponeTimer: ReturnType<typeof setTimeout> | null = null;
	private unlisten: (() => void) | null = null;

	init() {
		if (!inTauri || isAndroid) return;

		// Listen to download progress from backend
		void this.setupEventListener();

		// Check on launch after a gentle 10 second delay
		setTimeout(() => {
			void this.check(false);
		}, 10000);

		// Periodic background check every 4 hours
		setInterval(() => {
			void this.check(false);
		}, 4 * 3600 * 1000);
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
			if (cfg) {
				localStorage.setItem(STORAGE_KEY, JSON.stringify(cfg));
			} else {
				localStorage.removeItem(STORAGE_KEY);
			}
		} catch {}
	}

	async check(manual = false): Promise<boolean> {
		if (!inTauri) {
			if (manual) this.status = 'none';
			return false;
		}
		if (this.status === 'checking' || this.status === 'installing') return false;

		this.status = 'checking';
		try {
			const { invoke } = await import('@tauri-apps/api/core');
			const found = await invoke<{ version: string; notes?: string } | null>('update_check');

			if (found && found.version) {
				this.newVersion = found.version;
				this.releaseNotes = found.notes ?? null;
				this.status = 'available';

				// If this was checked manually from Settings, always open dialog
				if (manual) {
					this.dialogOpen = true;
					return true;
				}

				// Automatic check: see if postponed
				const cfg = this.getPostponeConfig();
				const now = Date.now();

				if (cfg && cfg.version === found.version) {
					if (cfg.delay === 'never') {
						return false;
					}
					if (typeof cfg.until === 'number' && now < cfg.until) {
						// Still postponed! Schedule timer if not already scheduled
						this.schedulePostponeTimer(cfg.until - now, cfg.autoInstall);
						return false;
					} else {
						// Postponement elapsed!
						if (cfg.autoInstall) {
							// Perform automatic update!
							void this.install();
							return true;
						}
					}
				}

				// Otherwise, open the update popup!
				this.dialogOpen = true;
				return true;
			} else {
				this.status = 'none';
				return false;
			}
		} catch (e) {
			console.warn('Update check failed:', e);
			this.status = 'failed';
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
		// Close modal dialog so the full-window Discord-style UpdateScreen takes over cleanly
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
		const effectiveAuto = delay === 'never' ? false : autoInstall;
		const cfg: PostponeConfig = {
			version: this.newVersion,
			until,
			autoInstall: effectiveAuto,
			delay
		};
		this.savePostponeConfig(cfg);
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
