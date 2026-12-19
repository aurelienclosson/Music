const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { test } = require('node:test');
const { createRequire } = require('node:module');

const repo = path.resolve(__dirname, '../../..');
const requireUi = createRequire(path.join(repo, 'apps/desktop/web/package.json'));
const ts = requireUi('typescript');
const { compileModule, parse } = requireUi('svelte/compiler');
const svelteInternalClient = requireUi('svelte/internal/client');

function readRepo(rel) {
	return fs.readFileSync(path.join(repo, rel), 'utf8');
}

function loadUiStore({ wakeLockFails = false } = {}) {
	const filename = path.join(repo, 'apps/desktop/web/src/lib/shared/ui.svelte.ts');
	const source = fs.readFileSync(filename, 'utf8');
	const esmJs = ts.transpileModule(source, {
		compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
	}).outputText;
	const svelteCompiled = compileModule(esmJs, { filename, generate: 'client' }).js.code;
	const cjsCode = ts.transpileModule(svelteCompiled, {
		compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS, allowJs: true }
	}).outputText;

	const carModeCalls = [];
	const wakeLockCalls = [];
	const wakeLockReleases = [];
	const savedSettings = [];
	const visibilityListeners = [];

	const windowObj = {
		innerWidth: 390,
		innerHeight: 844,
		__SEAOW_ANDROID__: {
			setCarMode(on) {
				carModeCalls.push(on);
			},
			setCarModeAutoOffBluetooth() {}
		}
	};

	const navigatorObj = {
		wakeLock: {
			async request(type) {
				wakeLockCalls.push(type);
				if (wakeLockFails) throw new Error('wakeLock denied');
				const sentinel = {
					released: false,
					async release() {
						if (!this.released) {
							this.released = true;
							wakeLockReleases.push(sentinel);
						}
					}
				};
				return sentinel;
			}
		}
	};

	const documentObj = {
		visibilityState: 'visible',
		addEventListener(type, fn) {
			if (type === 'visibilitychange') visibilityListeners.push(fn);
		}
	};

	const mocks = {
		'svelte/internal/client': svelteInternalClient,
		'#lib/shared/api.ts': { api: {} },
		'#lib/shared/i18n.svelte.ts': { t: (k) => k },
		'#lib/shared/membership.svelte.ts': { membership: { has: () => false, set() {}, announce() {} } },
		'#lib/shared/mock.ts': {},
		'#lib/desktop/preview.ts': { publish: () => Promise.resolve() },
		'#lib/shared/settings.ts': {
			inTauri: false,
			isAndroid: true,
			settings: { save: (patch) => { savedSettings.push(patch); return Promise.resolve(); } }
		},
		'#lib/shared/toast.svelte.ts': { toast: { show() {} } }
	};

	const moduleObj = { exports: {} };
	const context = vm.createContext({
		module: moduleObj,
		exports: moduleObj.exports,
		require: (id) => {
			if (id in mocks) return mocks[id];
			throw new Error(`Unexpected runtime require in ui.svelte.ts: ${id}`);
		},
		window: windowObj,
		navigator: navigatorObj,
		document: documentObj,
		console,
		setTimeout,
		clearTimeout,
		Promise,
		Set
	});
	vm.runInContext(cjsCode, context, { filename });
	return {
		ui: moduleObj.exports.ui,
		carModeCalls,
		wakeLockCalls,
		wakeLockReleases,
		savedSettings,
		visibilityListeners,
		documentObj
	};
}

const flushMicrotasks = () => new Promise((resolve) => setImmediate(resolve));

test('ui.svelte.ts: focusMode toggles WakeLock without CarMode, resets on setExpanded(false) & clearFocusOnIdle(), and keeps exact import allowlist', async () => {
	const source = readRepo('apps/desktop/web/src/lib/shared/ui.svelte.ts');
	const ast = ts.createSourceFile('ui.svelte.ts', source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
	const imports = ast.statements
		.filter((s) => ts.isImportDeclaration(s))
		.map((s) => s.moduleSpecifier.text)
		.sort();
	assert.deepEqual(imports, [
		'#lib/desktop/preview.ts',
		'#lib/shared/api.ts',
		'#lib/shared/i18n.svelte.ts',
		'#lib/shared/membership.svelte.ts',
		'#lib/shared/mock.ts',
		'#lib/shared/settings.ts',
		'#lib/shared/toast.svelte.ts'
	]);

	const h = loadUiStore();
	assert.equal(h.ui.focusMode, false);
	assert.equal(h.ui.carMode, false);

	// 1. Toggling Focus Mode ON acquires WakeLock without calling setCarMode or mutating carMode
	h.ui.expanded = true;
	h.ui.toggleFocusMode();
	await flushMicrotasks();
	assert.equal(h.ui.focusMode, true);
	assert.equal(h.ui.carMode, false);
	assert.deepEqual(h.carModeCalls, []);
	assert.equal(h.wakeLockCalls.length, 1);
	assert.equal(h.wakeLockReleases.length, 0);

	// 2. setExpanded(false) resets focusMode and releases WakeLock
	h.ui.setExpanded(false);
	await flushMicrotasks();
	assert.equal(h.ui.expanded, false);
	assert.equal(h.ui.focusMode, false);
	assert.equal(h.ui.carMode, false);
	assert.deepEqual(h.carModeCalls, []);
	assert.equal(h.wakeLockReleases.length, 1);

	// 3. clearFocusOnIdle() resets focusMode and releases WakeLock
	h.ui.expanded = true;
	h.ui.setFocusMode(true);
	await flushMicrotasks();
	assert.equal(h.ui.focusMode, true);
	assert.equal(h.wakeLockCalls.length, 2);
	h.ui.clearFocusOnIdle();
	await flushMicrotasks();
	assert.equal(h.ui.focusMode, false);
	assert.equal(h.wakeLockReleases.length, 2);

	// 4. Shared WakeLock stays held if carMode is ON when focusMode turns OFF, and releases when both are OFF
	h.ui.setCarMode(true);
	await flushMicrotasks();
	h.ui.setFocusMode(true);
	await flushMicrotasks();
	const releasesBeforeFocusOff = h.wakeLockReleases.length;
	h.ui.setFocusMode(false);
	await flushMicrotasks();
	assert.equal(h.ui.carMode, true);
	assert.equal(h.wakeLockReleases.length, releasesBeforeFocusOff, 'WakeLock must stay held while carMode is still true');
	h.ui.setCarMode(false);
	await flushMicrotasks();
	assert.equal(h.wakeLockReleases.length, releasesBeforeFocusOff + 1);
});

test('app.css & theme.css: Desktop breakpoint guarded against Android and Mobile tokens strictly scoped', () => {
	const appCss = readRepo('apps/desktop/web/src/app.css');
	const desktopMediaMatch = appCss.match(/@media\s*\(min-width:\s*768px\)\s*and\s*\(min-height:\s*500px\)\s*\{([\s\S]*?)\n\}/);
	assert.ok(desktopMediaMatch, 'Expected @media (min-width: 768px) and (min-height: 500px) block in apps/desktop/web/src/app.css');
	const block = desktopMediaMatch[1];
	for (const cls of ['.seaow-desktop-flex', '.seaow-desktop-block', '.seaow-mobile-flex', '.seaow-mobile-block']) {
		assert.match(
			block,
			new RegExp(`html:not\\(\\[data-mobile-platform='android'\\]\\)\\s*\\${cls}`),
			`Expected ${cls} to be guarded by html:not([data-mobile-platform='android'])`
		);
	}

	const mobileThemeCss = readRepo('apps/desktop/web/src/lib/mobile/theme.css');
	// Strip CSS comments before inspecting top-level declarations
	const stripped = mobileThemeCss.replace(/\/\*[\s\S]*?\*\//g, '');
	let depth = 0;
	let currentScope = '';
	const topScopes = [];
	let i = 0;
	while (i < stripped.length) {
		const ch = stripped[i];
		if (ch === '{') {
			if (depth === 0) {
				topScopes.push(currentScope.trim());
			}
			depth++;
			currentScope = '';
		} else if (ch === '}') {
			depth--;
			currentScope = '';
		} else if (depth === 0) {
			currentScope += ch;
		}
		i++;
	}
	assert.equal(depth, 0, 'Unbalanced braces in theme.css');
	assert.ok(topScopes.length > 0, 'Expected top-level CSS blocks in theme.css');

	const allowedTopScope = (sel) =>
		/^@media\s*\(width\s*<\s*768px\)\s*,\s*\(height\s*<\s*500px\)$/.test(sel) ||
		/^@media\s*\(prefers-reduced-motion:\s*reduce\)$/.test(sel) ||
		/^@keyframes\s+mob-[a-z-]+$/.test(sel) ||
		/^html(?:\.dark)?\[data-mobile-platform='android'\]/.test(sel) ||
		/^\.mob-[a-z-]+$/.test(sel);

	for (const sel of topScopes) {
		assert.ok(allowedTopScope(sel), `Unscoped top-level rule in theme.css would leak to Desktop: "${sel}"`);
	}
	assert.equal(topScopes.some((s) => s === ':root' || s === '.dark'), false, 'theme.css must never declare top-level :root or .dark');
});

test('NowPlaying.svelte: <500px height breakpoint, z-[70], playlist-done/list-plus after Heart, Focus wired to toggleFocusMode, Penpot audio output & 3-tab bottom pill, zero Car Mode chrome', () => {
	const src = readRepo('apps/desktop/web/src/lib/components/shared/player/NowPlaying.svelte');
	const portraitSrc = readRepo('apps/desktop/web/src/lib/components/shared/player/NowPlayingMobilePortrait.svelte');
	const landscapeSrc = readRepo('apps/desktop/web/src/lib/components/shared/player/NowPlayingMobileLandscape.svelte');
	const mobileNpSrc = `${src}\n${portraitSrc}\n${landscapeSrc}`;
	// Parse full Svelte files to ensure valid Svelte syntax
	assert.ok(parse(src).html, 'NowPlaying.svelte failed Svelte AST parse');
	assert.ok(parse(portraitSrc).html, 'NowPlayingMobilePortrait.svelte failed Svelte AST parse');
	assert.ok(parse(landscapeSrc).html, 'NowPlayingMobileLandscape.svelte failed Svelte AST parse');

	// 1. Height breakpoint < 500, never < 560
	assert.match(src, /viewportHeight\s*<\s*500/);
	assert.equal(/viewportHeight\s*<\s*560/.test(mobileNpSrc), false, 'Regressed viewportHeight < 560 detected in NowPlaying');

	// 2. Mobile expanded-player z-index is z-[70], not z-[80]
	assert.match(src, /isMobileDevice\s*\?\s*'fixed inset-0 z-\[70\] rounded-none'/);
	assert.equal(/isMobileDevice[\s\S]{0,80}z-\[80\]/.test(src), false, 'Mobile NowPlaying must use z-[70], not z-[80]');

	// 3. playlist-done / list-plus placed directly after Heart in [data-mobile-np-actions]
	const npActionsMatch = portraitSrc.match(/data-mobile-np-actions[\s\S]*?<\/div>/);
	assert.ok(npActionsMatch, 'Missing [data-mobile-np-actions] in NowPlayingMobilePortrait.svelte');
	const heartIdx = npActionsMatch[0].indexOf('data-mobile-np-heart');
	const addPlaylistIdx = npActionsMatch[0].indexOf('data-mobile-np-add-playlist');
	const statusIconIdx = npActionsMatch[0].indexOf("playlist-done' : 'list-plus'");
	assert.ok(heartIdx !== -1 && addPlaylistIdx !== -1 && statusIconIdx !== -1);
	assert.ok(heartIdx < addPlaylistIdx && addPlaylistIdx < statusIconIdx, 'Expected playlist-done/list-plus directly after Heart');

	// 4. Focus pills wired to toggleFocus -> ui.toggleFocusMode(), never toggleCarMode
	const focusBtns = [...mobileNpSrc.matchAll(/<button(?:(?!<\/button>)[\s\S])*?data-mobile-focus-btn(?:(?!<\/button>)[\s\S])*?<\/button>/g)].map((m) => m[0]);
	assert.ok(focusBtns.length >= 2, 'Expected Focus pills in NowPlaying mobile layouts');
	for (const btn of focusBtns) {
		assert.match(btn, /onclick=\{toggleFocus\}/);
		assert.match(btn, /aria-pressed=\{ui\.focusMode\}/);
		assert.equal(/carMode|toggleCarMode/.test(btn), false, 'Focus pill must NOT toggle Car Mode');
	}
	assert.match(src, /function\s+toggleFocus\s*\(\)\s*\{[\s\S]*?ui\.toggleFocusMode\(\)/);

	// 5. Penpot validated Mobile NowPlaying controls: top Download, audio output indicator, 3-state shuffle, 20 Actions sheet, zero Car Mode chrome
	assert.match(portraitSrc, /data-mobile-np-download/);
	assert.match(landscapeSrc, /data-mobile-np-download/);
	assert.match(portraitSrc, /data-mobile-np-audio-output/);
	assert.match(portraitSrc, /ui\.mobileDevicesOpen\s*=\s*true/);
	assert.match(portraitSrc, /ui\.openMobileTrackActions\(cur\)/);
	assert.match(portraitSrc, /player\.cycleShuffle\(\)/);
	assert.match(portraitSrc, /grid-cols-3[\s\S]*?t\('player\.lyrics'\)[\s\S]*?t\('mobile\.focus'\)[\s\S]*?t\('mobile\.queueTab'\)/);
	assert.equal(/data-mobile-car-exit|mobile-car-mode/.test(mobileNpSrc), false, 'Car Mode UI chrome must remain removed on Mobile (replaced by Mode Focus)');
});

test('+layout.svelte: !ui.mobile LoginPage gate, zero <Logo in Mobile branch, matchMedia sync, !isAndroid Desktop gates, Car Mode Back/nav guards', () => {
	const src = readRepo('apps/desktop/web/src/routes/+layout.svelte');
	const ast = parse(src);
	assert.ok(ast.html, '+layout.svelte failed Svelte AST parse');

	assert.match(src, /\{:else if !ui\.mobile && !auth\.signedIn && !auth\.switching && !inPreview\}\s*<LoginPage\s*\/>/);
	assert.match(src, /matchMedia\('\(min-width:\s*768px\) and \(min-height:\s*500px\)'\)/);
	assert.match(src, /desktopMq\?\.addEventListener\?\.\('change',\s*syncMobileViewport\)/);
	assert.match(src, /ui\.setMobile\(!desktopMq\.matches\)/);

	// Car Mode Back & afterNavigate guards
	assert.match(src, /if \(ui\.carMode\)\s*\{\s*ui\.setExpanded\(true\);\s*return 'handled';\s*\}/);
	assert.match(src, /afterNavigate\(\(\) => \{[\s\S]*?if \(!ui\.carMode\) ui\.setExpanded\(false\);/);

	// Splash loader has zero <Logo in Mobile branch
	const splashBranch = src.match(/\{#if ui\.mobile\}([\s\S]*?)\{:else\}([\s\S]*?)\{\/if\}/);
	assert.ok(splashBranch, 'Expected {#if ui.mobile} splash branch in +layout.svelte');
	assert.equal(/<Logo/.test(splashBranch[1]), false, 'Mobile splash branch must NOT render <Logo>');
	assert.match(splashBranch[2], /<Logo/);

	// Desktop chrome gated with !isAndroid
	for (const comp of ['RightColumn', 'TopBar', 'PlayerBar', 'Rail']) {
		assert.match(src, new RegExp(`\\{#if !isAndroid\\}[\\s\\S]*?<${comp}`), `Expected ${comp} to be gated by !isAndroid`);
	}
});

test('MobileSettingsView.svelte: ZERO API key fields or Car Mode toggles, History & Transfer links present, Linked Devices (QR) row present', () => {
	const src = readRepo('apps/desktop/web/src/lib/components/mobile/dialogs/MobileSettingsView.svelte');
	const ast = parse(src);
	assert.ok(ast.html, 'MobileSettingsView.svelte failed Svelte AST parse');

	// Never import desktop accountServices
	assert.equal(/accountServices/.test(src), false, 'MobileSettingsView must NOT import desktop accountServices');

	// Validated Penpot invariant: ZERO user API key fields (Last.fm / Gemini / Discord) and ZERO Car Mode toggle
	assert.equal(/lfmApiKey|lfmApiSecret|lfmSessionKey|geminiApiKey/i.test(src), false, 'MobileSettingsView must NOT expose any user API key input fields');
	assert.equal(/carModeAutoOffBluetooth/.test(src), false, 'Car Mode Bluetooth toggle must remain removed on Mobile');

	// History & Transfer links in account panel
	assert.match(src, /goto\('\/history'\)/);
	assert.match(src, /openExternal\('https:\/\/www\.tunemymusic\.com\/transfer\?mode=youtubemusic'\)/);

	// Linked Devices (Screen 23 QR) entry present in SERVICES & APPAREILS
	assert.match(src, /ui\.mobileLinkedDevicesOpen\s*=\s*true/);
});

test('MobileLibraryView.svelte & MobileSongsView.svelte: composite tile keys & 44px clear filter button', () => {
	const libSrc = readRepo('apps/desktop/web/src/lib/components/mobile/views/MobileLibraryView.svelte');
	assert.ok(parse(libSrc).html, 'MobileLibraryView.svelte failed Svelte AST parse');
	assert.match(libSrc, /\{#each albumTiles as tile \(`\$\{tile\.kind\}:\$\{tile\.id\}`\)\}/);
	assert.match(libSrc, /\{#each artistTiles as tile \(`\$\{tile\.kind\}:\$\{tile\.id\}`\)\}/);

	const songsSrc = readRepo('apps/desktop/web/src/lib/components/mobile/views/MobileSongsView.svelte');
	assert.ok(parse(songsSrc).html, 'MobileSongsView.svelte failed Svelte AST parse');
	const clearBtnMatch = songsSrc.match(/<button(?:(?!<\/button>)[\s\S])*?aria-label=\{t\('search\.clear'\)\}(?:(?!<\/button>)[\s\S])*?<\/button>/);
	assert.ok(clearBtnMatch, 'Expected clear filter button in MobileSongsView.svelte');
	assert.match(clearBtnMatch[0], /\bsize-11\b/);
});

test('Review regressions: Together invite integrity, NowPlaying Back/reset/icons, TopBar night greeting, Library offline tab, Settings EQ preset, Home charts fallback', () => {
	// 1. MobileTogetherSheet must never fabricate a broken 6-6 sliced invite code or show Host unconditionally
	const togetherSrc = readRepo('apps/desktop/web/src/lib/components/mobile/dialogs/MobileTogetherSheet.svelte');
	assert.ok(parse(togetherSrc).html, 'MobileTogetherSheet.svelte failed Svelte AST parse');
	assert.equal(/slice\(0,\s*6\)/.test(togetherSrc), false, 'Must not slice raw invite tokens into fake 6-6 codes');
	assert.match(togetherSrc, /normalizeInviteCode/);
	assert.match(togetherSrc, /parseInvite/);
	assert.match(togetherSrc, /\{#if hostedByMe\}/);
	assert.match(togetherSrc, /onpastecapture=\{onPaste\}/);
	assert.match(togetherSrc, /menu\.close\(\)/);

	// 2. NowPlaying: Android Back overlay for Lyrics/Queue, mobileView reset on collapse, Escape returns to player first, heroFailed onerror
	const npSrc = readRepo('apps/desktop/web/src/lib/components/shared/player/NowPlaying.svelte');
	const npBackdropSrc = readRepo('apps/desktop/web/src/lib/components/shared/player/NowPlayingBackdrop.svelte');
	const npPortraitSrc = readRepo('apps/desktop/web/src/lib/components/shared/player/NowPlayingMobilePortrait.svelte');
	const npClipStageSrc = readRepo('apps/desktop/web/src/lib/components/shared/player/NowPlayingMobileClipStage.svelte');
	assert.match(npSrc, /registerMobileOverlay\(\(\) => selectMobileView\('player'\)\)/);
	assert.match(npSrc, /if \(!ui\.expanded && mobileView !== 'player'\)/);
	assert.match(npSrc, /else if \(ui\.expanded && !isMobileLandscape && mobileView !== 'player'\)/);
	assert.match(npBackdropSrc, /onerror=\{\(\) => \(heroFailed = true\)\}/);

	// 3. MobileTopBar: night-safe hour boundary (5..12) and no duplicate /shelf title
	const topBarSrc = readRepo('apps/desktop/web/src/lib/components/mobile/layout/MobileTopBar.svelte');
	assert.ok(parse(topBarSrc).html, 'MobileTopBar.svelte failed Svelte AST parse');
	assert.match(topBarSrc, /hour >= 5 && hour < 12/);
	assert.equal(/path === '\/shelf'/.test(topBarSrc), false, 'MobileTopBar must not duplicate /shelf heading');

	// 4. MobileSettingsView: shows eqPresetLabel and does not hijack ui.libraryTab on /downloads navigation
	const settingsSrc = readRepo('apps/desktop/web/src/lib/components/mobile/dialogs/MobileSettingsView.svelte');
	assert.match(settingsSrc, /\{eqPresetLabel\}/);
	const openDownloadsBlock = settingsSrc.match(/function openDownloadsView\(\)\s*\{[\s\S]*?\}/);
	assert.ok(openDownloadsBlock, 'Expected openDownloadsView() in MobileSettingsView.svelte');
	assert.equal(/ui\.libraryTab/.test(openDownloadsBlock[0]), false, 'openDownloadsView must not hijack ui.libraryTab');

	// 5. library/+page.svelte: preserves offline initial downloads tab (even after async offline.init()) and tracks profilesLoading
	const libraryPageSrc = readRepo('apps/desktop/web/src/routes/library/+page.svelte');
	assert.match(libraryPageSrc, /isOfflineWithDownloads && !appliedInitialOffline && !userPickedTab/);
	assert.match(libraryPageSrc, /profilesLoading/);

	// 6. MobileHomeView: zero Lucide Compass, charts fallback for unsigned discovery, membership.last liked sync
	const homeSrc = readRepo('apps/desktop/web/src/lib/components/mobile/views/MobileHomeView.svelte');
	assert.ok(parse(homeSrc).html, 'MobileHomeView.svelte failed Svelte AST parse');
	assert.equal(/#lib\/icons/.test(homeSrc), false, 'MobileHomeView must not import Lucide icons');
	assert.match(homeSrc, /browse\('charts'/);
	assert.match(homeSrc, /membership\.last/);

	// 7. MobileCollectionView & MobileArtistView: ImmersiveCoverStage with handleImgError fallback & playTile on track tiles
	const immersiveStageSrc = readRepo('apps/desktop/web/src/lib/components/shared/ui/ImmersiveCoverStage.svelte');
	assert.ok(parse(immersiveStageSrc).html, 'ImmersiveCoverStage.svelte failed Svelte AST parse');
	assert.match(immersiveStageSrc, /onerror=\{handleImgError\}/);
	const colSrc = readRepo('apps/desktop/web/src/lib/components/mobile/views/MobileCollectionView.svelte');
	assert.ok(parse(colSrc).html, 'MobileCollectionView.svelte failed Svelte AST parse');
	assert.match(colSrc, /<ImmersiveCoverStage/);
	assert.match(colSrc, /playTile\(tile\)/);
	const artSrc = readRepo('apps/desktop/web/src/lib/components/mobile/views/MobileArtistView.svelte');
	assert.ok(parse(artSrc).html, 'MobileArtistView.svelte failed Svelte AST parse');
	assert.match(artSrc, /<ImmersiveCoverStage/);

	// 8. v1.0.5 Real-device fixes & Penpot fidelity invariants:
	// - MobileSelectionBar mounted once at viewport root (+layout.svelte), never trapped inside .gpu-scroll views
	const layoutSrc = readRepo('apps/desktop/web/src/routes/+layout.svelte');
	assert.match(layoutSrc, /<MobileSelectionBar\s*\/>/);
	for (const viewRel of [
		'apps/desktop/web/src/lib/components/mobile/views/MobileHomeView.svelte',
		'apps/desktop/web/src/lib/components/mobile/views/MobileLibraryView.svelte',
		'apps/desktop/web/src/lib/components/mobile/views/MobileSearchView.svelte',
		'apps/desktop/web/src/lib/components/mobile/views/MobileCollectionView.svelte',
		'apps/desktop/web/src/lib/components/mobile/views/MobileArtistView.svelte',
		'apps/desktop/web/src/lib/components/mobile/views/MobileDownloadsView.svelte',
		'apps/desktop/web/src/lib/components/mobile/views/MobileSongsView.svelte'
	]) {
		assert.equal(/<MobileSelectionBar/.test(readRepo(viewRel)), false, `${viewRel} must not mount MobileSelectionBar inside .gpu-scroll`);
	}
	// - MobileTrackActionsSheet snapshots track BEFORE calling close() so "Aller à l'artiste" navigates cleanly
	const actionsSrc = readRepo('apps/desktop/web/src/lib/components/mobile/dialogs/MobileTrackActionsSheet.svelte');
	const goArtistBlock = actionsSrc.match(/async function handleGoToArtist\(\)[\s\S]*?\n\t\}/);
	assert.ok(goArtistBlock, 'Expected async handleGoToArtist() in MobileTrackActionsSheet.svelte');
	assert.ok(goArtistBlock[0].indexOf('const tr = track;') < goArtistBlock[0].indexOf('close();'), 'Must snapshot track before close()');
	// - AndroidBluetoothRouter.kt reads Settings.Global.DEVICE_NAME for user device name, and connect.svelte.ts uses it
	const btRouterKt = readRepo('apps/android/app/src/main/kotlin/com/seaow/music/AndroidBluetoothRouter.kt');
	assert.match(btRouterKt, /Settings\.Global\.DEVICE_NAME/);
	const connectSrc = readRepo('apps/desktop/web/src/lib/shared/connect.svelte.ts');
	assert.match(connectSrc, /info\.deviceName/);
	// - NowPlaying portrait has NO redundant red CircleCheck beside the title, and has Penpot N01 Hero on Home
	assert.equal(/CircleCheck|data-mobile-download-title/.test(`${npSrc}\n${npPortraitSrc}`), false, 'NowPlaying must NOT show redundant red CircleCheck next to title');
	assert.match(homeSrc, /data-mobile-hero/);

	// 9. v1.0.7 Penpot fidelity fixes (D04/N04 Explorer, D24/N24 Docked Clip, D06b/N06b Settings Account):
	const searchSrc = readRepo('apps/desktop/web/src/lib/components/mobile/views/MobileSearchView.svelte');
	assert.ok(parse(searchSrc).html, 'MobileSearchView.svelte failed Svelte AST parse');
	assert.match(searchSrc, /\{#if status !== 'idle'\}[\s\S]*?data-mobile-search-tabs/);
	assert.match(searchSrc, /data-mobile-explore-tile/);
	assert.match(searchSrc, /data-mobile-explore-trending/);
	// Docked mobile portrait clip has ZERO VideoPlayerOverlay (no duplicate seekbar/timestamps/play/next)
	assert.ok(parse(npClipStageSrc).html, 'NowPlayingMobileClipStage.svelte failed Svelte AST parse');
	assert.match(npClipStageSrc, /data-mobile-clip-stage/);
	assert.equal(/<VideoPlayerOverlay/.test(npClipStageSrc), false, 'Docked mobile clip must NOT render VideoPlayerOverlay');
	assert.match(npClipStageSrc, /data-mobile-clip-fullscreen/);
	assert.match(npClipStageSrc, /data-mobile-clip-quality/);
	// Settings expanded Account uses grouped full-width rows matching Thème/Langue, without Voir mon profil
	assert.match(settingsSrc, /data-mobile-account-expanded/);
	assert.equal(/account\.viewProfile|\/profile\//.test(settingsSrc), false, 'MobileSettingsView must NOT include Voir mon profil');

	// 10. v1.0.8 Seaow System Logs (D26/N26), clean Settings Version row, and unbypassable sober Guided Update (D27/N27):
	assert.match(settingsSrc, /data-mobile-version-row[\s\S]{0,120}ui\.mobileLogsOpen\s*=\s*true/);
	assert.equal(/copySupportReport|copyDiagnostic|handleUnifiedUpdate|unifiedAction/.test(settingsSrc), false, 'MobileSettingsView must NOT expose manual Check now or Copy support info buttons');

	const logsSheetSrc = readRepo('apps/desktop/web/src/lib/components/mobile/dialogs/MobileLogsSheet.svelte');
	assert.ok(parse(logsSheetSrc).html, 'MobileLogsSheet.svelte failed Svelte AST parse');
	assert.match(logsSheetSrc, /z-\[90\]/);
	assert.match(logsSheetSrc, /parseSeaowLogs/);

	const updateDialogSrc = readRepo('apps/desktop/web/src/lib/components/mobile/dialogs/MobileUpdateDialog.svelte');
	assert.ok(parse(updateDialogSrc).html, 'MobileUpdateDialog.svelte failed Svelte AST parse');
	assert.match(updateDialogSrc, /z-\[120\]/);
	assert.match(updateDialogSrc, /data-mobile-guided-update/);
	assert.match(updateDialogSrc, /registerMobileOverlay\(/);
	assert.equal(/postpone|cancelUpdate|cancelInstallOverlay/.test(updateDialogSrc), false, 'MobileUpdateDialog must be unbypassable with zero postpone/cancel/close actions');
	assert.match(updateDialogSrc, /stage === 'completed'[\s\S]{0,80}mobileUpdater\.dismissResult\(\)/);

	// Verify seaowLogs.ts strips all third-party extractor/framework branding into seaow::* native modules
	const seaowLogsSrc = readRepo('apps/desktop/web/src/lib/mobile/seaowLogs.ts');
	const seaowLogsJs = ts.transpileModule(seaowLogsSrc, {
		compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
	}).outputText;
	const seaowLogsExports = {};
	vm.runInNewContext(seaowLogsJs, { exports: seaowLogsExports, module: { exports: seaowLogsExports } }, { filename: 'seaowLogs.ts' });
	const dirtySample = [
		'Seaow Music 1.0.8',
		'System: android aarch64',
		'--- last log lines ---',
		'2026-12-12T21:42:08Z INFO  [seaow_music_lib::shared::native] yt-dlp-ejs solved base.js for ANDROID_VR from [https URL redacted: rr1.googlevideo.com]',
		'2026-12-12T21:42:09Z WARN  [seaow_music_lib::shared::ytm::parse] innertube ytm_browse failed via reqwest on YouTube Music [https URL redacted: music.youtube.com]',
		'2026-12-12T21:42:10Z INFO  [seaow_music_lib::shared::player] rodio + symphonia audio ready',
		'2026-12-12T21:42:11Z INFO  [seaow_music_lib::mobile::ui_update] minisign verified bundle from cloudflare',
		'2026-12-12T21:42:12Z ERROR [ui] tauri webview unhandled error in svelte'
	].join('\n');
	const snap = seaowLogsExports.parseSeaowLogs(dirtySample, '1.0.8', 'Android');
	assert.equal(snap.entries.length, 5);
	for (const e of snap.entries) {
		assert.match(e.module, /^seaow::(stream|catalog|audio|updater|runtime|offline|sync|auth|scrobble)$/);
	}
	assert.equal(
		/yt-?dlp|ejs|ytm|youtube|innertube|googlevideo|base\.js|ANDROID_VR|WEB_REMIX|tauri|reqwest|rodio|symphonia|minisign|cloudflare|svelte|webview/i.test(snap.plainText),
		false,
		`Third-party identifier leaked into Seaow logs: ${snap.plainText}`
	);

	// 11. v1.0.9 Penpot collection header (D12/N12, D14/N14, D15/N15), triple-add prevention & mini-player Play/Pause alignment:
	const metaSrc = readRepo('apps/desktop/web/src/lib/mobile/collectionMeta.ts');
	const metaJs = ts.transpileModule(metaSrc, {
		compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }
	}).outputText;
	const metaExports = {};
	vm.runInNewContext(metaJs, { exports: metaExports, module: { exports: metaExports } }, { filename: 'collectionMeta.ts' });
	const fmtFrTracks = (n) => `${n} ${n <= 1 ? 'titre' : 'titres'}`;

	// Count-only stats ("205 titres") with empty live byline must NEVER erase author or duration
	const ownPlMeta = metaExports.buildPlaylistMeta({
		byline: '',
		fallbackAuthor: 'Aurélien',
		isLiked: false,
		stats: '205 titres',
		loadedTrackCount: 205,
		totalSeconds: 4680, // 1 h 18
		hasMore: false,
		locale: 'fr',
		formatTrackCount: fmtFrTracks
	});
	assert.equal(ownPlMeta, 'Par Aurélien · 205 titres · 1 h 18');

	// Generic YTM labels ("Playlist • Privée") must never leak into author
	const offlineClean = metaExports.buildPlaylistMeta({
		byline: 'Playlist • Privée',
		fallbackAuthor: 'Aurélien',
		isLiked: false,
		stats: '',
		loadedTrackCount: 24,
		totalSeconds: 4680,
		hasMore: false,
		locale: 'fr',
		formatTrackCount: fmtFrTracks
	});
	assert.equal(offlineClean, 'Par Aurélien · 24 titres · 1 h 18');

	// Liked songs (LM / D15/N15): no "Par ..." prefix, exact "{N titres} · {durée}"
	const likedMeta = metaExports.buildPlaylistMeta({
		byline: 'Aurélien',
		fallbackAuthor: 'Aurélien',
		isLiked: true,
		stats: '148 titres',
		loadedTrackCount: 148,
		totalSeconds: 31320, // 8 h 42
		hasMore: false,
		locale: 'fr',
		formatTrackCount: fmtFrTracks
	});
	assert.equal(likedMeta, '148 titres · 8 h 42');

	// Album (D14/N14): year + track count + compact duration
	const albumSuffix = metaExports.buildAlbumMetaSuffix({
		subtitle: 'Album • 2025',
		stats: '12 titres',
		loadedTrackCount: 12,
		totalSeconds: 2520, // 42 min
		locale: 'fr',
		formatTrackCount: fmtFrTracks
	});
	assert.equal(albumSuffix, '2025 · 12 titres · 42 min');

	// MobileCollectionView uses Penpot "Écouter" (mobile.listen) + allTracksDownloaded green check
	const colSrcV9 = readRepo('apps/desktop/web/src/lib/components/mobile/views/MobileCollectionView.svelte');
	assert.match(colSrcV9, /data-collection-play-cta[\s\S]{0,360}t\('mobile\.listen'\)/);
	assert.match(colSrcV9, /allTracksDownloaded/);
	assert.match(colSrcV9, /isCollectionDownloaded/);

	// Mini-player & expanded NowPlaying Play/Pause wrapper spans use flex centering (no baseline shift)
	const miniBarSrc = readRepo('apps/desktop/web/src/lib/components/mobile/player/MobilePlayerBar.svelte');
	assert.ok(parse(miniBarSrc).html, 'MobilePlayerBar.svelte failed Svelte AST parse');
	assert.match(miniBarSrc, /inline-flex items-center justify-center leading-none[\s\S]{0,160}mob-tap-pop inline-flex items-center justify-center leading-none/);
	assert.match(npPortraitSrc, /inline-flex items-center justify-center leading-none[\s\S]{0,180}mob-tap-pop inline-flex items-center justify-center leading-none/);

	// Triple-add prevention: picker has in-flight guard and Rust ytm_playlist_edit sends DEDUPE_OPTION_SKIP ONLY when allow_duplicate == true + call_once
	const pickerSrc = readRepo('apps/desktop/web/src/lib/shared/picker.svelte.ts');
	assert.match(pickerSrc, /inFlightEdits/);
	const ytmPlaylistsSrc = readRepo('apps/desktop/shell/src/shared/ytm/playlists.rs');
	assert.match(ytmPlaylistsSrc, /fn build_add_playlist_action[\s\S]{0,260}if allow_duplicate[\s\S]{0,120}DEDUPE_OPTION_SKIP/);
	assert.match(ytmPlaylistsSrc, /call_once\(\s*"browse\/edit_playlist"/);
});

test('Desktop v3 & Mobile Penpot invariants: zero AI/API-key fields, PC-only checkUpdates, deleted PC Focus/SleepTimer, button-triggered Appareils pairing, and uncropped HD wallpapers', () => {
	// Shared menus.ts remains intact
	const menusSrc = readRepo('apps/desktop/web/src/lib/shared/menus.ts');
	assert.match(menusSrc, /export function trackMenu/);
	assert.match(menusSrc, /export function playlistMenu/);

	// SettingsDialog: Split macOS sidebar, zero user API key fields, zero copyReport clutter, PC-only checkUpdates, version opens DesktopLogsDialog
	const deskSettingsSrc = readRepo('apps/desktop/web/src/lib/components/shared/dialogs/SettingsDialog.svelte');
	assert.ok(parse(deskSettingsSrc).html, 'SettingsDialog.svelte failed Svelte AST parse');
	assert.equal(/lfmApiKey|lfmApiSecret|lfmSessionKey|geminiApiKey/i.test(deskSettingsSrc), false, 'SettingsDialog must NOT expose user API key fields');
	assert.equal(/copyReport|settings\.copyReport/.test(deskSettingsSrc), false, 'SettingsDialog must NOT expose Copy Support Info clutter');
	assert.match(deskSettingsSrc, /\{#if !ui\.mobile && !isAndroid\}[\s\S]*?data-desktop-update-check-row[\s\S]*?settings\.checkUpdates/);
	assert.match(deskSettingsSrc, /data-desktop-version-row/);
	assert.match(deskSettingsSrc, /ui\.desktopLogsOpen\s*=\s*true/);

	// "À propos" / "About" rename verified in FR & EN dictionaries
	const frSrc = readRepo('apps/desktop/web/src/lib/i18n/fr.ts');
	const enSrc = readRepo('apps/desktop/web/src/lib/i18n/en.ts');
	assert.match(frSrc, /'desktop\.settings\.aboutLogsTab':\s*'À propos'/);
	assert.match(enSrc, /'desktop\.settings\.aboutLogsTab':\s*'About'/);

	// DesktopLogsDialog uses parseSeaowLogs (100% Seaow-branded English runtime logs)
	const deskLogsSrc = readRepo('apps/desktop/web/src/lib/components/desktop/dialogs/DesktopLogsDialog.svelte');
	assert.ok(parse(deskLogsSrc).html, 'DesktopLogsDialog.svelte failed Svelte AST parse');
	assert.match(deskLogsSrc, /parseSeaowLogs/);
	assert.match(deskLogsSrc, /title="System Logs"/);

	// Desktop PlayerProgress uses PixelWaveProgress; PC Focus & PC SleepTimer are removed while Mobile Focus & Mobile SleepTimer remain intact
	const progSrc = readRepo('apps/desktop/web/src/lib/components/shared/player/PlayerProgress.svelte');
	assert.match(progSrc, /PixelWaveProgress/);
	assert.equal(fs.existsSync(path.join(repo, 'apps/desktop/web/src/lib/components/shared/player/NowPlayingDesktopFocus.svelte')), false, 'NowPlayingDesktopFocus.svelte must remain deleted on PC');
	assert.equal(fs.existsSync(path.join(repo, 'apps/desktop/web/src/lib/components/desktop/dialogs/DesktopSleepTimerPopover.svelte')), false, 'DesktopSleepTimerPopover.svelte must remain deleted on PC');
	assert.equal(fs.existsSync(path.join(repo, 'apps/desktop/web/src/lib/components/mobile/dialogs/MobileSleepTimerSheet.svelte')), true, 'MobileSleepTimerSheet.svelte must remain intact on Mobile');
	const sanctuaryPillSrc = readRepo('apps/desktop/web/src/lib/components/desktop/player/DesktopSanctuaryPill.svelte');
	assert.ok(parse(sanctuaryPillSrc).html, 'DesktopSanctuaryPill.svelte failed Svelte AST parse');
	assert.match(sanctuaryPillSrc, /grid-cols-2/);

	// SoundDialog has live SVG curve for 10-band EQ
	const soundSrc = readRepo('apps/desktop/web/src/lib/components/shared/dialogs/SoundDialog.svelte');
	assert.ok(parse(soundSrc).html, 'SoundDialog.svelte failed Svelte AST parse');
	assert.match(soundSrc, /seaowEqFill/);

	// DesktopDevicesPopover & MobileDevicesSheet use button-triggered "+ Associer un appareil" pairing (zero auto-QR, zero "Seaow" chrome text)
	const devPopSrc = readRepo('apps/desktop/web/src/lib/components/desktop/dialogs/DesktopDevicesPopover.svelte');
	assert.ok(parse(devPopSrc).html, 'DesktopDevicesPopover.svelte failed Svelte AST parse');
	assert.match(devPopSrc, /qrSvgPath/);
	assert.match(devPopSrc, /data-desktop-pair-open/);
	const devPopTemplate = devPopSrc
		.replace(/<!--[\s\S]*?-->/g, '')
		.replace(/<script[\s\S]*?<\/script>/g, '')
		.replace(/--seaow-[\w-]+/g, '');
	assert.equal(/Seaow/i.test(devPopTemplate), false, 'DesktopDevicesPopover must render zero "Seaow" chrome text');

	const mobDevSrc = readRepo('apps/desktop/web/src/lib/components/mobile/dialogs/MobileDevicesSheet.svelte');
	assert.ok(parse(mobDevSrc).html, 'MobileDevicesSheet.svelte failed Svelte AST parse');
	assert.match(mobDevSrc, /data-mobile-pair-toggle/);
	const mobDevTemplate = mobDevSrc
		.replace(/<!--[\s\S]*?-->/g, '')
		.replace(/<script[\s\S]*?<\/script>/g, '')
		.replace(/--seaow-[\w-]+/g, '');
	assert.equal(/Seaow/i.test(mobDevTemplate), false, 'MobileDevicesSheet must render zero "Seaow" chrome text');

	// Zero-cropping 1200x1200 HD cover upscaling (hiResCover) & full-bleed animated ImmersiveCoverStage wallpapers across Desktop & Mobile views
	const stageCheckSrc = readRepo('apps/desktop/web/src/lib/components/shared/ui/ImmersiveCoverStage.svelte');
	assert.ok(parse(stageCheckSrc).html, 'ImmersiveCoverStage.svelte failed Svelte AST parse');
	assert.match(stageCheckSrc, /data-immersive-cover-stage/);
	assert.match(stageCheckSrc, /extractCoverPalette/);

	for (const [rel, hook] of [
		['apps/desktop/web/src/lib/components/shared/navigation/CollectionHeader.svelte', /<ImmersiveCoverStage[\s\S]*?variant="desktopHeader"/],
		['apps/desktop/web/src/lib/components/mobile/views/MobileCollectionView.svelte', /<ImmersiveCoverStage[\s\S]*?variant="mobileHeader"/],
		['apps/desktop/web/src/lib/components/mobile/views/MobileArtistView.svelte', /<ImmersiveCoverStage[\s\S]*?variant="mobileHeader"/],
		['apps/desktop/web/src/lib/components/shared/navigation/Hero.svelte', /<ImmersiveCoverStage[\s\S]*?variant="heroCard"/],
		['apps/desktop/web/src/lib/components/shared/player/NowPlayingBackdrop.svelte', /data-nowplaying-wallpaper/],
		['apps/desktop/web/src/lib/components/shared/player/NowPlayingDesktopSplit.svelte', /<ImmersiveCoverStage[\s\S]*?variant="desktopPlayer"/],
		['apps/desktop/web/src/lib/components/shared/player/NowPlayingMobilePortrait.svelte', /<ImmersiveCoverStage[\s\S]*?variant="mobilePlayer"/],
		['apps/desktop/web/src/lib/components/shared/player/NowPlayingMobileLandscape.svelte', /<ImmersiveCoverStage[\s\S]*?variant="desktopPlayer"/]
	]) {
		const viewSrc = readRepo(rel);
		assert.ok(parse(viewSrc).html, `${rel} failed Svelte AST parse`);
		assert.match(viewSrc, /hiResCover/, `${rel} must upscale artwork with hiResCover`);
		assert.match(viewSrc, hook, `${rel} must mount full-bleed animated ImmersiveCoverStage`);
		assert.equal(/size-\[200px\]/.test(viewSrc), false, `${rel} must not trap cover art inside a 200px square box`);
	}
});
