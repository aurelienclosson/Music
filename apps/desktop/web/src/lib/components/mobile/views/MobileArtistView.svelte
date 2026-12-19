<!--
  Mobile Artist Showcase View (< 768px or height < 500px).
  Renders 100% uncropped 1200x1200 HD artist artwork (1:1 square edge-to-edge or natural 16:9 wide
  banner with center-25% framing) melting seamlessly into a living 22s GPU-animated cover wallpaper aura.
-->
<script lang="ts">
	import { goto } from '$app/navigation';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import MobileQuickPlayCover from '#lib/components/mobile/ui/MobileQuickPlayCover.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { classifyArtworkRatio, type ArtworkShape } from '#lib/components/desktop/views/immersiveArtwork.ts';
	import { mobileDark } from '#lib/mobile/darkMode.svelte.ts';
	import { edgeBackSwipe } from '#lib/mobile/gestures.ts';
	import { immersiveColors } from '#lib/mobile/immersive.ts';
	import { api, type MoreView, type PageView, type ShelfView } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { coverSrc, hiResCover } from '#lib/shared/catalog.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import type { Tile, Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		id,
		title,
		stats = '',
		description = '',
		hue,
		cover = null,
		subscribed = null,
		tracks,
		shelves = [],
		needle = '',
		hasMore = false,
		songsPlaylistId = null,
		onplay,
		onshuffle,
		onloadall
	}: {
		id: string;
		title: string;
		stats?: string;
		description?: string;
		hue: number;
		cover?: string | null;
		subscribed?: boolean | null;
		tracks: Track[];
		shelves?: ShelfView[];
		needle?: string;
		hasMore?: boolean;
		songsPlaylistId?: string | null;
		onplay: () => void;
		onshuffle: () => void;
		onloadall?: () => void;
	} = $props();

	let showAllTracks = $state(false);
	let blurbExpanded = $state(false);
	let subBusy = $state(false);
	let subOverride = $state<boolean | null>(null);
	let subPop = $state(false);

	$effect(() => {
		id;
		showAllTracks = false;
		blurbExpanded = false;
		subBusy = false;
		subOverride = null;
	});

	const isSubscribed = $derived.by(() => {
		if (subOverride !== null) return subOverride;
		if (typeof subscribed === 'boolean') return subscribed;
		const cached = api.getCached<MoreView>('browse:library_artists');
		return Boolean(cached?.shelves.some((s) => s.tiles.some((x) => x.id === id)));
	});

	const heroUrl = $derived(hiResCover(cover, 1200) || coverSrc(cover, 1024) || cover || '');
	let heroFailed = $state(false);
	let heroRatio = $state(1);
	let heroShape = $state<ArtworkShape>('square');

	$effect(() => {
		void heroUrl;
		heroFailed = false;
		heroRatio = 1;
		heroShape = 'square';
	});

	function syncHeroAspect(img: HTMLImageElement) {
		if (img.naturalWidth > 0 && img.naturalHeight > 0) {
			const res = classifyArtworkRatio(img.naturalWidth, img.naturalHeight);
			heroRatio = res.ratio;
			heroShape = res.shape;
		}
	}

	function observeHeroImg(node: HTMLImageElement) {
		if (node.complete && node.naturalWidth > 0) syncHeroAspect(node);
	}

	const imm = $derived(immersiveColors(hue, mobileDark.dark));
	const visibleTracks = $derived(showAllTracks || needle ? tracks : tracks.slice(0, 5));

	function goBack() {
		if (typeof history !== 'undefined' && history.length > 1) {
			history.back();
		} else {
			void goto('/');
		}
	}

	async function toggleFollow() {
		if (subBusy) return;
		if (inTauri && !auth.signedIn) {
			ui.mobileAccountSheetOpen = true;
			return;
		}
		const prev = isSubscribed;
		const next = !prev;
		subBusy = true;
		subOverride = next;
		subPop = false;
		requestAnimationFrame(() => {
			subPop = true;
		});
		try {
			await api.toggleSubscribe(id, next);
			const cachedPage = api.getCached<PageView>(`page:artist:${id}`);
			if (cachedPage) {
				api.setCached(`page:artist:${id}`, { ...cachedPage, subscribed: next });
			}
			toast.show(t(next ? 'mobile.toast.artistFollowed' : 'mobile.toast.artistUnfollowed'));
		} catch {
			subOverride = prev;
			toast.show(t('mobile.toast.libraryActionFailed'));
		} finally {
			subBusy = false;
		}
	}

	function openArtistMenu() {
		ui.openMobileCollectionActions({
			kind: 'artist',
			id,
			title,
			subtitle: stats || t('kind.artist'),
			description,
			hue,
			cover,
			tracks,
			subscribed: isSubscribed,
			songsPlaylistId,
			onToggleLibrary: toggleFollow
		});
	}

	function handlePlusAction() {
		void toggleFollow();
	}

	function openTileSheet(tile: Tile, e: MouseEvent) {
		e.preventDefault();
		if (tile.track) {
			ui.openMobileTrackActions(tile.track);
			return;
		}
		if (tile.kind === 'album' || tile.kind === 'playlist' || tile.kind === 'artist') {
			ui.openMobileCollectionActions({
				kind: tile.kind === 'playlist' && tile.id.startsWith('MPSP') ? 'podcast' : tile.kind,
				id: tile.id,
				title: tile.title,
				subtitle: tile.subtitle,
				hue: tile.hue,
				mosaic: tile.mosaic,
				cover: tile.cover ?? null
			});
		}
	}

	function toggleSeeAll() {
		showAllTracks = !showAllTracks;
		if (showAllTracks && hasMore) {
			onloadall?.();
		}
	}
</script>

<div
	use:edgeBackSwipe={{ onBack: goBack }}
	class="mob-page-in relative isolate min-h-full w-full overflow-x-hidden bg-[var(--mob-bg-canvas)] pb-8 text-[var(--mob-ink-primary)]"
	data-mobile-immersive="artist"
>
	<!-- Layer 1: Full-Page Living Ambient Cover Wallpaper dissolving seamlessly behind metadata & tracks -->
	<div
		aria-hidden="true"
		data-mobile-living-wallpaper
		class="mob-wallpaper-mask pointer-events-none absolute inset-x-0 top-0 -z-10 h-[min(100%,960px)] overflow-hidden"
	>
		{#if heroUrl && !heroFailed}
			<img
				src={heroUrl}
				alt=""
				draggable="false"
				class="mob-ambient-drift size-full scale-[1.32] object-cover blur-[64px] saturate-[1.55] opacity-48 dark:opacity-78"
			/>
		{:else}
			<div class="mob-ambient-drift size-full opacity-55 dark:opacity-80" style:background={imm.fallbackArtBg}></div>
		{/if}
		<div
			class="absolute inset-0"
			style:background={mobileDark.dark
				? `linear-gradient(180deg, hsl(${hue} 28% 8% / 0.12) 0%, hsl(${hue} 26% 8% / 0.48) 54%, var(--mob-bg-canvas) 100%)`
				: `linear-gradient(180deg, rgba(255,255,255,0.16) 0%, rgba(248,248,250,0.58) 56%, var(--mob-bg-canvas) 100%)`}
		></div>
	</div>

	<!-- Floating Translucent Overlay Topbar (< and •••) -->
	<header class="pointer-events-none absolute inset-x-0 top-0 z-30 px-3 pt-[max(0.25rem,env(safe-area-inset-top,0px))]">
		<div class="flex h-[44px] items-center justify-between">
			<button
				type="button"
				onclick={goBack}
				aria-label={t('nav.back')}
				class="mob-glass-pill pointer-events-auto grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="caret-left-bold" size={20} />
			</button>

			<button
				type="button"
				onclick={openArtistMenu}
				aria-label={t('common.moreOptions')}
				aria-haspopup="menu"
				data-mobile-artist-more
				class="mob-glass-pill pointer-events-auto grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="dots-three-bold" size={20} />
			</button>
		</div>
	</header>

	<!-- Layer 2: Zero-Cropping HD Artist Stage (1:1 edge-to-edge or natural 16:9 wide banner with center-25% framing) -->
	<div
		data-mobile-uncropped-stage={heroShape}
		class={[
			'mob-hero-bottom-melt relative z-10 w-full overflow-hidden',
			heroShape === 'wide'
				? 'min-h-[224px] max-h-[60dvh] pt-[max(0px,env(safe-area-inset-top,0px))]'
				: 'aspect-square max-h-[62dvh]'
		]}
		style:aspect-ratio={heroShape === 'wide' ? `${Math.min(2.25, Math.max(1.24, heroRatio))}` : undefined}
	>
		{#if heroUrl && !heroFailed}
			<img
				src={heroUrl}
				alt=""
				draggable="false"
				use:observeHeroImg
				onload={(e) => syncHeroAspect(e.currentTarget as HTMLImageElement)}
				onerror={() => (heroFailed = true)}
				class={[
					'size-full',
					heroShape === 'wide'
						? 'object-contain object-[center_25%]'
						: heroShape === 'portrait'
							? 'object-contain object-center'
							: 'object-cover object-center [@media(max-height:500px)]:object-contain'
				]}
			/>
		{:else}
			<div class="size-full" style:background={imm.fallbackArtBg}></div>
		{/if}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-x-0 top-0 h-20"
			style:background={mobileDark.dark
				? 'linear-gradient(180deg, rgba(8,8,12,0.38) 0%, transparent 100%)'
				: 'linear-gradient(180deg, rgba(255,255,255,0.36) 0%, transparent 100%)'}
		></div>
	</div>

	<div class="relative z-20 -mt-3">
		<!-- Centered Artist Name & Stats/Subtitle -->
		<div class="px-5 text-center">
			<h1 class="text-[30px] font-bold leading-[1.12] tracking-[-0.025em] text-[var(--mob-ink-primary)] break-words">
				{title}
			</h1>
			<p class="mt-1.5 text-[14px] font-medium text-[var(--mob-ink-secondary)]">
				{stats || t('kind.artist')}
			</p>
		</div>

		<!-- Centered Action Cluster: [Shuffle 46px] [Écouter 148x48] [+ 46px] -->
		<div class="mt-5 flex items-center justify-center gap-3.5 px-5">
			<button
				type="button"
				disabled={tracks.length === 0}
				onclick={onshuffle}
				aria-label={t('collection.shuffle')}
				class="mob-glass-pill grid size-[46px] shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] disabled:opacity-40 active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="shuffle-bold" size={19} />
			</button>

			<button
				type="button"
				disabled={tracks.length === 0}
				onclick={onplay}
				class="flex h-[48px] w-[148px] shrink-0 items-center justify-center gap-2 rounded-full bg-[var(--mob-play-cta-bg)] text-[15px] font-semibold text-[var(--mob-play-cta-ink)] shadow-md disabled:opacity-40 active:scale-95 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="play-fill" size={18} />
				<span>{t('mobile.listen')}</span>
			</button>

			<button
				type="button"
				disabled={subBusy}
				onclick={handlePlusAction}
				aria-label={isSubscribed ? t('mobile.actions.unfollowArtist') : t('mobile.actions.followArtist')}
				aria-pressed={isSubscribed}
				data-artist-follow-btn
				class={[
					'mob-glass-pill grid size-[46px] shrink-0 place-items-center rounded-full transition-colors disabled:opacity-50 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
					isSubscribed ? 'text-[var(--mob-accent-success)]' : 'text-[var(--mob-ink-primary)]',
					subPop && 'mob-check-pop'
				]}
			>
				<PhosphorIcon name={isSubscribed ? 'check-bold' : 'plus-bold'} size={19} />
			</button>
		</div>

		<!-- Optional Editorial Bio Blurb (12px) -->
		{#if description}
			<button
				type="button"
				onclick={() => (blurbExpanded = !blurbExpanded)}
				class="mt-4 block w-full px-6 text-center text-[12px] leading-relaxed text-[var(--mob-ink-secondary)]"
			>
				<span class={blurbExpanded ? '' : 'line-clamp-2'}>{description}</span>
			</button>
		{/if}

		<!-- Popular Tracks & Discography Carousels -->
		<div class="mt-6 space-y-6">
			{#if visibleTracks.length > 0}
				<section class="px-3">
					<div class="mb-2 flex items-center justify-between px-1">
						<h2 class="text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
							{t('artist.popular')}
						</h2>
						{#if tracks.length > 5 || hasMore}
							<button
								type="button"
								onclick={toggleSeeAll}
								class="min-h-11 px-2 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
							>
								{showAllTracks ? t('common.close') : t('mobile.seeAll')}
							</button>
						{/if}
					</div>

					<div class="divide-y divide-[var(--mob-border-hairline)]">
						{#each visibleTracks as track, i (track.id + ':' + i)}
							<MobileTrackRow
								{track}
								index={i}
								action="heart"
								onplay={() => player.play(tracks, i)}
							/>
						{/each}
					</div>
				</section>
			{/if}

			{#each shelves as shelf, sIdx (shelf.title + ':' + sIdx)}
				{#if shelf.tracks?.length}
					<section class="px-3">
						<h2 class="mb-2 px-1 text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
							{shelf.title}
						</h2>
						<div class="divide-y divide-[var(--mob-border-hairline)]">
							{#each shelf.tracks as track, i (track.id + ':' + i)}
								<MobileTrackRow
									{track}
									index={i}
									action="heart"
									onplay={() => player.play(shelf.tracks ?? [], i)}
								/>
							{/each}
						</div>
					</section>
				{:else if shelf.tiles.length > 0}
					<section class="space-y-3">
						<h2 class="px-4 text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
							{shelf.title}
						</h2>
						<div class="flex gap-3 overflow-x-auto px-4 no-scrollbar">
							{#each shelf.tiles as tile, tIdx (tile.kind + ':' + tile.id + ':' + tIdx)}
								{@const href = tileHref(tile)}
								{@const round = tile.kind === 'artist'}
								<!-- svelte-ignore a11y_no_static_element_interactions -->
								<div
									data-mob-card
									oncontextmenu={(e) => openTileSheet(tile, e)}
									class="relative flex w-[122px] shrink-0 flex-col gap-2"
								>
									{#if round}
										<Cover
											hue={tile.hue}
											mosaic={tile.mosaic}
											src={tile.cover}
											px={260}
											round
											class="size-[122px] rounded-full"
										/>
									{:else}
										<MobileQuickPlayCover
											hue={tile.hue}
											mosaic={tile.mosaic}
											src={tile.cover}
											px={260}
											downloaded={offline.collectionStatus(tile.id).state === 'downloaded'}
											playLabel={t('common.playTitle', { title: tile.title })}
											onquickplay={() => void playTile(tile)}
											class="size-[122px]"
										/>
									{/if}
									<div class={['min-w-0 px-0.5', round && 'text-center']}>
										<a
											href={href ?? '#'}
											onclick={(e) => {
												if (!href) {
													e.preventDefault();
													void playTile(tile);
												}
											}}
											class="block truncate text-[13px] font-semibold text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[16px] after:content-[''] active:opacity-80"
										>
											{tile.title}
										</a>
										{#if tile.subtitle}
											<p class="mt-0.5 truncate text-[11px] text-[var(--mob-ink-secondary)]">{tile.subtitle}</p>
										{/if}
									</div>
								</div>
							{/each}
						</div>
					</section>
				{/if}
			{/each}

			{#if visibleTracks.length === 0 && shelves.length === 0}
				<p class="px-6 py-10 text-center text-[14px] text-[var(--mob-ink-secondary)]">
					{needle ? t('artist.noMatch', { q: needle }) : t('collection.mobileEmpty')}
				</p>
			{/if}
		</div>
	</div>
</div>

<style>
	.mob-hero-bottom-melt {
		-webkit-mask-image: linear-gradient(180deg, #000 0%, #000 78%, rgba(0, 0, 0, 0.5) 90%, transparent 100%);
		mask-image: linear-gradient(180deg, #000 0%, #000 78%, rgba(0, 0, 0, 0.5) 90%, transparent 100%);
	}
	.mob-wallpaper-mask {
		-webkit-mask-image: linear-gradient(180deg, #000 0%, #000 54%, rgba(0, 0, 0, 0.45) 80%, transparent 100%);
		mask-image: linear-gradient(180deg, #000 0%, #000 54%, rgba(0, 0, 0, 0.45) 80%, transparent 100%);
	}
	@keyframes mobAmbientDrift {
		0% {
			transform: translate3d(-2%, -1.5%, 0) scale(1.32);
		}
		100% {
			transform: translate3d(2.5%, 2%, 0) scale(1.4);
		}
	}
	.mob-ambient-drift {
		animation: mobAmbientDrift 22s ease-in-out infinite alternate;
		will-change: transform;
	}
	@media (prefers-reduced-motion: reduce) {
		.mob-ambient-drift {
			animation: none;
		}
	}
</style>
