import { publish } from '#lib/desktop/preview.ts';
import { settings, type Settings } from '#lib/shared/settings.ts';

export type Mode = 'system' | 'light' | 'dark';

// The saved mode lives in the settings file. A copy is kept in the webview's storage only so that
// app.html can apply it before the first paint, before the settings have been read.
const CACHE_KEY = 'seaow:mode';

class Theme {
	mode = $state<Mode>('dark');

	/** Applies the saved mode and follows the OS while the mode is `system`. */
	init(saved: Settings) {
		this.mode = saved.theme;
		this.cache();
		this.apply();
		matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => this.apply());
	}

	set(mode: Mode) {
		this.mode = mode;
		this.cache();
		this.apply();
		void settings.save({ theme: mode });
	}

	private cache() {
		try {
			localStorage.setItem(CACHE_KEY, this.mode);
		} catch {
			// no cache: the first paint may use the default colours for a moment
		}
	}

	private apply() {
		const dark =
			this.mode === 'dark' ||
			(this.mode === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
		document.documentElement.classList.toggle('dark', dark);
		void publish({ dark });
	}
}

export const theme = new Theme();
