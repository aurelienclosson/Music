// The signed-in account, as the Rust side (auth.rs) reports it. Seaow Music never handles a password:
// signing in happens on Google's pages in a separate window. Playback needs YouTube Premium; when
// it is refused, `gate` says why and PlayGate.svelte explains it.

import { api } from '#lib/shared/api.ts';
import { library } from '#lib/shared/library.svelte.ts';
import { hasTauri, inPreview, inTauri, isAndroid } from '#lib/shared/settings.ts';

export type Plan = 'premium' | 'free' | 'unknown';
export type Gate = 'signin' | 'premium';

export interface AuthInfo {
	signedIn: boolean;
	plan: Plan;
	name: string;
	avatar: string | null;
	/** The active account's YouTube Music profile, when the service exposes one. */
	channelId?: string | null;
}

async function ensureAndroidAuthListeners(): Promise<void> {
	if (!isAndroid) return;
	const webAudio = await import('#lib/mobile/webAudioEngine.ts');
	await webAudio.initWebAudioEngine?.();
}

class Account {
	/** The first answer from the Rust side has arrived. */
	ready = $state(false);
	signedIn = $state(false);
	plan = $state<Plan>('unknown');
	name = $state('');
	avatar = $state<string | null>(null);
	channelId = $state<string | null>(null);
	/** The sign-in or account switch window is open. */
	busy = $state(false);
	/** Desktop could not open the sign-in window, or Android sign-in failed; the existing session is kept. */
	loginError = $state(false);
	private loginRequest = 0;
	private switchTimer: ReturnType<typeof setTimeout> | undefined;
	/** Account switching is specifically in progress. */
	switching = $state(false);
	/** Set when playback was refused: what is missing. */
	gate = $state<Gate | null>(null);
	/** Increments whenever the authenticated identity changes. */
	epoch = $state(0);

	/** Signed in with an account that is not known to lack Premium. */
	get allowed() {
		return this.signedIn && this.plan !== 'free';
	}

	/** What the preview window shows: the real account when there is one, or the demo account. */
	private async followForPreview() {
		const demo: AuthInfo = { signedIn: true, plan: 'premium', name: 'Seaow', avatar: null };
		try {
			const { invoke } = await import('@tauri-apps/api/core');
			const { listen } = await import('#lib/shared/events.ts');
			const show = (info: AuthInfo) => this.apply(info.signedIn ? info : demo);
			await listen<AuthInfo>('seaow://auth', ({ payload }) => show(payload));
			show(await invoke<AuthInfo>('auth_state'));
		} catch {
			this.apply(demo);
		}
	}

	async init() {
		if (inPreview && hasTauri) return this.followForPreview();
		if (!inTauri) {
			// A browser has no account: the demo one stands in.
			this.apply({ signedIn: true, plan: 'premium', name: 'Seaow', avatar: null });
			return;
		}
		const request = this.loginRequest;
		const { listen } = await import('#lib/shared/events.ts');
		await listen<AuthInfo>('seaow://auth', ({ payload }) => {
			if (!this.busy && !this.switching && !this.loginError && this.isSameSession(payload)) {
				return;
			}
			const wasSwitching = this.switching;
			this.clearSwitchTimer();
			this.busy = false;
			this.switching = false;
			this.apply(payload, wasSwitching);
		});
		if (request !== this.loginRequest) return;
		try {
			const { invoke } = await import('@tauri-apps/api/core');
			if (isAndroid) {
				const webAudio = await import('#lib/mobile/webAudioEngine.ts');
				await webAudio.initWebAudioEngine?.().catch(() => undefined);
				if (request !== this.loginRequest) return;
				const cookieHeader = await webAudio.refreshAndroidAuthCookies();
				if (request !== this.loginRequest) return;
				if (cookieHeader) {
					try {
						const info = await invoke<AuthInfo>('auth_mobile_cookies', { cookieHeader, cookieScopeVersion: 1, refreshOnly: true });
						if (request === this.loginRequest) this.apply(info);
						return;
					} catch {
						if (request !== this.loginRequest) return;
					}
				}
			}
			if (request !== this.loginRequest) return;
			const info = await invoke<AuthInfo>('auth_refresh');
			if (request === this.loginRequest) this.apply(info);
		} catch {
			if (request === this.loginRequest) this.ready = true;
		}
	}

	private clearSwitchTimer() {
		if (this.switchTimer !== undefined) {
			clearTimeout(this.switchTimer);
			this.switchTimer = undefined;
		}
	}

	private normalizeChannelId(info: AuthInfo): string | null {
		return info.signedIn && typeof info.channelId === 'string' && /^UC[A-Za-z0-9_-]{22}$/.test(info.channelId) ? info.channelId : null;
	}

	private isSameSession(info: AuthInfo): boolean {
		const channelId = this.normalizeChannelId(info);
		return (
			this.ready &&
			info.signedIn === this.signedIn &&
			info.plan === this.plan &&
			info.name === this.name &&
			info.avatar === this.avatar &&
			channelId === this.channelId
		);
	}

	private apply(info: AuthInfo, wasSwitching = false) {
		this.clearSwitchTimer();
		this.loginRequest += 1;
		this.loginError = false;
		const channelId = this.normalizeChannelId(info);
		const identityChanged =
			wasSwitching ||
			(this.ready &&
				(info.signedIn !== this.signedIn ||
					(info.signedIn && (info.name !== this.name || info.avatar !== this.avatar || Boolean(this.channelId && channelId && this.channelId !== channelId)))));

		if (identityChanged) {
			api.clearCache();
			api.invalidate('home');
			this.epoch += 1;
		}

		// The account's playlists follow the sign-in: loaded when it appears, dropped when it goes.
		if (info.signedIn) {
			if (!this.signedIn || !this.ready || identityChanged) {
				library.clear();
				void library.load();
			}
		} else if (this.signedIn || !this.ready || wasSwitching) {
			library.clear();
			api.clearCache();
			api.invalidate('home');
		}
		this.signedIn = info.signedIn;
		this.plan = info.plan;
		this.name = info.name;
		this.avatar = info.avatar;
		this.channelId = channelId;
		this.ready = true;
	}

	applyExternal(info: AuthInfo) {
		if (!this.busy && !this.switching && !this.loginError && this.isSameSession(info)) {
			return;
		}
		const wasSwitching = this.switching;
		this.clearSwitchTimer();
		this.busy = false;
		this.switching = false;
		this.apply(info, wasSwitching);
	}

	failAndroidLogin(message?: string) {
		this.clearSwitchTimer();
		this.loginRequest += 1;
		if (message) console.warn('[auth] Android sign-in failed:', message);
		this.loginError = true;
		this.busy = false;
		this.switching = false;
	}

	cancelBusy() {
		this.clearSwitchTimer();
		this.loginRequest += 1;
		this.loginError = false;
		this.busy = false;
		this.switching = false;
	}

	async login() {
		if (!inTauri || this.busy) return;
		this.clearSwitchTimer();
		const request = ++this.loginRequest;
		this.busy = true;
		this.loginError = false;
		try {
			if (isAndroid && typeof ensureAndroidAuthListeners === 'function') {
				await ensureAndroidAuthListeners();
				if (request !== this.loginRequest) return;
			}
			const { invoke } = await import('@tauri-apps/api/core');
			await invoke('auth_login');
		} catch {
			if (request !== this.loginRequest) return;
			this.busy = false;
			this.loginError = true;
		}
	}

	async switchAccount() {
		if (!inTauri || this.busy) return;
		this.clearSwitchTimer();
		const request = ++this.loginRequest;
		this.busy = true;
		this.switching = true;
		// Safety timeout: reset switching state if window is closed or cancelled
		this.switchTimer = setTimeout(() => {
			this.switchTimer = undefined;
			if (request === this.loginRequest && this.switching) {
				this.busy = false;
				this.switching = false;
			}
		}, 45000);
		try {
			if (isAndroid && typeof ensureAndroidAuthListeners === 'function') {
				await ensureAndroidAuthListeners();
				if (request !== this.loginRequest) return;
			}
			const { invoke } = await import('@tauri-apps/api/core');
			await invoke('auth_switch');
		} catch (err) {
			if (request !== this.loginRequest) return;
			this.clearSwitchTimer();
			console.error('Failed to open account switch window:', err);
			this.busy = false;
			this.switching = false;
		}
	}

	async logout() {
		if (!inTauri || this.busy) return;
		this.clearSwitchTimer();
		this.loginRequest += 1;
		this.busy = true;
		try {
			const { invoke } = await import('@tauri-apps/api/core');
			api.clearCache();
			api.invalidate('home');
			this.apply(await invoke<AuthInfo>('auth_logout'));
		} finally {
			this.busy = false;
			this.switching = false;
		}
	}
}

export const auth = new Account();
