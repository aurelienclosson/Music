/**
 * Regression suite for Seaow Connect, Desktop PixelWave, and v2.0.0 Pure-Native Android invariants.
 *
 * Verifies:
 * - Pure-native Android manifests, Media3 `MediaLibraryService` (zero duplicate manual `requestAudioFocus`),
 *   Android Auto browse tree, Bluetooth post-call SCO recovery, zero startup `WebView` bridge,
 *   and `seaow://connect/pair` deep-link handling.
 * - Offline QR encoder + jsQR round-trip, Connect remote playback delegation, and responsive PixelWave width.
 */
import assert from 'node:assert/strict';
import { access, readFile } from 'node:fs/promises';
import path from 'node:path';
import { test } from 'node:test';
import { createPlayerFixture, loadSvelteModule, mkTrack, repoRoot, uiRoot } from './svelteModuleHarness.mjs';

test('Android v2.0.0 pure-native manifests, zero startup WebView, MediaLibraryService, zero duplicate AudioFocus, and SCO recovery', async () => {
	const readRepo = (rel) => readFile(path.join(repoRoot, rel), 'utf8');

	// Web zoom-disable contracts remain intact in legacy web assets.
	const appHtml = await readRepo('apps/desktop/web/src/app.html');
	assert.match(appHtml, /maximum-scale=1/);
	assert.match(appHtml, /user-scalable=no/);

	const appCss = await readRepo('apps/desktop/web/src/app.css');
	assert.match(appCss, /touch-action:\s*pan-x pan-y/);

	const mobileNav = await readRepo('apps/desktop/web/src/lib/components/mobile/layout/MobileNav.svelte');
	assert.equal(/pinch-zoom/.test(mobileNav), false, 'MobileNav must not re-enable pinch-zoom');

	// Pure-native MainActivity hosts Jetpack Compose with zero persistent WebView or JavascriptInterface bridge.
	const mainActivity = await readRepo('apps/android/app/src/main/kotlin/com/seaow/music/MainActivity.kt');
	const bluetoothRouter = await readRepo('apps/android/app/src/main/kotlin/com/seaow/music/AndroidBluetoothRouter.kt');
	assert.match(mainActivity, /class\s+MainActivity\s*:\s*ComponentActivity\(\)/);
	assert.match(mainActivity, /SeaowMobileShell\(/);
	assert.equal(/@JavascriptInterface/.test(mainActivity), false, 'MainActivity must not expose a WebView JS bridge');
	await assert.rejects(
		access(path.join(repoRoot, 'apps/android/app/src/main/kotlin/com/seaow/music/AndroidWebViewBridge.kt')),
		{ code: 'ENOENT' },
		'Retired AndroidWebViewBridge.kt must remain deleted in v2.0.0'
	);

	// Post-call / Bluetooth HFP SCO volume-0 recovery and output routing.
	assert.match(bluetoothRouter, /OnModeChangedListener/);
	assert.match(bluetoothRouter, /ACTION_SCO_AUDIO_STATE_UPDATED/);
	assert.match(bluetoothRouter, /shouldRestoreStreamVolumeAfterCall/);
	assert.match(bluetoothRouter, /onPostCallRouteRestored/);

	// Android Auto MediaLibraryService + MediaBrowserService + automotive_app_desc.xml.
	const manifest = await readRepo('apps/android/app/src/main/AndroidManifest.xml');
	assert.match(manifest, /com\.google\.android\.gms\.car\.application/);
	assert.match(manifest, /@xml\/automotive_app_desc/);
	assert.match(manifest, /android\.media\.browse\.MediaBrowserService/);
	assert.match(manifest, /androidx\.media3\.session\.MediaLibraryService/);

	const autoDesc = await readRepo('apps/android/app/src/main/res/xml/automotive_app_desc.xml');
	assert.match(autoDesc, /<uses\s+name="media"\s*\/>/);

	// SeaowMediaService extends Media3 MediaLibraryService, exposes Android Auto browse tree, and NEVER calls requestAudioFocus.
	const mediaService = await readRepo('apps/android/app/src/main/kotlin/com/seaow/music/SeaowMediaService.kt');
	const mediaLocks = await readRepo('apps/android/app/src/main/kotlin/com/seaow/music/SeaowMediaLocks.kt');
	assert.match(mediaService, /class\s+SeaowMediaService\s*:\s*MediaLibraryService\(\)/);
	assert.match(mediaService, /override\s+fun\s+onGetSession/);
	assert.match(mediaService, /override\s+fun\s+onGetLibraryRoot/);
	assert.match(mediaService, /override\s+fun\s+onGetChildren/);
	assert.match(mediaService, /fun\s+playFromMediaIdAsync/);
	assert.match(mediaService, /fun\s+playFromSearchAsync/);
	assert.match(mediaService, /hasResumableMediaSession/);
	assert.equal(
		/requestAudioFocus/.test(mediaService + mediaLocks),
		false,
		'CRITICAL: SeaowMediaService must NEVER request duplicate AudioFocus (Media3 ExoPlayer owns AudioFocus)'
	);

	const receiver = await readRepo('apps/android/app/src/main/kotlin/com/seaow/music/SeaowMediaButtonReceiver.kt');
	assert.match(receiver, /hasResumableMediaSession/);
});

test('Seaow Connect & Desktop PixelWave: QR scanner, jsQR round-trip, untrack auto-renew, transfer, deep-link, and dynamic wave width', async () => {
	// 1. Offline QR encoder + jsQR decoder round-trip with 4-module quiet zone.
	const { encodeQrMatrix } = await loadSvelteModule('src/lib/mobile/qrSvg.ts', {});
	const { default: jsQR } = await import('jsqr');
	for (const uri of ['seaow://connect/pair?code=A7B9K2', 'seaow://connect/pair?code=Y84G85']) {
		const m = encodeQrMatrix(uri);
		const pad = 4;
		const scale = 6;
		const w = (m.length + pad * 2) * scale;
		const rgba = new Uint8ClampedArray(w * w * 4).fill(255);
		for (let r = 0; r < m.length; r++) {
			for (let c = 0; c < m.length; c++) {
				if (!m[r][c]) continue;
				for (let dy = 0; dy < scale; dy++) {
					for (let dx = 0; dx < scale; dx++) {
						const idx = (((r + pad) * scale + dy) * w + ((c + pad) * scale + dx)) * 4;
						rgba[idx] = 11;
						rgba[idx + 1] = 11;
						rgba[idx + 2] = 15;
						rgba[idx + 3] = 255;
					}
				}
			}
		}
		const decoded = jsQR(rgba, w, w);
		assert.equal(decoded?.data, uri, `jsQR must decode ${uri} cleanly`);
	}

	// 2. extractPairCode handles raw codes, spaces, lowercase, and seaow:// deep-link URIs.
	const connectMod = await loadSvelteModule('src/lib/shared/connect.svelte.ts', {
		'#lib/shared/i18n.svelte.ts': { t: (k) => k },
		'#lib/shared/mock.ts': {},
		'#lib/shared/player.svelte.ts': {
			compactTracksWindow: (tracks, from = 0) => ({ tracks, index: from }),
			player: {
				volume: 70,
				muted: false,
				playing: false,
				elapsed: 0,
				length: 0,
				current: null,
				isRemote: false,
				localIsPlaying: false,
				localCurrent: null,
				remoteSession: null,
				setConnectSession() {},
				pauseLocalOnly() {},
				localSnapshot: () => ({ current: null, playing: false, position: 0, duration: 0, shuffleMode: 'off', repeat: 'off', queue: [], queueIndex: 0, priorityCount: 0 })
			}
		},
		'#lib/shared/settings.ts': { isAndroid: false },
		'#lib/shared/toast.svelte.ts': { toast: { show: () => {} } }
	});
	assert.equal(connectMod.extractPairCode('a7b 9k2'), 'A7B9K2');
	assert.equal(connectMod.extractPairCode('seaow://connect/pair?code=y84g85'), 'Y84G85');
	assert.equal(connectMod.extractPairCode('seaow://connect/pair?foo=1&code=ABC123&bar=2'), 'ABC123');
	assert.equal(connectMod.extractPairCode('12345'), '');
	assert.equal(connectMod.extractPairCode(''), '');

	// 3. PixelWaveProgress dynamically binds clientWidth so wide Desktop bars never stretch the wave.
	const waveSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/ui/PixelWaveProgress.svelte'), 'utf8');
	assert.match(waveSrc, /bind:clientWidth=\{trackWidth\}/);
	assert.match(waveSrc, /viewBox="0 0 \{waveWidth\} \{waveHeight\}"/);
	assert.equal(/const WAVE_WIDTH\s*=\s*400/.test(waveSrc), false, 'PixelWaveProgress must not hardcode a fixed 400px viewBox');

	// 4. Desktop & Mobile Connect sheets guard effects with untrack, auto-renew expired codes, use 4-module QR quiet zone, and omit <form>.
	const deskDevSrc = await readFile(path.join(uiRoot, 'src/lib/components/desktop/dialogs/DesktopDevicesPopover.svelte'), 'utf8');
	const mobLinkedSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileLinkedDevicesSheet.svelte'), 'utf8');
	const mobDevSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileDevicesSheet.svelte'), 'utf8');
	const scannerSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileQrScannerSheet.svelte'), 'utf8');
	const connectSrc = (
		await Promise.all([
			readFile(path.join(uiRoot, 'src/lib/shared/connect.svelte.ts'), 'utf8'),
			readFile(path.join(uiRoot, 'src/lib/shared/connectProtocol.ts'), 'utf8'),
			readFile(path.join(uiRoot, 'src/lib/shared/connectSocket.ts'), 'utf8'),
			readFile(path.join(uiRoot, 'src/lib/shared/connectHttp.ts'), 'utf8')
		])
	).join('\n');

	for (const [name, src] of [['DesktopDevicesPopover', deskDevSrc], ['MobileLinkedDevicesSheet', mobLinkedSrc]]) {
		assert.match(src, /untrack\(/, `${name} must wrap store reads inside untrack()`);
		assert.match(src, /ensureValidPairingCode/, `${name} must renew expired pairing codes`);
		assert.match(src, /-4 -4 \$\{qr\.size \+ 8\} \$\{qr\.size \+ 8\}/, `${name} QR must include a 4-module white quiet zone`);
		assert.equal(/<form\b/.test(src), false, `${name} must avoid <form> under CSP form-action 'none'`);
	}
	assert.match(mobLinkedSrc, /data-mobile-scan-qr/);
	assert.match(mobLinkedSrc, /ui\.mobileQrScannerOpen\s*=\s*true/);
	assert.match(mobDevSrc, /connect\.selectRemoteDevice\(dev\)/);
	assert.match(deskDevSrc, /connect\.selectRemoteDevice\(dev\)/);
	assert.equal(/<Slider\b/.test(deskDevSrc), false, 'DesktopDevicesPopover must not include an inline volume slider');
	assert.equal(/type="range"/.test(mobDevSrc), false, 'MobileDevicesSheet must not include an inline volume slider');
	assert.match(scannerSrc, /getUserMedia/);
	assert.match(scannerSrc, /decodeQrFromVideo/);
	assert.match(connectSrc, /case 'transfer':/);
	assert.match(connectSrc, /case 'play_tracks':/);
	assert.match(connectSrc, /WS_PING_INTERVAL_MS/);
	assert.match(connectSrc, /res\.status === 401/);

	// 5. Mobile NowPlaying renders ONE persistent portrait pill + ONE landscape pill, both using the animated fused capsule.
	const npMobileSrc = (
		await Promise.all([
			readFile(path.join(uiRoot, 'src/lib/components/shared/player/NowPlayingMobilePortrait.svelte'), 'utf8'),
			readFile(path.join(uiRoot, 'src/lib/components/shared/player/NowPlayingMobileLandscape.svelte'), 'utf8'),
			readFile(path.join(uiRoot, 'src/lib/components/shared/player/nowPlayingLayout.ts'), 'utf8')
		])
	).join('\n');
	assert.equal((npMobileSrc.match(/data-mobile-np-fused-capsule/g) ?? []).length, 2, 'Both mobile landscape and portrait pills must render the single animated fused capsule');
	assert.match(npMobileSrc, /calc\(66\.6667% - 5\.333px\)/);
	assert.equal((npMobileSrc.match(/data-mobile-np-tabs/g) ?? []).length, 2, 'NowPlaying must hoist ONE shared portrait pill across player/lyrics/queue + ONE landscape pill');

	// 6. Player Connect remote mode delegates controls & mirrors remote track/queue without mutating local queue.
	const { player: remoteTestPlayer } = await createPlayerFixture();
	const localTracks = [mkTrack('loc-1', 'Local Artist'), mkTrack('loc-2', 'Local Artist 2')];
	remoteTestPlayer.play(localTracks, 0);
	assert.equal(remoteTestPlayer.playing, true);
	assert.equal(remoteTestPlayer.current?.id, 'loc-1');

	const dispatched = [];
	const remoteQueue = [mkTrack('rem-1', 'Teddy Swims'), mkTrack('rem-2', 'Rosa Linn')];
	remoteTestPlayer.setConnectSession(
		{
			deviceId: 'pc-win',
			deviceName: 'PC Windows',
			platform: 'windows',
			outputName: 'Sony WH-1000XM5',
			playing: true,
			position: 42,
			duration: 210,
			updatedAtMs: Date.now(),
			shuffleMode: 'off',
			repeat: 'off',
			queue: remoteQueue,
			index: 0,
			priorityCount: 0
		},
		{
			send(cmd, payload) {
				dispatched.push({ cmd, payload });
				return true;
			}
		}
	);
	assert.equal(remoteTestPlayer.isRemote, true);
	assert.equal(remoteTestPlayer.localIsPlaying, false, 'entering remote mode must pause local engine immediately');
	assert.equal(remoteTestPlayer.current?.id, 'rem-1');
	assert.equal(remoteTestPlayer.localCurrent?.id, 'loc-1', 'local queue must remain untouched during remote mode');

	remoteTestPlayer.toggle();
	remoteTestPlayer.next();
	remoteTestPlayer.seek(77);
	remoteTestPlayer.cycleShuffle();
	remoteTestPlayer.cycleRepeat();
	remoteTestPlayer.jump(1);
	remoteTestPlayer.play([mkTrack('rem-3', 'Koda')], 0);
	assert.deepEqual(
		dispatched.map((d) => d.cmd),
		['pause', 'next', 'seek', 'shuffle', 'repeat', 'queue_jump', 'play_tracks']
	);
	assert.equal(remoteTestPlayer.localCurrent?.id, 'loc-1', 'remote commands must not overwrite local queue');

	remoteTestPlayer.setConnectSession(null, null);
	assert.equal(remoteTestPlayer.isRemote, false);
	assert.equal(remoteTestPlayer.current?.id, 'loc-1');

	// 7. Pure-native Android manifest & dispatch declare CAMERA permission and seaow://connect/pair deep-link handler.
	const manifestSrc = await readFile(path.join(repoRoot, 'apps/android/app/src/main/AndroidManifest.xml'), 'utf8');
	const mainActSrc = await readFile(path.join(repoRoot, 'apps/android/app/src/main/kotlin/com/seaow/music/MainActivity.kt'), 'utf8');
	const dispatchSrc = await readFile(path.join(repoRoot, 'apps/android/app/src/main/kotlin/com/seaow/music/AndroidMediaDispatch.kt'), 'utf8');
	const secPolSrc = await readFile(path.join(repoRoot, 'apps/android/app/src/main/kotlin/com/seaow/music/AndroidSecurityPolicy.kt'), 'utf8');
	assert.match(manifestSrc, /android\.permission\.CAMERA/);
	assert.match(manifestSrc, /android:scheme="seaow"/);
	assert.match(manifestSrc, /android:host="connect"/);
	assert.match(manifestSrc, /android:pathPrefix="\/pair"/);
	assert.match(secPolSrc, /fun canonicalConnectDeepLink/);
	assert.match(dispatchSrc, /fun consumePendingDeepLink/);
	assert.match(dispatchSrc, /fun dispatchConnectDeepLink/);
	assert.match(mainActSrc, /AndroidMediaDispatch\.dispatchConnectDeepLink/);
});
