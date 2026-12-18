/**
 * Mobile & Android-specific E2E verification scenarios.
 * Covers Android OTA/APK update dialogs at 360px, first-launch Découvrir & 1-attempt Google login,
 * unverified first-login retry recovery without ghost Invité state, 320px FR overflow bounds, and
 * Desktop Daylight LoginPage shadows.
 */

import assert from 'node:assert/strict';
import {
	attachErrorListeners,
	closeAllDialogs,
	MOBILE_VIEWPORTS,
	navigateSpa,
	openSettings,
	sleep,
	waitForAppReady
} from './harness.mjs';
import { inspectDaylightShadows, inspectViewportLayout } from './inspectors.mjs';

export async function runMobileFlowCases({ cdp, baseUrl, record, setSessionScript }) {
	await record('Android Update UI flow at 360px (OTA + APK dialogs, no overflow, EN colon spacing)', async () => {
		const runtimeErrors = [];
		const detach = attachErrorListeners(cdp, runtimeErrors);
		try {
			await setSessionScript({ mode: 'tauri-android', theme: 'light', locale: 'en', initialSignedIn: true, androidUpdateMode: 'ota-available' });
			await cdp.send('Emulation.setDeviceMetricsOverride', { width: 360, height: 780, deviceScaleFactor: 2, mobile: true });
			await cdp.send('Page.navigate', { url: `${baseUrl}/` });
			await waitForAppReady(cdp);

			await openSettings(cdp);
			await inspectViewportLayout(cdp, { viewport: MOBILE_VIEWPORTS[1], route: 'AndroidSettings-OTA', contextLabel: 'android-update' });

			const settingsText = await cdp.eval(`([...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player')?.innerText || '')`);
			assert.equal(/\S\s+:\s+\S/.test(settingsText), false, `Found ' : ' colon spacing in Android EN Settings: ${settingsText.match(/[^\n]*\S\s+:\s+\S[^\n]*/)?.[0]}`);

			await cdp.eval(`(() => {
				const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
				const btn = [...dlg.querySelectorAll('button')].find((b) => /Check now/i.test(b.textContent || ''));
				if (!btn) throw new Error('Android unified Check now button not found');
				btn.click();
			})()`);
			await cdp.eval(`(async () => {
				const deadline = Date.now() + 4_000;
				while (Date.now() < deadline) {
					const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player' && x.getBoundingClientRect().height > 0);
					if (dlg && (/Update ready|Applying update|Seaow Music update/i.test(dlg.textContent || ''))) return true;
					await new Promise((r) => setTimeout(r, 40));
				}
				throw new Error('MobileUiUpdateDialog did not open');
			})()`);
			await inspectViewportLayout(cdp, { viewport: MOBILE_VIEWPORTS[1], route: 'MobileUiUpdateDialog', contextLabel: 'android-update' });
			const otaDialogText = await cdp.eval(`([...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player')?.innerText || '')`);
			assert.equal(/\S\s+:\s+\S/.test(otaDialogText), false, `Found ' : ' colon spacing in MobileUiUpdateDialog EN: ${otaDialogText.match(/[^\n]*\S\s+:\s+\S[^\n]*/)?.[0]}`);
			await sleep(50);

			await setSessionScript({ mode: 'tauri-android', theme: 'light', locale: 'en', initialSignedIn: true, androidUpdateMode: 'apk-available' });
			await cdp.send('Page.navigate', { url: `${baseUrl}/` });
			await waitForAppReady(cdp);
			await openSettings(cdp);
			await cdp.eval(`(() => {
				const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player');
				const btn = [...dlg.querySelectorAll('button')].find((b) => /Check now/i.test(b.textContent || ''));
				btn.click();
			})()`);
			await cdp.eval(`(async () => {
				const deadline = Date.now() + 4_000;
				while (Date.now() < deadline) {
					const dlg = [...document.querySelectorAll('[role="dialog"]')].find((x) => x.id !== 'expanded-player' && x.getBoundingClientRect().height > 0);
					if (dlg && /Update available/i.test(dlg.textContent || '')) return true;
					await new Promise((r) => setTimeout(r, 40));
				}
				throw new Error('MobileUpdateDialog did not open');
			})()`);
			await inspectViewportLayout(cdp, { viewport: MOBILE_VIEWPORTS[1], route: 'MobileUpdateDialog', contextLabel: 'android-update' });

			assert.deepEqual(runtimeErrors, [], `Runtime errors: ${runtimeErrors.join('; ')}`);
		} finally {
			detach();
		}
	});

	await record('Mobile first-launch opens Découvrir + Sélection aléatoire & signs in via Paramètres in 1 attempt', async () => {
		const runtimeErrors = [];
		const detach = attachErrorListeners(cdp, runtimeErrors);
		try {
			await setSessionScript({ mode: 'tauri-android', theme: 'dark', locale: 'fr', initialSignedIn: false, displayName: '' });
			await cdp.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
			await cdp.send('Page.navigate', { url: `${baseUrl}/` });
			await waitForAppReady(cdp);

			const firstLaunch = await cdp.eval(`(() => ({
				hasHome: Boolean(document.querySelector('[data-mobile-home]')),
				topBarText: document.querySelector('[data-topbar]')?.textContent || '',
				homeText: document.querySelector('[data-mobile-home]')?.textContent || '',
				navLinks: [...document.querySelectorAll('nav.mobile-nav a')].map((a) => a.getAttribute('href')),
				hasLogoSvg: Boolean(document.querySelector('svg[data-seaow-logo], svg.seaow-logo'))
			}))()`);
			assert.equal(firstLaunch.hasHome, true, 'Expected MobileHomeView on unauthenticated Android launch');
			assert.match(firstLaunch.topBarText, /Découvrir/, `Expected Découvrir in MobileTopBar, got "${firstLaunch.topBarText}"`);
			assert.match(firstLaunch.homeText, /Sélection aléatoire/, 'Expected Sélection aléatoire on unauthenticated MobileHomeView');
			assert.deepEqual(firstLaunch.navLinks, ['/', '/search', '/library']);
			assert.equal(firstLaunch.hasLogoSvg, false);

			await navigateSpa(cdp, '/downloads');
			await inspectViewportLayout(cdp, { viewport: MOBILE_VIEWPORTS[0], route: '/downloads', contextLabel: 'android-mobile' });
			assert.equal(await cdp.eval(`Boolean(document.querySelector('[data-mobile-downloads]'))`), true, 'Expected MobileDownloadsView at /downloads');

			await navigateSpa(cdp, '/songs');
			await inspectViewportLayout(cdp, { viewport: MOBILE_VIEWPORTS[0], route: '/songs', contextLabel: 'android-mobile' });
			assert.equal(await cdp.eval(`Boolean(document.querySelector('[data-mobile-songs]'))`), true, 'Expected MobileSongsView at /songs');

			await openSettings(cdp);
			const clickedAdd = await cdp.eval(`(() => {
				const btn = document.querySelector('[data-mobile-add-account]');
				if (!btn) return false;
				btn.click();
				return true;
			})()`);
			assert.equal(clickedAdd, true, 'Connect Google account row not found in MobileSettingsView');

			await cdp.eval(`(async () => {
				const deadline = Date.now() + 4_000;
				while (Date.now() < deadline) {
					if ((window.__SEAOW_E2E_STATE__?.openedAuthUrls?.length || 0) > 0) return true;
					await new Promise((r) => setTimeout(r, 30));
				}
				throw new Error('__SEAOW_ANDROID__.openAuth was not triggered after clicking add account');
			})()`);

			await cdp.eval(`window.__SEAOW_ON_ANDROID_COOKIES__('SAPISID=valid_sapisid; SID=valid_sid', '0', '', 1)`);

			const accountText = await cdp.eval(`(async () => {
				const deadline = Date.now() + 4_000;
				while (Date.now() < deadline) {
					const settingsText = document.querySelector('[data-mobile-settings]')?.textContent || '';
					if (/Test User/.test(settingsText)) return settingsText;
					await new Promise((r) => setTimeout(r, 30));
				}
				throw new Error('MobileSettingsView did not update to Test User after cookie callback');
			})()`);
			assert.match(accountText, /Test User/);
			assert.equal(/Invité|Guest/i.test(accountText), false);

			await closeAllDialogs(cdp);
			const greetingText = await cdp.eval(`document.querySelector('[data-topbar]')?.textContent || ''`);
			assert.match(greetingText, /Test User/);
			assert.deepEqual(runtimeErrors, [], `Runtime errors: ${runtimeErrors.join('; ')}`);
		} finally {
			detach();
		}
	});

	await record('Mobile unverified first login shows error & retry in Settings without ghost Invité state', async () => {
		const runtimeErrors = [];
		const detach = attachErrorListeners(cdp, runtimeErrors);
		try {
			await setSessionScript({ mode: 'tauri-android', theme: 'dark', locale: 'fr', initialSignedIn: false, displayName: '', authBehavior: 'unverified-first' });
			await cdp.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
			await cdp.send('Page.navigate', { url: `${baseUrl}/` });
			await waitForAppReady(cdp);

			await openSettings(cdp);
			await cdp.eval(`document.querySelector('[data-mobile-add-account]')?.click()`);
			await sleep(120);

			await cdp.eval(`window.__SEAOW_ON_ANDROID_COOKIES__('SAPISID=immature', '0', '', 1)`);
			await cdp.eval(`(async () => {
				const deadline = Date.now() + 4_000;
				while (Date.now() < deadline) {
					const settings = document.querySelector('[data-mobile-settings]');
					const retryBtn = settings && [...settings.querySelectorAll('button')].find((b) => /Réessayer|Try again/i.test(b.textContent || ''));
					if (retryBtn) return true;
					await new Promise((r) => setTimeout(r, 30));
				}
				throw new Error('MobileSettingsView did not show retry CTA on unverified Android first-login attempt');
			})()`);

			const stateAfterFail = await cdp.eval(`(() => {
				const settings = document.querySelector('[data-mobile-settings]');
				const retryBtn = settings && [...settings.querySelectorAll('button')].find((b) => /Réessayer|Try again/i.test(b.textContent || ''));
				return {
					settingsText: settings?.textContent || '',
					buttonDisabled: Boolean(retryBtn?.disabled),
					topBarText: document.querySelector('[data-topbar]')?.textContent || ''
				};
			})()`);

			assert.equal(/Test User|Invité|Guest/i.test(stateAfterFail.topBarText), false, 'Unverified login must NOT ghost-authenticate TopBar');
			assert.match(stateAfterFail.topBarText, /Découvrir/);
			assert.equal(stateAfterFail.buttonDisabled, false, 'Retry button must be enabled');

			await cdp.eval(`(() => {
				const settings = document.querySelector('[data-mobile-settings]');
				const btn = [...settings.querySelectorAll('button')].find((b) => /Réessayer|Try again/i.test(b.textContent || ''));
				btn.click();
			})()`);
			await sleep(120);
			await cdp.eval(`window.__SEAOW_ON_ANDROID_COOKIES__('SAPISID=valid_sapisid; SID=valid_sid', '0', '', 1)`);

			const recoveredUser = await cdp.eval(`(async () => {
				const deadline = Date.now() + 4_000;
				while (Date.now() < deadline) {
					const text = document.querySelector('[data-mobile-settings]')?.textContent || '';
					if (/Test User/.test(text)) return text;
					await new Promise((r) => setTimeout(r, 30));
				}
				throw new Error('Retry did not complete login into Test User');
			})()`);
			assert.match(recoveredUser, /Test User/);
			assert.deepEqual(runtimeErrors, [], `Runtime errors: ${runtimeErrors.join('; ')}`);
		} finally {
			detach();
		}
	});

	await record('320x568 FR MobileSettingsView buttons do not overflow & Desktop Daylight LoginPage uses light shadow', async () => {
		const runtimeErrors = [];
		const detach = attachErrorListeners(cdp, runtimeErrors);
		try {
			await setSessionScript({ mode: 'tauri-desktop', theme: 'light', locale: 'fr', initialSignedIn: false });
			await cdp.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
			await cdp.send('Page.navigate', { url: `${baseUrl}/` });
			await waitForAppReady(cdp);
			await inspectDaylightShadows(cdp, 'LoginPage-Daylight', ['div.rounded-\\[32px\\]']);

			await setSessionScript({ mode: 'tauri-android', theme: 'light', locale: 'fr', initialSignedIn: true });
			await cdp.send('Emulation.setDeviceMetricsOverride', { width: 320, height: 568, deviceScaleFactor: 2, mobile: true });
			await cdp.send('Page.navigate', { url: `${baseUrl}/` });
			await waitForAppReady(cdp);
			await openSettings(cdp);
			await inspectViewportLayout(cdp, { viewport: { name: 'mobile-320', width: 320, height: 568, mobile: true }, route: 'SettingsDialog', contextLabel: 'fr-320' });
			const clippedBtns = await cdp.eval(`(() => {
				const dlg = document.querySelector('[data-mobile-settings]');
				const out = [];
				for (const b of dlg.querySelectorAll('button')) {
					const r = b.getBoundingClientRect();
					if (r.width === 0 || r.height === 0) continue;
					if (b.scrollWidth > b.clientWidth + 1) {
						out.push({ text: (b.textContent || '').trim(), scrollWidth: b.scrollWidth, clientWidth: b.clientWidth });
					}
				}
				return out;
			})()`);
			assert.deepEqual(clippedBtns, [], `MobileSettingsView buttons overflow at 320px FR: ${JSON.stringify(clippedBtns)}`);
			assert.deepEqual(runtimeErrors, [], `Runtime errors: ${runtimeErrors.join('; ')}`);
		} finally {
			detach();
		}
	});
}
