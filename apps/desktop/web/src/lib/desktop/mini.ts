import { hasTauri, inMini } from '#lib/shared/settings.ts';

// The mini player: a small window, always on top (mini.rs). The player lives in the main window, which
// tells the mini player what plays (mini.svelte.ts); the mini player sends back the buttons that are
// pressed, as the same `seaow://player` events the notification-area menu uses.

export const MINI_STATE = 'seaow://mini-state';
export const MINI_READY = 'seaow://mini-ready';
export const MINI_CLOSED = 'seaow://mini-closed';

/** What the mini player shows. */
export interface MiniState {
	/** Stable media identity; optional for compatibility with older open main windows. */
	trackId?: string | null;
	title: string;
	artist: string;
	/** Address of the cover, already sized for the small window. */
	cover: string | null;
	hue: number;
	playing: boolean;
	/** Seconds. */
	position: number;
	length: number;
	/** A track is loading or buffering. */
	busy: boolean;
}

export const nothingPlaying: MiniState = { trackId: null, title: '', artist: '', cover: null, hue: 350, playing: false, position: 0, length: 0, busy: false };

/** Opens the mini player, or closes it when it is open. */
export async function toggleMini() {
	const { invoke } = await import('@tauri-apps/api/core');
	await invoke('mini_toggle');
}

/** Mini player: shows what the main window sends, and asks it for what is playing right now. Returns the function that stops listening. */
export async function followMain(apply: (state: MiniState) => void): Promise<() => void> {
	if (!inMini || !hasTauri) return () => {};
	const { listen, emit } = await import('#lib/shared/events.ts');
	const off = await listen<MiniState>(MINI_STATE, ({ payload }) => {
		if (payload && typeof payload.title === 'string') apply(payload);
	});
	try {
		await emit(MINI_READY);
	} catch (error) {
		off();
		throw error;
	}
	return off;
}

/** Mini player: a button was pressed (`toggle`, `previous`, `next`, or `seek:<seconds>`). */
export async function command(name: string) {
	if (!hasTauri) return;
	const { emit } = await import('#lib/shared/events.ts');
	await emit('seaow://player', name);
}

/** Mini player: brings the main window back. */
export async function showMain() {
	if (!hasTauri) return;
	const { invoke } = await import('@tauri-apps/api/core');
	await invoke('app_show');
}
