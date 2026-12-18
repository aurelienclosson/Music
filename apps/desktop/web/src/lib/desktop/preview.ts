import { hasTauri, inMini, inPreview } from '#lib/shared/settings.ts';
import type { DisplayDensity } from '#lib/shared/settings.ts';

// The CSS preview: a second window shows the interface (with demonstration data) while the user edits
// their CSS in the settings of the main window. The main window sends what the preview needs to look
// the same (the CSS and whether the theme is dark) through Tauri events; the preview applies it at once.

const STATE = 'seaow://css-preview';
const READY = 'seaow://css-preview-ready';

export interface PreviewState {
	css: string;
	dark: boolean;
	/** The name the greeting uses (empty: the account's name). */
	displayName?: string;
	displayDensity?: DisplayDensity;
}

/** What the main window last said, so that a preview that opens later gets it straight away. */
let last: PreviewState = { css: '', dark: true };

/** Main window: tells the preview (if one is open) about a change. */
export async function publish(change: Partial<PreviewState>) {
	if (!hasTauri || inPreview || inMini) return;
	last = { ...last, ...change };
	try {
		const { emit } = await import('#lib/shared/events.ts');
		await emit(STATE, last);
	} catch {
		// no preview to tell
	}
}

/** Main window: a preview that has just opened asks for the current state. Returns cleanup unlisten. */
export async function servePreview(): Promise<() => void> {
	if (!hasTauri || inPreview || inMini) return () => {};
	try {
		const { listen, emit } = await import('#lib/shared/events.ts');
		return await listen(READY, () => void emit(STATE, last));
	} catch {
		// the preview then shows what it read from storage
		return () => {};
	}
}

/** Preview window: applies what the main window sends. Returns cleanup unlisten. */
export async function followPreview(apply: (state: PreviewState) => void): Promise<() => void> {
	if (!inPreview) return () => {};
	try {
		const { listen, emit } = await import('#lib/shared/events.ts');
		const unlisten = await listen<PreviewState>(STATE, ({ payload }) => {
			if (payload && typeof payload.css === 'string' && typeof payload.dark === 'boolean') apply(payload);
		});
		await emit(READY);
		return unlisten;
	} catch {
		// nothing to follow
		return () => {};
	}
}

/** Opens the preview window, or brings it to the front. */
export async function openPreview(title: string) {
	const { invoke } = await import('@tauri-apps/api/core');
	await invoke('css_preview_open', { title });
}
