import { inTauri } from '#lib/shared/settings.ts';

interface AndroidOpenBridge {
	openExternalUrl?: (url: string) => void;
}

/** Validates that an external link uses HTTPS with no embedded credentials. */
export function isSafeExternalUrl(raw: string): boolean {
	if (!raw || raw.length > 2048) return false;
	try {
		const parsed = new URL(raw);
		return parsed.protocol === 'https:' && !parsed.username && !parsed.password && Boolean(parsed.hostname);
	} catch {
		return false;
	}
}

/**
 * Opens an HTTPS URL in the user's default external web browser.
 * Works on Android (via SeaowAndroidBridge Intent.ACTION_VIEW), desktop Tauri (via open_url), and standard browsers.
 */
export async function openExternal(url: string): Promise<void> {
	if (!isSafeExternalUrl(url)) return;
	try {
		if (typeof window !== 'undefined') {
			const bridge = (window as unknown as { __SEAOW_ANDROID__?: AndroidOpenBridge }).__SEAOW_ANDROID__;
			if (bridge?.openExternalUrl) {
				bridge.openExternalUrl(url);
				return;
			}
		}
		if (inTauri) {
			const { invoke } = await import('@tauri-apps/api/core');
			await invoke('open_url', { url });
		} else {
			window.open(url, '_blank', 'noopener,noreferrer');
		}
	} catch (e) {
		console.error('Failed to open external url:', e);
	}
}

export const openUrl = openExternal;
