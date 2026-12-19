<!--
  Mobile Landscape Now Playing layout (2-column immersive backdrop + uncropped 1200x1200 HD cover
  with organic breathing aura + PixelWave scrubber + Focus / Lyrics / Queue fused 3-tab pill).
-->
<script lang="ts">
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import PixelWaveProgress from '#lib/components/mobile/ui/PixelWaveProgress.svelte';
	import { classifyArtworkRatio, type ArtworkShape } from '#lib/components/desktop/views/immersiveArtwork.ts';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import ProgressRing from '#lib/components/shared/ui/ProgressRing.svelte';
	import QueueList from '#lib/components/shared/tracks/QueueList.svelte';
	import LyricsView from './LyricsView.svelte';
	import type { MobilePillCapsule } from './nowPlayingLayout.ts';
	import { hiResCover } from '#lib/shared/catalog.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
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
		curDownloaded,
		curDownloading,
		curDownload,
		curDownloadButtonLabel,
		curInPlaylist,
		waiting,
		mobileView,
		mobilePillCapsule,
		dockedStage = $bindable(),
		onselectmobileview,
		toggleFocus,
		oncovertouchstart,
		oncovertouchend,
		oncovertouchcancel
	}: {
		cur: Track;
		curCover: string | undefined;
		docked: boolean;
		liked: boolean;
		curDownloaded: boolean;
		curDownloading: boolean;
		curDownload: OfflineTrackDownloadState | null;
		curDownloadButtonLabel: string;
		curInPlaylist: boolean;
		waiting: boolean;
		mobileView: 'player' | 'next' | 'lyrics';
		mobilePillCapsule: MobilePillCapsule;
		dockedStage: HTMLElement | undefined;
		onselectmobileview: (v: 'player' | 'next' | 'lyrics') => void;
		toggleFocus: () => void;
		oncovertouchstart: (e: TouchEvent) => void;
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

<!-- Mobile Landscape Layout — Immersive backdrop + Pixel wave + Focus / Lyrics / Up Next -->
<div
	data-no-swipe
	class="relative z-10 grid h-full w-full grid-cols-[minmax(240px,48%)_minmax(0,1fr)] gap-5 [@media(max-height:420px)]:gap-3 overflow-hidden px-[max(1.25rem,env(safe-area-inset-left,0px))] pr-[max(1.25rem,env(safe-area-inset-right,0px))] pt-[max(0.6rem,env(safe-area-inset-top,0px))] pb-[max(0.7rem,env(safe-area-inset-bottom,0px))] [@media(max-height:420px)]:pt-[max(0.35rem,env(safe-area-inset-top,0px))] [@media(max-height:420px)]:pb-[max(0.45rem,env(safe-area-inset-bottom,0px))] text-[var(--mob-ink-primary)] select-none"
>
	<!-- Left Column: Header + Cover/Video + Track Title/Artist + Pixel Wave + Transport Controls -->
	<div class="flex min-h-0 min-w-0 flex-col justify-between gap-2 [@media(max-height:420px)]:gap-1">
		<div class="grid grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-1 shrink-0">
			<div class="flex items-center justify-start">
				<button
					type="button"
					onclick={() => ui.setExpanded(false)}
					aria-label={t('common.close')}
					class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90"
				>
					<PhosphorIcon name="caret-down-bold" size={20} />
				</button>
			</div>

			<div class="flex items-center justify-center">
				{#if player.hasClip}
					<div role="group" aria-label={t('player.video')} class="mob-glass-pill inline-flex h-9 items-center gap-0.5 rounded-full p-0.5">
						<button
							type="button"
							onclick={() => player.setVideo(false)}
							aria-pressed={!(player.videoShown || player.video)}
							class={[
								'h-8 rounded-full px-3 text-[12px] transition-colors',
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
								'h-8 rounded-full px-3 text-[12px] transition-colors',
								(player.videoShown || player.video) ? 'mob-glass-pill-active font-semibold text-[var(--mob-ink-primary)]' : 'font-medium text-[var(--mob-ink-secondary)]'
							]}
						>
							{t('video.clip')}
						</button>
					</div>
				{/if}
			</div>

			<div class="flex items-center justify-end gap-1 shrink-0">
				<button
					type="button"
					onclick={() => void offline.toggleTrack(cur)}
					aria-label={isAndroid ? curDownloadButtonLabel : curDownloaded ? t('offline.remove') : t('offline.download')}
					data-mobile-np-download
					class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90"
				>
					{#if isAndroid && curDownload}
						{#if curDownload.state === 'downloaded'}
							<MobileStatusIcon kind="download-done" size={20} />
						{:else if curDownload.state === 'queued' || curDownload.state === 'downloading'}
							<ProgressRing size={20} percent={curDownload.percent} queued={curDownload.state === 'queued'} class={curDownload.state === 'queued' ? 'text-[var(--mob-ink-muted)]' : 'text-[var(--mob-accent-success)]'} />
						{:else}
							<MobileStatusIcon kind="download-idle" size={20} />
						{/if}
					{:else if curDownloading}
						<span class="size-4 rounded-full border-2 border-[var(--mob-accent-success)]/35 border-t-[var(--mob-accent-success)] animate-spin"></span>
					{:else if curDownloaded}
						<MobileStatusIcon kind="download-done" size={20} />
					{:else}
						<MobileStatusIcon kind="download-idle" size={20} />
					{/if}
				</button>
				<button
					type="button"
					onclick={() => ui.openMobileTrackActions(cur)}
					aria-label={t('common.moreOptions')}
					class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90"
				>
					<PhosphorIcon name="dots-three-bold" size={20} />
				</button>
			</div>
		</div>

		<!-- Uncropped 1200x1200 HD Artwork / Docked Clip + Title & Artist Row -->
		<div class="flex min-h-0 flex-1 items-center gap-3.5 [@media(max-height:420px)]:gap-2.5">
			{#if docked}
				<!-- svelte-ignore a11y_click_events_have_key_events -->
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<div
					bind:this={dockedStage}
					onclick={() => void player.fullscreenVideo(true)}
					class="aspect-video w-[52%] max-h-[min(38dvh,136px)] [@media(max-height:420px)]:max-h-[min(34dvh,112px)] shrink-0 overflow-hidden rounded-[18px] bg-black/75 shadow-lg cursor-pointer"
				></div>
			{:else}
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<div
					data-mobile-np-landscape-cover={coverShape}
					ontouchstart={oncovertouchstart}
					ontouchend={oncovertouchend}
					ontouchcancel={oncovertouchcancel}
					class="relative flex h-full shrink-0 items-center"
				>
					{#if hdCover && !coverFailed}
						<div
							aria-hidden="true"
							data-playing={player.playing ? 'true' : 'false'}
							class="np-landscape-cover-aura pointer-events-none absolute -inset-3 -z-10 opacity-55 blur-[26px] saturate-[1.5]"
						>
							<img src={hdCover} alt="" draggable="false" class="size-full rounded-[24px] object-cover" />
						</div>
						<img
							src={hdCover}
							alt=""
							decoding="async"
							draggable="false"
							use:observeCoverImg
							onload={(e) => syncCoverAspect(e.currentTarget as HTMLImageElement)}
							onerror={() => (coverFailed = true)}
							class={[
								'block shrink-0 rounded-[20px] shadow-[0_16px_38px_-10px_rgba(0,0,0,0.45)]',
								coverShape === 'wide'
									? 'h-auto w-[min(46dvh,172px)] max-h-[min(40dvh,140px)] [@media(max-height:420px)]:w-[min(42dvh,144px)] [@media(max-height:420px)]:max-h-[min(34dvh,108px)] object-contain'
									: coverShape === 'portrait'
										? 'h-[min(42dvh,144px)] [@media(max-height:420px)]:h-[min(34dvh,108px)] w-auto object-contain'
										: 'aspect-square h-[min(42dvh,144px)] w-[min(42dvh,144px)] [@media(max-height:420px)]:h-[min(34dvh,108px)] [@media(max-height:420px)]:w-[min(34dvh,108px)] object-cover'
							]}
						/>
					{:else}
						<Cover
							hue={cur.hue}
							src={undefined}
							px={512}
							class="aspect-square h-[min(42dvh,144px)] w-[min(42dvh,144px)] [@media(max-height:420px)]:h-[min(34dvh,108px)] [@media(max-height:420px)]:w-[min(34dvh,108px)] shrink-0 !rounded-[20px] shadow-lg"
						/>
					{/if}
				</div>
			{/if}
			<div class="flex min-w-0 flex-1 flex-col justify-center gap-1 [@media(max-height:420px)]:gap-0.5">
				<h2 class="line-clamp-2 text-[20px] [@media(max-height:420px)]:text-[17px] font-bold leading-tight tracking-[-0.02em] text-[var(--mob-ink-primary)]">
					{cur.title}
				</h2>
				<p class={['truncate text-[14px] [@media(max-height:420px)]:text-[12.5px] font-medium text-[var(--mob-ink-secondary)]', ui.carMode && 'pointer-events-none']}>
					<ArtistLinks track={cur} onnavigate={() => { if (!ui.carMode) ui.setExpanded(false); }} />
				</p>
				<div class="mt-0.5 flex items-center gap-1">
					<button
						type="button"
						onclick={() => ui.toggleLike(cur)}
						aria-label={liked ? t('common.unlike') : t('common.like')}
						aria-pressed={liked}
						class={[
							'grid size-11 place-items-center rounded-full active:scale-90',
							liked ? 'text-[var(--mob-accent-heart)]' : 'text-[var(--mob-ink-secondary)]'
						]}
					>
						<PhosphorIcon name={liked ? 'heart-fill' : 'heart-bold'} size={19} />
					</button>
					<button
						type="button"
						onclick={() => ui.openMobileAddToPlaylist(cur)}
						aria-label={t('menu.addToPlaylist')}
						aria-pressed={curInPlaylist}
						class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-secondary)] active:scale-90"
					>
						<MobileStatusIcon kind={curInPlaylist ? 'playlist-done' : 'list-plus'} size={19} />
					</button>
				</div>
			</div>
		</div>

		<!-- Bottom Pixel Wave Progress + Transport Row -->
		<div class="flex w-full shrink-0 flex-col gap-1">
			<PixelWaveProgress
				variant="scrubber"
				compact
				showTimes
				label={t('player.position')}
				value={player.elapsed}
				max={player.length}
				playing={player.playing}
				onchange={(v) => player.seek(v)}
			/>
			<div class="flex items-center justify-between px-1">
				<button
					type="button"
					onclick={() => player.cycleRepeat()}
					aria-label={player.repeat === 'one' ? t('player.repeatOne') : player.repeat === 'all' ? t('player.repeatAll') : t('player.repeatOff')}
					class={[
						'grid size-10 place-items-center rounded-full active:scale-90',
						player.repeat !== 'off' ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-secondary)]'
					]}
				>
					<PhosphorIcon name={player.repeat === 'one' ? 'repeat-once-bold' : 'repeat-bold'} size={19} />
				</button>
				<button
					type="button"
					onclick={() => player.prev()}
					aria-label={t('player.prev')}
					class={[
						'grid place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90',
						ui.carMode ? 'size-[52px] bg-[var(--mob-glass-pill-bg)]' : 'size-11'
					]}
				>
					<PhosphorIcon name="skip-back-fill" size={ui.carMode ? 26 : 23} />
				</button>
				<button
					type="button"
					onclick={() => player.toggle()}
					aria-label={player.playing ? t('player.pause') : t('player.play')}
					aria-busy={waiting}
					class={[
						'grid place-items-center rounded-full active:scale-90',
						ui.carMode ? 'size-14 bg-[var(--mob-play-cta-bg)] text-[var(--mob-play-cta-ink)] shadow-lg' : 'size-12 text-[var(--mob-ink-primary)]'
					]}
				>
					<span class={[waiting && 'animate-pulse']}>
						<PhosphorIcon name={player.playing ? 'pause-fill' : 'play-fill'} size={ui.carMode ? 34 : 30} />
					</span>
				</button>
				<button
					type="button"
					onclick={() => player.next()}
					aria-label={t('player.next')}
					class={[
						'grid place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90',
						ui.carMode ? 'size-[52px] bg-[var(--mob-glass-pill-bg)]' : 'size-11'
					]}
				>
					<PhosphorIcon name="skip-forward-fill" size={ui.carMode ? 26 : 23} />
				</button>
				<button
					type="button"
					onclick={() => player.cycleShuffle()}
					aria-label={player.shuffleMode === 'smart' ? t('mobile.smartShuffle') : t('player.shuffle')}
					aria-pressed={player.shuffle}
					class={[
						'relative grid size-10 place-items-center rounded-full active:scale-90',
						player.shuffle ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-secondary)]'
					]}
				>
					<PhosphorIcon name="shuffle-bold" size={19} />
					{#if player.shuffleMode === 'smart'}
						<PhosphorIcon name="sparkle-fill" size={10} class="absolute top-1.5 right-1.5 text-[var(--mob-accent-crimson)]" />
					{/if}
				</button>
			</div>
		</div>
	</div>

	<!-- Right Column: Unified 3-tab Liquid Glass Pill with Animated Fused Capsule (Paroles · Focus · File d'attente) + Panel -->
	<div class="flex min-h-0 min-w-0 flex-col gap-2.5">
		<div class="mob-glass-pill relative grid shrink-0 grid-cols-3 items-center overflow-hidden rounded-full p-1" data-mobile-np-tabs>
			<div
				aria-hidden="true"
				data-mobile-np-fused-capsule
				data-fused={mobilePillCapsule.fused ? 'true' : 'false'}
				class={[
					'mob-glass-pill-active pointer-events-none absolute top-1 bottom-1 z-0 rounded-full transition-[left,width,opacity,transform] duration-[320ms] ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none',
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
					'relative z-10 inline-flex h-10 items-center justify-center gap-1 rounded-full bg-transparent px-2 text-[11.5px] font-semibold transition-colors active:scale-95',
					mobileView === 'lyrics' ? 'text-[var(--mob-ink-primary)]' : 'text-[var(--mob-ink-secondary)]'
				]}
			>
				<PhosphorIcon name="microphone-stage-fill" size={13} />
				<span class="truncate">{t('player.lyrics')}</span>
			</button>
			<button
				type="button"
				onclick={toggleFocus}
				aria-pressed={ui.focusMode}
				aria-label={ui.focusMode ? t('mobile.focusActive') : t('mobile.focus')}
				title={t('mobile.focusHint')}
				data-mobile-focus-btn
				class={[
					'relative z-10 inline-flex h-10 items-center justify-center gap-1 rounded-full bg-transparent px-2 text-[11.5px] font-semibold transition-colors active:scale-95',
					ui.focusMode ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-secondary)]'
				]}
			>
				<PhosphorIcon name="crosshair-fill" size={13} />
				<span class="truncate">{t('mobile.focus')}</span>
			</button>
			<button
				type="button"
				onclick={() => onselectmobileview(mobileView === 'next' ? 'player' : 'next')}
				aria-pressed={mobileView === 'next'}
				class={[
					'relative z-10 inline-flex h-10 items-center justify-center gap-1 rounded-full bg-transparent px-2 text-[11.5px] font-semibold transition-colors active:scale-95',
					mobileView === 'next' ? 'text-[var(--mob-ink-primary)]' : 'text-[var(--mob-ink-secondary)]'
				]}
			>
				<PhosphorIcon name="queue-fill" size={13} />
				<span class="truncate">{t('mobile.queueTab')}</span>
			</button>
		</div>

		<div class="mob-glass-pill flex min-h-0 flex-1 flex-col overflow-hidden rounded-[22px] p-2">
			{#if mobileView === 'lyrics'}
				<div class="relative min-h-0 flex-1"><LyricsView large mobile /></div>
			{:else}
				<div class="flex items-center justify-between px-2.5 pb-1 shrink-0">
					<span class="text-[13px] font-bold text-[var(--mob-ink-primary)]">
						{t('mobile.queueCount', { n: player.upNext.length })}
					</span>
					{#if player.upNext.length > 0}
						<button
							type="button"
							onclick={() => { player.clearUpcoming(); toast.show(t('toast.queueCleared')); }}
							class="inline-flex min-h-11 min-w-11 items-center justify-center rounded-full px-2.5 text-[12px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
						>
							{t('queue.clear')}
						</button>
					{/if}
				</div>
				<div class="min-h-0 flex-1 overflow-y-auto overscroll-y-contain px-1">
					<QueueList variant="large" hideCurrent />
				</div>
			{/if}
		</div>
	</div>
</div>

<style>
	@keyframes npLandscapeCoverAura {
		0% {
			transform: translate3d(-2%, -2%, 0) scale(0.98);
		}
		100% {
			transform: translate3d(2%, 2%, 0) scale(1.07);
		}
	}
	.np-landscape-cover-aura {
		animation: npLandscapeCoverAura 18s ease-in-out infinite alternate;
		will-change: transform;
	}
	.np-landscape-cover-aura[data-playing='false'] {
		animation-play-state: paused;
	}
	@media (prefers-reduced-motion: reduce) {
		.np-landscape-cover-aura {
			animation: none;
		}
	}
</style>
