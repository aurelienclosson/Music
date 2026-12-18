// User settings. In the app they live in `settings.json`, owned by the Rust side (settings.rs): the
// UI loads them once at startup and sends small patches when something changes. In a plain browser
// (`pnpm dev`) the same shape is kept in localStorage so the interface behaves the same.

import { audioDefaults, type AudioSettings } from '#lib/shared/audio.ts';
import type { DiscordCard } from '#lib/desktop/discord.ts';
import type { Locale } from '#lib/shared/i18n.svelte.ts';
import type { Mode } from '#lib/shared/theme.svelte.ts';

export type DisplayDensity = 'compact' | 'comfortable';

export interface Settings {
	/** `null` follows the system language. */
	locale: Locale | null;
	theme: Mode;
	/** Desktop content spacing; missing keeps the comfortable layout on older settings. */
	displayDensity?: DisplayDensity;
	/** `null` uses the default width. */
	sidebarWidth: number | null;
	/** Width of the library column in pixels; missing uses the default. */
	libraryWidth?: number;
	playlistOrder: string[];
	/** Ids of the playlists hidden from the library. */
	hiddenPlaylists: string[];
	recentSearches: string[];
	/** Shows the current track on the Discord profile. */
	discordPresence: boolean;
	/** How the Discord card looks; missing means the default card (see discord.ts). */
	discordCard?: DiscordCard;
	/** Closing the window keeps Seaow Music running in the notification area. */
	closeToTray: boolean;
	/** Seaow Music starts when the user signs in to the desktop session. */
	launchAtStartup: boolean;
	/** Started that way, Seaow Music stays in the notification area instead of opening its window. */
	startMinimized: boolean;
	/** Automatically exits Car Mode when a Bluetooth audio device disconnects (enabled by default). */
	carModeAutoOffBluetooth?: boolean;
	/** The name the home greeting uses; empty follows the signed-in account's name. */
	displayName: string;
	/** The user's own CSS, applied on top of the interface's; empty is the default look. */
	customCss: string;
	/** The sound: equalizer, normalization, crossfade and streaming quality; missing means the defaults. */
	audio?: AudioSettings;
	/** Custom playlist cover artworks set by the user (id -> image URL / data URL). */
	playlistCovers?: Record<string, string>;
	/** Last.fm scrobbling account and configuration. */
	lastfm?: import('#lib/shared/lastfm.svelte.ts').LastfmConfig;
	/** Extensible key-value settings bag persisted natively for OTA UI features. */
	extensions?: Record<string, unknown>;
	legacyImported: boolean;
}

export type SettingsPatch = Partial<Settings>;

/** The window of the CSS preview (preview.rs marks it before the page starts): it shows the interface with demonstration data. */
export const inPreview = typeof window !== 'undefined' && '__SEAOW_PREVIEW__' in window;

/** The window of the mini player (mini.rs marks it before the page starts): it only draws the small player and talks to the main window. */
export const inMini = typeof window !== 'undefined' && '__SEAOW_MINI__' in window;

/** The floating video window (video.rs marks it before the page starts): it draws the video clip with overlay controls and titlebar. */
export const inVideo = typeof window !== 'undefined' && '__SEAOW_VIDEO__' in window;

/** Tauri's bridge is there (the main window, the preview window, the mini player, and the video window all have it). */
export const hasTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** The real app: the account, the audio engine and the settings file. The preview window is not: it uses the demo data. */
export const inTauri = hasTauri && !inPreview;

/** True when running inside the Android native WebView / APK. */
export const isAndroid =
	typeof window !== 'undefined' &&
	('__SEAOW_ANDROID__' in window || /Android/i.test(navigator.userAgent ?? ''));

const BROWSER_KEY = 'seaow:settings';

const defaults: Settings = {
	locale: null,
	theme: 'dark',
	displayDensity: 'comfortable',
	sidebarWidth: null,
	playlistOrder: [],
	hiddenPlaylists: ['LM', 'SE'],
	recentSearches: [],
	discordPresence: false,
	closeToTray: false,
	launchAtStartup: false,
	startMinimized: false,
	carModeAutoOffBluetooth: true,
	displayName: '',
	customCss: '',
	audio: audioDefaults,
	playlistCovers: {},
	legacyImported: true
};

const backend = {
	async get(): Promise<Settings> {
		// The preview window shows the user's own settings (language, theme, sizes, name), so that it looks like the real thing.
		if (hasTauri) {
			const { invoke } = await import('@tauri-apps/api/core');
			return invoke<Settings>('settings_get');
		}
		try {
			return { ...defaults, ...JSON.parse(localStorage.getItem(BROWSER_KEY) ?? '{}') };
		} catch {
			return { ...defaults };
		}
	},
	async update(patch: SettingsPatch): Promise<Settings> {
		// The preview only looks: whatever it does to its own interface is not kept.
		if (inPreview) return this.get();
		if (inTauri) {
			const { invoke } = await import('@tauri-apps/api/core');
			return invoke<Settings>('settings_update', { patch });
		}
		const current = await this.get();
		let mergedExtensions = current.extensions;
		if (patch.extensions) {
			const nextExt: Record<string, unknown> = { ...(current.extensions ?? {}) };
			for (const [k, v] of Object.entries(patch.extensions)) {
				if (v === null) delete nextExt[k];
				else nextExt[k] = v;
			}
			mergedExtensions = nextExt;
		}
		const next = { ...current, ...patch, ...(mergedExtensions ? { extensions: mergedExtensions } : {}) };
		try {
			localStorage.setItem(BROWSER_KEY, JSON.stringify(next));
		} catch {
			// not persisted
		}
		return next;
	}
};

/** Saves go through one chain, so two quick changes are written in the order they were made. */
let pending: Promise<unknown> = Promise.resolve();

export const settings = {
	/** Reads the settings from the native settings store (or localStorage in browser dev mode). */
	async load(): Promise<Settings> {
		try {
			const current = await backend.get();
			if (!current.legacyImported) {
				try {
					return await backend.update({ legacyImported: true });
				} catch {
					return current;
				}
			}
			return current;
		} catch {
			return { ...defaults };
		}
	},

	/** Saves a change. A failure only means it is not remembered: the UI keeps working. */
	save(patch: SettingsPatch): Promise<void> {
		const run = pending.then(() => backend.update(patch));
		pending = run.catch(() => undefined);
		return run.then(
			() => undefined,
			(e: unknown) => console.warn('Seaow Music: settings not saved', e)
		);
	}
};
