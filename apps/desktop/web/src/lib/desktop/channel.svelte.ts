import { inTauri } from '#lib/shared/settings.ts';

/**
 * The name of this build: "Seaow Music", or "Seaow Music PTB" / "Seaow Music Canary" (the product name in the Tauri configuration,
 * see apps/desktop/shell/tauri.ptb.conf.json). Each build has its own settings, account and process, so the three can run together.
 */
class Channel {
	name = $state('Seaow Music');
	version = $state('1.0.10');

	async init() {
		if (!inTauri) return;
		try {
			const { getName, getVersion } = await import('@tauri-apps/api/app');
			this.name = (await getName()) || 'Seaow Music';
			this.version = (await getVersion()) || '1.0.10';
		} catch {
			// keep the plain name
		}
	}
}

export const channel = new Channel();
