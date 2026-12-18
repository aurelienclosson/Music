/**
 * Desktop & multi-viewport matrix E2E verification scenarios.
 * Covers the viewport/theme/locale matrix (routes, chrome collisions, Daylight contrast/shadows,
 * Settings/Sound dialogs, NowPlaying), FR <-> EN language toggle completeness, and Desktop Update UI.
 */

import assert from 'node:assert/strict';
import {
	ALL_VIEWPORTS,
	attachErrorListeners,
	closeAllDialogs,
	closeNowPlaying,
	closeTopDialog,
	DESKTOP_VIEWPORTS,
	MOBILE_VIEWPORTS,
	navigateSpa,
	openNowPlaying,
	openSettings,
	openSoundFromSettings,
	ROUTES,
	sleep,
	waitForAppReady,
	waitForRouteSettled
} from './harness.mjs';
import { inspectDaylightContrast, inspectDaylightShadows, inspectViewportLayout } from './inspectors.mjs';

export async function runMatrixCases({ cdp, baseUrl, record, setSessionScript }) {
	const matrixPasses = [
		{ theme: 'dark', locale: 'fr', viewports: ALL_VIEWPORTS },
		{ theme: 'light', locale: 'en', viewports: ALL_VIEWPORTS },
		{ theme: 'light', locale: 'fr', viewports: [DESKTOP_VIEWPORTS[1], MOBILE_VIEWPORTS[1], MOBILE_VIEWPORTS[3]] },
		{ theme: 'dark', locale: 'en', viewports: [DESKTOP_VIEWPORTS[2], MOBILE_VIEWPORTS[0]] }
	];

	for (const pass of matrixPasses) {
		for (const vp of pass.viewports) {
			const label = `browser/${pass.theme}/${pass.locale}/${vp.name}`;
			await record(`Layout, chrome, routes, modals & contrast [${label}]`, async () => {
				const runtimeErrors = [];
				const detach = attachErrorListeners(cdp, runtimeErrors);
				try {
					await setSessionScript({ mode: 'browser', theme: pass.theme, locale: pass.locale, seedQueue: true });
					await cdp.send('Emulation.setDeviceMetricsOverride', {
						width: vp.width,
						height: vp.height,
						deviceScaleFactor: vp.mobile ? 2 : 1,
						mobile: vp.mobile
					});
					await cdp.send('Page.navigate', { url: `${baseUrl}/` });
					await waitForAppReady(cdp);

					const hasDarkClass = await cdp.eval(`document.documentElement.classList.contains('dark')`);
					assert.equal(hasDarkClass, pass.theme === 'dark', `Expected html.dark=${pass.theme === 'dark'}`);

					const passErrors = [];
					const tryCheck = async (fn) => {
						try {
							await fn();
						} catch (e) {
							passErrors.push(e instanceof Error ? e.message : String(e));
						}
					};

					for (const route of ROUTES) {
						if (route !== '/') await navigateSpa(cdp, route);
						else await waitForRouteSettled(cdp, '/');

						await tryCheck(() => inspectViewportLayout(cdp, { viewport: vp, route, contextLabel: label }));

						if (pass.theme === 'light' && route === '/') {
							await tryCheck(() => inspectDaylightShadows(cdp, `${label}${route}`, [
								'[data-topbar] button[aria-haspopup="menu"]',
								'[data-topbar] button[aria-label*="Ensemble"], [data-topbar] button[aria-label*="Together"]',
								'[data-topbar] form',
								'main section',
								'main section div.music-card',
								'main section div.music-card button',
								'main section a[href^="/playlist/"], main section a[href^="/album/"], main > div > div.rounded-3xl',
								'aside'
							]));
						}

						if (pass.theme === 'light' && route === '/playlist/MPSPdemo') {
							if (vp.mobile) {
								await tryCheck(async () => {
									await cdp.eval(`(() => {
										const btn = document.querySelector('[data-track-index] button');
										if (btn) btn.click();
									})()`);
									await sleep(120);
									const activeMobileRows = await cdp.eval(`document.querySelectorAll('[data-track-index] button span').length`);
									assert.ok(activeMobileRows >= 1, 'Expected MobileTrackRow title after activating row');
									await inspectDaylightContrast(cdp, `${label}${route}`);
									await inspectDaylightShadows(cdp, `${label}${route}`, ['[data-mobile-immersive]']);
								});
							} else {
								await tryCheck(async () => {
									await cdp.eval(`(() => {
										const row = document.querySelector('[role="table"] [role="row"][data-track-index]');
										if (row) {
											row.focus();
											row.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
										}
									})()`);
									await sleep(120);
									const activeRowCount = await cdp.eval(`document.querySelectorAll('[role="table"] [role="row"][data-track-index] p.text-primary').length`);
									assert.ok(activeRowCount >= 1, 'Expected active TrackList row after activating row');
									await inspectDaylightContrast(cdp, `${label}${route}`);
									await inspectDaylightShadows(cdp, `${label}${route}`, ['main > div']);
								});
							}
						}

						if (vp.mobile && route === '/playlist/MPSPdemo') {
							await tryCheck(async () => {
								const badTap = await cdp.eval(`(() => {
									const isCollectionMenu = document.querySelector('[data-mobile-immersive]');
									if (!isCollectionMenu) return { error: 'MobileCollectionView not mounted' };
									const btns = [...document.querySelectorAll('[data-track-index] button')].filter((b) => b.getBoundingClientRect().width > 0);
									if (!btns.length) return { error: 'MobileTrackRow buttons not found' };
									for (const b of btns) {
										const r = b.getBoundingClientRect();
										if (r.width < 40 || r.height < 40) return { label: b.getAttribute('aria-label'), width: r.width, height: r.height };
									}
									return null;
								})()`);
								assert.equal(badTap, null, `MobileCollectionView TrackRow tap target < 40px: ${JSON.stringify(badTap)}`);
							});
						}

						if (pass.locale === 'en' && route === '/explore') {
							await tryCheck(async () => {
								const exploreText = await cdp.eval(`document.querySelector('main')?.innerText || ''`);
								for (const leakedFr of ['Détente', 'Sommeil', 'Triste', 'Énergie', 'Bonne humeur', 'Fête', 'Pour la route', 'Concentration', 'Rap français', 'Électro', 'Classique', 'Indé']) {
									assert.equal(exploreText.includes(leakedFr), false, `Untranslated French mood/genre "${leakedFr}" leaked in EN mode`);
								}
							});
						}

						if (pass.theme === 'light' && route === '/explore') {
							await tryCheck(() => inspectDaylightShadows(cdp, `${label}${route}`, ['main a[href^="/browse/"]']));
						}
					}

					await openSettings(cdp);
					await tryCheck(() => inspectViewportLayout(cdp, { viewport: vp, route: 'SettingsDialog', contextLabel: label }));
					if (vp.mobile) {
						await tryCheck(async () => {
							const badThemeRow = await cdp.eval(`(() => {
								const row = document.querySelector('[data-mobile-theme-row]');
								if (!row) return { error: 'MobileSettingsView theme row not found' };
								row.click();
								return null;
							})()`);
							assert.equal(badThemeRow, null);
							await sleep(120);
							const badSeg = await cdp.eval(`(() => {
								const btns = [...document.querySelectorAll('[data-mobile-settings] button')].filter((b) => b.getBoundingClientRect().width > 0);
								for (const b of btns) {
									const r = b.getBoundingClientRect();
									if (r.height < 40) return { text: b.textContent?.trim(), width: r.width, height: r.height };
								}
								return null;
							})()`);
							assert.equal(badSeg, null, `MobileSettingsView button tap target < 40px: ${JSON.stringify(badSeg)}`);
						});
					}
					if (pass.theme === 'light') {
						await tryCheck(() => inspectDaylightContrast(cdp, `${label}/SettingsDialog`));
						if (!vp.mobile) {
							await tryCheck(async () => {
								await cdp.eval(`(() => {
									const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
									const btn = dlg?.querySelector('button[aria-haspopup="listbox"]');
									if (btn) btn.click();
								})()`);
								await sleep(160);
								await inspectDaylightShadows(cdp, `${label}/Select`, ['[role="listbox"]']);
								await cdp.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
								await sleep(120);
							});
						}
					}

					await openSoundFromSettings(cdp);
					await tryCheck(() => inspectViewportLayout(cdp, { viewport: vp, route: 'SoundDialog', contextLabel: label }));
					await closeAllDialogs(cdp);

					if (pass.theme === 'light' && vp.name === 'desktop-1280') {
						await tryCheck(async () => {
							await cdp.eval(`document.querySelector('[data-topbar] button[aria-haspopup="menu"]')?.click()`);
							await sleep(160);
							await inspectDaylightShadows(cdp, `${label}/AccountPopover`, ['[role="menu"]']);
							await cdp.eval(`document.querySelector('[data-topbar] button[aria-haspopup="menu"]')?.click()`);
							await sleep(120);
						});
					}

					await openNowPlaying(cdp, vp.mobile);
					await tryCheck(() => inspectViewportLayout(cdp, { viewport: vp, route: 'NowPlaying', contextLabel: label }));
					if (pass.theme === 'light') {
						await tryCheck(() => inspectDaylightContrast(cdp, `${label}/NowPlaying`));
					}
					if (vp.mobile) {
						if (vp.height < 500) {
							await tryCheck(async () => {
								const badTransport = await cdp.eval(`(() => {
									const out = [];
									for (const re of [/Lecture aléatoire|Shuffle/i, /Répét|Repeat/i]) {
										const btn = [...document.querySelectorAll('#expanded-player button[aria-label]')].find((b) => re.test(b.getAttribute('aria-label') || '') && b.getBoundingClientRect().width > 0);
										if (!btn) out.push({ missing: re.source });
										else {
											const r = btn.getBoundingClientRect();
											if (r.width < 40 || r.height < 40) out.push({ label: btn.getAttribute('aria-label'), width: r.width, height: r.height });
										}
									}
									return out;
								})()`);
								assert.deepEqual(badTransport, [], `NowPlaying landscape transport tap targets < 40px: ${JSON.stringify(badTransport)}`);
							});
						} else {
							await tryCheck(async () => {
								const npMeta = await cdp.eval(`(() => {
									const actions = document.querySelector('#expanded-player [data-mobile-np-actions]');
									const btns = actions ? [...actions.querySelectorAll('button')] : [];
									const tabs = [...document.querySelectorAll('#expanded-player [data-mobile-np-tabs] button')];
									const focusBtn = document.querySelector('#expanded-player [data-mobile-focus-btn]');
									return {
										hasHeart: btns[0]?.hasAttribute('data-mobile-np-heart') || false,
										hasAddPlaylistRightOfHeart: btns[1]?.hasAttribute('data-mobile-np-add-playlist') || false,
										tabCount: tabs.length,
										hasFocusBtn: Boolean(focusBtn)
									};
								})()`);
								assert.equal(npMeta.hasHeart, true, 'Missing Heart button in Mobile NowPlaying');
								assert.equal(npMeta.hasAddPlaylistRightOfHeart, true, 'Expected list-plus directly right of Heart in Mobile NowPlaying');
								assert.equal(npMeta.tabCount, 3, 'Expected 3 switcher buttons (Paroles · Focus · À suivre)');
								assert.equal(npMeta.hasFocusBtn, true, 'Missing Focus toggle button in Mobile NowPlaying');
							});
						}

						for (const viewKind of ['next', 'lyrics']) {
							await cdp.eval(`(() => {
								const re = ${viewKind === 'next' ? "/File d[’']attente|Queue|À suivre|Up next/i" : '/Paroles|Lyrics/i'};
								const btn = [...document.querySelectorAll('#expanded-player button')].find((b) => re.test(b.textContent || '') && b.getBoundingClientRect().width > 0);
								if (!btn) throw new Error('NowPlaying switcher button not found: ' + re.source);
								btn.click();
							})()`);
							await sleep(300);
							await tryCheck(() => inspectViewportLayout(cdp, { viewport: vp, route: `NowPlaying-${viewKind}`, contextLabel: label }));
							if (vp.height < 500) {
								await tryCheck(async () => {
									const badTabs = await cdp.eval(`(() => {
										const btns = [...document.querySelectorAll('#expanded-player button')].filter((b) => /Paroles|Lyrics|Focus|File d[’']attente|Queue|À suivre|Up next/i.test(b.textContent || '') && b.getBoundingClientRect().width > 0);
										if (btns.length < 3) return [{ missing: 'landscape Paroles/Focus/File d’attente buttons' }];
										const out = [];
										for (const t of btns) {
											const r = t.getBoundingClientRect();
											if (r.width < 40 || r.height < 40) out.push({ label: t.getAttribute('aria-label') || t.textContent?.trim(), width: r.width, height: r.height });
										}
										return out;
									})()`);
									assert.deepEqual(badTabs, [], `NowPlaying landscape switcher tap targets < 40px: ${JSON.stringify(badTabs)}`);
								});
							}
							if (viewKind === 'next') {
								await tryCheck(async () => {
									const badClear = await cdp.eval(`(() => {
										const btn = [...document.querySelectorAll('#expanded-player button')].find((b) => /Vider la file|Clear queue/i.test((b.textContent || '') + ' ' + (b.getAttribute('aria-label') || '')) && b.getBoundingClientRect().width > 0);
										if (!btn) return { error: 'Clear queue button not found' };
										const r = btn.getBoundingClientRect();
										return r.width < 40 || r.height < 40 ? { width: r.width, height: r.height } : null;
									})()`);
									assert.equal(badClear, null, `NowPlaying Clear Queue mobile tap target < 40px: ${JSON.stringify(badClear)}`);
								});
							}
							if (pass.theme === 'light') {
								await tryCheck(() => inspectDaylightContrast(cdp, `${label}/NowPlaying-${viewKind}`));
							}
						}
						await cdp.eval(`(() => {
							const np = document.querySelector('#expanded-player');
							const backBtn = np?.querySelector('header button[aria-label*="Masquer"], header button[aria-label*="Hide"]');
							if (backBtn) backBtn.click();
						})()`);
						await sleep(160);
					}
					await closeNowPlaying(cdp);
					assert.deepEqual(runtimeErrors, [], `Runtime errors detected: ${runtimeErrors.join('; ')}`);
					if (passErrors.length > 0) throw new Error(passErrors.join('\n        '));
				} finally {
					detach();
				}
			});
		}
	}
}

export async function runDesktopFlowCases({ cdp, baseUrl, record, setSessionScript }) {
	await record('Language completeness FR <-> EN toggle & Linux platform-neutral copy', async () => {
		const runtimeErrors = [];
		const detach = attachErrorListeners(cdp, runtimeErrors);
		try {
			await setSessionScript({
				mode: 'tauri-desktop', theme: 'light', locale: 'fr', initialSignedIn: true, seedQueue: true, platform: 'Linux x86_64'
			});
			await cdp.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
			await cdp.send('Page.navigate', { url: `${baseUrl}/` });
			await waitForAppReady(cdp);

			await openSettings(cdp);
			await cdp.eval(`(() => {
				const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
				const langBtn = [...dlg.querySelectorAll('button[aria-haspopup="listbox"]')].find((b) => /langue|language/i.test(b.getAttribute('aria-label') || ''));
				if (!langBtn) throw new Error('Language Select button not found');
				langBtn.click();
			})()`);
			await sleep(120);
			await cdp.eval(`(() => {
				const opts = [...document.querySelectorAll('[role="listbox"] [role="option"]')];
				const enOpt = opts.find((o) => /english/i.test(o.textContent || ''));
				if (!enOpt) throw new Error('English option not found');
				enOpt.click();
			})()`);
			await sleep(200);

			const settingsEnText = await cdp.eval(`(() => {
				const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
				return dlg ? dlg.innerText : '';
			})()`);

			assert.equal(/\S\s+:\s+\S/.test(settingsEnText), false, `Found French ' : ' colon spacing in English Settings: ${settingsEnText.match(/[^\n]*\S\s+:\s+\S[^\n]*/)?.[0]}`);
			assert.equal(/\bWindows\b/.test(settingsEnText), false, `Found 'Windows' wording in Linux Desktop Settings: ${settingsEnText.match(/[^\n]*Windows[^\n]*/)?.[0]}`);
			assert.match(settingsEnText, /Settings/);
			assert.doesNotMatch(settingsEnText, /Paramètres/);

			await closeTopDialog(cdp);
			await navigateSpa(cdp, '/album/al-2-0');
			const albumEn = await cdp.eval(`document.querySelector('main')?.innerText || ''`);
			assert.equal(albumEn.includes('Cet album'), false, 'Found untranslated "Cet album" in English mode');

			await navigateSpa(cdp, '/artist/aster');
			const artistEn = await cdp.eval(`document.querySelector('main')?.innerText || ''`);
			assert.equal(artistEn.includes('Cet artiste'), false, 'Found untranslated "Cet artiste" in English mode');

			await navigateSpa(cdp, '/playlist/PLdemo1');
			const plEn = await cdp.eval(`document.querySelector('main')?.innerText || ''`);
			assert.equal(plEn.includes('Cette playlist'), false, 'Found untranslated "Cette playlist" in English mode');

			assert.deepEqual(runtimeErrors, [], `Runtime errors: ${runtimeErrors.join('; ')}`);
		} finally {
			detach();
		}
	});

	await record('Desktop Update UI flow (Settings -> UpdateDialog -> UpdateScreen -> failed state)', async () => {
		const runtimeErrors = [];
		const detach = attachErrorListeners(cdp, runtimeErrors);
		try {
			await setSessionScript({ mode: 'tauri-desktop', theme: 'dark', locale: 'en', initialSignedIn: true, desktopUpdateBehavior: 'installing' });
			await cdp.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
			await cdp.send('Page.navigate', { url: `${baseUrl}/` });
			await waitForAppReady(cdp);

			await openSettings(cdp);
			const btnInfo = await cdp.eval(`(() => {
				const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
				const btn = [...dlg.querySelectorAll('button')].find((b) => /^Check$/i.test((b.textContent || '').trim()));
				if (!btn) return null;
				const r = btn.getBoundingClientRect();
				return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, vw: window.innerWidth };
			})()`);
			assert.ok(btnInfo, 'Desktop Settings Check update button not found');
			assert.ok(btnInfo.left >= 0 && btnInfo.right <= btnInfo.vw, 'Desktop update button clipped outside viewport');

			await cdp.eval(`(() => {
				const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
				const btn = [...dlg.querySelectorAll('button')].find((b) => /^Check$/i.test((b.textContent || '').trim()));
				btn.click();
			})()`);
			await cdp.eval(`(async () => {
				const deadline = Date.now() + 4_000;
				while (Date.now() < deadline) {
					const dlgs = [...document.querySelectorAll('[role="dialog"]')].filter((x) => x.id !== 'expanded-player' && x.getBoundingClientRect().height > 0);
					if (dlgs.find((d) => /Update available/i.test(d.textContent || ''))) return true;
					await new Promise((r) => setTimeout(r, 40));
				}
				throw new Error('UpdateDialog did not open after clicking Check');
			})()`);
			await inspectViewportLayout(cdp, { viewport: { name: 'desktop-1280', width: 1280, height: 800, mobile: false }, route: 'UpdateDialog', contextLabel: 'desktop-update' });

			await cdp.eval(`(() => {
				const updateDlg = [...document.querySelectorAll('[role="dialog"]')].find((d) => /Update available/i.test(d.textContent || ''));
				const installBtn = [...updateDlg.querySelectorAll('button')].find((b) => /Update now|Install/i.test(b.textContent || ''));
				if (!installBtn) throw new Error('Install button not found in UpdateDialog');
				installBtn.click();
			})()`);
			await cdp.eval(`(async () => {
				const deadline = Date.now() + 4_000;
				while (Date.now() < deadline) {
					const screen = document.querySelector('[role="status"]');
					if (screen && /42%|Downloading/i.test(screen.textContent || '')) return true;
					await new Promise((r) => setTimeout(r, 40));
				}
				throw new Error('UpdateScreen did not appear during installing state');
			})()`);

			await openSettings(cdp);
			const installingBtn = await cdp.eval(`(() => {
				const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
				const btn = [...dlg.querySelectorAll('button')].find((b) => /View update|Voir la mise à jour/i.test(b.textContent || ''));
				if (!btn) return null;
				return { disabled: btn.disabled, text: (btn.textContent || '').trim() };
			})()`);
			assert.ok(installingBtn, 'Settings update button not found during installing state');
			assert.equal(installingBtn.disabled, false, 'Desktop Settings update button must remain clickable during installing to reveal UpdateScreen');
			await cdp.eval(`(() => {
				const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
				const btn = [...dlg.querySelectorAll('button')].find((b) => /View update|Voir la mise à jour/i.test(b.textContent || ''));
				btn.click();
			})()`);
			const settingsClosed = await cdp.eval(`(async () => {
				const deadline = Date.now() + 1_500;
				while (Date.now() < deadline) {
					const open = [...document.querySelectorAll('[role="dialog"]')].some((x) => x.id !== 'expanded-player' && x.getBoundingClientRect().height > 0);
					if (!open) return true;
					await new Promise((r) => setTimeout(r, 40));
				}
				return false;
			})()`);
			assert.equal(settingsClosed, true, 'Clicking Settings update button during installing must close Settings to reveal UpdateScreen');

			await setSessionScript({ mode: 'tauri-desktop', theme: 'dark', locale: 'en', initialSignedIn: true, desktopUpdateBehavior: 'failed' });
			await cdp.send('Page.navigate', { url: `${baseUrl}/` });
			await waitForAppReady(cdp);
			await openSettings(cdp);
			await cdp.eval(`(() => {
				const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
				const btn = [...dlg.querySelectorAll('button')].find((b) => /^Check$/i.test((b.textContent || '').trim()));
				btn.click();
			})()`);
			await cdp.eval(`(async () => {
				const deadline = Date.now() + 4_000;
				while (Date.now() < deadline) {
					const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
					if (dlg && /Could not check for updates/i.test(dlg.textContent || '')) return true;
					await new Promise((r) => setTimeout(r, 40));
				}
				throw new Error('Failed update status text did not appear in SettingsDialog');
			})()`);

			assert.deepEqual(runtimeErrors, [], `Runtime errors: ${runtimeErrors.join('; ')}`);
		} finally {
			detach();
		}
	});
}
