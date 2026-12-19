<!--
  Mobile Portrait Immersive Player (Penpot Screens 05 Now Playing, 07 Paroles, 08 File d'attente, 24 Clip).
  Renders 100% uncropped 1200x1200 HD focal artwork with an organic breathing aura melting into
  NowPlayingBackdrop, PixelWave scrubber, audio output pill, and persistent fused 3-tab bottom capsule.
-->
<script lang="ts">
	import { fade } from 'svelte/transition';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import PixelWaveProgress from '#lib/components/mobile/ui/PixelWaveProgress.svelte';
	import { classifyArtworkRatio, type ArtworkShape } from '#lib/components/desktop/views/immersiveArtwork.ts';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import ProgressRing from '#lib/components/shared/ui/ProgressRing.svelte';
	import QueueList from '#lib/components/shared/tracks/QueueList.svelte';
	import LyricsView from './LyricsView.svelte';
	import NowPlayingMobileClipStage from './NowPlayingMobileClipStage.svelte';
	import type { MobilePillCapsule } from './nowPlayingLayout.ts';
	import { hiResCover } from '#lib/shared/catalog.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { offline, type OfflineTrackDownloadState } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		cur,
		curCover,
		docked,
		liked,
		heartPop,
		curDownloaded,
		curDownloading,
		curDownload,
		curDownloadButtonLabel,
		curInPlaylist,
		waiting,
		playingOnParts,
		mobileView,
		mobilePillCapsule,
		coverDragX,
		coverSnapping,
		dockedStage = $bindable(),
		dockedQualityOpen = $bindable(false),
		mobileClipBadgesVisible = $bindable(true),
		onselectmobileview,
		toggleFocus,
		ontriggerlike,
		onshare,
		oncovertouchstart,
		oncovertouchmove,
		oncovertouchend,
		oncovertouchcancel
	}: {
		cur: Track;
		curCover: string | undefined;
		docked: boolean;
		liked: boolean;
		heartPop: boolean;
		curDownloaded: boolean;
		curDownloading: boolean;
		curDownload: OfflineTrackDownloadState | null;
		curDownloadButtonLabel: string;
		curInPlaylist: boolean;
		waiting: boolean;
		playingOnParts: string[];
		mobileView: 'player' | 'next' | 'lyrics';
		mobilePillCapsule: MobilePillCapsule;
		coverDragX: number;
		coverSnapping: boolean;
		dockedStage: HTMLElement | undefined;
		dockedQualityOpen: boolean;
		mobileClipBadgesVisible: boolean;
		onselectmobileview: (v: 'player' | 'next' | 'lyrics') => void;
		toggleFocus: () => void;
		ontriggerlike: () => void;
		onshare: () => void;
		oncovertouchstart: (e: TouchEvent) => void;
		oncovertouchmove: (e: TouchEvent) => void;
		oncovertouchend: (e: TouchEvent) => void;
		oncovertouchcancel: () => void;
	} = $props();

	const hdCover = $derived(hiResCover(curCover, 1200) ?? curCover);
	let coverFailed = $state(false);
	let coverShape = $state<ArtworkShape>('square');

	$effect(() => {
		void hdCover;
		coverFailed = false;
		coverShape = 'square';
	});

	function syncCoverAspect(img: HTMLImageElement) {
		if (img.naturalWidth > 0 && img.naturalHeight > 0) {
			coverShape = classifyArtworkRatio(img.naturalWidth, img.naturalHeight).shape;
		}
	}

	function observeCoverImg(node: HTMLImageElement) {
		if (node.complete && node.naturalWidth > 0) syncCoverAspect(node);
	}
</script>

<!-- Mobile Portrait Immersive Player (Screens 05 Now Playing, 07 Paroles, 08 File d'attente) -->
<div class="relative z-10 flex h-full w-full flex-col overflow-hidden text-[var(--mob-ink-primary)] select-none">
	{#if mobileView === 'player'}
		<div in:fade={{ duration: 180 }} class="flex min-h-0 flex-1 flex-col">
			<!-- Validated Penpot Screen 05 & 24 Header: [⌄] [Titre | Clip] [↓✓] [···] -->
			<header class="grid h-[52px] shrink-0 grid-cols-[88px_minmax(0,1fr)_88px] items-center gap-1 px-3 mt-[env(safe-area-inset-top,0px)]">
				<div class="flex items-center justify-start">
					<button
						type="button"
						onclick={() => ui.setExpanded(false)}
						aria-label={t('common.close')}
						class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<PhosphorIcon name="caret-down-bold" size={22} />
					</button>
				</div>

				<div class="flex items-center justify-center">
					{#if player.hasClip}
						<div role="group" aria-label={t('player.video')} class="mob-glass-pill grid h-10 grid-cols-2 items-center rounded-full p-0.5">
							<button
								type="button"
								onclick={() => player.setVideo(false)}
								aria-pressed={!(player.videoShown || player.video)}
								class={[
									'h-9 rounded-full px-3.5 text-[12px] transition-colors',
									!(player.videoShown || player.video) ? 'mob-glass-pill-active font-semibold text-[var(--mob-ink-primary)]' : 'font-medium text-[var(--mob-ink-secondary)]'
								]}
							>
								{t('video.song')}
							</button>
							<button
								type="button"
								onclick={() => player.setVideo(true)}
								aria-pressed={Boolean(player.videoShown || player.video)}
								class={[
									'h-9 rounded-full px-3.5 text-[12px] transition-colors',
									(player.videoShown || player.video) ? 'mob-glass-pill-active font-semibold text-[var(--mob-ink-primary)]' : 'font-medium text-[var(--mob-ink-secondary)]'
								]}
							>
								{t('video.clip')}
							</button>
						</div>
					{/if}
				</div>

				<div class="flex shrink-0 items-center justify-end gap-0.5">
					<button
						type="button"
						onclick={() => void offline.toggleTrack(cur)}
						aria-label={isAndroid ? curDownloadButtonLabel : curDownloaded ? t('offline.remove') : t('offline.download')}
						data-mobile-np-download
						class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						{#if isAndroid && curDownload}
							{#if curDownload.state === 'downloaded'}
								<MobileStatusIcon kind="download-done" size={21} />
							{:else if curDownload.state === 'queued' || curDownload.state === 'downloading'}
								<ProgressRing size={21} percent={curDownload.percent} queued={curDownload.state === 'queued'} class={curDownload.state === 'queued' ? 'text-[var(--mob-ink-muted)]' : 'text-[var(--mob-accent-success)]'} />
							{:else}
								<MobileStatusIcon kind="download-idle" size={21} />
							{/if}
						{:else if curDownloading}
							<span class="size-4.5 rounded-full border-2 border-[var(--mob-accent-success)]/35 border-t-[var(--mob-accent-success)] animate-spin"></span>
						{:else if curDownloaded}
							<MobileStatusIcon kind="download-done" size={21} />
						{:else}
							<MobileStatusIcon kind="download-idle" size={21} />
						{/if}
					</button>
					<button
						type="button"
						onclick={() => ui.openMobileTrackActions(cur)}
						aria-label={t('common.moreOptions')}
						data-mobile-np-more
						class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<PhosphorIcon name="dots-three-bold" size={20} />
					</button>
				</div>
			</header>

			<!-- Uncropped 1200x1200 HD Artwork Stage (or Docked 16:9 Clip — Penpot D24/N24) -->
			{#if docked}
				<NowPlayingMobileClipStage
					bind:dockedStage
					bind:dockedQualityOpen
					bind:mobileClipBadgesVisible
				/>
			{:else}
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<div
					data-no-swipe
					data-mobile-np-uncropped-stage={coverShape}
					ontouchstart={oncovertouchstart}
					ontouchmove={oncovertouchmove}
					ontouchend={oncovertouchend}
					ontouchcancel={oncovertouchcancel}
					class="relative flex min-h-0 flex-1 w-full items-center justify-center px-6 py-2"
				>
					<div
						class="relative flex max-h-full max-w-full items-center justify-center"
						style:transform={coverDragX !== 0 || coverSnapping ? `translate3d(${coverDragX.toFixed(1)}px, 0, 0)` : undefined}
						style:opacity={coverDragX !== 0 ? Math.max(0.45, 1 - Math.abs(coverDragX) / 220) : undefined}
						style:transition={coverSnapping ? 'transform 240ms cubic-bezier(0.22, 1, 0.36, 1), opacity 200ms ease' : undefined}
					>
						{#if hdCover && !coverFailed}
							<!-- Organic subtle breathing aura melting seamlessly into NowPlayingBackdrop -->
							<div
								aria-hidden="true"
								data-playing={player.playing ? 'true' : 'false'}
								class="np-portrait-cover-aura pointer-events-none absolute -inset-5 -z-10 opacity-55 blur-[36px] saturate-[1.55]"
							>
								<img src={hdCover} alt="" draggable="false" class="size-full rounded-[32px] object-cover" />
							</div>

							{#key cur.id}
								<img
									src={hdCover}
									alt=""
									decoding="async"
									draggable="false"
									use:observeCoverImg
									onload={(e) => syncCoverAspect(e.currentTarget as HTMLImageElement)}
									onerror={() => (coverFailed = true)}
									class={[
										'mob-cover-in block rounded-[24px] shadow-[0_22px_52px_-14px_rgba(0,0,0,0.46)] transition-transform duration-500 ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none',
										player.playing ? 'scale-100' : 'scale-[0.955]',
										coverShape === 'wide'
											? 'h-auto w-[min(86vw,352px)] max-h-[38dvh] object-contain'
											: coverShape === 'portrait'
												? 'h-[min(41dvh,332px)] w-auto max-w-[84vw] object-contain'
												: 'aspect-square w-[min(82vw,328px,41dvh)] object-cover'
									]}
								/>
							{/key}
						{:else}
							<Cover
								hue={cur.hue}
								src={undefined}
								px={512}
								class="aspect-square w-[min(78vw,308px,39dvh)] !rounded-[24px] shadow-[0_20px_46px_-14px_rgba(0,0,0,0.42)]"
							/>
						{/if}
					</div>
				</div>
			{/if}

			<!-- Screen 05 Lower Controls Stack -->
			<div data-no-swipe class="flex shrink-0 flex-col gap-4 px-6 pb-3">
				<!-- Title, Artist & Centered [Heart · Add to Playlist] Quick Actions -->
				<div
					class="flex flex-col items-center text-center"
					style:transform={coverDragX !== 0 || coverSnapping ? `translate3d(${coverDragX.toFixed(1)}px, 0, 0)` : undefined}
					style:opacity={coverDragX !== 0 ? Math.max(0.45, 1 - Math.abs(coverDragX) / 220) : undefined}
					style:transition={coverSnapping ? 'transform 240ms cubic-bezier(0.22, 1, 0.36, 1), opacity 200ms ease' : undefined}
				>
					<p class="max-w-full truncate text-[28px] leading-[1.15] font-bold tracking-[-0.025em] text-[var(--mob-ink-primary)]">{cur.title}</p>

					<p class={['mt-1 max-w-full truncate text-[14px] font-medium text-[var(--mob-ink-secondary)]', ui.carMode && 'pointer-events-none']}>
						<ArtistLinks track={cur} onnavigate={() => { if (!ui.carMode) ui.setExpanded(false); }} />
					</p>

					<!-- Quick Actions: Heart + playlist-done / list-plus directly to its right -->
					<div class="mt-1.5 flex items-center justify-center gap-2.5" data-mobile-np-actions>
						<button
							type="button"
							onclick={ontriggerlike}
							aria-label={liked ? t('common.unlike') : t('common.like')}
							aria-pressed={liked}
							data-mobile-np-heart
							class={[
								'grid size-11 place-items-center rounded-full transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
								liked ? 'text-[var(--mob-accent-heart)]' : 'text-[var(--mob-ink-secondary)]',
								heartPop && 'mob-heart-pop'
							]}
						>
							<PhosphorIcon name={liked ? 'heart-fill' : 'heart-bold'} size={20} />
						</button>
						<button
							type="button"
							onclick={() => ui.openMobileAddToPlaylist(cur)}
							aria-label={t('menu.addToPlaylist')}
							aria-pressed={curInPlaylist}
							data-mobile-np-add-playlist
							data-playlist-status={curInPlaylist ? 'done' : 'idle'}
							class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-secondary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
						>
							<MobileStatusIcon kind={curInPlaylist ? 'playlist-done' : 'list-plus'} size={20} />
						</button>
					</div>
				</div>

				<!-- Pixel Wavy Scrubber -->
				<PixelWaveProgress
					variant="scrubber"
					showTimes
					label={t('player.position')}
					value={player.elapsed}
					max={player.length}
					playing={player.playing}
					onchange={(v) => player.seek(v)}
				/>

				<!-- Whisper-thin centered audio output indicator directly above Play/Pause controls (Penpot 05 / 24) -->
				<div class="-my-2 flex justify-center">
					<button
						type="button"
						onclick={() => (ui.mobileDevicesOpen = true)}
						data-mobile-np-audio-output
						class="inline-flex min-h-10 max-w-full items-center justify-center gap-1.5 rounded-full px-3 text-[12px] text-[var(--mob-ink-primary)] transition-opacity active:opacity-70 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<PhosphorIcon
							name={connect.activeOutputIcon}
							size={14}
							class="shrink-0 text-[var(--mob-accent-crimson)]"
						/>
						<span class="truncate">
							<span class="font-normal text-[var(--mob-ink-muted)]">{playingOnParts[0]}</span><span class={['font-semibold', connect.isRemoteMode ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-primary)]']}>{connect.activeOutputLabel}</span>{#if playingOnParts[1]}<span class="font-normal text-[var(--mob-ink-muted)]">{playingOnParts[1]}</span>{/if}
						</span>
					</button>
				</div>

				<!-- Minimal High-Contrast Transport Row -->
				<div class="flex items-center justify-between px-2">
					<button
						type="button"
						onclick={() => player.cycleRepeat()}
						aria-label={player.repeat === 'one' ? t('player.repeatOne') : player.repeat === 'all' ? t('player.repeatAll') : t('player.repeatOff')}
						aria-pressed={player.repeat !== 'off'}
						class={[
							'grid size-11 place-items-center rounded-full transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
							player.repeat !== 'off' ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-secondary)]'
						]}
					>
						{#key player.repeat}
							<span class="mob-tap-pop inline-flex items-center justify-center leading-none">
								<PhosphorIcon name={player.repeat === 'one' ? 'repeat-once-bold' : 'repeat-bold'} size={20} />
							</span>
						{/key}
					</button>

					<button
						type="button"
						onclick={() => player.prev()}
						aria-label={t('player.prev')}
						class="grid size-12 place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<PhosphorIcon name="skip-back-fill" size={24} />
					</button>

					<button
						type="button"
						onclick={() => player.toggle()}
						aria-label={player.playing ? t('player.pause') : t('player.play')}
						aria-pressed={player.playing}
						aria-busy={waiting}
						class="grid size-[68px] place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<span class={['inline-flex items-center justify-center leading-none', waiting && 'animate-pulse motion-reduce:animate-none']}>
							{#key player.playing}
								<span class="mob-tap-pop inline-flex items-center justify-center leading-none">
									<PhosphorIcon name={player.playing ? 'pause-fill' : 'play-fill'} size={34} />
								</span>
							{/key}
						</span>
					</button>

					<button
						type="button"
						onclick={() => player.next()}
						aria-label={t('player.next')}
						class="grid size-12 place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<PhosphorIcon name="skip-forward-fill" size={24} />
					</button>

					<button
						type="button"
						onclick={() => player.cycleShuffle()}
						aria-label={player.shuffleMode === 'smart' ? t('mobile.smartShuffle') : t('player.shuffle')}
						aria-pressed={player.shuffle}
						data-shuffle-mode={player.shuffleMode}
						class={[
							'relative grid size-11 place-items-center rounded-full transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
							player.shuffle ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-secondary)]'
						]}
					>
						{#key player.shuffleMode}
							<span class="mob-tap-pop inline-flex items-center justify-center leading-none">
								<PhosphorIcon name="shuffle-bold" size={20} />
							</span>
						{/key}
						{#if player.shuffleMode === 'smart'}
							<PhosphorIcon name="sparkle-fill" size={11} class="mob-check-pop absolute top-1.5 right-1.5 text-[var(--mob-accent-crimson)]" />
						{/if}
					</button>
				</div>
			</div>
		</div>
	{:else if mobileView === 'lyrics'}
		<div in:fade={{ duration: 180 }} class="flex min-h-0 flex-1 flex-col">
			<!-- Screen 07 Paroles -->
			<header class="flex min-h-[76px] shrink-0 items-center gap-3 px-4 pt-[max(0.75rem,env(safe-area-inset-top,0px))] pb-2">
				<button
					type="button"
					onclick={() => onselectmobileview('player')}
					class="flex min-w-0 flex-1 items-center gap-2.5 text-left outline-none active:opacity-75"
				>
					<Cover hue={cur.hue} src={hdCover} px={256} class="size-[54px] shrink-0 rounded-[12px] shadow-md" />
					<div class="min-w-0 flex-1">
						<p class="truncate text-[17px] font-bold leading-tight text-[var(--mob-ink-primary)]">{cur.title}</p>
						<p class="mt-0.5 truncate text-[12px] font-normal text-[var(--mob-ink-secondary)]">{cur.artist}</p>
					</div>
				</button>
				<div class="flex shrink-0 items-center gap-0.5">
					<button
						type="button"
						onclick={() => ui.toggleLike(cur)}
						aria-label={liked ? t('common.unlike') : t('common.like')}
						aria-pressed={liked}
						class={[
							'grid size-11 shrink-0 place-items-center rounded-full active:scale-90',
							liked ? 'text-[var(--mob-accent-heart)]' : 'text-[var(--mob-ink-secondary)]'
						]}
					>
						<PhosphorIcon name={liked ? 'heart-fill' : 'heart-bold'} size={20} />
					</button>
					<button
						type="button"
						onclick={() => ui.openMobileAddToPlaylist(cur)}
						aria-label={t('menu.addToPlaylist')}
						aria-pressed={curInPlaylist}
						data-mobile-lyrics-add-playlist
						data-playlist-status={curInPlaylist ? 'done' : 'idle'}
						class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-secondary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<MobileStatusIcon kind={curInPlaylist ? 'playlist-done' : 'list-plus'} size={20} />
					</button>
					<button
						type="button"
						onclick={() => onselectmobileview('player')}
						aria-label={t('player.hidePlayer')}
						class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90"
					>
						<PhosphorIcon name="caret-down-bold" size={22} />
					</button>
				</div>
			</header>

			<div data-no-swipe class="relative min-h-0 flex-1">
				<LyricsView large mobile />
			</div>

			<footer data-no-swipe class="flex shrink-0 flex-col gap-3 px-6 pt-2 pb-2.5">
				<PixelWaveProgress
					variant="scrubber"
					compact
					label={t('player.position')}
					value={player.elapsed}
					max={player.length}
					playing={player.playing}
					onchange={(v) => player.seek(v)}
				/>
				<!-- Compact transport controls (Prev · Pause · Next + Share) -->
				<div class="grid grid-cols-[44px_minmax(0,1fr)_44px] items-center" data-mobile-lyrics-transport>
					<span aria-hidden="true"></span>
					<div class="flex items-center justify-center gap-5">
						<button
							type="button"
							onclick={() => player.prev()}
							aria-label={t('player.prev')}
							class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
						>
							<PhosphorIcon name="skip-back-fill" size={22} />
						</button>
						<button
							type="button"
							onclick={() => player.toggle()}
							aria-label={player.playing ? t('player.pause') : t('player.play')}
							aria-pressed={player.playing}
							aria-busy={waiting}
							class="grid size-12 place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
						>
							<span class={[waiting && 'animate-pulse motion-reduce:animate-none']}>
								<PhosphorIcon name={player.playing ? 'pause-fill' : 'play-fill'} size={28} />
							</span>
						</button>
						<button
							type="button"
							onclick={() => player.next()}
							aria-label={t('player.next')}
							class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
						>
							<PhosphorIcon name="skip-forward-fill" size={22} />
						</button>
					</div>
					<button
						type="button"
						onclick={onshare}
						aria-label={t('mobile.actions.share')}
						data-mobile-lyrics-share
						class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-secondary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<PhosphorIcon name="share-network-bold" size={19} />
					</button>
				</div>
			</footer>
		</div>
	{:else}
		<div in:fade={{ duration: 180 }} class="flex min-h-0 flex-1 flex-col">
			<!-- Screen 08 File d'attente -->
			<header class="flex min-h-[64px] shrink-0 items-center gap-3 px-3 pt-[max(0.75rem,env(safe-area-inset-top,0px))] pb-2">
				<button
					type="button"
					onclick={() => onselectmobileview('player')}
					class="flex min-w-0 flex-1 items-center gap-2.5 text-left outline-none active:opacity-75"
				>
					<Cover hue={cur.hue} src={hdCover} px={256} class="size-11 shrink-0 rounded-[10px] shadow-sm" />
					<div class="min-w-0 flex-1">
						<p class="truncate text-[15px] font-bold leading-tight text-[var(--mob-ink-primary)]">{cur.title}</p>
						<p class="mt-0.5 truncate text-[12px] font-normal text-[var(--mob-accent-crimson)]">
							{t('mobile.nowPlayingBy', { artist: cur.artist })}
						</p>
					</div>
				</button>
				<button
					type="button"
					onclick={() => onselectmobileview('player')}
					aria-label={t('player.hidePlayer')}
					class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90"
				>
					<PhosphorIcon name="caret-down-bold" size={22} />
				</button>
			</header>

			<div class="flex shrink-0 items-center justify-between px-4 pb-2">
				<span class="text-[17px] font-bold text-[var(--mob-ink-primary)]">
					{t('mobile.queueCount', { n: player.upNext.length })}
				</span>
				{#if player.upNext.length > 0}
					<button
						type="button"
						onclick={() => { player.clearUpcoming(); toast.show(t('toast.queueCleared')); }}
						class="inline-flex min-h-11 min-w-11 items-center justify-center rounded-full px-2.5 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
					>
						{t('queue.clear')}
					</button>
				{/if}
			</div>

			<div data-no-swipe class="min-h-0 flex-1 overflow-y-auto overscroll-y-contain px-4 pb-2">
				<QueueList variant="large" hideCurrent />
			</div>
		</div>
	{/if}

	<!-- Persistent Shared Bottom 3-Tab Pill with Animated Liquid Fused Capsule (Penpot D07/N07 & D08/N08) -->
	<div
		data-no-swipe
		data-mobile-np-tabs
		class="shrink-0 px-6 pt-1 pb-[max(1.1rem,env(safe-area-inset-bottom,0px))]"
	>
		<div class="relative mx-auto grid h-[58px] w-full max-w-[318px] grid-cols-3 items-center overflow-hidden rounded-[29px] border border-[var(--mob-nav-capsule-rim)] bg-[var(--mob-nav-capsule-bg)] p-1 backdrop-blur-2xl saturate-180 [box-shadow:0_12px_28px_-6px_var(--mob-shadow-soft)]">
			<!-- Single continuous sliding/fusing highlight capsule behind the 3 transparent tabs -->
			<div
				aria-hidden="true"
				data-mobile-np-fused-capsule
				data-fused={mobilePillCapsule.fused ? 'true' : 'false'}
				class={[
					'pointer-events-none absolute top-1 bottom-1 z-0 rounded-[25px] bg-[var(--mob-nav-active-pill)] transition-[left,width,opacity,transform] duration-[320ms] ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none',
					mobilePillCapsule.visible ? 'scale-100 opacity-100' : 'scale-90 opacity-0'
				]}
				style:left={mobilePillCapsule.left}
				style:width={mobilePillCapsule.width}
			></div>

			<button
				type="button"
				onclick={() => onselectmobileview(mobileView === 'lyrics' ? 'player' : 'lyrics')}
				aria-pressed={mobileView === 'lyrics'}
				class={[
					'relative z-10 flex h-full min-w-0 flex-col items-center justify-center gap-[3px] rounded-[25px] bg-transparent transition-[color,transform] duration-200 active:scale-95 focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--mob-accent-crimson)]',
					mobileView === 'lyrics' ? 'text-[var(--mob-nav-active-ink)]' : 'text-[var(--mob-nav-idle-ink)]'
				]}
			>
				<PhosphorIcon name="microphone-stage-fill" size={18} />
				<span class={['max-w-full truncate px-1 text-[10px] leading-none', mobileView === 'lyrics' ? 'font-semibold' : 'font-medium']}>{t('player.lyrics')}</span>
			</button>

			<button
				type="button"
				onclick={toggleFocus}
				aria-pressed={ui.focusMode}
				aria-label={ui.focusMode ? t('mobile.focusActive') : t('mobile.focus')}
				title={t('mobile.focusHint')}
				data-mobile-focus-btn
				class={[
					'relative z-10 flex h-full min-w-0 flex-col items-center justify-center gap-[3px] rounded-[25px] bg-transparent transition-[color,transform] duration-200 active:scale-95 focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--mob-accent-crimson)]',
					ui.focusMode ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-nav-idle-ink)]'
				]}
			>
				<PhosphorIcon name="crosshair-fill" size={18} />
				<span class={['max-w-full truncate px-1 text-[10px] leading-none', ui.focusMode ? 'font-semibold' : 'font-medium']}>{t('mobile.focus')}</span>
			</button>

			<button
				type="button"
				onclick={() => onselectmobileview(mobileView === 'next' ? 'player' : 'next')}
				aria-pressed={mobileView === 'next'}
				class={[
					'relative z-10 flex h-full min-w-0 flex-col items-center justify-center gap-[3px] rounded-[25px] bg-transparent transition-[color,transform] duration-200 active:scale-95 focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--mob-accent-crimson)]',
					mobileView === 'next' ? 'text-[var(--mob-nav-active-ink)]' : 'text-[var(--mob-nav-idle-ink)]'
				]}
			>
				<PhosphorIcon name="queue-fill" size={18} />
				<span class={['max-w-full truncate px-1 text-[10px] leading-none', mobileView === 'next' ? 'font-semibold' : 'font-medium']}>{t('mobile.queueTab')}</span>
			</button>
		</div>
	</div>
</div>

<style>
	@keyframes npPortraitCoverAura {
		0% {
			transform: translate3d(-2%, -2%, 0) scale(0.98);
		}
		100% {
			transform: translate3d(2%, 2%, 0) scale(1.07);
		}
	}
	.np-portrait-cover-aura {
		animation: npPortraitCoverAura 18s ease-in-out infinite alternate;
		will-change: transform;
	}
	.np-portrait-cover-aura[data-playing='false'] {
		animation-play-state: paused;
	}
	@media (prefers-reduced-motion: reduce) {
		.np-portrait-cover-aura {
			animation: none;
		}
	}
</style>
