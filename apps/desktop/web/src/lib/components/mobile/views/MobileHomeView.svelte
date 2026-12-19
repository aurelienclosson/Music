<!--
  Mobile Home Discovery View (< 768px or height < 500px).
  Renders the uncropped 1:1 1200x1200 HD Hero card over a living blurred cover-aura backdrop,
  156px rounded-18px recently played carousel, and liked/random quick-pick track list.
-->
<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import MobileQuickPlayCover from '#lib/components/mobile/ui/MobileQuickPlayCover.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { api, type MoreView, type PageView, type ShelfView } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { coverSrc, hiResCover } from '#lib/shared/catalog.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { openMobileTileActions } from '#lib/mobile/tileActions.ts';
	import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
	import type { Tile, Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { shelfPage } from '#lib/shared/shelfPage.svelte.ts';

	interface HeroSlide {
		id: string;
		title: string;
		subtitle: string;
		hue: number;
		cover?: string;
		href: string | null;
		tile?: Tile;
		track?: Track;
	}

	let {
		view,
		status,
		loadingMore = false,
		moreError = false,
		onretry,
		onloadmore
	}: {
		view: MoreView | null;
		status: 'loading' | 'ready' | 'error';
		loadingMore?: boolean;
		moreError?: boolean;
		onretry: () => void;
		onloadmore: () => void;
	} = $props();

	// Stable per-mount seed so "Sélection aléatoire" on unsigned launch stays consistent.
	const sessionSeed = (Math.floor(Math.random() * 0x7ffffffe) + 1) >>> 0;

	let likedTracks = $state.raw<Track[]>([]);
	let discoveryView = $state.raw<MoreView | null>(api.getCached<MoreView>('browse:explore') ?? null);
	let chartsView = $state.raw<MoreView | null>(api.getCached<MoreView>('browse:charts') ?? null);
	let discoveryLoading = $state(false);
	let heroIndex = $state(0);
	let heroTouchStart: { x: number; y: number } | null = null;
	let heroImgFailed = $state<Record<string, boolean>>({});

	function seededShuffle<T>(items: T[], seed: number): T[] {
		const out = [...items];
		let s = seed || 1;
		for (let i = out.length - 1; i > 0; i--) {
			s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
			const j = s % (i + 1);
			[out[i], out[j]] = [out[j], out[i]];
		}
		return out;
	}

	function uniqueTracksList(list: Track[]): Track[] {
		const seen = new Set<string>();
		const out: Track[] = [];
		for (const tr of list) {
			if (!seen.has(tr.id)) {
				seen.add(tr.id);
				out.push(tr);
			}
		}
		return out;
	}

	function uniqueTilesList(list: Tile[]): Tile[] {
		const seen = new Set<string>();
		const out: Tile[] = [];
		for (const tl of list) {
			const key = `${tl.kind}:${tl.id}`;
			if (!seen.has(key)) {
				seen.add(key);
				out.push(tl);
			}
		}
		return out;
	}

	function extractTracksFromView(v: MoreView | null): Track[] {
		if (!v) return [];
		const out: Track[] = [...v.tracks];
		for (const shelf of v.shelves) {
			if (shelf.tracks) out.push(...shelf.tracks);
			for (const tl of shelf.tiles) {
				if (tl.track) out.push(tl.track);
			}
		}
		return uniqueTracksList(out);
	}

	// Load liked tracks for signed-in home section
	$effect(() => {
		if (!auth.signedIn) {
			likedTracks = [];
			return;
		}
		const cached = api.getCached<PageView>('page:playlist:LM');
		if (cached?.tracks.length) {
			likedTracks = membership.reconcile('LM', cached.tracks, 'newest-first').slice(0, 12);
			return;
		}
		const ctl = new AbortController();
		api
			.page('playlist', 'LM', ctl.signal)
			.then((res) => {
				if (ctl.signal.aborted) return;
				const rec = membership.reconcile('LM', res.tracks, 'newest-first');
				membership.seed('LM', rec.map((tr) => tr.id));
				likedTracks = rec.slice(0, 12);
			})
			.catch(() => {});
		return () => ctl.abort();
	});

	let seenLikedEdit = untrack(() => membership.last?.seq ?? 0);
	$effect(() => {
		const edit = membership.last;
		if (!edit || edit.seq <= seenLikedEdit) return;
		seenLikedEdit = edit.seq;
		if (!auth.signedIn || playlistKey(edit.playlist) !== 'LM') return;
		if (edit.add) {
			if (!likedTracks.some((x) => x.id === edit.track.id)) {
				likedTracks = [edit.track, ...likedTracks].slice(0, 12);
			}
		} else {
			likedTracks = likedTracks.filter((x) => x.id !== edit.track.id);
		}
	});

	const homeTracks = $derived(extractTracksFromView(view));
	const homeShelves = $derived(view?.shelves ?? []);
	const homeTiles = $derived(uniqueTilesList(homeShelves.flatMap((s) => s.tiles)));

	// Fetch public discovery fallback when unsigned home has sparse tracks/shelves
	$effect(() => {
		const needFallback = !auth.signedIn && homeTracks.length === 0;
		if (!needFallback) return;
		const ctl = new AbortController();
		discoveryLoading = true;
		const jobs: Promise<void>[] = [];

		if (!discoveryView) {
			const cached = api.getCached<MoreView>('browse:explore');
			if (cached) {
				discoveryView = cached;
			} else {
				jobs.push(
					api
						.browse('explore', ctl.signal)
						.then((res) => {
							if (!ctl.signal.aborted) discoveryView = res;
						})
						.catch(() => {})
				);
			}
		}
		if (!chartsView) {
			const cached = api.getCached<MoreView>('browse:charts');
			if (cached) {
				chartsView = cached;
			} else {
				jobs.push(
					api
						.browse('charts', ctl.signal)
						.then((res) => {
							if (!ctl.signal.aborted) chartsView = res;
						})
						.catch(() => {})
				);
			}
		}

		if (jobs.length === 0) {
			discoveryLoading = false;
			return () => ctl.abort();
		}

		void Promise.all(jobs).finally(() => {
			if (!ctl.signal.aborted) discoveryLoading = false;
		});
		return () => ctl.abort();
	});

	const fallbackDiscoveryTracks = $derived(
		uniqueTracksList([...extractTracksFromView(chartsView), ...extractTracksFromView(discoveryView)])
	);

	const allTracks = $derived(uniqueTracksList([...homeTracks, ...fallbackDiscoveryTracks]));

	const discoveryFallbackTiles = $derived(
		uniqueTilesList([
			...(chartsView?.shelves.flatMap((s) => s.tiles) ?? []),
			...(discoveryView?.shelves.flatMap((s) => s.tiles) ?? [])
		])
	);

	const featuredTiles = $derived.by(() => {
		const primary = homeTiles.filter((tl) => tl.kind === 'album' || tl.kind === 'playlist' || tl.kind === 'artist');
		if (primary.length > 0) return primary.slice(0, 14);
		return discoveryFallbackTiles
			.filter((tl) => tl.kind === 'album' || tl.kind === 'playlist' || tl.kind === 'artist')
			.slice(0, 14);
	});

	const primaryTrackList = $derived.by(() => {
		if (auth.signedIn && likedTracks.length > 0) return likedTracks.slice(0, 10);
		if (!auth.signedIn) return seededShuffle(allTracks, sessionSeed).slice(0, 10);
		return allTracks.slice(0, 10);
	});

	const primaryTrackHeading = $derived(
		!auth.signedIn
			? t('mobile.randomSelection')
			: likedTracks.length > 0
				? t('library.liked')
				: t('home.quick')
	);

	// Validated Penpot N01 Editorial Hero Card slides ("POUR VOUS CE SOIR", up to 4 slides)
	const heroSlides = $derived.by<HeroSlide[]>(() => {
		const collectionTiles = featuredTiles.filter((tl) => tl.kind === 'playlist' || tl.kind === 'album');
		const sourceTiles = collectionTiles.length > 0 ? collectionTiles : featuredTiles;
		if (sourceTiles.length > 0) {
			return sourceTiles.slice(0, 4).map((tl) => ({
				id: `${tl.kind}:${tl.id}`,
				title: tl.title,
				subtitle: tl.subtitle || t('home.featured'),
				hue: tl.hue,
				cover: tl.cover,
				href: tileHref(tl) ?? null,
				tile: tl
			}));
		}
		return primaryTrackList.slice(0, 4).map((tr) => ({
			id: `track:${tr.id}`,
			title: tr.title,
			subtitle: tr.artist,
			hue: tr.hue,
			cover: offline.getTrack(tr.id)?.cover ?? tr.cover,
			href: null,
			track: tr
		}));
	});

	$effect(() => {
		if (heroIndex >= heroSlides.length && heroSlides.length > 0) {
			heroIndex = 0;
		}
	});

	const currentHero = $derived(heroSlides[heroIndex] ?? null);

	// First carousel ("Écoutés récemment" / first home shelf tiles)
	const recentTiles = $derived.by(() => {
		const heroIds = new Set(heroSlides.map((h) => h.id));
		const rest = featuredTiles.filter((tl) => !heroIds.has(`${tl.kind}:${tl.id}`));
		return (rest.length >= 3 ? rest : featuredTiles).slice(0, 12);
	});

	const secondaryShelves = $derived<ShelfView[]>(
		homeShelves.filter((s) => s.tiles.length > 0).slice(1, 7)
	);

	function onHeroTouchStart(e: TouchEvent) {
		if (e.touches.length !== 1) return;
		heroTouchStart = { x: e.touches[0].clientX, y: e.touches[0].clientY };
	}

	function onHeroTouchEnd(e: TouchEvent) {
		if (!heroTouchStart || e.changedTouches.length !== 1 || heroSlides.length < 2) {
			heroTouchStart = null;
			return;
		}
		const dx = e.changedTouches[0].clientX - heroTouchStart.x;
		const dy = e.changedTouches[0].clientY - heroTouchStart.y;
		heroTouchStart = null;
		if (Math.abs(dx) > 40 && Math.abs(dx) > Math.abs(dy) * 1.2) {
			heroIndex = (heroIndex + (dx < 0 ? 1 : heroSlides.length - 1)) % heroSlides.length;
		}
	}

	function playHero(slide: HeroSlide, e?: MouseEvent) {
		e?.stopPropagation();
		if (slide.tile) {
			void playTile(slide.tile);
		} else if (slide.track) {
			const idx = primaryTrackList.findIndex((x) => x.id === slide.track!.id);
			player.play(primaryTrackList, idx >= 0 ? idx : 0);
		}
	}

	function openOrPlayTile(tile: Tile) {
		if (tile.kind === 'track') {
			void playTile(tile);
		}
	}
</script>

{#snippet penpotTile(tile: Tile)}
	{@const href = tileHref(tile)}
	{@const round = tile.kind === 'artist'}
	{#if href}
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			data-mob-card
			oncontextmenu={(e) => openMobileTileActions(tile, e)}
			class="group relative flex w-[156px] shrink-0 flex-col gap-2 rounded-[18px]"
		>
			{#if round}
				<Cover
					hue={tile.hue}
					mosaic={tile.mosaic}
					src={tile.cover}
					px={320}
					round
					class="size-[156px] rounded-full shadow-sm"
				/>
			{:else}
				<MobileQuickPlayCover
					hue={tile.hue}
					mosaic={tile.mosaic}
					src={tile.cover}
					px={320}
					downloaded={offline.collectionStatus(tile.id).state === 'downloaded'}
					playLabel={t('common.playTitle', { title: tile.title })}
					onquickplay={() => void playTile(tile)}
					class="size-[156px] rounded-[18px] shadow-sm"
				/>
			{/if}
			<div class={['min-w-0 px-0.5', round && 'text-center']}>
				<a
					{href}
					class="block truncate text-[14px] font-semibold leading-tight text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[18px] after:content-[''] active:opacity-80 focus-visible:after:ring-2 focus-visible:after:ring-[var(--mob-accent-crimson)]"
				>
					{tile.title}
				</a>
				{#if tile.subtitle}
					<p class="mt-0.5 truncate text-[12px] leading-tight text-[var(--mob-ink-secondary)]">
						{tile.subtitle}
					</p>
				{/if}
			</div>
		</div>
	{:else}
		<button
			type="button"
			data-mob-card
			onclick={() => openOrPlayTile(tile)}
			oncontextmenu={(e) => openMobileTileActions(tile, e)}
			class="group flex w-[156px] shrink-0 flex-col gap-2 rounded-[18px] text-left outline-none active:opacity-80 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
		>
			<Cover
				hue={tile.hue}
				mosaic={tile.mosaic}
				src={tile.cover}
				px={320}
				{round}
				class={`size-[156px] shadow-sm ${round ? 'rounded-full' : 'rounded-[18px]'}`}
			/>
			<div class="min-w-0 px-0.5">
				<p class="truncate text-[14px] font-semibold leading-tight text-[var(--mob-ink-primary)]">
					{tile.title}
				</p>
				{#if tile.subtitle}
					<p class="mt-0.5 truncate text-[12px] leading-tight text-[var(--mob-ink-secondary)]">
						{tile.subtitle}
					</p>
				{/if}
			</div>
		</button>
	{/if}
{/snippet}

<div class="mob-page-in min-w-0 pb-6 text-[var(--mob-ink-primary)]" data-mobile-home>
	{#if status === 'loading' && !view}
		<div class="space-y-6 px-4 pt-2" role="status" aria-label={t('common.loading')}>
			<div class="h-[296px] w-full animate-pulse rounded-[24px] bg-[var(--mob-bg-surface)]"></div>
			<div class="space-y-3">
				<div class="h-5 w-44 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
				<div class="flex gap-3.5 overflow-hidden">
					{#each [0, 1, 2] as i (i)}
						<div class="w-[156px] shrink-0 space-y-2">
							<div class="size-[156px] animate-pulse rounded-[18px] bg-[var(--mob-bg-surface)]"></div>
							<div class="h-3.5 w-28 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
						</div>
					{/each}
				</div>
			</div>
		</div>
	{:else if status === 'error' && !view}
		<EmptyState title={t('page.error.title')} description={t('page.error.hint')}>
			{#snippet icon()}<PhosphorIcon name="compass-fill" size={24} />{/snippet}
			{#snippet action()}
				<button
					type="button"
					onclick={onretry}
					class="inline-flex min-h-11 items-center rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-95"
				>
					{t('common.retry')}
				</button>
			{/snippet}
		</EmptyState>
	{:else}
		<div class="space-y-7 pt-2">
			<!-- Validated Penpot N01 Editorial Hero Card ("POUR VOUS CE SOIR") with Uncropped 1:1 HD Focal Cover -->
			{#if currentHero}
				{@const heroUrl = currentHero.cover ? (hiResCover(currentHero.cover, 1200) ?? coverSrc(currentHero.cover, 720)) : undefined}
				<section class="px-4" aria-label={t('mobile.home.forYouTonight')} data-mobile-hero>
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<div
						ontouchstart={onHeroTouchStart}
						ontouchend={onHeroTouchEnd}
						ontouchcancel={() => (heroTouchStart = null)}
						oncontextmenu={(e) => {
							if (currentHero.tile) openMobileTileActions(currentHero.tile, e);
						}}
						class="relative min-h-[264px] w-full overflow-hidden rounded-[24px] shadow-[0_14px_34px_-12px_rgba(0,0,0,0.45)]"
						style:background="linear-gradient(145deg, hsl({currentHero.hue} 60% 34%), hsl({(currentHero.hue + 38) % 360} 52% 16%))"
					>
						{#key currentHero.id}
							{#if heroUrl && !heroImgFailed[currentHero.id]}
								<img
									src={heroUrl}
									alt=""
									draggable="false"
									onerror={() => {
										heroImgFailed = { ...heroImgFailed, [currentHero.id]: true };
									}}
									class="mob-cover-in pointer-events-none absolute inset-0 size-full scale-[1.3] object-cover object-center blur-[38px] saturate-[1.55] opacity-85"
								/>
							{/if}
						{/key}

						<!-- Editorial atmospheric scrim -->
						<div
							aria-hidden="true"
							class="pointer-events-none absolute inset-0"
							style="background: linear-gradient(180deg, rgba(11,11,15,0.12) 0%, rgba(11,11,15,0.34) 48%, rgba(11,11,15,0.84) 100%);"
						></div>

						<div class="relative z-10 flex min-h-[264px] flex-col justify-between gap-4 p-5">
							<div class="flex items-start justify-between gap-3.5">
								<div class="min-w-0 flex-1 pt-1">
									<p class="text-[11px] font-bold tracking-[0.11em] text-white/78 uppercase">
										{t('mobile.home.forYouTonight')}
									</p>
									{#if currentHero.href}
										<a
											href={currentHero.href}
											class="mt-1.5 line-clamp-3 block text-[24px] leading-[1.12] font-bold tracking-[-0.025em] text-white outline-none after:absolute after:inset-0 after:z-0 after:content-[''] active:opacity-85"
										>
											{currentHero.title}
										</a>
									{:else}
										<h2 class="mt-1.5 line-clamp-3 text-[24px] leading-[1.12] font-bold tracking-[-0.025em] text-white">
											{currentHero.title}
										</h2>
									{/if}
									{#if currentHero.subtitle}
										<p class="mt-1.5 line-clamp-2 text-[13px] font-medium text-white/80">
											{currentHero.subtitle}
										</p>
									{/if}
								</div>

								{#if heroUrl && !heroImgFailed[currentHero.id]}
									<div
										data-mobile-hero-uncropped
										class="pointer-events-none size-[108px] shrink-0 overflow-hidden rounded-[18px] shadow-[0_14px_30px_-8px_rgba(0,0,0,0.55)] ring-1 ring-white/16"
									>
										<img
											src={heroUrl}
											alt=""
											draggable="false"
											class="size-full object-cover object-center"
										/>
									</div>
								{/if}
							</div>

							<div class="relative z-10 flex items-center justify-between gap-3">
								<button
									type="button"
									onclick={(e) => playHero(currentHero, e)}
									class="inline-flex h-10 items-center justify-center gap-2 rounded-full bg-white px-5 text-[14px] font-semibold text-[#111116] shadow-md transition-transform active:scale-95 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
								>
									<PhosphorIcon name="play-fill" size={14} class="translate-x-[0.5px]" />
									<span>{t('mobile.listen')}</span>
								</button>

								{#if heroSlides.length > 1}
									<div class="flex items-center gap-1.5" role="tablist" aria-label={t('home.featured')}>
										{#each heroSlides as slide, idx (slide.id)}
											<button
												type="button"
												role="tab"
												aria-selected={idx === heroIndex}
												aria-label={slide.title}
												onclick={(e) => {
													e.stopPropagation();
													heroIndex = idx;
												}}
												class={[
													'h-1.5 rounded-full transition-all duration-200',
													idx === heroIndex ? 'w-5 bg-white' : 'w-1.5 bg-white/40'
												]}
											></button>
										{/each}
									</div>
								{/if}
							</div>
						</div>
					</div>
				</section>
			{/if}

			<!-- Validated Penpot N01 Carousel: "Écoutés récemment ›" with large 156px rounded-[18px] cards -->
			{#if recentTiles.length > 0}
				<section class="space-y-3" aria-label={t('mobile.home.recentlyPlayed')}>
					<div class="flex items-center justify-between px-4">
						<a
							href="/history"
							class="inline-flex items-center gap-1 text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)] active:opacity-75"
						>
							<span>{t('mobile.home.recentlyPlayed')}</span>
							<PhosphorIcon name="caret-right-bold" size={16} class="text-[var(--mob-ink-muted)]" />
						</a>
					</div>
					<div class="flex gap-3.5 overflow-x-auto px-4 no-scrollbar">
						{#each recentTiles as tile (tile.kind + ':' + tile.id)}
							{@render penpotTile(tile)}
						{/each}
					</div>
				</section>
			{/if}

			<!-- Primary Track List: "Titres aimés" (signed-in) or "Sélection aléatoire" (unsigned) -->
			{#if primaryTrackList.length > 0}
				<section class="px-3">
					<div class="mb-1.5 flex items-center justify-between px-1">
						<h2 class="text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
							{primaryTrackHeading}
						</h2>
						{#if auth.signedIn && likedTracks.length > 0}
							<a
								href="/songs"
								class="inline-flex min-h-11 items-center px-1 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
							>
								{t('mobile.seeAll')}
							</a>
						{:else}
							<button
								type="button"
								onclick={() => player.play(primaryTrackList, 0)}
								class="inline-flex min-h-11 items-center px-1 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
							>
								{t('common.playAll')}
							</button>
						{/if}
					</div>
					<div class="divide-y divide-[var(--mob-border-hairline)]">
						{#each primaryTrackList as track, i (track.id + ':' + i)}
							<MobileTrackRow
								{track}
								index={i}
								action="heart"
								onplay={() => player.play(primaryTrackList, i)}
							/>
						{/each}
					</div>
				</section>
			{:else if discoveryLoading}
				<div class="space-y-3 px-4" role="status" aria-label={t('common.loading')}>
					<div class="h-5 w-44 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
					{#each [0, 1, 2, 3] as i (i)}
						<div class="flex h-14 items-center gap-3">
							<div class="size-10 animate-pulse rounded-[10px] bg-[var(--mob-bg-surface)]"></div>
							<div class="flex-1 space-y-1.5">
								<div class="h-3.5 w-2/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
								<div class="h-2.5 w-1/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
							</div>
						</div>
					{/each}
				</div>
			{/if}

			<!-- Remaining Clean Home Carousels (Penpot 156px rhythm) -->
			{#each secondaryShelves as shelf, sIdx (shelf.title + ':' + sIdx)}
				<section class="space-y-3">
					<div class="flex items-center justify-between gap-2 px-4">
						<h2 class="min-w-0 truncate text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
							{shelf.title}
						</h2>
						{#if shelf.tiles.length > 12}
							<button
								type="button"
								onclick={() => {
									shelfPage.open(shelf);
									void goto('/shelf');
								}}
								class="inline-flex min-h-11 shrink-0 items-center px-1 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
							>
								{t('mobile.seeAll')}
							</button>
						{/if}
					</div>
					<div class="flex gap-3.5 overflow-x-auto px-4 no-scrollbar">
						{#each shelf.tiles.slice(0, 12) as tile, tIdx (tile.kind + ':' + tile.id + ':' + tIdx)}
							{@render penpotTile(tile)}
						{/each}
					</div>
				</section>
			{/each}

			{#if featuredTiles.length === 0 && primaryTrackList.length === 0 && secondaryShelves.length === 0 && !discoveryLoading}
				<EmptyState title={t('home.empty.title')} description={t('home.empty.hint')}>
					{#snippet icon()}<PhosphorIcon name="compass-fill" size={24} />{/snippet}
					{#snippet action()}
						<button
							type="button"
							onclick={onretry}
							class="inline-flex min-h-11 items-center rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-95"
						>
							{t('common.retry')}
						</button>
						<a
							href="/explore"
							class="inline-flex min-h-11 items-center rounded-full bg-[var(--mob-bg-surface)] px-6 text-[14px] font-semibold text-[var(--mob-ink-primary)] active:scale-95"
						>
							{t('nav.explore')}
						</a>
					{/snippet}
				</EmptyState>
			{/if}

			<InfiniteScroll hasMore={Boolean(view?.continuation)} loading={loadingMore} error={moreError} {onloadmore} />
		</div>
	{/if}
</div>
