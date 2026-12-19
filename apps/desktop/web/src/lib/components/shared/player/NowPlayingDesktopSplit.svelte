<!--
  Desktop Expanded Sanctuary Player (`NowPlayingDesktopSplit`).
  - Header (`52px`): separated from stage padding (`pl-4` left, `pr-[132px]` right with zero double padding)
    so collapse `⌄` sits at `16px`, `Titre | Clip` (`grid-cols-2`) sits at the exact `50%` mathematical center
    of the window, and `• <Hostname>` + PiP/Mini sit cleanly `8px` before the `|` & `- □ ×` window controls.
  - Stage: borderless 100% uncropped `1200x1200` HD focal artwork (`aspect-square` `1:1` for square covers,
    `object-contain` for non-square video thumbnails) melting via soft ambient aura into the living wallpaper,
    paired with open editorial karaoke lyrics or queue.
  - Bottom center: symmetric 2-tab `50% / 50%` capsule (`Paroles · File d'attente`).
-->
<script lang="ts">
	import {
		ChevronDown,
		Heart,
		MonitorPlay,
		Music2,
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
	import DesktopSanctuaryPill from '#lib/components/desktop/player/DesktopSanctuaryPill.svelte';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import PixelWaveProgress from '#lib/components/mobile/ui/PixelWaveProgress.svelte';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import QueueList from '#lib/components/shared/tracks/QueueList.svelte';
	import Slider from '#lib/components/shared/ui/Slider.svelte';
	import LyricsView from './LyricsView.svelte';
	import VideoPlayerOverlay from './VideoPlayerOverlay.svelte';
	import { toggleMini } from '#lib/desktop/mini.ts';
	import { playerReveal } from '#lib/desktop/playerMotion.ts';
	import { appWindow } from '#lib/desktop/window.ts';
	import { hiResCover } from '#lib/shared/catalog.ts';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { playlistMenu, trackMenu } from '#lib/shared/menus.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inMini, inTauri } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		cur,
		curCover,
		docked,
		liked,
		curDownloaded,
		curInPlaylist,
		waiting,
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
		curInPlaylist: boolean;
		waiting: boolean;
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

	const clipActive = $derived(Boolean(player.videoShown || player.video));
	const desktopVolLevel = $derived(player.muted ? 0 : player.volume);
	const hdCover = $derived(hiResCover(curCover, 1200) ?? curCover);

	let coverFallback = $state(false);
	let coverBroken = $state(false);
	let nonSquareCover = $state(false);

	const activeCoverSrc = $derived(coverFallback ? curCover : hdCover);

	$effect(() => {
		void hdCover;
		void cur.id;
		coverFallback = false;
		coverBroken = false;
		nonSquareCover = false;
	});

	function handleCoverLoad(e: Event) {
		const img = e.currentTarget as HTMLImageElement;
		if (img.naturalWidth > 0 && img.naturalHeight > 0) {
			const ratio = img.naturalWidth / img.naturalHeight;
			nonSquareCover = Math.abs(ratio - 1) > 0.12;
		}
	}

	function handleCoverError() {
		if (!coverFallback && curCover && hdCover && curCover !== hdCover) {
			coverFallback = true;
		} else {
			coverBroken = true;
		}
	}

	function toggleDesktopMute() {
		if (player.muted && player.volume === 0) player.volume = 50;
		player.muted = !player.muted;
	}

	function handlePipOrMiniToggle() {
		if (clipActive || player.videoFloating) {
			player.floatVideo(!player.videoFloating);
		} else if (inTauri && !inMini) {
			void toggleMini();
		}
	}
</script>

<div
	class="relative z-10 flex h-full w-full flex-col justify-between overflow-hidden pb-5 select-none"
	data-tauri-drag-region
>
	<!-- Top Bar: Symmetric 3-Column Grid (`pl-4` left, `50%` mathematical center `Titre | Clip`, `pr-[132px]` right) -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<header
		data-tauri-drag-region
		ondblclick={(e) => {
			if (!(e.target as Element | null)?.closest?.('button, a, [role="group"]')) {
				appWindow.toggleMaximize();
			}
		}}
		class="grid h-[52px] w-full shrink-0 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-4"
	>
		<div class="flex items-center pl-4">
			<button
				data-desktop-player-close
				type="button"
				aria-label={t('player.hidePlayer')}
				title={t('player.hidePlayer')}
				onclick={() => (ui.expanded = false)}
				class="state grid size-9 shrink-0 place-items-center rounded-full text-on-surface-variant transition-colors hover:bg-on-surface/[0.07] hover:text-on-surface cursor-pointer"
			>
				<ChevronDown size={19} />
			</button>
		</div>

		<!-- Mathematically Centered `Titre | Clip` Equal-Width 2-Column Pill -->
		<div
			role="group"
			aria-label={t('player.video')}
			class="grid h-8.5 min-w-[152px] grid-cols-2 items-center gap-1 rounded-full border border-[var(--seaow-v3-pill-border)] bg-[var(--seaow-v3-pill-bg)] p-1 backdrop-blur-xl"
		>
			<button
				type="button"
				onclick={() => player.setVideo(false)}
				aria-pressed={!clipActive}
				class={[
					'inline-flex h-full items-center justify-center rounded-full px-3.5 text-[12px] leading-none transition-colors cursor-pointer',
					!clipActive
						? 'bg-[var(--seaow-v3-pill-thumb)] font-bold text-on-surface shadow-xs'
						: 'font-medium text-on-surface-variant hover:text-on-surface'
				]}
			>
				{t('video.song')}
			</button>
			<button
				type="button"
				disabled={!player.hasClip}
				title={player.hasClip ? t('player.video') : t('video.none')}
				onclick={() => {
					if (player.hasClip) player.setVideo(true);
				}}
				aria-pressed={clipActive}
				class={[
					'inline-flex h-full items-center justify-center rounded-full px-3.5 text-[12px] leading-none transition-colors disabled:pointer-events-none disabled:opacity-45 cursor-pointer',
					clipActive
						? 'bg-[var(--seaow-v3-pill-thumb)] font-bold text-on-surface shadow-xs'
						: 'font-medium text-on-surface-variant hover:text-on-surface'
				]}
			>
				{t('video.clip')}
			</button>
		</div>

		<div
			data-tauri-drag-region
			class={[
				'flex items-center justify-end gap-1.5',
				appWindow.available ? 'pr-[132px]' : 'pr-4'
			]}
		>
			<!-- `• <Hostname>` Output Trigger -->
			<button
				type="button"
				data-desktop-devices-trigger
				onclick={() => {
					ui.desktopDevicesOpen = !ui.desktopDevicesOpen;
				}}
				aria-label={t('desktop.rail.devices')}
				title={t('desktop.rail.devices')}
				aria-expanded={ui.desktopDevicesOpen}
				class={[
					'state inline-flex h-8 max-w-[172px] items-center gap-1.5 rounded-full px-2.5 text-[12px] leading-none font-medium transition-colors cursor-pointer',
					ui.desktopDevicesOpen || connect.isRemoteMode
						? 'bg-primary/14 text-primary'
						: 'text-on-surface-variant hover:bg-on-surface/[0.07] hover:text-on-surface'
				]}
			>
				<span aria-hidden="true" class="size-[6px] shrink-0 rounded-full bg-[var(--seaow-color-success)]"></span>
				<span class="truncate">{connect.activeOutputLabel}</span>
			</button>

			<!-- Video / PiP / Mini-player Toggle -->
			<button
				type="button"
				onclick={handlePipOrMiniToggle}
				disabled={!(clipActive || player.videoFloating || (inTauri && !inMini))}
				aria-label={clipActive || player.videoFloating ? t('video.window') : t('player.mini')}
				title={clipActive || player.videoFloating ? t('video.window') : t('player.mini')}
				aria-pressed={player.videoFloating}
				class={[
					'state grid size-8 shrink-0 place-items-center rounded-full transition-colors disabled:pointer-events-none disabled:opacity-35 cursor-pointer',
					player.videoFloating ? 'bg-primary/14 text-primary' : 'text-on-surface-variant hover:bg-on-surface/[0.07] hover:text-on-surface'
				]}
			>
				{#if clipActive || player.videoFloating}
					<PictureInPicture2 size={15} />
				{:else}
					<MonitorPlay size={15} />
				{/if}
			</button>

			{#if appWindow.available}
				<span aria-hidden="true" class="ml-1 h-3.5 w-px shrink-0 bg-on-surface/12"></span>
			{/if}
		</div>
	</header>

	<!-- Sanctuary Two-Column Stage (`px-6 md:px-12` isolated below `<header>`) -->
	<div class="mx-auto grid min-h-0 w-full max-w-[1240px] flex-1 grid-cols-1 items-center gap-8 px-6 py-2 md:grid-cols-[minmax(280px,380px)_minmax(0,1fr)] md:px-12 lg:grid-cols-[minmax(360px,424px)_minmax(0,1fr)] lg:gap-16">
		<!-- Left Column: Uncropped 1:1 HD Focal Artwork + Metadata/Actions + PixelWave + Transport + Volume -->
		<div id="expanded-player-stage" class="mx-auto flex w-full max-w-[424px] flex-col gap-3.5">
			<div class="flex w-full items-center justify-center">
				{#if docked}
					<!-- svelte-ignore a11y_click_events_have_key_events -->
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<div
						data-no-swipe
						class="group relative aspect-video w-full overflow-hidden rounded-[22px] bg-black shadow-2xl"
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
								<div class="grid size-full place-items-center bg-linear-to-br from-black via-neutral-900 to-black text-body-md text-white/70">
									{t('player.video')}
								</div>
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
					<div
						data-desktop-focal-artwork
						class="relative aspect-square w-[clamp(210px,calc(100dvh-386px),420px)] max-w-full shrink-0"
					>
						<!-- Soft borderless ambient aura melting focal cover into the living wallpaper -->
						{#if activeCoverSrc && !coverBroken}
							<img
								src={activeCoverSrc}
								alt=""
								aria-hidden="true"
								decoding="async"
								draggable="false"
								class="pointer-events-none absolute -inset-3 size-[calc(100%+24px)] max-w-none rounded-[32px] object-cover opacity-38 blur-2xl saturate-150 dark:opacity-52"
							/>
						{/if}

						<div
							class="relative size-full overflow-hidden rounded-[24px] shadow-[0_26px_64px_-14px_rgba(0,0,0,0.48)]"
							style:background={`radial-gradient(circle at 28% 22%, hsl(${cur.hue} 54% 54% / 0.72), transparent 60%), radial-gradient(circle at 82% 88%, hsl(${(cur.hue + 38) % 360} 48% 40% / 0.58), transparent 64%), var(--surface-2)`}
						>
							{#if activeCoverSrc && !coverBroken}
								{#if nonSquareCover}
									<img
										src={activeCoverSrc}
										alt=""
										aria-hidden="true"
										decoding="async"
										draggable="false"
										class="pointer-events-none absolute inset-0 size-full scale-115 object-cover opacity-55 blur-2xl saturate-140"
									/>
								{/if}
								<img
									src={activeCoverSrc}
									alt={cur.title}
									loading="eager"
									fetchpriority="high"
									decoding="async"
									draggable="false"
									onload={handleCoverLoad}
									onerror={handleCoverError}
									class={[
										'relative z-10 size-full transition-transform duration-500 ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none',
										nonSquareCover ? 'object-contain' : 'object-cover'
									]}
								/>
							{:else}
								<div class="grid size-full place-items-center text-on-surface-variant/45">
									<Music2 size={44} />
								</div>
							{/if}
						</div>
					</div>
				{/if}
			</div>

			{#if player.videoFloating}
				<div class="flex items-center justify-between gap-2 rounded-full border border-outline-variant/65 bg-surface-container-low/85 px-3.5 py-1.5 text-[12px] text-on-surface-variant">
					<span class="truncate">{t('video.floating')}</span>
					<button
						type="button"
						class="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-surface-container-highest px-2.5 py-1 text-[11.5px] font-semibold text-on-surface hover:bg-on-surface/12 cursor-pointer"
						onclick={() => player.floatVideo(false)}
					>
						<PictureInPicture2 size={13} />
						<span>{t('video.dock')}</span>
					</button>
				</div>
			{/if}

			<!-- Title + `↓✓ Artist` paired horizontally with uniform `[ ♥ ] [ ≣✓ / ≣+ ] [ ⋮ ]` -->
			<div class="flex w-full items-center justify-between gap-3 pt-1">
				<div class="min-w-0 flex-1">
					<h2 class="truncate text-[22px] leading-tight font-extrabold tracking-[-0.025em] text-on-surface" title={cur.title}>
						{cur.title}
					</h2>
					<div class="mt-1 flex min-w-0 items-center gap-1.5 text-[13.5px] font-medium text-on-surface-variant">
						{#if curDownloaded}
							<MobileStatusIcon kind="download-done" size={13} class="shrink-0" />
						{/if}
						<ArtistLinks
							track={cur}
							class="min-w-0 truncate"
							onnavigate={() => {
								if (!ui.carMode) ui.expanded = false;
							}}
						/>
					</div>
				</div>

				<div class="flex shrink-0 items-center gap-0.5">
					<button
						type="button"
						onclick={ontriggerlike}
						aria-label={liked ? t('common.unlike') : t('common.like')}
						title={liked ? t('common.unlike') : t('common.like')}
						aria-pressed={liked}
						class={[
							'state grid size-8.5 place-items-center rounded-full transition-colors cursor-pointer',
							liked ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
						]}
					>
						<Heart size={18} fill={liked ? 'currentColor' : 'none'} />
					</button>
					<button
						type="button"
						onclick={(e) => menu.openFrom(playlistMenu(cur), e.currentTarget)}
						aria-label={t('menu.addToPlaylist')}
						title={t('menu.addToPlaylist')}
						aria-pressed={curInPlaylist}
						class="state grid size-8.5 place-items-center rounded-full text-on-surface-variant transition-colors hover:text-on-surface cursor-pointer"
					>
						<MobileStatusIcon kind={curInPlaylist ? 'playlist-done' : 'list-plus'} size={18} />
					</button>
					<button
						type="button"
						onclick={(e) => menu.openFrom(trackMenu(cur), e.currentTarget)}
						aria-label={t('common.moreOptions')}
						title={t('common.moreOptions')}
						aria-haspopup="menu"
						class="state grid size-8.5 place-items-center rounded-full text-on-surface-variant transition-colors hover:text-on-surface cursor-pointer"
					>
						<PhosphorIcon name="dots-three-vertical-bold" size={17} />
					</button>
				</div>
			</div>

			<!-- Living PixelWave Scrubber -->
			<div class="w-full">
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

			<!-- Full 5-Button Transport (`🔀 ⏮ ⏸ ⏭ 🔁`) -->
			<div class="flex items-center justify-center gap-6 py-0.5">
				<button
					type="button"
					onclick={() => player.cycleShuffle()}
					aria-label={player.shuffleMode === 'smart' ? t('mobile.smartShuffle') : t('player.shuffle')}
					aria-pressed={player.shuffle}
					title={player.shuffleMode === 'smart' ? t('mobile.smartShuffle') : t('player.shuffle')}
					class={[
						'state relative grid size-9 place-items-center rounded-full transition-colors cursor-pointer',
						player.shuffle ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
					]}
				>
					<Shuffle size={17} />
					{#if player.shuffleMode === 'smart'}
						<Sparkles size={9} class="absolute top-1 right-1 text-primary" />
					{:else if player.shuffle}
						<span aria-hidden="true" class="absolute -bottom-0.5 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
					{/if}
				</button>

				<button
					type="button"
					onclick={() => player.prev()}
					aria-label={t('player.prev')}
					title={t('player.prev')}
					class="state grid size-10 place-items-center rounded-full text-on-surface transition-transform hover:scale-105 active:scale-92 cursor-pointer"
				>
					<PhosphorIcon name="skip-back-fill" size={20} />
				</button>

				<button
					type="button"
					onclick={() => player.toggle()}
					aria-label={player.playing ? t('player.pause') : t('player.play')}
					title={player.playing ? t('player.pause') : t('player.play')}
					aria-pressed={player.playing}
					aria-busy={waiting}
					class="grid size-[52px] place-items-center rounded-full bg-[var(--seaow-play-cta-bg)] text-[var(--seaow-play-cta-ink)] shadow-xl transition-transform duration-150 hover:scale-105 active:scale-95 cursor-pointer"
				>
					<span class={['inline-flex items-center justify-center leading-none', waiting && 'animate-pulse']}>
						{#if player.playing}
							<Pause size={22} fill="currentColor" />
						{:else}
							<Play size={22} fill="currentColor" class="translate-x-[1px]" />
						{/if}
					</span>
				</button>

				<button
					type="button"
					onclick={() => player.next()}
					aria-label={t('player.next')}
					title={t('player.next')}
					class="state grid size-10 place-items-center rounded-full text-on-surface transition-transform hover:scale-105 active:scale-92 cursor-pointer"
				>
					<PhosphorIcon name="skip-forward-fill" size={20} />
				</button>

				<button
					type="button"
					onclick={() => player.cycleRepeat()}
					aria-label={player.repeat === 'one' ? t('player.repeatOne') : player.repeat === 'all' ? t('player.repeatAll') : t('player.repeatOff')}
					title={player.repeat === 'one' ? t('player.repeatOne') : player.repeat === 'all' ? t('player.repeatAll') : t('player.repeatOff')}
					aria-pressed={player.repeat !== 'off'}
					class={[
						'state relative grid size-9 place-items-center rounded-full transition-colors cursor-pointer',
						player.repeat !== 'off' ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
					]}
				>
					{#if player.repeat === 'one'}
						<Repeat1 size={17} />
					{:else}
						<Repeat size={17} />
					{/if}
					{#if player.repeat !== 'off'}
						<span aria-hidden="true" class="absolute -bottom-0.5 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
					{/if}
				</button>
			</div>

			<!-- Subtle Full-Width Volume Slider (`🔈 ────────●──── 🔊`) -->
			<div class="flex w-full items-center gap-2.5 pt-0.5">
				<button
					type="button"
					onclick={toggleDesktopMute}
					aria-label={player.muted ? t('player.unmute') : t('player.mute')}
					title={player.muted ? t('player.unmute') : t('player.mute')}
					class="state grid size-6.5 shrink-0 place-items-center rounded-full text-on-surface-variant transition-colors hover:text-on-surface cursor-pointer"
				>
					{#if desktopVolLevel === 0}
						<VolumeX size={14} />
					{:else}
						<Volume1 size={14} />
					{/if}
				</button>

				<Slider
					label={t('player.volume')}
					value={desktopVolLevel}
					max={100}
					valuetext="{Math.round(desktopVolLevel)}%"
					class="min-w-0 flex-1"
					oninput={(v) => {
						player.volume = Math.round(v);
						player.muted = v === 0;
					}}
					onchange={(v) => {
						player.volume = Math.round(v);
						player.muted = v === 0;
					}}
				/>

				<button
					type="button"
					onclick={() => {
						player.muted = false;
						player.volume = Math.min(100, Math.max(70, player.volume + 10));
					}}
					aria-label={t('player.volume')}
					title={t('player.volume')}
					class="state grid size-6.5 shrink-0 place-items-center rounded-full text-on-surface-variant transition-colors hover:text-on-surface cursor-pointer"
				>
					<Volume2 size={14} />
				</button>
			</div>
		</div>

		<!-- Right Column: Open Editorial Karaoke Lyrics (`LyricsView`) or Queue (`QueueList`) -->
		<div
			data-no-swipe
			class="@container/queue relative hidden h-full max-h-[640px] min-h-0 min-w-0 flex-col md:flex"
		>
			{#if tab === 'lyrics'}
				<div
					id="expanded-player-lyrics"
					role="tabpanel"
					aria-label={t('player.lyrics')}
					in:playerReveal={{ mobile: false, surface: 'lyrics' }}
					class="relative min-h-0 flex-1"
				>
					<LyricsView large />
				</div>
			{:else}
				<div
					id="expanded-player-next"
					role="tabpanel"
					aria-label={t('queue.next')}
					class="flex min-h-0 flex-1 flex-col overflow-hidden"
				>
					<div class="flex shrink-0 items-center justify-between gap-3 px-3 pb-3">
						<p class="text-[12px] font-bold tracking-[0.1em] uppercase text-on-surface-variant">
							{t('mobile.queueTab')}
						</p>
						{#if player.upNext.length > 0}
							<button
								type="button"
								title={t('queue.clear')}
								aria-label={t('queue.clear')}
								onclick={() => {
									player.clearUpcoming();
									toast.show(t('toast.queueCleared'));
								}}
								class="state inline-flex h-7.5 items-center gap-1.5 rounded-full px-3 text-[12px] font-semibold text-on-surface-variant transition-colors hover:bg-on-surface/8 hover:text-primary cursor-pointer"
							>
								<Trash2 size={14} />
								<span>{t('queue.clear')}</span>
							</button>
						{/if}
					</div>
					<div class="min-h-0 flex-1 overflow-y-auto overscroll-y-contain px-2 pb-4">
						<QueueList variant="large" />
					</div>
				</div>
			{/if}
		</div>
	</div>

	<!-- Bottom Center: Symmetric 2-Tab `50% / 50%` Capsule (`Paroles · File d'attente`) -->
	<div class="flex shrink-0 justify-center px-6 pt-1">
		<DesktopSanctuaryPill {tab} onselecttab={onselectdesktoptab} />
	</div>
</div>
