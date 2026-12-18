// Diagnostics, UI side. Unexpected errors are written to Seaow Music's log file (diagnostics.rs) so a bug
// report can include them. Nothing is sent anywhere: the report is only copied on request.

import { inTauri, isAndroid } from '#lib/shared/settings.ts';
import { sanitizeUpdateMessage } from '#lib/mobile/updateDiagnostics.ts';

const MAX_PER_SESSION = 30;

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
	const { invoke } = await import('@tauri-apps/api/core');
	return invoke<T>(command, args);
}

/** Writes uncaught errors and rejected promises to the log. Call once. */
export function startDiagnostics() {
	if (!inTauri) return;
	let sent = 0;
	const seen = new Set<string>();
	const report = (message: string) => {
		// The same error in a loop must not fill the log.
		if (sent >= MAX_PER_SESSION || seen.has(message)) return;
		seen.add(message);
		sent += 1;
		void call('diag_log', { level: 'error', message }).catch(() => undefined);
	};
	window.addEventListener('error', (e) => report(`${e.message} (${e.filename}:${e.lineno}:${e.colno})`));
	window.addEventListener('unhandledrejection', (e) => {
		const r: unknown = e.reason;
		let detail: string;
		if (r instanceof Error) {
			detail = r.stack ?? r.message;
		} else if (typeof r === 'object' && r !== null) {
			try {
				detail = JSON.stringify(r);
			} catch {
				detail = String(r);
			}
		} else {
			detail = String(r);
		}
		report(`unhandled rejection: ${detail}`);
	});
}

/** The text a user can paste into a bug report. Native installation errors are not Rust logs. */
export async function diagnosticReport(): Promise<string> {
	const report = await call<string>('diag_report');
	if (!isAndroid || typeof window === 'undefined') return report;
	const bridge = window.__SEAOW_ANDROID__;
	const lines: string[] = [];
	const append = (label: string, value: unknown) => {
		const text = typeof value === 'number' && Number.isFinite(value)
			? String(value) : sanitizeUpdateMessage(value);
		if (text) lines.push(`${label}: ${text}`);
	};
	const read = (get: (() => string) | undefined): Record<string, unknown> => {
		try {
			const result: unknown = JSON.parse(get?.() || '{}');
			return result !== null && typeof result === 'object' && !Array.isArray(result)
				? result as Record<string, unknown> : {};
		} catch { return {}; }
	};
	// Call methods on their bridge object: older Android WebViews require that receiver.
	const build = read(bridge?.getAppBuildInfo ? () => bridge.getAppBuildInfo!() : undefined);
	const update = read(bridge?.getUpdateDiagnostics ? () => bridge.getUpdateDiagnostics!()
		: bridge?.getUpdateState ? () => bridge.getUpdateState!() : undefined);
	for (const key of ['versionName', 'versionCode', 'androidSdk', 'androidRelease', 'deviceManufacturer', 'deviceModel', 'installingPackageName']) {
		append(key, build[key]);
	}
	for (const key of ['stage', 'reason', 'message', 'versionName', 'percent', 'installerStatus', 'installerLegacyStatus', 'installerSessionId', 'developerVerificationReason']) {
		append(`update.${key}`, update[key]);
	}
	return lines.length ? `${report}\n\n--- Android installation ---\n${lines.join('\n')}` : report;
}

export const openLogFolder = () => call<void>('diag_open_folder');
