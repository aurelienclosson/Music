import { getCurrentWindow, type Window } from '@tauri-apps/api/window';
import { hasTauri } from '#lib/shared/settings.ts';

type ResizeDirection = Parameters<Window['startResizeDragging']>[0];

const isMobilePlatform =
	typeof navigator !== 'undefined' && /android|iphone|ipad|ipod/i.test(navigator.userAgent);

// The UI runs in desktop (Tauri) and preview window:
// desktop window management calls are available in desktop Tauri windows.

function win(): Window | null {
	return hasTauri && !isMobilePlatform ? getCurrentWindow() : null;
}

export const appWindow = {
	available: hasTauri && !isMobilePlatform,
	minimize: () => void win()?.minimize().catch(() => undefined),
	toggleMaximize: () => void win()?.toggleMaximize().catch(() => undefined),
	close: () => void win()?.close().catch(() => undefined),
	startDragging: () => void win()?.startDragging().catch(() => undefined),
	startResizeDragging: (direction: ResizeDirection) => void win()?.startResizeDragging(direction).catch(() => undefined),
	setTitle: (title: string) => void win()?.setTitle(title).catch(() => undefined),
	async isMaximized(): Promise<boolean> {
		try {
			return (await win()?.isMaximized()) ?? false;
		} catch {
			return false;
		}
	},
	/** Calls `cb` whenever the window is resized; returns the unsubscribe function. */
	async onResized(cb: () => void): Promise<() => void> {
		const w = win();
		if (!w) return () => {};
		try {
			return await w.onResized(cb);
		} catch {
			return () => {};
		}
	}
};
