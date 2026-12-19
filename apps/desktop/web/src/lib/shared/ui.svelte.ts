/**
 * Shared reactive UI shell state (dialogs, panels, mobile sheets, display density,
 * sidebar width, screen WakeLock for Mobile Focus & Car Mode, and optimistic like toggles).
 */

import { api } from '#lib/shared/api.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import { membership } from '#lib/shared/membership.svelte.ts';
import type { Track } from '#lib/shared/mock.ts';
import { publish } from '#lib/desktop/preview.ts';
import { inTauri, isAndroid, settings, type DisplayDensity, type Settings } from '#lib/shared/settings.ts';
import { toast } from '#lib/shared/toast.svelte.ts';

/**
 * The library column: its usual width, how far it may be stretched, and the width it shrinks to when it is
 * pulled in (icons only, like a slim sidebar). Between the two it jumps from one to the other: a width in
 * between would fit neither.
 */
export const LIBRARY_DEFAULT = 268;
export const LIBRARY_MIN = 80;
export const LIBRARY_WIDE_MIN = 228;
export const LIBRARY_MAX = 480;

export type Panel = 'queue' | 'lyrics';

export interface MobileCollectionActionTarget {
	kind: 'album' | 'playlist' | 'podcast' | 'artist';
	id: string;
	title: string;
	subtitle?: string;
	description?: string;
	hue: number;
	mosaic?: number[];
	cover?: string | null;
	tracks?: Track[];
	bylineHref?: string;
	isOwnPlaylist?: boolean;
	audioPlaylistId?: string | null;
	inLibrary?: boolean;
	subscribed?: boolean;
	songsPlaylistId?: string | null;
	onToggleLibrary?: () => Promise<void> | void;
	onToggleDownload?: () => Promise<void> | void;
}

class UI {
	settingsOpen = $state(false);
	newPlaylistOpen = $state(false);
	/** The song a new playlist is made for (it goes in as the playlist is created). */
	newPlaylistTrack = $state.raw<Track | null>(null);
	/** Dialog to edit a playlist's name, description, and cover artwork. */
	coverDialog = $state<{ open: boolean; playlistId: string; playlistTitle: string; playlistDescription?: string; tracks: Track[] }>({ open: false, playlistId: '', playlistTitle: '', playlistDescription: undefined, tracks: [] });
	/** Dialog to confirm playlist deletion. */
	deleteDialog = $state<{ open: boolean; playlistId: string; playlistTitle: string }>({ open: false, playlistId: '', playlistTitle: '' });
	/** The Discord card editor. */
	discordOpen = $state(false);
	/** The sound dialog (equalizer). */
	soundOpen = $state(false);
	/** The interface editor (custom CSS). */
	cssOpen = $state(false);
	/** The active tab in the Settings dialog. */
	settingsTab = $state<'appearance' | 'sound' | 'connections' | 'system' | 'offline' | 'about'>('appearance');
	/** Desktop anchored Devices & Seaow Connect popover. */
	desktopDevicesOpen = $state(false);
	/** Desktop anchored Sleep Timer popover. */
	desktopTimerOpen = $state(false);
	/** Desktop System Logs (English, Seaow-branded) modal opened from Settings > Version. */
	desktopLogsOpen = $state(false);
	/** Tracks if a subdialog was opened from Settings so closing it returns to Settings. */
	returnToSettings = $state(false);

	closeDesktopPopovers() {
		this.desktopDevicesOpen = false;
		this.desktopTimerOpen = false;
	}

	openDesktopFocus() {
		this.closeDesktopPopovers();
		this.expanded = true;
	}

	closeTopDesktopOverlay(): boolean {
		if (this.desktopLogsOpen) {
			this.desktopLogsOpen = false;
			return true;
		}
		if (this.desktopTimerOpen) {
			this.desktopTimerOpen = false;
			return true;
		}
		if (this.desktopDevicesOpen) {
			this.desktopDevicesOpen = false;
			return true;
		}
		return false;
	}

	openFromSettings(sub: 'sound' | 'discord' | 'css') {
		this.returnToSettings = true;
		this.settingsOpen = false;
		if (sub === 'sound') this.soundOpen = true;
		else if (sub === 'discord') this.discordOpen = true;
		else if (sub === 'css') this.cssOpen = true;
	}

	closeSubDialog(sub: 'sound' | 'discord' | 'css') {
		if (sub === 'sound') this.soundOpen = false;
		else if (sub === 'discord') this.discordOpen = false;
		else if (sub === 'css') this.cssOpen = false;

		if (this.returnToSettings) {
			this.returnToSettings = false;
			this.settingsOpen = true;
		}
	}
	/** The queue or the lyrics, shown in the right column (or in the drawer of a narrow window). */
	panel = $state<Panel | null>(null);
	/** The library drawer of a narrow window, which has no right column. */
	libraryOpen = $state(false);
	/** Closing the window hides Seaow Music in the notification area (the Rust side acts on it). */
	closeToTray = $state(false);
	/** Seaow Music starts with the desktop session (the Rust side writes the entry), and then stays in the notification area if asked. */
	launchAtStartup = $state(false);
	startMinimized = $state(false);
	/** The name the home greeting uses; empty follows the signed-in account's name. */
	displayName = $state('');
	/** Desktop spacing for cards and track lists. */
	displayDensity = $state<DisplayDensity>('comfortable');
	/** The pointer is over the page (between the rail and the library, the player excepted): the home greeting gives way to the search. */
	overPage = $state(false);
	/** Width of the library column in a wide window. */
	libraryWidth = $state(LIBRARY_DEFAULT);
	/** True while the user is actively dragging the library resizer handle. */
	libraryDragging = $state(false);
	/** Brief flag set when crossing between compact (88px) and wide (240px+) so the snap animates smoothly. */
	librarySnapping = $state(false);
	private snapTimer: ReturnType<typeof setTimeout> | undefined;
	/** Full-window "now playing" view. */
	expanded = $state(false);
	/** Dedicated driver-friendly Car Mode view (keeps screen awake & allows portrait/landscape rotation). */
	carMode = $state(false);
	/** Mobile Focus toggle inside Now Playing (keeps screen awake without Car Mode chrome/rotation). */
	focusMode = $state(false);
	/** Automatically exit Car Mode when a Bluetooth audio device disconnects (enabled by default). */
	carModeAutoOffBluetooth = $state(true);
	private wakeLockSentinel: { release: () => Promise<void> } | null = null;
	private wakeLockGeneration = 0;
	private wakeLockListenerAdded = false;
	/** Liked track ids (demo, not persisted). */
	liked = $state<Set<string>>(new Set());
	/** Allows exploring the app without logging in */
	guestMode = $state(false);
	/** True when running on Android or in compact mobile viewport (<768px width or <500px height). */
	mobile = $state(
		isAndroid ||
			(typeof window !== 'undefined' && (window.innerWidth < 768 || window.innerHeight < 500))
	);
	/** Mobile Listen Together bottom sheet state. */
	togetherOpen = $state(false);
	/** Mobile 20 Actions ··· bottom sheet target track + optional playlist context. */
	mobileTrackActions = $state.raw<{ track: Track; playlistId?: string; playlistTitle?: string } | null>(null);
	/** Mobile collection/artist ··· bottom sheet (replaces desktop ContextMenu on mobile). */
	mobileCollectionActions = $state.raw<MobileCollectionActionTarget | null>(null);
	/** Mobile quick-add songs sheet opened from `+` on an own playlist. */
	mobileAddSongsToPlaylist = $state.raw<{ playlistId: string; playlistTitle: string } | null>(null);
	/** Mobile 17 Ajouter à une playlist bottom sheet target tracks. */
	mobileAddToPlaylist = $state.raw<Track[] | null>(null);
	/** Mobile 25 Créer une playlist modal/sheet state. */
	mobileCreatePlaylistOpen = $state(false);
	mobileCreatePlaylistTracks = $state.raw<Track[]>([]);
	/** Mobile 21 Minuteur bottom sheet state. */
	mobileSleepTimerOpen = $state(false);
	/** Mobile 22 Appareils bottom sheet state. */
	mobileDevicesOpen = $state(false);
	/** Mobile 23 Appareils liés (QR) bottom sheet state. */
	mobileLinkedDevicesOpen = $state(false);
	/** Mobile 28 Scanner QR full-screen camera viewfinder state. */
	mobileQrScannerOpen = $state(false);
	/** Mobile 16 Compte & Connexion modal state. */
	mobileAccountSheetOpen = $state(false);
	/** Mobile 26 Journal système (Seaow logs) bottom sheet state. */
	mobileLogsOpen = $state(false);
	/** Active tab inside the Mobile Library view. */
	libraryTab = $state<'playlists' | 'tracks' | 'downloads' | 'albums' | 'artists'>('playlists');

	openMobileTrackActions(track: Track, context?: { playlistId?: string; playlistTitle?: string }) {
		this.mobileTrackActions = { track, ...context };
	}

	closeMobileTrackActions() {
		this.mobileTrackActions = null;
	}

	openMobileCollectionActions(target: MobileCollectionActionTarget) {
		this.mobileCollectionActions = target;
	}

	closeMobileCollectionActions() {
		this.mobileCollectionActions = null;
	}

	openMobileAddSongsToPlaylist(playlistId: string, playlistTitle: string) {
		this.mobileAddSongsToPlaylist = { playlistId, playlistTitle };
	}

	closeMobileAddSongsToPlaylist() {
		this.mobileAddSongsToPlaylist = null;
	}

	openMobileAddToPlaylist(tracks: Track | Track[]) {
		const list = Array.isArray(tracks) ? tracks : [tracks];
		if (list.length === 0) return;
		this.mobileAddToPlaylist = list;
	}

	closeMobileAddToPlaylist() {
		this.mobileAddToPlaylist = null;
	}

	openMobileCreatePlaylist(initialTracks: Track[] = []) {
		this.mobileCreatePlaylistTracks = initialTracks;
		this.mobileCreatePlaylistOpen = true;
	}

	closeMobileCreatePlaylist() {
		this.mobileCreatePlaylistOpen = false;
		this.mobileCreatePlaylistTracks = [];
	}

	get hasOpenMobileSheet(): boolean {
		return Boolean(
			this.mobileQrScannerOpen ||
				this.mobileLogsOpen ||
				this.mobileCreatePlaylistOpen ||
				this.mobileLinkedDevicesOpen ||
				this.mobileSleepTimerOpen ||
				this.mobileAccountSheetOpen ||
				this.mobileAddSongsToPlaylist ||
				this.mobileAddToPlaylist ||
				this.mobileDevicesOpen ||
				this.mobileCollectionActions ||
				this.mobileTrackActions
		);
	}

	closeTopMobileSheet(): boolean {
		if (this.mobileQrScannerOpen) {
			this.mobileQrScannerOpen = false;
			return true;
		}
		if (this.mobileLogsOpen) {
			this.mobileLogsOpen = false;
			return true;
		}
		if (this.mobileCreatePlaylistOpen) {
			this.closeMobileCreatePlaylist();
			return true;
		}
		if (this.mobileLinkedDevicesOpen) {
			this.mobileLinkedDevicesOpen = false;
			return true;
		}
		if (this.mobileSleepTimerOpen) {
			this.mobileSleepTimerOpen = false;
			return true;
		}
		if (this.mobileAccountSheetOpen) {
			this.mobileAccountSheetOpen = false;
			return true;
		}
		if (this.mobileAddSongsToPlaylist) {
			this.closeMobileAddSongsToPlaylist();
			return true;
		}
		if (this.mobileAddToPlaylist) {
			this.closeMobileAddToPlaylist();
			return true;
		}
		if (this.mobileDevicesOpen) {
			this.mobileDevicesOpen = false;
			return true;
		}
		if (this.mobileCollectionActions) {
			this.closeMobileCollectionActions();
			return true;
		}
		if (this.mobileTrackActions) {
			this.closeMobileTrackActions();
			return true;
		}
		return false;
	}

	setMobile(on: boolean) {
		this.mobile = isAndroid || on;
		if (!this.mobile && this.focusMode) {
			this.setFocusMode(false);
		}
	}

	setExpanded(on: boolean) {
		this.expanded = on;
		if (!on && this.focusMode) {
			this.setFocusMode(false);
		}
	}

	private ensureWakeLockListener() {
		if (!this.wakeLockListenerAdded && typeof document !== 'undefined') {
			this.wakeLockListenerAdded = true;
			document.addEventListener('visibilitychange', () => {
				if (document.visibilityState === 'visible' && (this.carMode || this.focusMode)) {
					void this.acquireWakeLock();
				}
			});
		}
	}

	private syncWakeLock(forceAcquire = false) {
		if (typeof window === 'undefined') return;
		this.ensureWakeLockListener();
		if (this.carMode || this.focusMode) {
			if (forceAcquire || !this.wakeLockSentinel) {
				void this.acquireWakeLock();
			}
		} else {
			void this.releaseWakeLock();
		}
	}

	setCarMode(on: boolean) {
		this.carMode = on;
		if (on) {
			this.expanded = true;
		}
		if (typeof window !== 'undefined') {
			window.__SEAOW_ANDROID__?.setCarMode?.(on);
			this.syncWakeLock(on);
		}
	}

	toggleCarMode() {
		this.setCarMode(!this.carMode);
	}

	setFocusMode(on: boolean) {
		if (this.focusMode === on) return;
		this.focusMode = on;
		if (typeof window !== 'undefined') {
			window.__SEAOW_ANDROID__?.setFocusMode?.(on);
		}
		this.syncWakeLock(on);
	}

	toggleFocusMode() {
		this.setFocusMode(!this.focusMode);
	}

	clearFocusOnIdle() {
		if (this.focusMode) {
			this.setFocusMode(false);
		}
	}

	setCarModeAutoOffBluetooth(on: boolean) {
		this.carModeAutoOffBluetooth = on;
		if (typeof window !== 'undefined') {
			try {
				window.__SEAOW_ANDROID__?.setCarModeAutoOffBluetooth?.(on);
			} catch {
				// Ignore bridge errors
			}
		}
		void settings.save({ carModeAutoOffBluetooth: on });
	}

	private async acquireWakeLock() {
		const generation = ++this.wakeLockGeneration;
		try {
			const nav = navigator as unknown as {
				wakeLock?: { request: (type: 'screen') => Promise<{ release: () => Promise<void> }> };
			};
			if (nav.wakeLock?.request) {
				await this.releaseWakeLock(false);
				if (!(this.carMode || this.focusMode) || generation !== this.wakeLockGeneration) return;
				const sentinel = await nav.wakeLock.request('screen');
				if (!(this.carMode || this.focusMode) || generation !== this.wakeLockGeneration) {
					// Car Mode and Focus Mode may have ended (or reacquired a newer lock) while the browser was answering.
					await sentinel.release();
				} else {
					this.wakeLockSentinel = sentinel;
				}
			}
		} catch {
			// Ignore if unsupported or denied
		}
	}

	private async releaseWakeLock(invalidatePending = true) {
		if (invalidatePending) this.wakeLockGeneration++;
		if (this.wakeLockSentinel) {
			const sentinel = this.wakeLockSentinel;
			this.wakeLockSentinel = null;
			try {
				await sentinel.release();
			} catch {
				// Ignore
			}
		}
	}

	init(saved: Settings) {
		this.closeToTray = saved.closeToTray;
		this.launchAtStartup = saved.launchAtStartup ?? false;
		this.libraryWidth = this.clampLibrary(saved.libraryWidth ?? LIBRARY_DEFAULT);
		this.startMinimized = saved.startMinimized ?? false;
		this.carModeAutoOffBluetooth = saved.carModeAutoOffBluetooth ?? true;
		this.displayName = saved.displayName ?? '';
		this.displayDensity = saved.displayDensity === 'compact' ? 'compact' : 'comfortable';
		if (typeof window !== 'undefined') {
			try {
				window.__SEAOW_ANDROID__?.setCarModeAutoOffBluetooth?.(this.carModeAutoOffBluetooth);
			} catch {
				// Ignore bridge errors
			}
			window.__SEAOW_ON_ANDROID_BT_DISCONNECT__ = () => {
				if (this.carMode && this.carModeAutoOffBluetooth) {
					this.setCarMode(false);
				}
			};
		}
	}

	/** Applies and remembers the Desktop content spacing. */
	setDisplayDensity(density: DisplayDensity) {
		this.displayDensity = density === 'compact' ? 'compact' : 'comfortable';
		void publish({ displayDensity: this.displayDensity });
		void settings.save({ displayDensity: this.displayDensity });
	}

	/** Sets the name the home greeting uses (empty goes back to the account's name). */
	setDisplayName(name: string) {
		this.displayName = name.trim().slice(0, 40);
		void publish({ displayName: this.displayName });
		void settings.save({ displayName: this.displayName });
	}

	setCloseToTray(on: boolean) {
		this.closeToTray = on;
		void settings.save({ closeToTray: on });
	}

	openCoverDialog(playlistId: string, playlistTitle: string, tracks: Track[], playlistDescription?: string) {
		this.coverDialog = { open: true, playlistId, playlistTitle, playlistDescription, tracks };
	}

	openDeleteDialog(playlistId: string, playlistTitle: string) {
		this.deleteDialog = { open: true, playlistId, playlistTitle };
	}

	/** The widest the library may be while the page keeps room to breathe. */
	private clampLibrary(w: number) {
		if (w < (LIBRARY_MIN + LIBRARY_WIDE_MIN) / 2) return LIBRARY_MIN;
		const room = typeof window === 'undefined' ? LIBRARY_MAX : window.innerWidth - 640;
		return Math.round(Math.max(LIBRARY_WIDE_MIN, Math.min(w, LIBRARY_MAX, Math.max(LIBRARY_WIDE_MIN, room))));
	}

	/** The library is pulled in to its icons. */
	get libraryCompact() {
		return this.libraryWidth <= LIBRARY_MIN;
	}

	/** Sets the library's width; save keeps it (once the user lets go of the handle). */
	setLibraryWidth(w: number, save = true) {
		const wasCompact = this.libraryCompact;
		const next = this.clampLibrary(w);
		if (next === this.libraryWidth && !save) return;
		this.libraryWidth = next;
		const nowCompact = this.libraryCompact;
		if (wasCompact !== nowCompact) {
			this.librarySnapping = true;
			clearTimeout(this.snapTimer);
			this.snapTimer = setTimeout(() => {
				this.librarySnapping = false;
			}, 220);
		}
		if (save) void settings.save({ libraryWidth: this.libraryWidth });
	}

	setLaunchAtStartup(on: boolean) {
		this.launchAtStartup = on;
		void settings.save({ launchAtStartup: on });
	}

	setStartMinimized(on: boolean) {
		this.startMinimized = on;
		void settings.save({ startMinimized: on });
	}

	togglePanel(p: Panel) {
		this.panel = this.panel === p ? null : p;
	}

	isLiked(id: string) {
		return inTauri ? membership.has('LM', id) : this.liked.has(id);
	}

	toggleLike(trackOrId: Track | string) {
		const id = typeof trackOrId === 'string' ? trackOrId : trackOrId.id;
		const track = typeof trackOrId === 'string' ? null : trackOrId;
		if (!inTauri) {
			const next = new Set(this.liked);
			if (!next.delete(id)) next.add(id);
			this.liked = next;
			return;
		}
		const add = !membership.has('LM', id);
		membership.set('LM', id, add);
		if (track) membership.announce('LM', track, add);
		api.editPlaylist('LM', id, add).catch(() => {
			membership.set('LM', id, !add);
			if (track) membership.announce('LM', track, !add);
			toast.show(t('toast.playlistEditFailed', { name: t('library.liked') }));
		});
	}
}

export const ui = new UI();
