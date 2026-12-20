/**
 * Deep verification tests for:
 * 1. Priority queue & 3-state shuffle (`off -> shuffle -> smart`) in `player.svelte.ts`.
 * 2. Playlist deletion tombstones & membership helpers in `membership.svelte.ts`.
 * 3. Offline ISO QR SVG encoder (`qrSvg.ts`) & Sleep Timer (`sleepTimer.svelte.ts`).
 * 4. Validated Penpot Mobile UI contracts across sheets, dialogs, and Android audio routing.
 */
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { test } from 'node:test';
import { compile } from 'svelte/compiler';
import { createPlayerFixture, loadSvelteModule, mkTrack, repoRoot, uiRoot } from './svelteModuleHarness.mjs';


test('Google Doc #2: enqueue() places tracks in FIFO priority ahead of context queue, and playNext() prepends ahead of priority queue', async () => {
	const { player } = await createPlayerFixture();
	const [A, B, C, D, X, Y, Z] = ['A', 'B', 'C', 'D', 'X', 'Y', 'Z'].map((id) => mkTrack(id));

	player.play([A, B, C, D], 0);
	assert.deepEqual(Array.from(player.queue, (t) => t.id), ['A', 'B', 'C', 'D']);
	assert.equal(player.priorityCount, 0);

	// Enqueue X -> inserted at index 1 BEFORE B, C, D
	player.enqueue([X]);
	assert.deepEqual(Array.from(player.queue, (t) => t.id), ['A', 'X', 'B', 'C', 'D']);
	assert.equal(player.priorityCount, 1);

	// Enqueue Y -> inserted FIFO at index 2 (after X, BEFORE B, C, D)
	player.enqueue([Y]);
	assert.deepEqual(Array.from(player.queue, (t) => t.id), ['A', 'X', 'Y', 'B', 'C', 'D']);
	assert.equal(player.priorityCount, 2);

	// playNext Z -> inserted at index 1 (before X and Y)
	player.playNext([Z]);
	assert.deepEqual(Array.from(player.queue, (t) => t.id), ['A', 'Z', 'X', 'Y', 'B', 'C', 'D']);
	assert.equal(player.priorityCount, 3);

	// Advancing with next() consumes priority tracks in exact order Z -> X -> Y -> B
	player.next();
	assert.equal(player.current?.id, 'Z');
	assert.equal(player.priorityCount, 2);

	player.next();
	assert.equal(player.current?.id, 'X');
	assert.equal(player.priorityCount, 1);

	player.next();
	assert.equal(player.current?.id, 'Y');
	assert.equal(player.priorityCount, 0);

	player.next();
	assert.equal(player.current?.id, 'B');
	assert.equal(player.priorityCount, 0);
});

test('Google Doc #2: priorityCount remains consistent across remove(), jump(), move(), clearUpcoming(), cycleShuffle(), and save/restore', async () => {
	const { player, store } = await createPlayerFixture();
	const tracks = [
		mkTrack('1', 'Alpha'),
		mkTrack('2', 'Alpha'),
		mkTrack('3', 'Alpha'),
		mkTrack('4', 'Beta'),
		mkTrack('5', 'Beta'),
		mkTrack('6', 'Gamma')
	];
	const [P1, P2] = [mkTrack('P1', 'Prio'), mkTrack('P2', 'Prio')];

	player.play(tracks, 0);
	player.enqueue([P1, P2]);
	assert.deepEqual(Array.from(player.queue.slice(0, 4), (t) => t.id), ['1', 'P1', 'P2', '2']);
	assert.equal(player.priorityCount, 2);

	// Remove priority item P1 -> priorityCount decrements to 1
	player.remove(1);
	assert.equal(player.priorityCount, 1);
	assert.equal(player.queue[1].id, 'P2');

	// Remove context item (index 3) -> priorityCount stays 1
	player.remove(3);
	assert.equal(player.priorityCount, 1);

	// Move context item into priority band -> priorityCount increments to 2
	player.move(3, 1);
	assert.equal(player.priorityCount, 2);

	// Reordering INSIDE priority band (1 <-> 2) must preserve priorityCount === 2
	const beforeSwap = [player.queue[1].id, player.queue[2].id];
	player.move(1, 2);
	assert.equal(player.priorityCount, 2, 'Internal priority reorder must NOT demote priority tracks');
	assert.deepEqual([player.queue[1].id, player.queue[2].id], [beforeSwap[1], beforeSwap[0]]);

	// Move priority item back out of priority band -> priorityCount decrements to 1
	player.move(1, 3);
	assert.equal(player.priorityCount, 1);

	// prev() and jump() backward keep priority tracks right after the new track without mislabeling context tracks
	player.play([tracks[0], tracks[1], tracks[2]], 1);
	player.enqueue([P1, P2]);
	assert.deepEqual(Array.from(player.queue, (t) => t.id), ['1', '2', 'P1', 'P2', '3']);
	player.prev();
	assert.equal(player.index, 0);
	assert.equal(player.priorityCount, 2);
	assert.deepEqual(Array.from(player.queue, (t) => t.id), ['1', 'P1', 'P2', '2', '3']);

	// Disabling shuffle while playing an external priority track still unshuffles remaining context tracks
	player.play(tracks, 0);
	player.cycleShuffle(); // shuffle on
	player.enqueue([P1]);
	player.next(); // now playing P1 (not in original!)
	assert.equal(player.current?.id, 'P1');
	player.cycleShuffle(); // smart
	player.cycleShuffle(); // off -> must restore original context order after P1
	assert.equal(player.shuffleMode, 'off');
	assert.deepEqual(Array.from(player.queue.slice(1), (t) => t.id), ['1', '2', '3', '4', '5', '6']);

	// Restore test state for shuffle/save/jump/clearUpcoming checks
	player.play(tracks, 0);
	player.enqueue([P2]);

	// Cycle shuffle: off -> shuffle -> smart -> off, keeping priority track pinned at index 1
	assert.equal(player.shuffleMode, 'off');
	player.cycleShuffle();
	assert.equal(player.shuffleMode, 'shuffle');
	assert.equal(player.shuffle, true);
	assert.equal(player.priorityCount, 1);
	assert.equal(player.queue[1].id, 'P2');

	player.cycleShuffle();
	assert.equal(player.shuffleMode, 'smart');
	assert.equal(player.shuffle, true);
	assert.equal(player.priorityCount, 1);
	assert.equal(player.queue[1].id, 'P2');

	// Save persists priorityCount and shuffleMode
	await player.flushSave();
	const saved = JSON.parse(store.get('seaow:player'));
	assert.equal(saved.priorityCount, 1);
	const savedPrefs = JSON.parse(store.get('seaow:player:prefs'));
	assert.equal(savedPrefs.shuffleMode, 'smart');

	player.cycleShuffle();
	assert.equal(player.shuffleMode, 'off');
	assert.equal(player.shuffle, false);
	assert.equal(player.priorityCount, 1);
	assert.equal(player.queue[1].id, 'P2');

	// Jump past priority band clears priorityCount
	player.jump(3);
	assert.equal(player.priorityCount, 0);

	// Enqueue and clearUpcoming resets priorityCount
	player.enqueue([P1]);
	assert.equal(player.priorityCount, 1);
	player.clearUpcoming();
	assert.equal(player.priorityCount, 0);
});

test('Google Doc #7: membership.read() applies deletion tombstones against stale CDN responses and tracks non-LM playlist membership', async () => {
	let fetchCount = 0;
	const ns = await loadSvelteModule('src/lib/shared/membership.svelte.ts', {
		'#lib/shared/api.ts': {
			api: {
				getCached: () => undefined,
				playlistIds: async () => {
					fetchCount++;
					// Simulate stale YouTube Music CDN still returning deleted track t1
					return ['t1', 't2'];
				},
				page: async () => ({ tracks: [mkTrack('t1'), mkTrack('t2')] })
			}
		},
		'#lib/shared/mock.ts': {},
		'#lib/shared/settings.ts': { inTauri: true }
	});
	const { membership } = ns;

	membership.seed('PLtest', ['t1', 't2']);
	membership.seed('LM', ['t1']);
	assert.equal(membership.isInAnyPlaylist('t1'), true);
	assert.equal(membership.playlistCountFor('t1'), 1, 'LM must not be counted as a user playlist');

	// Delete t1 from PLtest (same sequence as toggleTrackInPlaylist: set + announce)
	membership.set('PLtest', 't1', false);
	membership.announce('PLtest', mkTrack('t1'), false);
	assert.equal(membership.has('PLtest', 't1'), false);
	assert.equal(membership.isInAnyPlaylist('t1'), false, 't1 only remains in LM, not in any user playlist');
	assert.equal(membership.isInAnyPlaylist('t2'), true);

	// Stale seed() must NOT resurrect t1
	membership.seed('PLtest', ['t1', 't2']);
	assert.equal(membership.has('PLtest', 't1'), false, 'tombstone must prevent seed() from resurrecting deleted track');

	// Stale network read() must NOT resurrect t1
	await membership.read('PLtest');
	assert.equal(fetchCount, 1);
	assert.equal(membership.has('PLtest', 't1'), false, 'tombstone must strip stale deleted track from read()');
	assert.equal(membership.has('PLtest', 't2'), true);

	// Reconcile also strips t1 from track arrays
	const reconciled = membership.reconcile('PLtest', [mkTrack('t1'), mkTrack('t2')]);
	assert.deepEqual(Array.from(reconciled, (t) => t.id), ['t2']);
});

test('Screen 23: offline ISO QR SVG encoder produces valid finder patterns, path geometry, and handles edge cases', async () => {
	const { encodeQrMatrix, qrSvgPath } = await loadSvelteModule('src/lib/mobile/qrSvg.ts', {});

	for (const payload of ['SEAOW:AB12CD', 'https://music.seaow.com/pair?code=AB12CD', '']) {
		const matrix = encodeQrMatrix(payload);
		const n = matrix.length;
		assert.ok([21, 25, 29, 33].includes(n), `Expected standard QR version size, got ${n}`);
		for (const row of matrix) assert.equal(row.length, n);
		// Top-left, top-right, bottom-left 7x7 finder outer corners are dark (true)
		assert.equal(matrix[0][0], true);
		assert.equal(matrix[0][n - 1], true);
		assert.equal(matrix[n - 1][0], true);
		// Center 3x3 dot of top-left finder is dark (true)
		assert.equal(matrix[3][3], true);

		const svg = qrSvgPath(payload);
		assert.equal(svg.size, n);
		assert.ok(svg.path.startsWith('M') && svg.path.includes('h1v1h-1z'));
	}

	// Oversized input caps gracefully at Version 4 without throwing
	const huge = qrSvgPath('X'.repeat(200));
	assert.equal(huge.size, 33);
});

test('Screen 21: sleepTimer validates zero duration, counts down, and pauses active playback at expiry', async () => {
	let nowMs = 1_000_000;
	let intervalCb = null;
	let toggleCalls = 0;
	const toasts = [];
	const playerMock = {
		playing: true,
		toggle() {
			toggleCalls++;
			this.playing = !this.playing;
		}
	};

	const { sleepTimer } = await loadSvelteModule(
		'src/lib/mobile/sleepTimer.svelte.ts',
		{
			'#lib/shared/i18n.svelte.ts': { t: (k) => k },
			'#lib/shared/player.svelte.ts': { player: playerMock },
			'#lib/shared/toast.svelte.ts': { toast: { show: (msg) => toasts.push(msg) } }
		},
		{
			Date: { now: () => nowMs },
			setInterval: (fn) => {
				intervalCb = fn;
				return 42;
			},
			clearInterval: () => {
				intervalCb = null;
			}
		}
	);

	// Zero duration must not activate timer
	sleepTimer.start(0, 0, 0);
	assert.equal(sleepTimer.active, false);

	// Start 1m 30s timer
	sleepTimer.start(0, 1, 30);
	assert.equal(sleepTimer.active, true);
	assert.equal(sleepTimer.remainingSeconds, 90);
	assert.equal(sleepTimer.formattedRemaining, '01:30');
	assert.ok(typeof intervalCb === 'function');

	// Advance 90s -> pauses player and notifies user
	nowMs += 90_000;
	intervalCb();
	assert.equal(sleepTimer.active, false);
	assert.equal(toggleCalls, 1);
	assert.equal(playerMock.playing, false);
	assert.deepEqual(toasts, ['sleepTimer.finished']);
});

test('Penpot Mobile UI: all 7 new sheets & shared primitives compile with 0 warnings and obey Seaow design invariants', async () => {
	const files = [
		'src/lib/components/mobile/ui/MobileStatusIcon.svelte',
		'src/lib/components/mobile/ui/MobileQuickPlayCover.svelte',
		'src/lib/components/mobile/ui/MobileSelectionBar.svelte',
		'src/lib/components/mobile/dialogs/MobileTrackActionsSheet.svelte',
		'src/lib/components/mobile/dialogs/MobileSleepTimerSheet.svelte',
		'src/lib/components/mobile/dialogs/MobileDevicesSheet.svelte',
		'src/lib/components/mobile/dialogs/MobileLinkedDevicesSheet.svelte',
		'src/lib/components/mobile/dialogs/MobileAddToPlaylistSheet.svelte',
		'src/lib/components/mobile/dialogs/MobileCreatePlaylistSheet.svelte',
		'src/lib/components/mobile/dialogs/MobileAccountSheet.svelte',
		'src/lib/components/mobile/dialogs/MobileSoundSheet.svelte'
	];

	for (const rel of files) {
		const abs = path.join(uiRoot, rel);
		const src = await readFile(abs, 'utf8');
		const compiled = compile(src, { filename: abs, generate: 'client' });
		assert.deepEqual(
			compiled.warnings.map((w) => `${w.code}: ${w.message}`),
			[],
			`${rel} compiled with Svelte warnings`
		);
		assert.equal(/Inter Tight/.test(src), false, `${rel} must never reference Inter Tight`);
	}

	// Screen 20 Actions: no Son & Égaliseur row
	const actionsSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileTrackActionsSheet.svelte'), 'utf8');
	assert.equal(/ui\.soundOpen|settings\.sound|mobile\.settings\.soundEq/.test(actionsSrc), false, 'Screen 20 Actions must NOT include Son & Égaliseur');

	// Screen 18 Multi-select: no Tout cocher button
	const selSrc = (await readFile(path.join(uiRoot, 'src/lib/components/mobile/ui/MobileSelectionBar.svelte'), 'utf8')).replace(/<!--[\s\S]*?-->/g, '');
	assert.equal(/Tout cocher|selectAll/i.test(selSrc), false, 'Screen 18 Multi-select must NOT include Tout cocher');

	// Screen 22 Devices: SORTIE AUDIO -> separator -> AUTRES APPAREILS
	const devSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileDevicesSheet.svelte'), 'utf8');
	const outIdx = devSrc.indexOf("t('mobile.devices.audioOutput')");
	const otherIdx = devSrc.indexOf("t('mobile.devices.otherDevices')");
	assert.ok(outIdx !== -1 && otherIdx !== -1 && outIdx < otherIdx, 'Screen 22 Devices must order SORTIE AUDIO before AUTRES APPAREILS');

	// Unified track row format: [ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]
	const rowSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/ui/MobileTrackRow.svelte'), 'utf8');
	assert.match(rowSrc, /playlist-done.*list-plus/);
	assert.match(rowSrc, /dots-three-vertical-bold/);

	// Z-index stacking invariant: MobileLinkedDevicesSheet & MobileSoundSheet must stack ABOVE MobileSettingsView (z-[80])
	const settingsSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileSettingsView.svelte'), 'utf8');
	const linkedSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileLinkedDevicesSheet.svelte'), 'utf8');
	const soundSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileSoundSheet.svelte'), 'utf8');
	const settingsZ = Number(settingsSrc.match(/z-\[(\d+)\]/)?.[1] ?? 0);
	const linkedZ = Number(linkedSrc.match(/z-\[(\d+)\]/)?.[1] ?? 0);
	const soundZ = Number(soundSrc.match(/z-\[(\d+)\]/)?.[1] ?? 0);
	assert.ok(linkedZ > settingsZ, `MobileLinkedDevicesSheet (z-[${linkedZ}]) must render above MobileSettingsView (z-[${settingsZ}])`);
	assert.ok(soundZ > settingsZ, `MobileSoundSheet (z-[${soundZ}]) must render above MobileSettingsView (z-[${settingsZ}])`);

	// Audio Output crimson accent invariant (never green --mob-accent-success)
	const miniBarSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/player/MobilePlayerBar.svelte'), 'utf8');
	assert.equal(/--mob-accent-success/.test(miniBarSrc), false, 'MobilePlayerBar audio output must use crimson, not green');
	assert.match(miniBarSrc, /hasExternalAudio\s*\?\s*'text-\[var\(--mob-accent-crimson\)\]'/);
	assert.match(miniBarSrc, /connect\.activeOutputIcon/);

	assert.equal(/--mob-accent-success/.test(devSrc), false, 'MobileDevicesSheet must use crimson, not green');
	assert.match(devSrc, /name="check-bold"/);
	assert.match(devSrc, /name="device-mobile-fill"/);
	assert.match(devSrc, /text-\[var\(--mob-accent-crimson\)\]/);

	const npSrc = await readFile(path.join(uiRoot, 'src/lib/components/shared/player/NowPlaying.svelte'), 'utf8');
	const npPortraitSrc = await readFile(path.join(uiRoot, 'src/lib/components/shared/player/NowPlayingMobilePortrait.svelte'), 'utf8');
	const audioOutputBlock = npPortraitSrc.match(/data-mobile-np-audio-output[\s\S]*?<\/button>/);
	assert.ok(audioOutputBlock, 'Missing data-mobile-np-audio-output button in NowPlayingMobilePortrait.svelte');
	assert.equal(/--mob-accent-success/.test(audioOutputBlock[0]), false, 'NowPlaying audio output indicator must use crimson, not green');
	assert.match(audioOutputBlock[0], /--mob-accent-crimson/);
	assert.match(audioOutputBlock[0], /--mob-ink-muted/);
	assert.match(audioOutputBlock[0], /text-\[var\(--mob-ink-primary\)\]/);

	// Screen 07 Paroles: header has playlist-done/list-plus next to heart; footer has compact transport + Share; shared fused 3-tab pill sits persistently below views
	const lyricsBranch = npPortraitSrc.match(/\{:else if mobileView === 'lyrics'\}([\s\S]*?)\{:else\}/);
	assert.ok(lyricsBranch, 'Missing mobileView === lyrics branch in NowPlayingMobilePortrait.svelte');
	assert.match(lyricsBranch[1], /data-mobile-lyrics-add-playlist/);
	assert.match(lyricsBranch[1], /ui\.openMobileAddToPlaylist\(cur\)/);
	assert.match(lyricsBranch[1], /data-mobile-lyrics-transport/);
	assert.match(lyricsBranch[1], /data-mobile-lyrics-share/);
	assert.match(npPortraitSrc, /data-mobile-np-fused-capsule[\s\S]*?t\('player\.lyrics'\)[\s\S]*?t\('mobile\.focus'\)[\s\S]*?t\('mobile\.queueTab'\)/);

	// Screen 09 Son & Égaliseur bottom sheet: 4 equal preset pills, 2x5 vertical crimson EQ bars, summary rows
	assert.match(soundSrc, /data-mobile-eq-presets/);
	assert.match(soundSrc, /grid-cols-4/);
	assert.match(soundSrc, /grid-cols-5/);
	assert.match(soundSrc, /t\('mobile\.audioQuality'\)/);
	assert.match(soundSrc, /t\('mobile\.balanceVolume'\)/);
	assert.match(soundSrc, /t\('mobile\.crossfadeShort'\)/);

	// Screen 21 Minuteur: real CSS scroll-snap wheel picker, zero <select> dropdowns, scrollable on landscape, roving option focus, smooth fling
	const timerSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileSleepTimerSheet.svelte'), 'utf8');
	assert.equal(/<select\b/i.test(timerSrc), false, 'MobileSleepTimerSheet must not use <select> dropdowns');
	assert.match(timerSrc, /scroll-snap-type:\s*y\s+mandatory/);
	assert.equal(/scroll-snap-stop:\s*always/.test(timerSrc), false, 'MobileSleepTimerSheet must not use scroll-snap-stop: always (blocks 60-item touch flings)');
	assert.match(timerSrc, /sheet-scroll\s+max-h-\[88dvh\][\s\S]*?overflow-y-auto/);
	assert.match(timerSrc, /role="option"\s+tabindex="-1"/);
	assert.match(timerSrc, /aria-activedescendant=/);
	assert.match(timerSrc, /data-mobile-wheel-picker/);
	assert.match(timerSrc, /data-wheel-selection-band/);

	// Stacking & Escape-key invariants: MobileSoundSheet layers over MobileSettingsView without unmounting it; Escape guards respect open mobile sheets
	assert.match(settingsSrc, /onclick=\{\(\)\s*=>\s*\(ui\.soundOpen\s*=\s*true\)\}/, 'MobileSettingsView must keep Settings open behind MobileSoundSheet');
	assert.match(settingsSrc, /ui\.hasOpenMobileSheet/, 'MobileSettingsView Escape handler must ignore Escape while a sheet is stacked above it');
	assert.match(npSrc, /ui\.hasOpenMobileSheet/, 'NowPlaying modalOrMenuOpen must include ui.hasOpenMobileSheet');
	assert.equal(/--mob-accent-success/.test(linkedSrc), false, 'MobileLinkedDevicesSheet online indicator must use crimson, not green');

	// Tombstone safety: playlistsFor() hydration must use membership.seed() so stale CDN contains cannot erase removal tombstones
	const pickerSrc = await readFile(path.join(uiRoot, 'src/lib/shared/picker.svelte.ts'), 'utf8');
	const addSheetSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/dialogs/MobileAddToPlaylistSheet.svelte'), 'utf8');
	assert.match(pickerSrc, /membership\.seed\(c\.id,\s*\[track\.id\]\)/, 'picker.svelte.ts must hydrate playlistsFor contains via membership.seed');
	assert.match(addSheetSrc, /membership\.seed\(item\.id,\s*\[track\.id\]\)/, 'MobileAddToPlaylistSheet must hydrate playlistsFor contains via membership.seed');

	// Valid HTML5: MobileQuickPlayCover must never be nested inside an <a> tag
	for (const view of [
		'src/lib/components/mobile/views/MobileHomeView.svelte',
		'src/lib/components/mobile/views/MobileSearchView.svelte',
		'src/lib/components/mobile/views/MobileArtistView.svelte',
		'src/lib/components/mobile/views/MobileCollectionView.svelte',
		'src/lib/components/mobile/views/MobileDownloadsView.svelte',
		'src/lib/components/mobile/views/MobileLibraryView.svelte'
	]) {
		const vSrc = await readFile(path.join(uiRoot, view), 'utf8');
		assert.equal(/<a\b[^>]*>(?:(?!<\/a>)[\s\S])*?<MobileQuickPlayCover/.test(vSrc), false, `${view} must not nest <MobileQuickPlayCover> inside <a>`);
	}

	// Library removes "Tout" tab and defaults to "playlists" (matching validated Penpot D03/N03)
	const libViewSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/views/MobileLibraryView.svelte'), 'utf8');
	const libPageSrc = await readFile(path.join(uiRoot, 'src/routes/library/+page.svelte'), 'utf8');
	const uiStoreSrc = await readFile(path.join(uiRoot, 'src/lib/shared/ui.svelte.ts'), 'utf8');
	assert.equal(/search\.tab\.all/.test(libViewSrc), false, 'MobileLibraryView must not render the removed Tout tab');
	assert.match(uiStoreSrc, /libraryTab\s*=\s*\$state<[^>]+>\('playlists'\)/, 'ui.libraryTab must default to playlists');
	assert.match(libPageSrc, /ui\.libraryTab\s*\|\|\s*'playlists'/, 'library/+page.svelte must default mobile tab to playlists');

	// Settings & mobile sheets support finger-tracking swipeSheet gestures (swipe down + swipe right in Settings)
	assert.match(settingsSrc, /use:swipeSheet=\{\{\s*onClose:\s*closeSettings,\s*onSwipeRight:\s*handleSettingsSwipeRight/);
	assert.match(devSrc, /use:swipeSheet=\{\{\s*onClose:\s*close\s*\}\}/);
	assert.match(devSrc, /onclick=\{\(\)\s*=>\s*handleSelectLocalOutput\(dev\.id\)\}/);
	assert.match(devSrc, /onclick=\{\(\)\s*=>\s*handleSelectLocalOutput\(connect\.speakerOutput\.id\)\}/);
	assert.equal(/type="range"/.test(devSrc), false, 'MobileDevicesSheet must not render an inline volume slider');

	// Android audio output switching (MediaRouter2) + hardware-only volume (no saved-volume override) + unity WebAudio gain
	const manifestSrc = await readFile(path.join(repoRoot, 'apps/android/app/src/main/AndroidManifest.xml'), 'utf8');
	const mainActSrc = await readFile(path.join(repoRoot, 'apps/android/app/src/main/kotlin/com/seaow/music/MainActivity.kt'), 'utf8');
	const btRouterSrc = await readFile(path.join(repoRoot, 'apps/android/app/src/main/kotlin/com/seaow/music/AndroidBluetoothRouter.kt'), 'utf8');
	const webAudioSrc = await readFile(path.join(uiRoot, 'src/lib/mobile/webAudioEngine.ts'), 'utf8');
	assert.match(manifestSrc, /android\.permission\.MODIFY_AUDIO_SETTINGS/);
	assert.match(btRouterSrc, /fun selectAudioOutput\(/);
	assert.match(btRouterSrc, /showSystemOutputSwitcher/);
	assert.match(btRouterSrc, /android\.media\.VOLUME_CHANGED_ACTION/);
	assert.equal(/restoreSavedVolumeIfNeeded\(force = false\)/.test(mainActSrc + btRouterSrc), false, 'Android audio router must not override hardware volume on startup or playback');
	assert.match(webAudioSrc, /hasAndroidHardwareVolume\(\)\s*\?\s*100\s*:/);

	// Performance: progressive track batching in MobileCollectionView & content-visibility on MobileTrackRow
	const colViewSrc = await readFile(path.join(uiRoot, 'src/lib/components/mobile/views/MobileCollectionView.svelte'), 'utf8');
	const mobThemeCss = await readFile(path.join(uiRoot, 'src/lib/mobile/theme.css'), 'utf8');
	assert.match(colViewSrc, /renderedTracks/);
	assert.match(colViewSrc, /edgeBackSwipe/);
	assert.match(mobThemeCss, /content-visibility:\s*auto/);
});

