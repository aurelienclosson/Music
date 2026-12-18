<!--
  Expanded Now Playing overlay orchestrator across Mobile Portrait, Mobile Landscape,
  Desktop Focus Cinéma, Desktop Split Stage, and Fullscreen Video.
  Owns swipe-down/cover-skip touch gestures, Android WebVideo/clip-mode bridge effects,
  keyboard shortcuts, and atmospheric backdrop while delegating each viewport surface to
  cohesive sibling components (`NowPlaying*.svelte`).
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import NowPlayingBackdrop from './NowPlayingBackdrop.svelte';
	import NowPlayingDesktopFocus from './NowPlayingDesktopFocus.svelte';
	import NowPlayingDesktopSplit from './NowPlayingDesktopSplit.svelte';
	import NowPlayingFullscreenVideo from './NowPlayingFullscreenVideo.svelte';
	import NowPlayingMobileLandscape from './NowPlayingMobileLandscape.svelte';
	import NowPlayingMobilePortrait from './NowPlayingMobilePortrait.svelte';
	import {
		computeMobilePillCapsule,
		desktopFocus,
		notifyAndroidClipMode,
		notifyAndroidVideoFullscreen,
		resolveDesktopNowPlayingKey,
		resolveRotationFullscreen,
		shareTrackLink
	} from './nowPlayingLayout.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { coverSrc } from '#lib/shared/catalog.ts';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { duplicatePrompt } from '#lib/shared/duplicate.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { isTrackInAnyPlaylist } from '#lib/shared/picker.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import { updater } from '#lib/desktop/updater.svelte.ts';
	import { playerReveal } from '#lib/desktop/playerMotion.ts';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { mountWebVideo, syncWebVideo } from '#lib/mobile/webAudioEngine.ts';

	let tab = $state<'next' | 'lyrics'>('next');
	let mobileView = $state<'player' | 'next' | 'lyrics'>('player');
	let heartPop = $state(false);

	const mobilePillCapsule = $derived(computeMobilePillCapsule(mobileView, ui.focusMode));

	function triggerLikeCurrent() {
		if (!cur) return;
		heartPop = false;
		requestAnimationFrame(() => {
			heartPop = true;
		});
		ui.toggleLike(cur);
	}

	let viewportWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 390);
	let viewportHeight = $state(typeof window !== 'undefined' ? window.innerHeight : 844);

	/** True on Android or mobile-sized viewports (including rotated phones where height < 500px). Desktop min size in tauri.conf.json is 960x620. */
	const isMobileDevice = $derived(
		isAndroid || (viewportWidth > 0 && viewportWidth < 768) || (viewportHeight > 0 && viewportHeight < 500)
	);
	const isMobileLandscape = $derived(
		isMobileDevice && viewportWidth > viewportHeight && viewportWidth >= 480
	);

	function selectMobileView(v: 'player' | 'next' | 'lyrics') {
		mobileView = v;
		if (v === 'next' || v === 'lyrics') tab = v;
	}

	function selectDesktopTab(v: 'next' | 'lyrics') {
		tab = v;
		if (mobileView !== 'player') mobileView = v;
	}

	const cur = $derived(player.current);
	const curCover = $derived(cur ? (offline.getTrack(cur.id)?.cover ?? cur.cover) : undefined);
	const heroCoverUrl = $derived(coverSrc(curCover, 720) || curCover || '');
	let heroFailed = $state(false);
	$effect(() => {
		void heroCoverUrl;
		heroFailed = false;
	});
	const liked = $derived(cur ? ui.isLiked(cur.id) : false);
	const curDownloaded = $derived(cur ? offline.isTrackDownloaded(cur.id) : false);
	const curDownloading = $derived(cur ? offline.isTrackDownloading(cur.id) : false);
	const curDownload = $derived(isAndroid ? offline.trackDownloadState(cur?.id) : null);
	const curDownloadLabel = $derived(
		curDownload?.state === 'downloaded' ? t('offline.downloaded') :
		curDownload?.state === 'queued' ? t('offline.queued') :
		curDownload?.state === 'downloading' ? t('offline.trackProgress', { percent: Math.round(curDownload.percent) }) : t('offline.download')
	);
	const curDownloadAction = $derived(
		curDownload?.state === 'downloaded' ? t('offline.remove') :
		curDownload?.state === 'queued' || curDownload?.state === 'downloading' ? t('offline.cancelDownload') : t('offline.download')
	);
	const curDownloadButtonLabel = $derived(curDownload?.state === 'none' ? curDownloadAction : `${curDownloadAction} · ${curDownloadLabel}`);
	const curInPlaylist = $derived(cur ? isTrackInAnyPlaylist(cur.id) : false);
	const waiting = $derived(player.loading || player.buffering);
	const playingOnParts = $derived(t('mobile.playingOn', { device: '\u0000' }).split('\u0000'));

	function shareCurrentTrack() {
		if (!cur) return;
		void shareTrackLink(cur, () => toast.show(t('toast.linkCopied')), () => toast.show(t('toast.copyFailed')));
	}

	$effect(() => {
		if (ui.expanded && isMobileDevice) {
			connect.init();
			connect.refreshAudioOutputs();
		} else if (ui.expanded && !isMobileDevice) {
			connect.init();
		}
	});

	$effect(() => {
		if (!ui.expanded || !cur) {
			ui.clearFocusOnIdle();
		}
		if (!ui.expanded && mobileView !== 'player') {
			mobileView = 'player';
		}
	});

	$effect(() => {
		if (!isMobileDevice || isMobileLandscape || !ui.expanded || mobileView === 'player') return;
		return registerMobileOverlay(() => selectMobileView('player'));
	});

	function toggleFocus() {
		ui.toggleFocusMode();
		if (ui.focusMode) {
			toast.show(t('mobile.focusHint'));
		}
	}

	let touchStartX = $state<number | null>(null);
	let touchStartY = $state<number | null>(null);
	let touchStartId: number | null = null;
	let touchLastY = 0;
	let touchLastTime = 0;
	let touchVelY = 0;
	let npDragY = $state(0);
	let npDragging = $state(false);
	let npSnapping = $state(false);
	let npSnapTimer: ReturnType<typeof setTimeout> | null = null;

	function resetNpDrag(animate: boolean) {
		if (npSnapTimer !== null) {
			clearTimeout(npSnapTimer);
			npSnapTimer = null;
		}
		npDragging = false;
		if (!animate || npDragY === 0) {
			npSnapping = false;
			npDragY = 0;
			return;
		}
		npSnapping = true;
		npDragY = 0;
		npSnapTimer = setTimeout(() => {
			npSnapTimer = null;
			npSnapping = false;
		}, 270);
	}

	function cancelTouch() {
		touchStartX = null;
		touchStartY = null;
		touchStartId = null;
		resetNpDrag(true);
	}
	function handleTouchStart(e: TouchEvent) {
		if (ui.carMode || e.touches.length !== 1) {
			cancelTouch();
			return;
		}
		const target = e.target as HTMLElement | null;
		if (
			target?.closest?.(
				'[data-no-swipe], [role="slider"], button, a, input, [data-queue-row], .karaoke-line'
			)
		) {
			touchStartX = null;
			touchStartY = null;
			touchStartId = null;
			return;
		}
		if (npSnapTimer !== null && typeof clearTimeout === 'function') {
			clearTimeout(npSnapTimer);
			npSnapTimer = null;
			npSnapping = false;
		}
		touchStartX = e.touches[0].clientX;
		touchStartY = e.touches[0].clientY;
		touchLastY = touchStartY;
		touchLastTime = Date.now();
		touchVelY = 0;
		touchStartId = e.touches[0].identifier;
	}
	function handleTouchMove(e: TouchEvent) {
		if (!isMobileDevice || ui.carMode || touchStartY === null || touchStartX === null) return;
		const touch = Array.from(e.touches).find((t) => t.identifier === touchStartId);
		if (!touch) return;
		const now = Date.now();
		const dt = Math.max(1, now - touchLastTime);
		touchVelY = (touch.clientY - touchLastY) / dt;
		touchLastY = touch.clientY;
		touchLastTime = now;

		const dx = touch.clientX - touchStartX;
		const dy = touch.clientY - touchStartY;
		if (!npDragging) {
			if (dy > 10 && dy > Math.abs(dx) * 1.25) {
				npDragging = true;
			} else if (Math.abs(dx) > 12 || dy < -10) {
				touchStartX = null;
				touchStartY = null;
				touchStartId = null;
				return;
			}
		}
		if (npDragging) {
			if (e.cancelable) e.preventDefault();
			npDragY = Math.max(0, dy);
		}
	}
	function handleTouchEnd(e: TouchEvent) {
		if (isAndroid && (e.touches.length !== 0 || e.changedTouches.length !== 1 || e.changedTouches[0].identifier !== touchStartId)) {
			cancelTouch();
			return;
		}
		if (ui.carMode) {
			touchStartX = null;
			touchStartY = null;
			resetNpDrag(false);
			return;
		}
		if (touchStartY !== null && touchStartX !== null && e.changedTouches.length === 1) {
			const dx = e.changedTouches[0].clientX - touchStartX;
			const dy = e.changedTouches[0].clientY - touchStartY;
			const shouldClose = (dy > 88 && dy > Math.abs(dx) * 1.3) || (npDragging && dy > 36 && touchVelY >= 0.52);
			touchStartX = null;
			touchStartY = null;
			touchStartId = null;
			if (shouldClose) {
				resetNpDrag(false);
				ui.expanded = false;
				return;
			}
		}
		touchStartX = null;
		touchStartY = null;
		touchStartId = null;
		resetNpDrag(true);
	}

	let coverTouchX: number | null = null;
	let coverTouchY: number | null = null;
	let coverTouchId: number | null = null;
	let coverLastX = 0;
	let coverLastY = 0;
	let coverLastTime = 0;
	let coverVelX = 0;
	let coverVelY = 0;
	let coverAxis: 'none' | 'x' | 'y' = 'none';
	let coverDragX = $state(0);
	let coverSnapping = $state(false);
	let coverSnapTimer: ReturnType<typeof setTimeout> | null = null;

	function resetCoverDrag(animate: boolean) {
		if (coverSnapTimer !== null) {
			clearTimeout(coverSnapTimer);
			coverSnapTimer = null;
		}
		coverAxis = 'none';
		if (!animate || coverDragX === 0) {
			coverSnapping = false;
			coverDragX = 0;
			return;
		}
		coverSnapping = true;
		coverDragX = 0;
		coverSnapTimer = setTimeout(() => {
			coverSnapTimer = null;
			coverSnapping = false;
		}, 260);
	}

	function cancelCoverTouch() {
		coverTouchX = null;
		coverTouchY = null;
		coverTouchId = null;
		resetCoverDrag(true);
		resetNpDrag(true);
	}
	function onCoverTouchStart(e: TouchEvent) {
		if (e.touches.length !== 1) {
			cancelCoverTouch();
			return;
		}
		if (coverSnapTimer !== null && typeof clearTimeout === 'function') {
			clearTimeout(coverSnapTimer);
			coverSnapTimer = null;
			coverSnapping = false;
		}
		coverTouchX = e.touches[0].clientX;
		coverTouchY = e.touches[0].clientY;
		coverLastX = coverTouchX;
		coverLastY = coverTouchY;
		coverLastTime = Date.now();
		coverVelX = 0;
		coverVelY = 0;
		coverAxis = 'none';
		coverTouchId = e.touches[0].identifier;
	}
	function onCoverTouchMove(e: TouchEvent) {
		if (coverTouchX === null || coverTouchY === null) return;
		const touch = Array.from(e.touches).find((t) => t.identifier === coverTouchId);
		if (!touch) return;
		const now = Date.now();
		const dt = Math.max(1, now - coverLastTime);
		coverVelX = (touch.clientX - coverLastX) / dt;
		coverVelY = (touch.clientY - coverLastY) / dt;
		coverLastX = touch.clientX;
		coverLastY = touch.clientY;
		coverLastTime = now;

		const dx = touch.clientX - coverTouchX;
		const dy = touch.clientY - coverTouchY;
		if (coverAxis === 'none') {
			if (Math.abs(dx) < 8 && Math.abs(dy) < 8) return;
			if (dy > 10 && dy > Math.abs(dx) * 1.25 && !ui.carMode) {
				coverAxis = 'y';
				npDragging = true;
			} else if (Math.abs(dx) > 10 && Math.abs(dx) > Math.abs(dy) * 1.15) {
				coverAxis = 'x';
			} else {
				return;
			}
		}
		if (coverAxis === 'y') {
			if (e.cancelable) e.preventDefault();
			npDragY = Math.max(0, dy);
		} else if (coverAxis === 'x') {
			if (e.cancelable) e.preventDefault();
			coverDragX = Math.max(-110, Math.min(110, dx * 0.65));
		}
	}
	function onCoverTouchEnd(e: TouchEvent) {
		if (isAndroid && (e.touches.length !== 0 || e.changedTouches.length !== 1 || e.changedTouches[0].identifier !== coverTouchId)) {
			cancelCoverTouch();
			return;
		}
		if (coverTouchX === null || coverTouchY === null || e.changedTouches.length !== 1) return;
		const dx = e.changedTouches[0].clientX - coverTouchX;
		const dy = e.changedTouches[0].clientY - coverTouchY;
		const axis = coverAxis;
		coverTouchX = null;
		coverTouchY = null;
		coverTouchId = null;

		if (axis === 'y' || (dy > 80 && dy > Math.abs(dx) * 1.4)) {
			const shouldClose = dy > 84 || (dy > 34 && coverVelY >= 0.5);
			resetCoverDrag(false);
			if (shouldClose && !ui.carMode) {
				resetNpDrag(false);
				ui.expanded = false;
			} else {
				resetNpDrag(true);
			}
			return;
		}
		resetNpDrag(true);
		const shouldSkip = (Math.abs(dx) > 52 && Math.abs(dx) > Math.abs(dy) * 1.25) || (axis === 'x' && Math.abs(dx) > 24 && Math.abs(coverVelX) >= 0.5);
		resetCoverDrag(true);
		if (shouldSkip) {
			if (dx < 0) player.next();
			else player.prev();
		}
	}

	/** Quality dropdown menus & video stage state */
	let dockedQualityOpen = $state(false);
	let fullscreenQualityOpen = $state(false);
	let mobileClipBadgesVisible = $state(true);

	$effect(() => {
		if (!isMobileDevice || !dockedQualityOpen) return;
		return registerMobileOverlay(() => { dockedQualityOpen = false; });
	});

	$effect(() => {
		if (!docked) {
			dockedQualityOpen = false;
			mobileClipBadgesVisible = true;
		}
	});

	const modalOrMenuOpen = $derived(
		!!menu.items || ui.settingsOpen || ui.newPlaylistOpen || ui.coverDialog.open || ui.deleteDialog.open ||
		ui.discordOpen || ui.soundOpen || ui.togetherOpen || ui.cssOpen || ui.desktopDevicesOpen ||
		ui.desktopTimerOpen || ui.desktopLogsOpen || ui.hasOpenMobileSheet || Boolean(duplicatePrompt.pending) ||
		updater.dialogOpen || auth.gate !== null || dockedQualityOpen || fullscreenQualityOpen
	);

	let dockedStage = $state<HTMLElement>();
	let fullscreenStage = $state<HTMLElement>();
	const docked = $derived(player.videoShown && !player.videoFloating);

	let autoFullscreenByRotation = $state(false);
	let prevMobileLandscape = false;
	let prevClipActive = false;

	$effect(() => {
		const clipActive = Boolean(ui.expanded && (player.videoShown || player.video) && !player.videoFloating);
		notifyAndroidClipMode(clipActive);
		return () => notifyAndroidClipMode(false);
	});

	$effect(() => { notifyAndroidVideoFullscreen(Boolean(player.videoFullscreen && !player.videoFloating)); });

	$effect(() => {
		if (!isMobileDevice) { prevMobileLandscape = false; prevClipActive = false; return; }
		const clipActive = Boolean(ui.expanded && (player.videoShown || player.video) && !player.videoFloating);
		const res = resolveRotationFullscreen({
			clipActive, isMobileLandscape, prevMobileLandscape, prevClipActive,
			videoFullscreen: player.videoFullscreen, autoFullscreenByRotation
		});
		prevMobileLandscape = isMobileLandscape;
		prevClipActive = clipActive;
		autoFullscreenByRotation = res.nextAuto;
		if (res.command === 'enter') void player.fullscreenVideo(true);
		else if (res.command === 'exit') void player.fullscreenVideo(false);
	});

	let dockedHovered = $state(false);
	let dockedTimer: ReturnType<typeof setTimeout> | undefined;

	function resetDockedActive() {
		dockedHovered = true;
		clearTimeout(dockedTimer);
		dockedTimer = setTimeout(() => {
			if (player.playing && !dockedQualityOpen) dockedHovered = false;
		}, 2800);
	}

	let idle = $state(false);
	let idleTimer: ReturnType<typeof setTimeout> | undefined;

	function resetIdle() {
		if (!player.videoFullscreen) return;
		idle = false;
		clearTimeout(idleTimer);
		if (player.playing) {
			idleTimer = setTimeout(() => {
				if (player.videoFullscreen && player.playing && !fullscreenQualityOpen) idle = true;
			}, 3000);
		}
	}

	$effect(() => {
		if (player.videoFullscreen) resetIdle();
		else { idle = false; clearTimeout(idleTimer); }
	});

	const activeStage = $derived(player.videoFullscreen ? fullscreenStage : dockedStage);

	$effect(() => {
		const active = player.videoShown && !player.videoFloating;
		syncWebVideo(player.videoUrl, active, player.playing && !player.loading && !player.buffering, player.elapsed);
	});

	$effect(() => {
		const target = player.videoShown && !player.videoFloating ? (activeStage ?? null) : null;
		mountWebVideo(target);
		return () => mountWebVideo(null);
	});

	let stageClickTimer: ReturnType<typeof setTimeout> | undefined;
	let lastStagePointerType = 'mouse';

	function handleStagePointerDown(e: PointerEvent) { lastStagePointerType = e.pointerType; }

	function handleStageClick(onReset: () => void, isDockedStage = false) {
		clearTimeout(stageClickTimer);
		stageClickTimer = setTimeout(() => {
			if (lastStagePointerType === 'touch') {
				if (isDockedStage) {
					if (dockedHovered) { clearTimeout(dockedTimer); dockedHovered = false; }
					else resetDockedActive();
				} else if (idle) {
					resetIdle();
				} else {
					clearTimeout(idleTimer); idle = true;
				}
				return;
			}
			player.toggle();
			onReset();
		}, 200);
	}

	function handleStageDblClick(nextFullscreen: boolean, onReset: () => void) {
		clearTimeout(stageClickTimer);
		void player.fullscreenVideo(nextFullscreen);
		onReset();
	}

	onDestroy(() => {
		clearTimeout(idleTimer);
		clearTimeout(dockedTimer);
		clearTimeout(stageClickTimer);
		mountWebVideo(null);
	});

	function handleDesktopKey(e: KeyboardEvent) {
		const action = resolveDesktopNowPlayingKey(e, {
			modalOrMenuOpen, videoFullscreen: player.videoFullscreen, videoFloating: player.videoFloating,
			videoShown: player.videoShown, expanded: ui.expanded, focusMode: ui.focusMode, carMode: ui.carMode, hasCurrent: Boolean(cur)
		});
		if (!action) return;
		if (action === 'exit-fullscreen') { autoFullscreenByRotation = false; void player.fullscreenVideo(false); }
		else if (action === 'exit-focus') ui.toggleFocusMode();
		else if (action === 'collapse') ui.expanded = false;
		else if (action === 'toggle') { player.toggle(); resetIdle(); }
		else if (action === 'toggle-fullscreen') { autoFullscreenByRotation = false; void player.fullscreenVideo(!player.videoFullscreen); resetIdle(); }
		e.preventDefault();
	}

	function handleKey(e: KeyboardEvent) {
		if (!isMobileDevice) return handleDesktopKey(e);
		if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
		const target = e.target as HTMLElement | null;
		if (Boolean(target?.closest?.('input, textarea, select, [contenteditable="true"]')) || modalOrMenuOpen) return;
		if (e.key === 'Escape') {
			if (player.videoFullscreen) { autoFullscreenByRotation = false; void player.fullscreenVideo(false); e.preventDefault(); }
			else if (ui.expanded && !isMobileLandscape && mobileView !== 'player') { selectMobileView('player'); e.preventDefault(); }
			else if (ui.expanded && !ui.carMode) { ui.setExpanded(false); e.preventDefault(); }
		} else if (e.key === ' ' && player.videoFullscreen && !player.videoFloating) {
			player.toggle(); resetIdle(); e.preventDefault();
		} else if ((e.key === 'f' || e.key === 'F') && (player.videoFullscreen || (ui.expanded && player.videoShown && !player.videoFloating))) {
			autoFullscreenByRotation = false; void player.fullscreenVideo(!player.videoFullscreen); resetIdle(); e.preventDefault();
		}
	}
</script>

<svelte:window
	bind:innerWidth={viewportWidth}
	bind:innerHeight={viewportHeight}
	onkeydown={handleKey}
	onmousemove={resetIdle}
	onpointermove={resetIdle}
/>

{#if player.videoFullscreen && !player.videoFloating && cur}
	<NowPlayingFullscreenVideo
		{cur}
		{isMobileDevice}
		{idle}
		bind:fullscreenStage
		bind:fullscreenQualityOpen
		onresetidle={resetIdle}
		onstagepointerdown={handleStagePointerDown}
		onstageclick={() => handleStageClick(resetIdle, false)}
		onstagedblclick={() => handleStageDblClick(false, resetIdle)}
		onexitautofullscreen={() => (autoFullscreenByRotation = false)}
	/>
{/if}

{#if ui.expanded && cur}
	<div
		use:desktopFocus={{ mobile: isMobileDevice, closeFirst: true }}
		class={[
			'overflow-hidden bg-surface-container',
			isMobileDevice
				? 'fixed inset-0 z-[70] rounded-none'
				: 'fixed inset-0 z-[55] rounded-none bg-surface'
		]}
		transition:playerReveal={{ mobile: isMobileDevice, surface: 'expanded' }}
		style:transform={isMobileDevice && (npDragging || npSnapping || npDragY > 0)
			? `translate3d(0, ${npDragY.toFixed(1)}px, 0) scale(${(1 - Math.min(0.05, npDragY / 6400)).toFixed(4)})`
			: undefined}
		style:border-radius={isMobileDevice && npDragY > 4 ? `${Math.min(32, Math.round(npDragY / 4))}px` : undefined}
		style:transition={isMobileDevice && npSnapping
			? 'transform 260ms cubic-bezier(0.22, 1, 0.36, 1), border-radius 240ms ease'
			: undefined}
		ontouchstart={handleTouchStart}
		ontouchmove={handleTouchMove}
		ontouchend={handleTouchEnd}
		ontouchcancel={cancelTouch}
		role="dialog"
		tabindex="-1"
		aria-label={t('player.nowPlaying')}
		id="expanded-player"
	>
		<NowPlayingBackdrop
			{cur}
			{heroCoverUrl}
			{isMobileDevice}
			{isMobileLandscape}
			{mobileView}
			{docked}
			bind:heroFailed
		/>

		{#if isMobileLandscape}
			<NowPlayingMobileLandscape
				{cur}
				{curCover}
				{docked}
				{liked}
				{curDownloaded}
				{curDownloading}
				{curDownload}
				{curDownloadButtonLabel}
				{curInPlaylist}
				{waiting}
				{mobileView}
				{mobilePillCapsule}
				bind:dockedStage
				onselectmobileview={selectMobileView}
				{toggleFocus}
				oncovertouchstart={onCoverTouchStart}
				oncovertouchend={onCoverTouchEnd}
				oncovertouchcancel={cancelCoverTouch}
			/>
		{:else if isMobileDevice}
			<NowPlayingMobilePortrait
				{cur}
				{curCover}
				{docked}
				{liked}
				{heartPop}
				{curDownloaded}
				{curDownloading}
				{curDownload}
				{curDownloadButtonLabel}
				{curInPlaylist}
				{waiting}
				{playingOnParts}
				{mobileView}
				{mobilePillCapsule}
				{coverDragX}
				{coverSnapping}
				bind:dockedStage
				bind:dockedQualityOpen
				bind:mobileClipBadgesVisible
				onselectmobileview={selectMobileView}
				{toggleFocus}
				ontriggerlike={triggerLikeCurrent}
				onshare={shareCurrentTrack}
				oncovertouchstart={onCoverTouchStart}
				oncovertouchmove={onCoverTouchMove}
				oncovertouchend={onCoverTouchEnd}
				oncovertouchcancel={cancelCoverTouch}
			/>
		{:else if ui.focusMode}
			<NowPlayingDesktopFocus
				{cur}
				{curCover}
				{liked}
				{curInPlaylist}
				{waiting}
				{playingOnParts}
				ontriggerlike={triggerLikeCurrent}
				onselectdesktoptab={selectDesktopTab}
			/>
		{:else}
			<NowPlayingDesktopSplit
				{cur}
				{curCover}
				{docked}
				{liked}
				{curDownloaded}
				{curDownloading}
				{curInPlaylist}
				{waiting}
				{playingOnParts}
				{tab}
				{dockedHovered}
				bind:dockedStage
				bind:dockedQualityOpen
				onselectdesktoptab={selectDesktopTab}
				ontriggerlike={triggerLikeCurrent}
				onresetdockedactive={resetDockedActive}
				ondockedmouseleave={() => {
					clearTimeout(dockedTimer);
					if (player.playing && !dockedQualityOpen) dockedHovered = false;
				}}
				onstagepointerdown={handleStagePointerDown}
				onstageclick={() => handleStageClick(resetDockedActive, true)}
				onstagedblclick={() => handleStageDblClick(true, resetDockedActive)}
			/>
		{/if}
	</div>
{/if}
