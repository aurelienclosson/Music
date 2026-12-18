import { theme } from '#lib/shared/theme.svelte.ts';

class DarkMode {
	private systemDark = $state(
		typeof window !== 'undefined' && typeof window.matchMedia === 'function'
			? window.matchMedia('(prefers-color-scheme: dark)').matches
			: false
	);

	constructor() {
		if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
			const mq = window.matchMedia('(prefers-color-scheme: dark)');
			const onChange = (e: MediaQueryListEvent) => {
				this.systemDark = e.matches;
			};
			mq.addEventListener?.('change', onChange);
		}
	}

	get dark(): boolean {
		if (theme.mode === 'dark') return true;
		if (theme.mode === 'light') return false;
		return this.systemDark;
	}
}

export const mobileDark = new DarkMode();
