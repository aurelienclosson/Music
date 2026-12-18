<script lang="ts">
	import '../app.css';
	import { onMount, tick, untrack } from 'svelte';
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import { afterNavigate, beforeNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import ContextMenu from '#lib/components/shared/ui/ContextMenu.svelte';
	import MiniPlayer from '#lib/components/desktop/player/MiniPlayer.svelte';
	import VideoWindow from '#lib/components/desktop/player/VideoWindow.svelte';
	import NowPlaying from '#lib/components/shared/player/NowPlaying.svelte';
	import DiscordDialog from '#lib/components/desktop/dialogs/DiscordDialog.svelte';
	import DuplicateDialog from '#lib/components/shared/dialogs/DuplicateDialog.svelte';
	import CssDialog from '#lib/components/desktop/dialogs/CssDialog.svelte';
	import DesktopDevicesPopover from '#lib/components/desktop/dialogs/DesktopDevicesPopover.svelte';
	import DesktopLogsDialog from '#lib/components/desktop/dialogs/DesktopLogsDialog.svelte';
	import DesktopSleepTimerPopover from '#lib/components/desktop/dialogs/DesktopSleepTimerPopover.svelte';
	import SoundDialog from '#lib/components/shared/dialogs/SoundDialog.svelte';
	import NewPlaylistDialog from '#lib/components/shared/dialogs/NewPlaylistDialog.svelte';
	import PlaylistCoverDialog from '#lib/components/shared/dialogs/PlaylistCoverDialog.svelte';
	import PlaylistDeleteDialog from '#lib/components/shared/dialogs/PlaylistDeleteDialog.svelte';
	import PlayGate from '#lib/components/shared/player/PlayGate.svelte';
	import LoginPage from '#lib/components/shared/auth/LoginPage.svelte';
	import Logo from '#lib/components/shared/ui/Logo.svelte';
	import LibraryResizer from '#lib/components/desktop/layout/LibraryResizer.svelte';
	import MobileNav from '#lib/components/mobile/layout/MobileNav.svelte';
	import MobileTopBar from '#lib/components/mobile/layout/MobileTopBar.svelte';
	import MobilePlayerBar from '#lib/components/mobile/player/MobilePlayerBar.svelte';
	import MobileSelectionBar from '#lib/components/mobile/ui/MobileSelectionBar.svelte';
	import PlayerBar from '#lib/components/desktop/player/PlayerBar.svelte';
	import Rail from '#lib/components/desktop/layout/Rail.svelte';
	import RightColumn from '#lib/components/desktop/layout/RightColumn.svelte';
	import SettingsDialog from '#lib/components/shared/dialogs/SettingsDialog.svelte';
	import UpdateDialog from '#lib/components/desktop/dialogs/UpdateDialog.svelte';
	import UpdateScreen from '#lib/components/desktop/dialogs/UpdateScreen.svelte';
	import MobileUpdateDialog from '#lib/components/mobile/dialogs/MobileUpdateDialog.svelte';
	import MobileUiUpdateDialog from '#lib/components/mobile/dialogs/MobileUiUpdateDialog.svelte';
	import MobileSettingsView from '#lib/components/mobile/dialogs/MobileSettingsView.svelte';
	import MobileSoundSheet from '#lib/components/mobile/dialogs/MobileSoundSheet.svelte';
	import MobileTogetherSheet from '#lib/components/mobile/dialogs/MobileTogetherSheet.svelte';
	import MobileTrackActionsSheet from '#lib/components/mobile/dialogs/MobileTrackActionsSheet.svelte';
	import MobileCollectionActionsSheet from '#lib/components/mobile/dialogs/MobileCollectionActionsSheet.svelte';
	import MobileAddSongsSheet from '#lib/components/mobile/dialogs/MobileAddSongsSheet.svelte';
	import MobileAddToPlaylistSheet from '#lib/components/mobile/dialogs/MobileAddToPlaylistSheet.svelte';
	import MobileCreatePlaylistSheet from '#lib/components/mobile/dialogs/MobileCreatePlaylistSheet.svelte';
	import MobileSleepTimerSheet from '#lib/components/mobile/dialogs/MobileSleepTimerSheet.svelte';
	import MobileDevicesSheet from '#lib/components/mobile/dialogs/MobileDevicesSheet.svelte';
	import MobileLinkedDevicesSheet from '#lib/components/mobile/dialogs/MobileLinkedDevicesSheet.svelte';
	import MobileQrScannerSheet from '#lib/components/mobile/dialogs/MobileQrScannerSheet.svelte';
	import MobileAccountSheet from '#lib/components/mobile/dialogs/MobileAccountSheet.svelte';
	import MobileLogsSheet from '#lib/components/mobile/dialogs/MobileLogsSheet.svelte';
	import TopBar from '#lib/components/desktop/layout/TopBar.svelte';
	import WindowControls from '#lib/components/desktop/layout/WindowControls.svelte';
	import WindowNav from '#lib/components/desktop/layout/WindowNav.svelte';
	import { updater } from '#lib/desktop/updater.svelte.ts';
	import { mobileUpdater } from '#lib/mobile/updater.svelte.ts';
	import { mobileUiUpdater } from '#lib/mobile/uiUpdater.svelte.ts';
	import { closeTopMobileOverlay } from '#lib/mobile/back.ts';
	import { initMobileTactileFeedback } from '#lib/mobile/press.ts';
	import { mobileSelection } from '#lib/mobile/selection.svelte.ts';
	import { api } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { duplicatePrompt } from '#lib/shared/duplicate.svelte.ts';
	import { startDiagnostics } from '#lib/shared/diagnostics.ts';
	import { i18n, t } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { discord, startPresenceSync } from '#lib/desktop/presence.svelte.ts';
	import { recentSearches, setupSearchShortcutListener } from '#lib/shared/search.svelte.ts';
	import { hasTauri, inMini, inPreview, inVideo, isAndroid, settings } from '#lib/shared/settings.ts';
	import { audio } from '#lib/shared/audio.svelte.ts';
	import { applyCss, customCss } from '#lib/desktop/customCss.svelte.ts';
	import { channel } from '#lib/desktop/channel.svelte.ts';
	import { followPreview, servePreview } from '#lib/desktop/preview.ts';
	import { theme } from '#lib/shared/theme.svelte.ts';
	import { startMediaSync } from '#lib/shared/media.svelte.ts';
	import { drainAndroidEventListeners } from '#lib/shared/events.ts';
	import { together } from '#lib/shared/together.svelte.ts';
	import { startMiniSync } from '#lib/desktop/mini.svelte.ts';
	import { lastfm, startLastFmSync } from '#lib/shared/lastfm.svelte.ts';
	import { startTraySync } from '#lib/desktop/tray.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import { appWindow } from '#lib/desktop/window.ts';

	let { children } = $props();

	let scroller = $state<HTMLElement>();

	let isScrolling = $state(false);
	let scrollTimeout: ReturnType<typeof setTimeout> | undefined;
	function handleScroll() {
		if (!isScrolling) isScrolling = true;
		clearTimeout(scrollTimeout);
		scrollTimeout = setTimeout(() => {
			isScrolling = false;
		}, 120);
	}

	const glow = $derived(player.current?.hue ?? 350);
	const immersiveMobileRoute = $derived(
		ui.mobile &&
			(page.url.pathname.startsWith('/playlist/') ||
				page.url.pathname.startsWith('/artist/') ||
				page.url.pathname.startsWith('/album/'))
	);

	const desktopMq =
		typeof window !== 'undefined' && typeof window.matchMedia === 'function'
			? window.matchMedia('(min-width: 768px) and (min-height: 500px)')
			: null;

	function syncMobileViewport() {
		if (typeof window === 'undefined') return;
		if (desktopMq) {
			ui.setMobile(!desktopMq.matches);
		} else {
			ui.setMobile(window.innerWidth < 768 || window.innerHeight < 500);
		}
	}

	// Nothing is drawn until the settings are read, so the window never shows the wrong language
	// or theme for a moment.
	let ready = $state(false);
	let documentStopped = $state(false);
	beforeNavigate((navigation) => {
		// Preserve the native document challenge until this rendered generation
		// is acknowledged. Full document navigations (including rollback) stay native.
		if (isAndroid && (documentStopped || mobileUiUpdater.bootNavigationLocked) && !navigation.willUnload) navigation.cancel();
	});

	onMount(() => {
		let disposed = false;
		let teardown: Promise<void> | undefined;
		let stopUiUpdater = () => {};
		const stoppedAndroidBack = (): 'handled' => 'handled';
		if (isAndroid) document.documentElement.dataset.mobilePlatform = 'android';
		syncMobileViewport();
		desktopMq?.addEventListener?.('change', syncMobileViewport);
		const stopSyncs: (() => void | Promise<void>)[] = [
			() => desktopMq?.removeEventListener?.('change', syncMobileViewport)
		];
		window.addEventListener('contextmenu', handleContextMenu, { capture: true });
		window.addEventListener('focus', handleFocus);
		window.addEventListener('keydown', handleKeydown);
		window.addEventListener('selectstart', handleSelectStart);
		startDiagnostics();
		void channel.init();

		const handleAndroidBack = (): 'handled' | 'minimize' => {
			if (mobileUiUpdater.supported && mobileUiUpdater.activating) return 'handled';
			if (menu.items !== null) {
				menu.close();
				return 'handled';
			}
			if (typeof ui.closeTopMobileSheet === 'function' && ui.closeTopMobileSheet()) return 'handled';
			if (typeof mobileSelection !== 'undefined' && mobileSelection.active) {
				mobileSelection.exit();
				return 'handled';
			}
			if (closeTopMobileOverlay()) return 'handled';
			if (auth.gate !== null) {
				auth.gate = null;
				return 'handled';
			}
			if (duplicatePrompt.pending) {
				duplicatePrompt.answer(false);
				return 'handled';
			}
			if (player.videoFullscreen) {
				void player.fullscreenVideo(false);
				return 'handled';
			}
			if (ui.cssOpen) {
				ui.closeSubDialog('css');
				return 'handled';
			}
			if (ui.soundOpen) {
				ui.closeSubDialog('sound');
				return 'handled';
			}
			if (ui.discordOpen) {
				ui.closeSubDialog('discord');
				return 'handled';
			}
			if (ui.newPlaylistOpen) {
				ui.newPlaylistOpen = false;
				return 'handled';
			}
			if (ui.coverDialog.open) {
				ui.coverDialog.open = false;
				return 'handled';
			}
			if (ui.deleteDialog.open) {
				ui.deleteDialog.open = false;
				return 'handled';
			}
			if (mobileUpdater.overlayOpen) {
				mobileUpdater.cancelInstallOverlay();
				return 'handled';
			}
			if (mobileUpdater.dialogOpen) {
				mobileUpdater.dialogOpen = false;
				return 'handled';
			}
			if (ui.settingsOpen) {
				ui.settingsOpen = false;
				return 'handled';
			}
			if (ui.togetherOpen) {
				ui.togetherOpen = false;
				return 'handled';
			}
			if (ui.carMode) {
				ui.setExpanded(true);
				return 'handled';
			}
			if (ui.expanded) {
				ui.expanded = false;
				return 'handled';
			}
			if (ui.libraryOpen || ui.panel) {
				ui.libraryOpen = false;
				ui.panel = null;
				return 'handled';
			}
			if (window.location.pathname !== '/') {
				history.back();
				return 'handled';
			}
			return 'minimize';
		};
		window.__SEAOW_ON_ANDROID_BACK__ = handleAndroidBack;

		function handleLinkHover(e: Event) {
			const target = (e.target as HTMLElement | null)?.closest?.('a');
			if (!target) return;
			const href = target.getAttribute('href');
			if (href && !href.startsWith('http') && !href.startsWith('#') && !href.startsWith('mailto:')) {
				api.prefetchRoute(href);
			}
		}
		stopSyncs.push(initMobileTactileFeedback());
		window.addEventListener('pointerenter', handleLinkHover, { capture: true, passive: true });
		window.addEventListener('pointerdown', handleLinkHover, { capture: true, passive: true });
		window.addEventListener('focusin', handleLinkHover, { capture: true, passive: true });
		function stopDocument(blockBack = false): Promise<void> {
			if (teardown) return teardown;
			teardown = (async () => {
				disposed = true;
				documentStopped = true;
				clearTimeout(scrollTimeout);
				window.removeEventListener('contextmenu', handleContextMenu, { capture: true });
				window.removeEventListener('focus', handleFocus);
				window.removeEventListener('keydown', handleKeydown);
				window.removeEventListener('selectstart', handleSelectStart);
				window.removeEventListener('pointerenter', handleLinkHover, { capture: true });
				window.removeEventListener('pointerdown', handleLinkHover, { capture: true });
				window.removeEventListener('focusin', handleLinkHover, { capture: true });
				if (window.__SEAOW_ON_ANDROID_BACK__ === handleAndroidBack) {
					if (blockBack) window.__SEAOW_ON_ANDROID_BACK__ = stoppedAndroidBack;
					else delete window.__SEAOW_ON_ANDROID_BACK__;
				}
				// Unmount descendants and their listeners explicitly. A native document
				// navigation is not a reliable Svelte layout destruction boundary.
				const results = await Promise.allSettled([tick()]);
				results.push(...await Promise.allSettled(stopSyncs.splice(0).map(async stop => { await stop(); })));
				if (isAndroid) {
					results.push(...await Promise.allSettled([Promise.resolve().then(() => together.leave())]));
					results.push(...await Promise.allSettled([drainAndroidEventListeners()]));
				}
				if (results.some(result => result.status === 'rejected')) throw new Error('ui_document_cleanup');
			})();
			return teardown;
		}
		function prepareDocumentReload(): Promise<void> {
			mobileUpdater.suspendForDocumentReload();
			return stopDocument(true);
		}
		const stopPreparation = isAndroid ? mobileUiUpdater.setBeforeActivate(prepareDocumentReload) : () => {};

		void (async () => {
			const saved = await settings.load();
			if (disposed) return;
			theme.init(saved);
			customCss.init(saved);
			// The mini player and floating video window only need the look and the language: the player stays in the main window.
			if (inMini || inVideo) {
				i18n.init(saved);
				ready = true;
				return;
			}
			ui.init(saved);
			audio.init(saved);
			library.init(saved);
			stopSyncs.push(offline.init());
			i18n.init(saved);
			recentSearches.init(saved);
			discord.init(saved);
			lastfm.init(saved);
			ready = true;
			// The main window feeds the CSS preview window; the preview window follows it.
			if (inPreview) {
				void followPreview(({ css, dark, displayName, displayDensity }) => {
					applyCss(css);
					document.documentElement.classList.toggle('dark', dark);
					if (displayName !== undefined) ui.displayName = displayName;
					if (displayDensity !== undefined) ui.displayDensity = displayDensity === 'compact' ? 'compact' : 'comfortable';
				}).then((stop) => {
					if (disposed) stop();
					else stopSyncs.push(stop);
				});
			} else {
				void servePreview().then((stop) => {
					if (disposed) stop();
					else stopSyncs.push(stop);
				});
			}
			void auth.init();
			connect.init();
			updater.init();
			mobileUpdater.init();
			stopSyncs.push(startPresenceSync(), startLastFmSync(), startTraySync(), startMediaSync(), startMiniSync());
			if (isAndroid) {
				stopUiUpdater = mobileUiUpdater.init();
				await tick();
				if (disposed || !ready) return;
				const frame = requestAnimationFrame(() => { if (!disposed) void mobileUiUpdater.confirmBootAfterRender(); });
				stopSyncs.push(() => cancelAnimationFrame(frame));
			}
		})();

		return () => {
			stopPreparation(); stopUiUpdater();
			if (window.__SEAOW_ON_ANDROID_BACK__ === stoppedAndroidBack) delete window.__SEAOW_ON_ANDROID_BACK__;
			void stopDocument().catch(() => undefined);
		};
	});

	// Once an account that may play is known, the stream lookup is prepared in the background.
	$effect(() => {
		if (documentStopped) return;
		if (auth.allowed) player.warm();
	});

	// The window (and so the taskbar) is called Seaow Music (or PTB / Canary), followed by the song being played.
	$effect(() => {
		if (documentStopped) return;
		if (inPreview || inMini || inVideo) return; // auxiliary windows keep their own title
		const current = player.current;
		const title = current ? `${channel.name} - ${current.title}` : channel.name;
		appWindow.setTitle(title);
		document.title = title;
	});

	// Leaving the expanded view cuts the video clip unless it is floating in its own window.
	let wasExpanded = false;
	$effect(() => {
		if (documentStopped) return;
		if (ui.carMode && !player.current) {
			ui.setCarMode(false);
		}
		if (ui.focusMode && (!ui.expanded || !player.current)) {
			ui.setFocusMode(false);
		}
	});
	$effect(() => {
		if (documentStopped) return;
		const exp = ui.expanded;
		if (wasExpanded && !exp) {
			if (player.videoFullscreen && !player.videoFloating) {
				void player.fullscreenVideo(false);
			}
			if ((player.video || player.videoShown) && !player.videoFloating) {
				player.setVideo(false);
			}
		}
		wasExpanded = exp;
	});

	// Publish live local playback state to paired Seaow Connect peers whenever local track, queue, play state, seek, shuffle, or repeat changes.
	// Untrack publishPlaybackState itself so per-tick elapsed reads never spam the WebSocket (15s drift timer handles long plays).
	$effect(() => {
		if (documentStopped || !connect.connected || player.isRemote) return;
		void player.localCurrent?.id;
		const isPlaying = player.localIsPlaying;
		void player.epoch;
		void player.queue.length;
		void player.index;
		void player.shuffleMode;
		void player.repeat;
		void player.priorityCount;
		void player.loading;
		void connect.localOutputLabel;
		untrack(() => {
			connect.publishPlaybackState({ claimActive: isPlaying });
		});
	});

	// Each page starts at the top, and leaving the expanded player when navigating.
	afterNavigate(() => {
		if (documentStopped) return;
		menu.close();
		mobileSelection.exit();
		scroller?.scrollTo({ top: 0 });
		if (!ui.carMode) ui.setExpanded(false);
		if (ui.mobile || (typeof window !== 'undefined' && window.innerWidth < 768)) {
			ui.libraryOpen = false;
			ui.panel = null;
		}
	});

	$effect(() => {
		if (documentStopped) return;
		return setupSearchShortcutListener();
	});

	let lastFocusTime = Date.now();
	function handleFocus() {
		if (documentStopped) return;
		const now = Date.now();
		// Throttle library refresh on window focus to at most once every 60 seconds
		if (now - lastFocusTime > 60000 && !ui.coverDialog.open) {
			lastFocusTime = now;
			void library.load();
		}
	}

	function handleKeydown(e: KeyboardEvent) {
		// Prevent destructive WebView context reset on F5 / Ctrl+R in the desktop app
		if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && (e.key === 'r' || e.key === 'R'))) {
			e.preventDefault();
			if (!inMini && !inVideo && !inPreview) {
				// Gracefully refresh library and user data without blowing away WebView / auth session
				void library.load();
			}
			return;
		}
		if (e.key === 'Escape' && !e.defaultPrevented && !menu.items) {
			if (ui.mobile && ui.closeTopMobileSheet()) {
				e.preventDefault();
			} else if (!ui.mobile && ui.closeTopDesktopOverlay()) {
				e.preventDefault();
			}
		}
	}

	function handleContextMenu(e: MouseEvent) {
		const target = e.target as HTMLElement | null;
		// Allow default browser context menu ONLY in text input/textarea elements where copy/paste is useful
		const isEditable = target?.matches?.('input, textarea, [contenteditable="true"]');
		if (!isEditable) {
			e.preventDefault();
		}
	}

	function handleSelectStart(e: Event) {
		const target = e.target as HTMLElement | null;
		// Only allow native text selection in text inputs and textareas
		const isEditable = target?.matches?.('input, textarea, [contenteditable="true"]');
		if (!isEditable) {
			e.preventDefault();
		}
	}
</script>

<svelte:window onresize={syncMobileViewport} />

{#if !documentStopped}

<!-- Desktop keeps the library on the left and the page/player in the centre. The decorative
     rail on the right yields space first in narrow windows; the library is a drawer only on mobile. -->
{#if inMini}
	{#if ready}<MiniPlayer />{/if}
{:else if inVideo}
	{#if ready}<VideoWindow />{/if}
{:else if ready}
	{#if !auth.ready && !inPreview}
		<div class="ambient relative flex h-screen w-screen items-center justify-center select-none" style="--glow-h: {glow}">
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="absolute inset-x-0 top-0 h-9 shrink-0" data-tauri-drag-region ondblclick={() => appWindow.toggleMaximize()}></div>
			<div class="flex flex-col items-center gap-3">
				{#if ui.mobile}
					<div class="size-8 animate-spin rounded-full border-[2.5px] border-[var(--mob-border-hairline)] border-t-[var(--mob-accent-crimson)]" aria-label={t('common.loading')}></div>
				{:else}
					<Logo class="size-14 animate-pulse drop-shadow-lg" />
				{/if}
			</div>
		</div>
	{:else if !ui.mobile && !auth.signedIn && !auth.switching && !inPreview}
		<LoginPage />
	{:else}
		<div class="ambient flex h-dvh flex-col" data-density={isAndroid ? undefined : ui.displayDensity} style="--glow-h: {glow}">
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class={[
					'shrink-0',
					ui.mobile
						? immersiveMobileRoute
							? 'h-0'
							: 'h-[env(safe-area-inset-top,0px)]'
						: 'h-[max(0.375rem,env(safe-area-inset-top,0px))] md:h-2'
				]}
				data-tauri-drag-region
				ondblclick={() => appWindow.toggleMaximize()}
			></div>
			{#if !isAndroid}
				<div class="seaow-desktop-block shrink-0 px-3 pb-2" style="z-index: 40" data-tauri-drag-region>
					<TopBar />
				</div>
			{/if}
			<div
				class={[
					'flex min-h-0 min-w-0 flex-1 overflow-hidden',
					ui.mobile ? 'gap-0 px-0 pb-0' : 'gap-2 md:gap-3.5 md:[--shell-gap:0.875rem] px-2.5 pb-1.5 md:px-3 md:pb-0'
				]}
				style="z-index: 2"
			>
				{#if !isAndroid}
					<div
						class={[
							'seaow-desktop-block relative shrink-0',
							!ui.libraryDragging && 'transition-[width] duration-160 ease-[cubic-bezier(0.2,0,0,1)] motion-reduce:transition-none'
						]}
						style:width="min({ui.libraryWidth}px, max(228px, calc(100vw - {ui.panel ? 860 : 620}px)))"
					>
						<LibraryResizer />
						<RightColumn />
					</div>
				{/if}

				<div
					class={['relative flex min-h-0 min-w-0 flex-1 flex-col', ui.mobile ? 'gap-0' : 'gap-2']}
					onpointermove={(e) => (ui.overPage = !(e.target as Element).closest('footer, [data-top-nav]'))}
					onpointerleave={() => (ui.overPage = false)}
					role="presentation"
				>
					{#if ui.mobile}
						<MobileTopBar />
					{/if}
					<div class="relative min-h-0 min-w-0 flex-1 overflow-hidden">
						<div
							bind:this={scroller}
							onscroll={handleScroll}
							class={[
								'gpu-scroll h-full w-full overflow-y-auto overflow-x-hidden overscroll-contain',
								!ui.mobile && '[-webkit-mask-image:linear-gradient(to_bottom,transparent,#000_12px,#000_calc(100%-12px),transparent)] [mask-image:linear-gradient(to_bottom,transparent,#000_12px,#000_calc(100%-12px),transparent)]',
								isScrolling && 'is-scrolling'
							]}
						>
							<main class={['min-w-0 w-full', ui.mobile ? 'p-0' : 'px-3 md:px-5 pt-2 pb-6']}>
								{#key auth.epoch}
									{@render children()}
								{/key}
							</main>
						</div>
						{#if !isAndroid && ui.libraryOpen}
							<!-- svelte-ignore a11y_click_events_have_key_events -->
							<!-- svelte-ignore a11y_no_static_element_interactions -->
							<div
								transition:fade={{ duration: 180 }}
								onclick={() => {
									ui.libraryOpen = false;
								}}
								class="seaow-mobile-block absolute inset-0 z-[41] rounded-3xl bg-black/45 backdrop-blur-[2px]"
							></div>
							<div
								transition:fly={{ x: -340, duration: 250, easing: cubicOut }}
								class="seaow-mobile-block absolute inset-y-0 left-0 z-[42] w-full sm:w-[340px] max-w-full will-change-transform transform-gpu"
							>
								<RightColumn compact />
							</div>
						{/if}
					</div>
					{#if ui.mobile && player.current}
						<div class="px-2.5 pt-1 pb-1">
							<MobilePlayerBar />
						</div>
					{/if}
				</div>

				{#if !isAndroid}
					<Rail />
				{/if}
			</div>
			{#if !isAndroid}
				<div class="seaow-desktop-block shrink-0 px-3 pt-2.5 pb-3" style="z-index: 30">
					<PlayerBar />
				</div>
			{/if}
			{#if ui.mobile}
				<MobileNav />
			{/if}
		</div>
	{/if}

	<NowPlaying />

	{#if inPreview && hasTauri}
		<p class="pointer-events-none fixed top-1.5 left-1/2 z-[90] -translate-x-1/2 rounded-full bg-primary px-3 py-1 text-label-md text-on-primary shadow-elevation-2">{t('settings.cssPreviewBadge')}</p>
	{/if}
	{#if !isAndroid && !ui.carMode && !ui.expanded && auth.signedIn && updater.status !== 'installing' && !player.videoFullscreen}
		<WindowNav />
	{/if}
	<UpdateScreen />
	{#if !isAndroid && !player.videoFullscreen}
		<WindowControls />
	{/if}
	{#if ui.mobile}
		<MobileSelectionBar />
		<MobileSettingsView />
		<MobileSoundSheet />
		<MobileTogetherSheet />
		<MobileTrackActionsSheet />
		<MobileCollectionActionsSheet />
		<MobileAddSongsSheet />
		<MobileAddToPlaylistSheet />
		<MobileCreatePlaylistSheet />
		<MobileSleepTimerSheet />
		<MobileDevicesSheet />
		<MobileLinkedDevicesSheet />
		<MobileQrScannerSheet />
		<MobileAccountSheet />
		<MobileLogsSheet />
	{:else}
		<SettingsDialog />
		<SoundDialog />
		<CssDialog />
		<DiscordDialog />
		<DesktopDevicesPopover />
		<DesktopSleepTimerPopover />
		<DesktopLogsDialog />
	{/if}
	<UpdateDialog />
	<MobileUpdateDialog />
	<NewPlaylistDialog />
	<PlaylistCoverDialog />
	<PlaylistDeleteDialog />
	<DuplicateDialog />
	<PlayGate />
	<ContextMenu />
{/if}
{/if}
{#if isAndroid && ready}<MobileUiUpdateDialog />{/if}
