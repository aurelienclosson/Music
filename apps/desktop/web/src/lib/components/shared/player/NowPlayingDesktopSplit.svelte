<!--
  Desktop Expanded Split Stage (Penpot 06_nowplaying_lyrics & 07_nowplaying_clip).
  Provides the resizable two-pane split layout: left stage (docked clip or artwork, metadata,
  PixelWave scrubber, output indicator, transport, volume) and right frosted glass Lyrics/Queue pane.
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import {
		ChevronDown,
		Ellipsis,
		Heart,
		ListMusic,
		MicVocal,
		Pause,
		PictureInPicture2,
		Play,
		Repeat,
		Repeat1,
		Shuffle,
		Sparkles,
		Trash2,
		Volume1,
		Volume2,
		VolumeX
	} from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import PixelWaveProgress from '#lib/components/mobile/ui/PixelWaveProgress.svelte';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import QueueList from '#lib/components/shared/tracks/QueueList.svelte';
	import Slider from '#lib/components/shared/ui/Slider.svelte';
	import LyricsView from './LyricsView.svelte';
	import VideoPlayerOverlay from './VideoPlayerOverlay.svelte';
	import {
		clampQueueWidth,
		DEFAULT_QUEUE_RATIO,
		loadInitialQueueRatio,
		MAX_QUEUE_PX,
		MIN_QUEUE_PX,
		MIN_STAGE_PX,
		saveQueueRatio
	} from './nowPlayingLayout.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { playlistMenu, trackMenu } from '#lib/shared/menus.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import { playerReveal } from '#lib/desktop/playerMotion.ts';
	import { sleepTimer } from '#lib/mobile/sleepTimer.svelte.ts';

	let {
		cur,
		curCover,
		docked,
		liked,
		curDownloaded,
		curDownloading,
		curInPlaylist,
		waiting,
		playingOnParts,
		tab,
		dockedHovered,
		dockedStage = $bindable(),
		dockedQualityOpen = $bindable(false),
		onselectdesktoptab,
		ontriggerlike,
		onresetdockedactive,
		ondockedmouseleave,
		onstagepointerdown,
		onstageclick,
		onstagedblclick
	}: {
		cur: Track;
		curCover: string | undefined;
		docked: boolean;
		liked: boolean;
		curDownloaded: boolean;
		curDownloading: boolean;
		curInPlaylist: boolean;
		waiting: boolean;
		playingOnParts: string[];
		tab: 'next' | 'lyrics';
		dockedHovered: boolean;
		dockedStage: HTMLElement | undefined;
		dockedQualityOpen: boolean;
		onselectdesktoptab: (v: 'next' | 'lyrics') => void;
		ontriggerlike: () => void;
		onresetdockedactive: () => void;
		ondockedmouseleave: () => void;
		onstagepointerdown: (e: PointerEvent) => void;
		onstageclick: () => void;
		onstagedblclick: () => void;
	} = $props();

	let desktopView = $state<'player' | 'next' | 'lyrics'>('player');
	let queueRatio = $state<number>(loadInitialQueueRatio());
	let queueDragging = $state(false);
	let splitContainer = $state<HTMLElement>();
	let splitWidth = $state(0);
	const desktopCompact = $derived(splitWidth > 0 && splitWidth < MIN_STAGE_PX + MIN_QUEUE_PX + 88);
	const queueWidth = $derived(clampQueueWidth(queueRatio * splitWidth, splitWidth));
	let resizeRaf = 0;

	$effect(() => {
		if (!splitContainer) return;
		const node = splitContainer;
		const measure = () => { splitWidth = node.getBoundingClientRect().width; };
		measure();
		const observer = new ResizeObserver(measure);
		observer.observe(node);
		return () => observer.disconnect();
	});

	onDestroy(() => {
		if (resizeRaf) cancelAnimationFrame(resizeRaf);
	});

	function startQueueResize(e: PointerEvent) {
		if (e.button !== 0 || !splitContainer) return;
		const target = e.currentTarget as HTMLElement;
		target.setPointerCapture(e.pointerId);
		queueDragging = true;
		document.body.style.cursor = 'col-resize';
		document.body.style.userSelect = 'none';

		let pendingClientX = e.clientX;
		const apply = () => {
			resizeRaf = 0;
			if (!splitContainer) return;
			const rect = splitContainer.getBoundingClientRect();
			const clampedPx = clampQueueWidth(rect.right - 32 - pendingClientX - 12, rect.width);
			queueRatio = Math.max(0.18, Math.min(0.58, clampedPx / Math.max(1, rect.width)));
		};

		const onMove = (ev: PointerEvent) => {
			pendingClientX = ev.clientX;
			if (!resizeRaf) resizeRaf = requestAnimationFrame(apply);
		};

		const onUp = () => {
			if (resizeRaf) { cancelAnimationFrame(resizeRaf); apply(); }
			queueDragging = false;
			document.body.style.cursor = '';
			document.body.style.userSelect = '';
			saveQueueRatio(queueRatio);
			target.removeEventListener('pointermove', onMove);
			target.removeEventListener('pointerup', onUp);
			target.removeEventListener('pointercancel', onUp);
		};

		target.addEventListener('pointermove', onMove);
		target.addEventListener('pointerup', onUp);
		target.addEventListener('pointercancel', onUp);
	}

	function toggleCompactQueue() {
		if (!splitContainer) { queueRatio = DEFAULT_QUEUE_RATIO; return; }
		const rect = splitContainer.getBoundingClientRect();
		const minRatio = Math.max(0.18, MIN_QUEUE_PX / Math.max(1, rect.width));
		queueRatio = Math.abs(queueRatio - minRatio) < 0.03 ? DEFAULT_QUEUE_RATIO : minRatio;
		saveQueueRatio(queueRatio);
	}

	function onQueueResizerKey(e: KeyboardEvent) {
		if (!splitContainer) return;
		const rect = splitContainer.getBoundingClientRect();
		const currentPx = clampQueueWidth(queueRatio * rect.width, rect.width);
		if (e.key === 'ArrowLeft') {
			e.preventDefault();
			queueRatio = clampQueueWidth(currentPx + 24, rect.width) / Math.max(1, rect.width);
		} else if (e.key === 'ArrowRight') {
			e.preventDefault();
			queueRatio = clampQueueWidth(currentPx - 24, rect.width) / Math.max(1, rect.width);
		}
	}

	function selectDesktopView(v: 'player' | 'next' | 'lyrics') {
		desktopView = v;
		if (v !== 'player') onselectdesktoptab(v);
	}

	function onCompactViewKey(e: KeyboardEvent) {
		if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(e.key)) return;
		e.preventDefault();
		const views = ['player', 'next', 'lyrics'] as const;
		const step = e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 1;
		const index = e.key === 'Home' ? 0 : e.key === 'End' ? views.length - 1 : (views.indexOf(desktopView) + step + views.length) % views.length;
		const next = views[index];
		selectDesktopView(next);
		(e.currentTarget as HTMLElement).parentElement?.querySelector<HTMLElement>(`[data-desktop-view="${next}"]`)?.focus();
	}

	function onDesktopTabKey(e: KeyboardEvent) {
		if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
		e.preventDefault();
		const next = e.key === 'Home' ? 'next' : e.key === 'End' ? 'lyrics' : tab === 'next' ? 'lyrics' : 'next';
		onselectdesktoptab(next);
		(e.currentTarget as HTMLElement).parentElement?.querySelector<HTMLElement>(`[data-desktop-tab="${next}"]`)?.focus();
	}

	const desktopVolLevel = $derived(player.muted ? 0 : player.volume);
	const DesktopVolIcon = $derived(desktopVolLevel === 0 ? VolumeX : desktopVolLevel < 50 ? Volume1 : Volume2);
	function toggleDesktopMute() {
		if (player.muted && player.volume === 0) player.volume = 50;
		player.muted = !player.muted;
	}
</script>

<!-- Desktop Expanded Split Stage (Penpot 06_nowplaying_lyrics / 07_nowplaying_clip) -->
<div
	bind:this={splitContainer}
	style="--np-queue-w: {queueWidth}px"
	class={[
		'relative z-10 flex h-full flex-col overflow-hidden px-6 pt-4 pb-6 md:grid md:gap-0 md:px-8 md:pt-5 md:pb-7 md:grid-rows-[auto_minmax(0,1fr)] select-none',
		desktopCompact ? 'md:grid-cols-[minmax(0,1fr)]' : 'md:grid-cols-[minmax(380px,1fr)_24px_var(--np-queue-w)]',
		!queueDragging && 'md:transition-[grid-template-columns] md:duration-250 md:ease-[cubic-bezier(0.22,1,0.36,1)]'
	]}
	data-tauri-drag-region
>
	<!-- Top Header Bar -->
	<div data-tauri-drag-region class="col-span-full grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-3 pb-4 pr-32">
		<div class="flex items-center gap-2">
			<button
				data-desktop-player-close
				type="button"
				aria-label={t('player.hidePlayer')}
				title={t('player.hidePlayer')}
				onclick={() => (ui.expanded = false)}
				class="grid size-9 shrink-0 place-items-center rounded-full border border-outline-variant/55 bg-surface-container-low/75 text-on-surface-variant backdrop-blur-xl transition-colors hover:bg-surface-container-high hover:text-on-surface cursor-pointer"
			>
				<ChevronDown size={20} />
			</button>
		</div>

		<div class="flex items-center justify-center">
			{#if desktopCompact}
				<div role="tablist" aria-label={t('player.nowPlaying')} class="inline-flex h-9 shrink-0 items-center gap-0.5 rounded-full border border-outline-variant/65 bg-surface-container-low/85 p-1 backdrop-blur-xl">
					{#each [{ id: 'player' as const, label: t('player.label') }, { id: 'next' as const, label: t('queue.next') }, { id: 'lyrics' as const, label: t('player.lyrics') }] as view (view.id)}
						<button
							type="button"
							role="tab"
							data-desktop-view={view.id}
							aria-selected={desktopView === view.id}
							aria-controls={view.id === 'player' ? 'expanded-player-stage' : `expanded-player-${view.id}`}
							tabindex={desktopView === view.id ? 0 : -1}
							onclick={() => selectDesktopView(view.id)}
							onkeydown={onCompactViewKey}
							class={[
								'inline-flex h-full items-center justify-center whitespace-nowrap rounded-full px-3 text-[12px] transition-colors cursor-pointer',
								desktopView === view.id ? 'bg-surface-container-highest font-semibold text-on-surface shadow-xs' : 'font-medium text-on-surface-variant hover:text-on-surface'
							]}
						>
							{view.label}
						</button>
					{/each}
				</div>
			{:else if player.hasClip}
				<div role="group" aria-label={t('player.video')} class="inline-flex h-9 items-center gap-0.5 rounded-full border border-outline-variant/65 bg-surface-container-low/85 p-1 backdrop-blur-xl">
					<button
						type="button"
						onclick={() => player.setVideo(false)}
						aria-pressed={!(player.videoShown || player.video)}
						class={[
							'inline-flex h-7 items-center justify-center rounded-full px-4 text-[12px] transition-colors cursor-pointer',
							!(player.videoShown || player.video) ? 'bg-surface-container-highest font-semibold text-on-surface shadow-xs' : 'font-medium text-on-surface-variant hover:text-on-surface'
						]}
					>
						{t('video.song')}
					</button>
					<button
						type="button"
						onclick={() => player.setVideo(true)}
						aria-pressed={Boolean(player.videoShown || player.video)}
						class={[
							'inline-flex h-7 items-center justify-center rounded-full px-4 text-[12px] transition-colors cursor-pointer',
							(player.videoShown || player.video) ? 'bg-surface-container-highest font-semibold text-on-surface shadow-xs' : 'font-medium text-on-surface-variant hover:text-on-surface'
						]}
					>
						{t('video.clip')}
					</button>
				</div>
			{:else}
				<span class="text-[12px] font-semibold tracking-[0.04em] uppercase text-on-surface-variant/85">
					{t('player.nowPlaying')}
				</span>
			{/if}
		</div>

		<div class="flex items-center justify-end gap-1.5">
			{#if inTauri}
				<button
					type="button"
					onclick={() => void offline.toggleTrack(cur)}
					aria-label={curDownloaded ? t('offline.remove') : t('offline.download')}
					title={curDownloaded ? t('offline.remove') : t('offline.download')}
					class={[
						'grid size-9 place-items-center rounded-full border transition-colors cursor-pointer',
						curDownloaded
							? 'border-[var(--seaow-color-success)]/35 bg-[var(--seaow-color-success-soft)] text-[var(--seaow-color-success)]'
							: 'border-outline-variant/55 bg-surface-container-low/75 text-on-surface-variant hover:bg-surface-container-high hover:text-on-surface'
					]}
				>
					{#if curDownloading}
						<span class="size-4 rounded-full border-2 border-[var(--seaow-color-success)]/35 border-t-[var(--seaow-color-success)] animate-spin"></span>
					{:else if curDownloaded}
						<MobileStatusIcon kind="download-done" size={17} />
					{:else}
						<MobileStatusIcon kind="download-idle" size={17} />
					{/if}
				</button>
			{/if}
			<button
				type="button"
				onclick={() => {
					ui.desktopDevicesOpen = false;
					ui.desktopTimerOpen = !ui.desktopTimerOpen;
				}}
				aria-label={t('desktop.rail.timer')}
				aria-pressed={ui.desktopTimerOpen || sleepTimer.active}
				title={t('desktop.rail.timer')}
				class={[
					'relative grid size-9 place-items-center rounded-full border transition-colors cursor-pointer',
					sleepTimer.active || ui.desktopTimerOpen
						? 'border-primary/35 bg-primary/14 text-primary'
						: 'border-outline-variant/55 bg-surface-container-low/75 text-on-surface-variant hover:bg-surface-container-high hover:text-on-surface'
				]}
			>
				<PhosphorIcon name="timer-bold" size={16} />
				{#if sleepTimer.active}
					<span aria-hidden="true" class="absolute top-1.5 right-1.5 size-1.5 rounded-full bg-primary"></span>
				{/if}
			</button>
			<button
				type="button"
				onclick={() => ui.toggleFocusMode()}
				aria-label={t('desktop.rail.focus')}
				title={t('desktop.rail.focus')}
				class="grid size-9 place-items-center rounded-full border border-outline-variant/55 bg-surface-container-low/75 text-on-surface-variant transition-colors hover:bg-surface-container-high hover:text-on-surface cursor-pointer"
			>
				<PhosphorIcon name="crosshair-fill" size={16} />
			</button>
			<button
				type="button"
				onclick={(e) => menu.openFrom(trackMenu(cur), e.currentTarget)}
				aria-label={t('common.moreOptions')}
				aria-haspopup="menu"
				title={t('common.moreOptions')}
				class="grid size-9 place-items-center rounded-full border border-outline-variant/55 bg-surface-container-low/75 text-on-surface-variant transition-colors hover:bg-surface-container-high hover:text-on-surface cursor-pointer"
			>
				<Ellipsis size={16} />
			</button>
		</div>
	</div>

	<!-- Left Column: Stage (Cover / Video + Metadata + PixelWave + Output + Transport + Volume) -->
	<div
		id="expanded-player-stage"
		role={desktopCompact ? 'tabpanel' : undefined}
		aria-label={desktopCompact ? t('player.label') : undefined}
		class={[
			'flex min-h-0 min-w-0 flex-1 flex-col items-center justify-center gap-4 px-2',
			desktopCompact && desktopView !== 'player' && 'md:hidden'
		]}
	>
		<div class="flex min-h-0 w-full shrink items-center justify-center">
			{#if docked}
				<!-- svelte-ignore a11y_click_events_have_key_events -->
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<div
					data-no-swipe
					class={[
						'group relative aspect-video w-full max-w-[min(640px,100%,calc((100vh-370px)*16/9))] overflow-hidden rounded-[22px] border border-white/12 bg-black shadow-2xl',
						!queueDragging && 'transition-[width,height] duration-200 ease-out'
					]}
					role="region"
					aria-label={t('player.video')}
					onmouseenter={onresetdockedactive}
					onmousemove={onresetdockedactive}
					onmouseleave={ondockedmouseleave}
				>
					<div
						bind:this={dockedStage}
						onpointerdown={onstagepointerdown}
						onclick={onstageclick}
						ondblclick={onstagedblclick}
						class="relative size-full cursor-pointer bg-black select-none"
					>
						{#if !inTauri}
							<div class="grid size-full place-items-center bg-linear-to-br from-black via-neutral-900 to-black text-body-md text-white/70">{t('player.video')}</div>
						{/if}
					</div>

					<VideoPlayerOverlay
						visible={dockedHovered}
						playing={player.playing}
						elapsed={player.elapsed}
						length={player.length}
						volume={player.volume}
						muted={player.muted}
						quality={player.videoQuality}
						floating={player.videoFloating}
						fullscreen={false}
						bind:qualityOpen={dockedQualityOpen}
						ontoggle={() => { player.toggle(); onresetdockedactive(); }}
						onprev={() => { player.prev(); onresetdockedactive(); }}
						onnext={() => { player.next(); onresetdockedactive(); }}
						onseek={(v) => { player.seek(v); onresetdockedactive(); }}
						onvolume={(v) => { player.volume = v; player.muted = v === 0; onresetdockedactive(); }}
						ontogglemute={() => { if (player.muted && player.volume === 0) player.volume = 50; player.muted = !player.muted; onresetdockedactive(); }}
						onquality={(q) => { player.setVideoQuality(q); onresetdockedactive(); }}
						onfloat={() => player.floatVideo(!player.videoFloating)}
						onfullscreen={() => player.fullscreenVideo(true)}
					/>
				</div>
			{:else}
				<Cover
					hue={cur.hue}
					src={curCover}
					px={640}
					class="aspect-square w-[min(340px,38vh,100%)] rounded-[22px] shadow-2xl ring-1 ring-on-surface/12"
				/>
			{/if}
		</div>

		<!-- Centered Title, Artist & Unified Quick Actions [ ♥ ] [ ≣✓ / ≣+ ] -->
		<div class="flex w-full max-w-[460px] shrink-0 flex-col items-center text-center">
			<h2 class="max-w-full truncate text-[24px] leading-tight font-extrabold tracking-[-0.025em] text-on-surface">{cur.title}</h2>
			<p class="mt-1 max-w-full truncate text-[14px] font-medium text-on-surface-variant">
				<ArtistLinks track={cur} onnavigate={() => { if (!ui.carMode) ui.expanded = false; }} />{#if cur.album}{' · '}{cur.album}{/if}
			</p>
			<div class="mt-2 flex items-center justify-center gap-2">
				<button
					type="button"
					onclick={ontriggerlike}
					aria-label={liked ? t('common.unlike') : t('common.like')}
					aria-pressed={liked}
					class={[
						'grid size-9 place-items-center rounded-full transition-colors cursor-pointer',
						liked ? 'text-primary hover:bg-primary/12' : 'text-on-surface-variant hover:bg-on-surface/8 hover:text-on-surface'
					]}
				>
					<Heart size={19} fill={liked ? 'currentColor' : 'none'} />
				</button>
				<button
					type="button"
					onclick={(e) => menu.openFrom(playlistMenu(cur), e.currentTarget)}
					aria-label={t('menu.addToPlaylist')}
					aria-pressed={curInPlaylist}
					class="grid size-9 place-items-center rounded-full text-on-surface-variant transition-colors hover:bg-on-surface/8 hover:text-on-surface cursor-pointer"
				>
					<MobileStatusIcon kind={curInPlaylist ? 'playlist-done' : 'list-plus'} size={19} />
				</button>
			</div>
		</div>

		{#if player.videoFloating}
			<div class="flex shrink-0 items-center gap-2.5 rounded-full border border-outline-variant/65 bg-surface-container-low/85 px-3.5 py-1.5 text-[12px] text-on-surface-variant">
				<span>{t('video.floating')}</span>
				<button
					type="button"
					class="inline-flex items-center gap-1.5 rounded-full bg-surface-container-highest px-2.5 py-1 text-[11.5px] font-semibold text-on-surface hover:bg-on-surface/12 cursor-pointer"
					onclick={() => player.floatVideo(false)}
				>
					<PictureInPicture2 size={13} />
					<span>{t('video.dock')}</span>
				</button>
			</div>
		{/if}

		<!-- PixelWave Scrubber -->
		<div class="w-full max-w-[440px] shrink-0">
			<PixelWaveProgress
				variant="scrubber"
				showTimes
				label={t('player.position')}
				value={player.elapsed}
				max={player.length}
				playing={player.playing}
				onchange={(v) => player.seek(v)}
			/>
		</div>

		<!-- Centered Audio Output Whisper Indicator above Play Controls -->
		<button
			type="button"
			onclick={() => {
				ui.desktopTimerOpen = false;
				ui.desktopDevicesOpen = !ui.desktopDevicesOpen;
			}}
			class="-my-1.5 inline-flex h-7 max-w-full shrink-0 items-center justify-center gap-1.5 rounded-full px-3 text-[12px] text-on-surface-variant transition-colors hover:bg-on-surface/8 hover:text-on-surface cursor-pointer"
		>
			<PhosphorIcon name={connect.activeOutputIcon} size={14} class="shrink-0 text-primary" />
			<span class="truncate">
				<span>{playingOnParts[0]}</span><span class={['font-semibold', connect.isRemoteMode ? 'text-primary' : 'text-on-surface']}>{connect.activeOutputLabel}</span>{#if playingOnParts[1]}<span>{playingOnParts[1]}</span>{/if}
			</span>
		</button>

		<!-- Transport Controls Row -->
		<div class="flex shrink-0 items-center justify-center gap-4">
			<button
				type="button"
				onclick={() => player.cycleShuffle()}
				aria-label={player.shuffleMode === 'smart' ? t('mobile.smartShuffle') : t('player.shuffle')}
				aria-pressed={player.shuffle}
				title={player.shuffleMode === 'smart' ? t('mobile.smartShuffle') : t('player.shuffle')}
				class={[
					'relative grid size-9 place-items-center rounded-full transition-colors cursor-pointer',
					player.shuffle ? 'text-primary bg-primary/10' : 'text-on-surface-variant hover:bg-on-surface/8 hover:text-on-surface'
				]}
			>
				<Shuffle size={17} />
				{#if player.shuffleMode === 'smart'}
					<Sparkles size={9} class="absolute top-1 right-1 text-primary" />
				{/if}
			</button>
			<button
				type="button"
				onclick={() => player.prev()}
				aria-label={t('player.prev')}
				class="grid size-10 place-items-center rounded-full text-on-surface transition-colors hover:bg-on-surface/8 active:scale-92 cursor-pointer"
			>
				<PhosphorIcon name="skip-back-fill" size={21} />
			</button>
			<button
				type="button"
				onclick={() => player.toggle()}
				aria-label={player.playing ? t('player.pause') : t('player.play')}
				aria-pressed={player.playing}
				aria-busy={waiting}
				class="grid size-[54px] place-items-center rounded-full bg-[var(--seaow-play-cta-bg)] text-[var(--seaow-play-cta-ink)] shadow-xl transition-transform duration-150 hover:scale-105 active:scale-95 cursor-pointer"
			>
				<span class={[waiting && 'animate-pulse']}>
					{#if player.playing}
						<Pause size={24} fill="currentColor" />
					{:else}
						<Play size={24} fill="currentColor" class="translate-x-[1px]" />
					{/if}
				</span>
			</button>
			<button
				type="button"
				onclick={() => player.next()}
				aria-label={t('player.next')}
				class="grid size-10 place-items-center rounded-full text-on-surface transition-colors hover:bg-on-surface/8 active:scale-92 cursor-pointer"
			>
				<PhosphorIcon name="skip-forward-fill" size={21} />
			</button>
			<button
				type="button"
				onclick={() => player.cycleRepeat()}
				aria-label={player.repeat === 'one' ? t('player.repeatOne') : player.repeat === 'all' ? t('player.repeatAll') : t('player.repeatOff')}
				aria-pressed={player.repeat !== 'off'}
				class={[
					'grid size-9 place-items-center rounded-full transition-colors cursor-pointer',
					player.repeat !== 'off' ? 'text-primary bg-primary/10' : 'text-on-surface-variant hover:bg-on-surface/8 hover:text-on-surface'
				]}
			>
				{#if player.repeat === 'one'}
					<Repeat1 size={17} />
				{:else}
					<Repeat size={17} />
				{/if}
			</button>
		</div>

		<!-- Compact Volume Control -->
		<div class="flex w-full max-w-[200px] shrink-0 items-center gap-2 pt-0.5">
			<button
				type="button"
				onclick={toggleDesktopMute}
				aria-label={player.muted ? t('player.unmute') : t('player.mute')}
				class="grid size-7 shrink-0 place-items-center rounded-full text-on-surface-variant transition-colors hover:bg-on-surface/8 hover:text-on-surface cursor-pointer"
			>
				<DesktopVolIcon size={15} />
			</button>
			<Slider
				label={t('player.volume')}
				value={desktopVolLevel}
				max={100}
				valuetext="{Math.round(desktopVolLevel)}%"
				class="min-w-0 flex-1"
				onchange={(v) => {
					player.volume = Math.round(v);
					player.muted = v === 0;
				}}
			/>
		</div>
	</div>

	<!-- Desktop Interactive Resizer between Stage and Queue/Lyrics -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
	<div
		role="separator"
		aria-orientation="vertical"
		aria-label={t('queue.next')}
		aria-valuemin={MIN_QUEUE_PX}
		aria-valuemax={clampQueueWidth(MAX_QUEUE_PX, splitWidth)}
		aria-valuenow={queueWidth}
		tabindex="0"
		onpointerdown={startQueueResize}
		ondblclick={toggleCompactQueue}
		onkeydown={onQueueResizerKey}
		class={['group hidden h-full w-6 cursor-col-resize items-center justify-center select-none outline-none', !desktopCompact && 'md:flex']}
	>
		<span
			class={[
				'w-1 rounded-full transition-all duration-150',
				queueDragging
					? 'h-20 bg-primary shadow-[0_0_12px_var(--accent)]'
					: 'h-12 bg-on-surface/14 group-hover:h-16 group-hover:bg-on-surface/40 group-focus-visible:h-16 group-focus-visible:bg-primary'
			]}
		></span>
	</div>

	<!-- Right Frosted Glass Pane (Paroles · File d'attente) -->
	<div
		data-no-swipe
		class={[
			'@container/queue flex min-h-0 min-w-0 flex-1 flex-col rounded-[22px] border border-outline-variant/65 bg-surface-container-low/82 p-3 backdrop-blur-2xl',
			desktopCompact && desktopView === 'player' && 'md:hidden'
		]}
	>
		<div class={['hidden grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-2 px-1 pt-0.5 pb-3', !desktopCompact && 'md:grid']}>
			<div
				role="tablist"
				class="col-start-2 justify-self-center inline-flex h-10 items-center gap-0.5 rounded-full border border-outline-variant/65 bg-surface-container/80 p-1"
			>
				<button
					type="button"
					role="tab"
					data-desktop-tab="lyrics"
					aria-controls="expanded-player-lyrics"
					tabindex={tab === 'lyrics' ? 0 : -1}
					onkeydown={onDesktopTabKey}
					aria-selected={tab === 'lyrics'}
					onclick={() => onselectdesktoptab('lyrics')}
					class={[
						'inline-flex h-8 items-center gap-1.5 rounded-full px-4 text-[12.5px] whitespace-nowrap transition-colors cursor-pointer',
						tab === 'lyrics'
							? 'bg-surface-container-highest font-semibold text-on-surface shadow-xs'
							: 'font-medium text-on-surface-variant hover:text-on-surface'
					]}
				>
					<MicVocal size={14} />
					<span>{t('player.lyrics')}</span>
				</button>
				<button
					type="button"
					role="tab"
					data-desktop-tab="next"
					aria-controls="expanded-player-next"
					tabindex={tab === 'next' ? 0 : -1}
					onkeydown={onDesktopTabKey}
					aria-selected={tab === 'next'}
					onclick={() => onselectdesktoptab('next')}
					class={[
						'inline-flex h-8 items-center gap-1.5 rounded-full px-4 text-[12.5px] whitespace-nowrap transition-colors cursor-pointer',
						tab === 'next'
							? 'bg-surface-container-highest font-semibold text-on-surface shadow-xs'
							: 'font-medium text-on-surface-variant hover:text-on-surface'
					]}
				>
					<ListMusic size={14} />
					<span>{t('mobile.queueTab')}</span>
				</button>
			</div>
			{#if tab === 'next' && player.upNext.length > 0}
				<button
					type="button"
					title={t('queue.clear')}
					aria-label={t('queue.clear')}
					onclick={() => { player.clearUpcoming(); toast.show(t('toast.queueCleared')); }}
					class="col-start-3 justify-self-end inline-flex h-8 items-center justify-center whitespace-nowrap rounded-full px-3 text-[12px] font-semibold text-on-surface-variant transition-colors hover:bg-on-surface/8 hover:text-primary cursor-pointer"
				>
					<Trash2 size={15} class="@[440px]/queue:hidden" />
					<span class="hidden @[440px]/queue:inline">{t('queue.clear')}</span>
				</button>
			{/if}
		</div>

		<div id="expanded-player-next" role="tabpanel" aria-label={t('queue.next')} class={tab === 'next' ? 'min-h-0 flex-1 overflow-y-auto overscroll-y-contain px-1 pb-2' : 'hidden'}>
			{#if tab === 'next'}
				<QueueList variant="large" />
			{/if}
		</div>
		{#if tab === 'lyrics'}
			<div id="expanded-player-lyrics" role="tabpanel" aria-label={t('player.lyrics')} in:playerReveal={{ mobile: false, surface: 'lyrics' }} class="relative min-h-0 flex-1">
				<LyricsView large />
			</div>
		{/if}
	</div>
</div>
