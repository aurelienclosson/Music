/**
 * Document-init script generator injected via CDP `Page.addScriptToEvaluateOnNewDocument`.
 * Seeds localStorage/sessionStorage and installs deterministic `__TAURI_INTERNALS__` and
 * `__SEAOW_ANDROID__` shims before Svelte mounts.
 */

export function buildMockScript(config) {
	const serialized = JSON.stringify(config);
	return `(() => {
		const cfg = ${serialized};
		const noop = () => {};
		try {
			localStorage.clear();
			sessionStorage.clear();
			localStorage.setItem('seaow:mode', cfg.theme);
			localStorage.setItem('seaow:settings', JSON.stringify({
				locale: cfg.locale,
				theme: cfg.theme,
				displayDensity: 'comfortable',
				sidebarWidth: null,
				playlistOrder: [],
				hiddenPlaylists: ['LM', 'SE'],
				recentSearches: ['Nova', 'Lueur'],
				discordPresence: false,
				closeToTray: false,
				launchAtStartup: false,
				startMinimized: false,
				carModeAutoOffBluetooth: true,
				displayName: cfg.displayName ?? 'Seaow',
				customCss: '',
				legacyImported: true
			}));
			if (cfg.seedQueue) {
				const queuePayload = JSON.stringify({
					tracks: [
						{ id: 'quick_0', title: 'Lueur Nocturne', artist: 'Aster', album: 'Horizon', duration: 214, hue: 345 },
						{ id: 'quick_1', title: 'Dérive Solaire', artist: 'Nova', album: 'Ciel de verre', duration: 198, hue: 210 },
						{ id: 'quick_2', title: 'Quartz Horizon', artist: 'Lune', album: 'Marées', duration: 242, hue: 140 }
					],
					original: [
						{ id: 'quick_0', title: 'Lueur Nocturne', artist: 'Aster', album: 'Horizon', duration: 214, hue: 345 },
						{ id: 'quick_1', title: 'Dérive Solaire', artist: 'Nova', album: 'Ciel de verre', duration: 198, hue: 210 },
						{ id: 'quick_2', title: 'Quartz Horizon', artist: 'Lune', album: 'Marées', duration: 242, hue: 140 }
					],
					index: 0,
					shuffle: false,
					repeat: 'off',
					volume: 70,
					muted: false
				});
				localStorage.setItem('seaow:player', queuePayload);
				sessionStorage.setItem('seaow:player', queuePayload);
			}
		} catch {}

		try {
			Object.defineProperty(navigator, 'platform', { value: cfg.platform || 'Linux x86_64', configurable: true });
		} catch {}

		if (cfg.mode === 'browser') return;

		const state = {
			settings: {
				locale: cfg.locale,
				theme: cfg.theme,
				displayDensity: 'comfortable',
				sidebarWidth: null,
				playlistOrder: [],
				hiddenPlaylists: ['LM', 'SE'],
				recentSearches: ['Nova'],
				discordPresence: false,
				closeToTray: false,
				launchAtStartup: false,
				startMinimized: false,
				carModeAutoOffBluetooth: true,
				displayName: cfg.displayName ?? 'Seaow',
				customCss: '',
				legacyImported: true
			},
			auth: cfg.initialSignedIn
				? { signedIn: true, plan: 'premium', name: 'Test User', avatar: null, channelId: 'UC1234567890123456789012' }
				: { signedIn: false, plan: 'unknown', name: '', avatar: null, channelId: null },
			loginAttempts: 0,
			openedAuthUrls: [],
			invocations: [],
			uiUpdate: {
				supported: true, revision: 1, phase: 'idle',
				currentUiVersion: '1.0.2', currentReleaseId: 'rel-102', nativeVersion: '1.0.2', nativeVersionCode: 102,
				available: null, downloadedBytes: 0, totalBytes: 0, completedFiles: 0, totalFiles: 0, error: null
			}
		};

		window.__SEAOW_E2E_STATE__ = state;

		const callbacks = new Map();
		let nextCbId = 1;
		const eventListeners = new Map();
		let nextEventId = 1;

		function emitEvent(event, payload) {
			const listeners = eventListeners.get(event);
			if (!listeners) return;
			for (const entry of listeners.values()) {
				const fn = callbacks.get(entry.handler);
				if (fn) fn({ event, id: entry.id, payload });
			}
		}

		window.__SEAOW_E2E_EMIT__ = emitEvent;

		window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
			unregisterListener(event, id) {
				eventListeners.get(event)?.delete(id);
			}
		};

		const sampleEntries = [
			{ kind: 'track', id: 'quick_0', title: 'Lueur Nocturne', artist: 'Aster', album: 'Horizon', duration: 214 },
			{ kind: 'track', id: 'quick_1', title: 'Dérive Solaire', artist: 'Nova', album: 'Ciel de verre', duration: 198 },
			{ kind: 'album', id: 'al-2-0', title: 'Horizon', subtitle: 'Album · Aster' },
			{ kind: 'podcast', id: 'MPSPdemo', title: 'Ondes Nocturnes', subtitle: 'Seaow Studio' }
		];

		window.__TAURI_INTERNALS__ = {
			metadata: {
				currentWindow: { label: 'main' },
				currentWebview: { label: 'main', windowLabel: 'main' }
			},
			transformCallback(cb, once = false) {
				const id = nextCbId++;
				callbacks.set(id, (data) => {
					if (once) callbacks.delete(id);
					return cb(data);
				});
				return id;
			},
			unregisterCallback(id) {
				callbacks.delete(id);
			},
			convertFileSrc(path) {
				return path;
			},
			async invoke(cmd, args = {}) {
				state.invocations.push({ cmd, args });

				if (cmd === 'plugin:event|listen') {
					const id = nextEventId++;
					if (!eventListeners.has(args.event)) eventListeners.set(args.event, new Map());
					eventListeners.get(args.event).set(id, { id, handler: args.handler });
					return id;
				}
				if (cmd === 'plugin:event|unlisten') {
					eventListeners.get(args.event)?.delete(args.eventId);
					return;
				}
				if (cmd === 'plugin:event|emit' || cmd === 'plugin:event|emit_to') {
					emitEvent(args.event, args.payload);
					return;
				}
				if (cmd === 'plugin:app|name') return 'Seaow Music';
				if (cmd === 'plugin:app|version') return cfg.mode === 'tauri-android' ? '1.0.2' : '1.0.1';
				if (cmd.startsWith('plugin:window|')) return null;

				if (cmd === 'settings_get') return { ...state.settings };
				if (cmd === 'settings_update') {
					state.settings = { ...state.settings, ...(args.patch || {}) };
					return { ...state.settings };
				}

				if (cmd === 'auth_state' || cmd === 'auth_refresh') return { ...state.auth };
				if (cmd === 'auth_logout') {
					state.auth = { signedIn: false, plan: 'unknown', name: '', avatar: null, channelId: null };
					emitEvent('seaow://auth', state.auth);
					return { ...state.auth };
				}
				if (cmd === 'auth_login') {
					state.loginAttempts++;
					if (cfg.mode === 'tauri-android') {
						emitEvent('seaow://mobile-auth', {
							url: 'https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmusic.youtube.com%2F%3Fapp%3Ddesktop'
						});
					}
					return null;
				}
				if (cmd === 'auth_switch') return null;
				if (cmd === 'auth_mobile_cookies') {
					if (args.refreshOnly) return { ...state.auth };
					if (cfg.authBehavior === 'unverified-first' && state.loginAttempts === 1) {
						throw new Error('mobile_auth_unverified');
					}
					if (String(args.cookieHeader || '').includes('immature')) {
						throw new Error('mobile_auth_unverified');
					}
					state.auth = {
						signedIn: true,
						plan: 'premium',
						name: 'Test User',
						avatar: null,
						channelId: 'UC1234567890123456789012'
					};
					emitEvent('seaow://auth', state.auth);
					return { ...state.auth };
				}

				if (cmd === 'offline_state') return { tracks: [], collections: [], queueIds: [], totalBytes: 0 };

				if (cmd === 'update_check') {
					await new Promise((r) => setTimeout(r, 80));
					if (cfg.desktopUpdateBehavior === 'available' || cfg.desktopUpdateBehavior === 'installing') {
						return { version: '1.0.9', notes: 'Bug fixes & UX polish' };
					}
					if (cfg.desktopUpdateBehavior === 'failed') throw new Error('network_error');
					return null;
				}
				if (cmd === 'update_install') {
					emitEvent('seaow://update', { type: 'stage', stage: 'downloading' });
					emitEvent('seaow://update', { type: 'progress', percent: 42 });
					if (cfg.desktopUpdateBehavior === 'installing') await new Promise(() => {});
					return null;
				}

				if (cmd === 'mobile_update_check') {
					await new Promise((r) => setTimeout(r, 60));
					if (cfg.androidUpdateMode === 'apk-available') {
						return {
							version: '1.0.9',
							notes: 'Android APK update notes',
							downloadUrl: 'https://music.seaow.com/android/SeaowMusic-1.0.9.apk',
							sha256: 'a'.repeat(64)
						};
					}
					return null;
				}

				if (cmd === 'ui_update_state') return { ...state.uiUpdate };
				if (cmd === 'ui_update_check') {
					await new Promise((r) => setTimeout(r, 60));
					if (cfg.androidUpdateMode === 'ota-error') {
						state.uiUpdate = { ...state.uiUpdate, revision: state.uiUpdate.revision + 1, phase: 'error', error: 'ui_network_error' };
						return { ...state.uiUpdate };
					}
					if (cfg.androidUpdateMode === 'ota-available') {
						state.uiUpdate = {
							...state.uiUpdate,
							revision: state.uiUpdate.revision + 1,
							phase: 'available',
							available: { version: '1.0.3', releaseId: 'rel-103', sequence: 2, totalBytes: 1_500_000, totalFiles: 12 },
							totalBytes: 1_500_000,
							totalFiles: 12
						};
						return { ...state.uiUpdate };
					}
					state.uiUpdate = { ...state.uiUpdate, revision: state.uiUpdate.revision + 1, phase: 'idle', available: null };
					return { ...state.uiUpdate };
				}
				if (cmd === 'ui_update_download') {
					await new Promise((r) => setTimeout(r, 80));
					state.uiUpdate = {
						...state.uiUpdate,
						revision: state.uiUpdate.revision + 1,
						phase: 'ready',
						downloadedBytes: 1_500_000,
						totalBytes: 1_500_000,
						completedFiles: 12,
						totalFiles: 12
					};
					return { ...state.uiUpdate };
				}
				if (cmd === 'ui_update_activate') {
					state.uiUpdate = { ...state.uiUpdate, revision: state.uiUpdate.revision + 1, phase: 'applying' };
					return { ...state.uiUpdate };
				}
				if (cmd === 'ui_update_cancel') {
					state.uiUpdate = { ...state.uiUpdate, revision: state.uiUpdate.revision + 1, phase: 'idle', available: null };
					return { ...state.uiUpdate };
				}

				if (cmd === 'ytm_home' || cmd === 'ytm_browse' || cmd === 'ytm_history') {
					return {
						shelves: [
							{ title: 'Sélection rapide', entries: sampleEntries.slice(0, 2) },
							{ title: 'Albums pour vous', entries: [sampleEntries[2], sampleEntries[3]] }
						],
						tracks: sampleEntries.slice(0, 2),
						continuation: null
					};
				}
				if (cmd === 'ytm_library') {
					return [
						{ kind: 'playlist', id: 'PLdemo1', title: 'Nuits blanches', subtitle: 'Seaow' },
						{ kind: 'podcast', id: 'MPSPdemo', title: 'Ondes Nocturnes', subtitle: 'Seaow Studio' }
					];
				}
				if (cmd === 'ytm_page') {
					return {
						header: { title: args.id === 'MPSPdemo' ? 'Ondes Nocturnes' : 'Ma Playlist', artist: 'Seaow', stats: '2 titres' },
						tracks: sampleEntries.slice(0, 2),
						shelves: [],
						continuation: null
					};
				}
				if (cmd === 'ytm_search') return { top: sampleEntries[0], entries: sampleEntries };
				if (cmd === 'ytm_suggest') return ['Lueur', 'Nova'];
				if (cmd === 'ytm_lyrics') return { lines: [{ text: 'Les lumières s’allument au loin', startMs: 0 }], synced: true, source: null };
				if (cmd === 'ytm_playlists_for' || cmd === 'ytm_playlist_ids' || cmd === 'ytm_playlist_tracks') return [];

				if (cmd === 'player_snapshot') {
					return cfg.seedQueue
						? { active: true, id: 'quick_0', title: 'Lueur Nocturne', position: 42, duration: 214, paused: true }
						: { active: false, id: null, position: 0, duration: 0, paused: true };
				}
				if (cmd === 'player_has_clip') return false;
				return null;
			}
		};

		if (cfg.mode === 'tauri-android') {
			window.__SEAOW_ANDROID__ = {
				refreshYoutubeCookies(id) {
					setTimeout(() => {
						const cookie = cfg.initialSignedIn ? 'SAPISID=valid_sapisid; SID=valid_sid' : '';
						window.__SEAOW_ON_ANDROID_COOKIE_REFRESH__?.(id, cookie, 1);
					}, 10);
				},
				openAuth(url) {
					state.openedAuthUrls.push(url);
				},
				clearCookies: noop,
				getAppBuildInfo() {
					return JSON.stringify({
						versionName: '1.0.2',
						versionCode: 102,
						distributionFlavor: 'direct',
						isStoreManaged: false,
						allowsApkSideload: true
					});
				},
				getUpdateState() {
					return JSON.stringify({ stage: 'idle' });
				},
				downloadAndInstallUpdate: noop,
				dismissUpdateResult: noop,
				cancelUpdate: noop,
				notifyPlaybackActive: noop
			};
		}
	})();`;
}
