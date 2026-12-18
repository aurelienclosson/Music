/**
 * Android WebView authentication cookie bridge and isolated JS challenge-solver dispatcher.
 * Keeps cookie-scope validation (`cookieScopeVersion === 1`, bounded header length, no CRLF/NUL)
 * and isolated WebWorker challenge solving cleanly decoupled from the dual-deck audio loop.
 */

import { invoke } from '@tauri-apps/api/core';
import { auth, type AuthInfo } from '#lib/shared/auth.svelte.ts';
import { MobileSolverWorker } from './solverWorker.ts';
import type { SolverRequestPayload } from './webAudioTypes.ts';

// Remote player code only executes outside the DOM/Tauri/Android bridge realm.
export const challengeSolver = new MobileSolverWorker(() => invoke<string>('solver_bundle'));

let cookieRefreshSequence = 0;
let cookieRefreshPending: { id: string; promise: Promise<string | null>; finish: (header: string | null) => void } | null = null;
let lastSolverErrorLogAt = 0;

/** Restore a previously selected account from the browser's Music-scoped jar, never a Google merge. */
export function refreshAndroidAuthCookies(): Promise<string | null> {
	if (typeof window === 'undefined' || !window.__SEAOW_ANDROID__?.refreshYoutubeCookies) return Promise.resolve(null);
	if (cookieRefreshPending) return cookieRefreshPending.promise;
	const id = String(++cookieRefreshSequence);
	let resolve!: (header: string | null) => void;
	const promise = new Promise<string | null>((done) => {
		resolve = done;
	});
	const finish = (header: string | null) => {
		if (cookieRefreshPending?.id !== id) return;
		clearTimeout(timer);
		cookieRefreshPending = null;
		resolve(header);
	};
	const timer = setTimeout(() => finish(null), 4_000);
	cookieRefreshPending = { id, promise, finish };
	window.__SEAOW_ON_ANDROID_COOKIE_REFRESH__ = (requestId, header, version) => {
		if (requestId !== cookieRefreshPending?.id) return;
		finish(
			version === 1 &&
				typeof header === 'string' &&
				header.length <= 65_536 &&
				!/[\u0000-\u001f\u007f]/.test(header) &&
				/(?:^|;\s*)(?:SAPISID|__Secure-[13]PAPISID)=[^;\s]+/.test(header)
				? header
				: null
		);
	};
	try {
		window.__SEAOW_ANDROID__.refreshYoutubeCookies(id);
	} catch {
		finish(null);
	}
	return promise;
}

function logSolverFailure(reason: string): void {
	const now = Date.now();
	if (now - lastSolverErrorLogAt < 5_000) return;
	lastSolverErrorLogAt = now;
	void invoke('diag_log', { level: 'warn', message: `[web-solver] ${reason}` }).catch(() => {});
}

export async function handleSolverRequest(payload: SolverRequestPayload): Promise<void> {
	if (!Number.isSafeInteger(payload?.id) || payload.id < 1) return;
	try {
		const result = await challengeSolver.run(payload.message);
		if (!result.ok && result.error !== 'unknown player') {
			logSolverFailure(result.error);
		}
		await invoke('solver_respond', { id: payload.id, result });
	} catch (error) {
		const message = error instanceof Error ? error.message : 'solver failed';
		logSolverFailure(message);
		await invoke('solver_respond', {
			id: payload.id,
			result: { ok: false, error: message }
		}).catch(() => {});
	}
}

function failAndroidAuth(reason?: string): void {
	if (typeof auth.failAndroidLogin === 'function') {
		auth.failAndroidLogin(reason);
	} else {
		auth.cancelBusy();
	}
}

export function installAndroidAuthCallbacks(): void {
	window.__SEAOW_ON_ANDROID_COOKIES__ = (
		cookieHeader: string,
		authuser?: string,
		pageId?: string,
		cookieScopeVersion?: number
	) => {
		if (cookieScopeVersion === 1 && cookieHeader && cookieHeader.trim().length > 0) {
			void invoke<AuthInfo>('auth_mobile_cookies', {
				cookieHeader,
				authuser: authuser && authuser.trim().length > 0 ? authuser.trim() : null,
				pageId: pageId && pageId.trim().length > 0 ? pageId.trim() : null,
				cookieScopeVersion: 1
			})
				.then((info) => {
					if (!info) return;
					const infoChannel =
						info.signedIn && typeof info.channelId === 'string' && /^UC[A-Za-z0-9_-]{22}$/.test(info.channelId)
							? info.channelId
							: null;
					const alreadyApplied =
						auth.ready === true &&
						!auth.busy &&
						!auth.switching &&
						auth.signedIn === info.signedIn &&
						auth.plan === info.plan &&
						auth.name === info.name &&
						auth.avatar === info.avatar &&
						(auth.channelId ?? null) === infoChannel;
					if (!alreadyApplied) {
						auth.applyExternal(info);
					}
				})
				.catch((err) => {
					failAndroidAuth(err instanceof Error ? err.message : String(err ?? 'mobile_auth_failed'));
				});
		} else {
			failAndroidAuth('invalid_mobile_cookies');
		}
	};

	window.__SEAOW_ON_ANDROID_AUTH_CANCELLED__ = () => {
		auth.cancelBusy();
	};

	window.__SEAOW_ON_ANDROID_AUTH_FAILED__ = (
		payload?: string | { cancelled?: boolean; reason?: string; message?: string }
	) => {
		if (payload === 'cancelled' || (typeof payload === 'object' && payload !== null && payload.cancelled === true)) {
			auth.cancelBusy();
			return;
		}
		const reason = typeof payload === 'string' ? payload : (payload?.message ?? payload?.reason);
		failAndroidAuth(reason);
	};
}
