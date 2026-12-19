<!--
  Desktop v3 Explore View ("Think Different · Le Sanctuaire Sonore" — Penpot N02 v3 · Explorer).
  Implements pure typographic category tabs, 3 wide photographic editorial banners (zero rainbow
  gradient cards), and the ~58%/~42% editorial split ("Sorties remarquées ›" + "Podcasts du moment"
  on the left, "Tendances" 1..5 numbered chart rows on the right).
-->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { ChevronRight } from '#lib/icons/index.ts';
	import DesktopEditorialCard from '#lib/components/desktop/views/DesktopEditorialCard.svelte';
	import DesktopEditorialTrackRow from '#lib/components/desktop/views/DesktopEditorialTrackRow.svelte';
	import DesktopMoodTabs, { type DesktopTabItem } from '#lib/components/desktop/views/DesktopMoodTabs.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import { api, type MoreView, type ShelfView } from '#lib/shared/api.ts';
	import { hiResCover } from '#lib/shared/catalog.ts';
	import { i18n, t, type Key } from '#lib/shared/i18n.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { tileMenu } from '#lib/shared/menus.ts';
	import type { Tile, Track } from '#lib/shared/mock.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { shelfPage } from '#lib/shared/shelfPage.svelte.ts';

	type ExploreTabId = 'featured' | 'new' | 'charts' | 'podcasts' | 'moods';

	let {
		view,
		status,
		hasContent = false,
		loadingMore = false,
		moreError = false,
		onretry,
		onloadmore
	}: {
		view: MoreView | null;
		status: 'loading' | 'ready' | 'error';
		hasContent?: boolean;
		loadingMore?: boolean;
		moreError?: boolean;
		onretry: () => void;
		onloadmore: () => void;
	} = $props();

	let activeTab = $state<ExploreTabId>('featured');
	let newView = $state.raw<MoreView | null>(api.getCached<MoreView>('browse:new') ?? null);
	let chartsView = $state.raw<MoreView | null>(api.getCached<MoreView>('browse:charts') ?? null);
	let podcastsView = $state.raw<MoreView | null>(api.getCached<MoreView>('browse:podcasts') ?? null);

	// Warm & subscribe to New Releases, Charts, and Podcasts so banners, Notable Releases, Podcasts, and Trending rows stay populated with real catalog imagery.
	$effect(() => {
		void i18n.locale;
		const ctl = new AbortController();
		const unsubNew = api.subscribe<MoreView>('browse:new', (v) => (newView = v));
		const unsubCharts = api.subscribe<MoreView>('browse:charts', (v) => (chartsView = v));
		const unsubPodcasts = api.subscribe<MoreView>('browse:podcasts', (v) => (podcastsView = v));

		newView = api.getCached<MoreView>('browse:new') ?? null;
		chartsView = api.getCached<MoreView>('browse:charts') ?? null;
		podcastsView = api.getCached<MoreView>('browse:podcasts') ?? null;

		if (!newView) {
			void api
				.browse('new', ctl.signal)
				.then((v) => {
					if (!ctl.signal.aborted) newView = v;
				})
				.catch(() => {});
		}
		if (!chartsView) {
			void api
				.browse('charts', ctl.signal)
				.then((v) => {
					if (!ctl.signal.aborted) chartsView = v;
				})
				.catch(() => {});
		}
		if (!podcastsView) {
			void api
				.browse('podcasts', ctl.signal)
				.then((v) => {
					if (!ctl.signal.aborted) podcastsView = v;
				})
				.catch(() => {});
		}

		return () => {
			ctl.abort();
			unsubNew();
			unsubCharts();
			unsubPodcasts();
		};
	});

	const categoryTabs = $derived<DesktopTabItem<ExploreTabId>[]>([
		{ id: 'featured', label: t('home.featured') },
		{ id: 'new', label: t('explore.new') },
		{ id: 'charts', label: t('explore.charts') },
		{ id: 'podcasts', label: t('search.tab.podcasts') },
		{ id: 'moods', label: i18n.locale === 'fr' ? 'Ambiances' : 'Moods' }
	]);

	function dedupeTracks(list: Track[]): Track[] {
		const seen = new Set<string>();
		const out: Track[] = [];
		for (const tr of list) {
			if (tr.id && !seen.has(tr.id)) {
				seen.add(tr.id);
				out.push(tr);
			}
		}
		return out;
	}

	function dedupeTiles(list: Tile[]): Tile[] {
		const seen = new Set<string>();
		const out: Tile[] = [];
		for (const tl of list) {
			const key = `${tl.kind}:${tl.id}`;
			if (tl.id && !seen.has(key)) {
				seen.add(key);
				out.push(tl);
			}
		}
		return out;
	}

	function pickBannerArtwork(
		sources: (MoreView | null | undefined)[],
		usedCovers: Set<string>,
		fallbackHue: number
	): { cover?: string; mosaic?: number[]; hue: number } {
		for (const src of sources) {
			if (!src) continue;
			for (const shelf of src.shelves) {
				for (const tl of shelf.tiles) {
					if (tl.cover && !usedCovers.has(tl.cover)) {
						usedCovers.add(tl.cover);
						return { cover: tl.cover, mosaic: tl.mosaic, hue: tl.hue };
					}
				}
				for (const tr of shelf.tracks ?? []) {
					if (tr.cover && !usedCovers.has(tr.cover)) {
						usedCovers.add(tr.cover);
						return { cover: tr.cover, hue: tr.hue };
					}
				}
			}
			for (const tr of src.tracks) {
				if (tr.cover && !usedCovers.has(tr.cover)) {
					usedCovers.add(tr.cover);
					return { cover: tr.cover, hue: tr.hue };
				}
			}
		}
		// Fallback to mosaic tile if running in offline/demo mode without external cover URLs
		for (const src of sources) {
			if (!src) continue;
			for (const shelf of src.shelves) {
				const mosaicTile = shelf.tiles.find((tl) => tl.mosaic && tl.mosaic.length > 0);
				if (mosaicTile) return { mosaic: mosaicTile.mosaic, hue: mosaicTile.hue };
			}
		}
		return { hue: fallbackHue };
	}

	interface EditorialBanner {
		id: 'new' | 'charts' | 'moods';
		href: string;
		selectTab?: ExploreTabId;
		title: string;
		subtitle: string;
		cover?: string;
		mosaic?: number[];
		hue: number;
	}

	const editorialBanners = $derived.by((): EditorialBanner[] => {
		const used = new Set<string>();
		const newArt = pickBannerArtwork([newView, view], used, 224);
		const chartsArt = pickBannerArtwork([chartsView, view], used, 22);
		const moodsArt = pickBannerArtwork([view, podcastsView, newView], used, 198);
		const fr = i18n.locale === 'fr';
		return [
			{
				id: 'new' as const,
				href: '/browse/new',
				title: t('explore.new'),
				subtitle: fr ? 'Sorties de la semaine' : 'Releases of the week',
				...newArt
			},
			{
				id: 'charts' as const,
				href: '/browse/charts',
				title: t('explore.charts'),
				subtitle: fr ? 'Les plus écoutés' : 'Top tracks right now',
				...chartsArt
			},
			{
				id: 'moods' as const,
				href: '/browse/podcasts',
				selectTab: 'moods' as ExploreTabId,
				title: fr ? 'Ambiances & Mix' : 'Moods & Mixes',
				subtitle: fr ? 'Nuit, silence et concentration' : 'Night, calm and focus',
				...moodsArt
			}
		];
	});

	const notableReleases = $derived.by(() => {
		const pool: Tile[] = [];
		for (const src of [newView, view]) {
			if (!src) continue;
			for (const shelf of src.shelves) {
				for (const tl of shelf.tiles) {
					if (
						(tl.kind === 'album' || tl.kind === 'playlist') &&
						!/^(VL)?MPSP/.test(tl.id) &&
						!/podcast/i.test(`${shelf.title} ${tl.subtitle}`)
					) {
						pool.push(tl);
					}
				}
			}
		}
		return dedupeTiles(pool).slice(0, 3);
	});

	const trendingPodcasts = $derived.by(() => {
		const pool: Tile[] = [];
		for (const src of [podcastsView, view]) {
			if (!src) continue;
			for (const shelf of src.shelves) {
				const isPodShelf = /podcast|émission|episode|épisode/i.test(shelf.title);
				for (const tl of shelf.tiles) {
					if (/^(VL)?MPSP|^MPED/.test(tl.id) || isPodShelf) {
						pool.push(tl);
					}
				}
			}
		}
		return dedupeTiles(pool).slice(0, 4);
	});

	const trendingChartTracks = $derived.by(() => {
		const pool: Track[] = [];
		for (const src of [chartsView, view]) {
			if (!src) continue;
			pool.push(...src.tracks);
			for (const shelf of src.shelves) {
				if (shelf.tracks?.length) pool.push(...shelf.tracks);
			}
		}
		return dedupeTracks(pool).slice(0, 5);
	});

	const showcasedIds = $derived(new Set(notableReleases.map((tl) => `${tl.kind}:${tl.id}`)));

	const extraExploreShelves = $derived.by(() => {
		if (!view) return [];
		return view.shelves
			.map((shelf) => ({
				...shelf,
				tiles: shelf.tiles.filter((tl) => !showcasedIds.has(`${tl.kind}:${tl.id}`))
			}))
			.filter((shelf) => (shelf.tracks?.length ?? 0) > 0 || shelf.tiles.length >= 3);
	});

	const moodEntriesKeys: Key[] = [
		'explore.mood.chill',
		'explore.mood.focus',
		'explore.mood.sleep',
		'explore.mood.energy',
		'explore.mood.feelGood',
		'explore.mood.commute',
		'explore.mood.workout',
		'explore.mood.romance',
		'explore.mood.party',
		'explore.genre.electronic',
		'explore.genre.indie',
		'explore.genre.jazz',
		'explore.genre.classical',
		'explore.genre.rock',
		'explore.genre.pop',
		'explore.genre.rnb',
		'explore.genre.lofi',
		'explore.genre.frenchRap'
	];

	const moodCollectionCards = $derived.by(() => {
		const coverPool: string[] = [];
		for (const src of [view, newView, chartsView, podcastsView]) {
			if (!src) continue;
			for (const shelf of src.shelves) {
				for (const tl of shelf.tiles) {
					if (tl.cover && !coverPool.includes(tl.cover)) coverPool.push(tl.cover);
				}
			}
		}
		return moodEntriesKeys.map((key, idx) => ({
			id: key,
			label: t(key),
			cover: coverPool.length > 0 ? coverPool[idx % coverPool.length] : undefined,
			hue: (idx * 37 + 210) % 360
		}));
	});

	const activeSectionView = $derived(
		activeTab === 'new'
			? newView
			: activeTab === 'charts'
				? chartsView
				: activeTab === 'podcasts'
					? podcastsView
					: view
	);

	function openShelfView(shelf: ShelfView) {
		shelfPage.open(shelf);
		void goto('/shelf');
	}

	const notableHeading = $derived(i18n.locale === 'fr' ? 'Sorties remarquées' : 'Notable releases');
	const podcastsHeading = $derived(i18n.locale === 'fr' ? 'Podcasts du moment' : 'Trending podcasts');
	const trendingHeading = $derived(i18n.locale === 'fr' ? 'Tendances' : 'Trending');
</script>

<div class="min-w-0 space-y-9 pb-24">
	<header class="rise flex flex-wrap items-baseline justify-between gap-x-8 gap-y-3 pt-1">
		<h1 class="text-[30px] lg:text-[32px] leading-[1.12] font-extrabold tracking-[-0.03em] text-on-surface">
			{t('nav.explore')}
		</h1>

		<DesktopMoodTabs
			tabs={categoryTabs}
			active={activeTab}
			ariaLabel={t('nav.explore')}
			onselect={(id) => (activeTab = id as ExploreTabId)}
		/>
	</header>

	{#if activeTab === 'featured'}
		<!-- 3 Wide Photographic Editorial Banners with Uncropped 1:1 HD Focal Artwork (Penpot N02 v3) -->
		<div class="rise grid grid-cols-1 gap-5 md:grid-cols-3">
			{#each editorialBanners as banner (banner.id)}
				{@const bannerHdCover = hiResCover(banner.cover, 1200) ?? banner.cover}
				<a
					href={banner.href}
					onclick={(e) => {
						if (banner.selectTab) {
							e.preventDefault();
							activeTab = banner.selectTab;
						}
					}}
					class="group relative block min-h-[164px] lg:min-h-[178px] overflow-hidden rounded-[18px] bg-[#121218] ring-1 ring-on-surface/[0.08] [box-shadow:var(--seaow-shadow-floating)] outline-none transition-transform duration-200 hover:-translate-y-0.5 focus-visible:ring-2 focus-visible:ring-primary"
					style="background-image: linear-gradient(132deg, hsl({banner.hue} 62% 26%) 0%, hsl({(banner.hue + 34) % 360} 52% 15%) 100%)"
				>
					<div class="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden="true">
						<Cover
							hue={banner.hue}
							mosaic={banner.mosaic}
							src={bannerHdCover}
							px={1024}
							class="size-full !rounded-none object-cover scale-[1.28] blur-[38px] saturate-[1.5] opacity-85 transition-transform duration-500 ease-out group-hover:scale-[1.33]"
						/>
					</div>
					<span
						aria-hidden="true"
						class="pointer-events-none absolute inset-0"
						style="background: linear-gradient(180deg, rgba(9, 9, 12, 0.14) 0%, rgba(9, 9, 12, 0.36) 48%, rgba(9, 9, 12, 0.84) 100%)"
					></span>

					<div class="relative z-10 flex h-full min-h-[164px] lg:min-h-[178px] items-center justify-between gap-3.5 p-5 lg:p-6 text-left">
						<div class="flex h-full min-w-0 flex-1 flex-col justify-end self-stretch">
							<span class="block truncate text-[21px] lg:text-[22px] leading-tight font-extrabold tracking-[-0.025em] text-white drop-shadow-xs">
								{banner.title}
							</span>
							<span class="mt-1 block truncate text-[13px] font-medium text-white/82">
								{banner.subtitle}
							</span>
						</div>
						<div class="flex shrink-0 items-center gap-2.5">
							{#if bannerHdCover || (banner.mosaic && banner.mosaic.length > 0)}
								<div
									data-explore-banner-uncropped
									class="size-[78px] lg:size-[90px] shrink-0 overflow-hidden rounded-[14px] shadow-[0_14px_28px_-8px_rgba(0,0,0,0.52)] ring-1 ring-white/15"
								>
									<Cover
										hue={banner.hue}
										mosaic={banner.mosaic}
										src={bannerHdCover}
										px={544}
										class="size-full !rounded-[14px] object-cover transition-transform duration-300 ease-out group-hover:scale-[1.03]"
									/>
								</div>
							{/if}
							<span class="grid size-8 shrink-0 place-items-center rounded-full border border-white/15 bg-black/42 text-white backdrop-blur-md transition-transform duration-200 group-hover:translate-x-0.5 group-hover:bg-white/20">
								<ChevronRight size={15} />
							</span>
						</div>
					</div>
				</a>
			{/each}
		</div>

		{#if status === 'ready' && view}
			<!-- 2-Column Editorial Split (~58% / ~42%) -->
			{#if notableReleases.length > 0 || trendingPodcasts.length > 0 || trendingChartTracks.length > 0}
				<div class="grid grid-cols-1 items-start gap-8 lg:grid-cols-[minmax(0,1.38fr)_minmax(0,1fr)]">
					<div class="min-w-0 space-y-8">
						{#if notableReleases.length > 0}
							<section class="rise min-w-0 space-y-4">
								<div class="flex items-baseline justify-between gap-4">
									<a
										href="/browse/new"
										class="group inline-flex min-w-0 items-center gap-1.5 outline-none focus-visible:text-primary"
									>
										<span class="truncate text-[21px] font-extrabold tracking-[-0.025em] text-on-surface">
											{notableHeading}
										</span>
										<ChevronRight size={18} class="shrink-0 text-on-surface-variant transition-transform duration-150 group-hover:translate-x-0.5" />
									</a>
								</div>

								<div class="grid grid-cols-2 gap-4 sm:grid-cols-3">
									{#each notableReleases as tile, idx (`${tile.kind}:${tile.id}:${idx}`)}
										<DesktopEditorialCard {tile} />
									{/each}
								</div>
							</section>
						{/if}

						{#if trendingPodcasts.length > 0}
							<section class="rise min-w-0 space-y-3.5">
								<div class="flex items-baseline justify-between gap-4">
									<a
										href="/browse/podcasts"
										class="group inline-flex min-w-0 items-center gap-1.5 outline-none focus-visible:text-primary"
									>
										<span class="truncate text-[18.5px] font-bold tracking-[-0.02em] text-on-surface">
											{podcastsHeading}
										</span>
									</a>
								</div>

								<div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
									{#each trendingPodcasts.slice(0, 2) as pod, idx (`${pod.id}:${idx}`)}
										{@const href = tileHref(pod)}
										<!-- svelte-ignore a11y_no_static_element_interactions -->
										<div
											oncontextmenu={(e) => menu.openAt(() => tileMenu(pod), e)}
											class="group relative flex min-w-0 items-center gap-3.5 rounded-[14px] p-1.5 transition-colors duration-150 hover:bg-on-surface/[0.04]"
										>
											<div class="size-16 shrink-0 overflow-hidden rounded-[12px] ring-1 ring-on-surface/[0.08] [box-shadow:var(--seaow-shadow-floating)]">
												<Cover hue={pod.hue} mosaic={pod.mosaic} src={pod.cover} px={160} class="size-full rounded-[12px] transition-transform duration-300 group-hover:scale-[1.03]" />
											</div>
											<div class="min-w-0 flex-1">
												{#if href}
													<a
														{href}
														class="block truncate text-[14.5px] leading-snug font-bold tracking-[-0.01em] text-on-surface outline-none after:absolute after:inset-0 after:rounded-[14px] focus-visible:text-primary"
													>
														{pod.title}
													</a>
												{:else}
													<button
														type="button"
														onclick={() => void playTile(pod)}
														class="block w-full truncate text-left text-[14.5px] leading-snug font-bold tracking-[-0.01em] text-on-surface outline-none after:absolute after:inset-0 after:rounded-[14px] cursor-pointer"
													>
														{pod.title}
													</button>
												{/if}
												{#if pod.subtitle}
													<p class="mt-0.5 truncate text-[12.5px] font-medium text-on-surface-variant">
														{pod.subtitle.replace(/\s*•\s*/g, ' · ')}
													</p>
												{/if}
											</div>
										</div>
									{/each}
								</div>
							</section>
						{/if}
					</div>

					{#if trendingChartTracks.length > 0}
						<section class="rise min-w-0">
							<div class="mb-3 flex items-baseline justify-between gap-3 px-1">
								<h2 class="truncate text-[21px] font-extrabold tracking-[-0.025em] text-on-surface">
									{trendingHeading}
								</h2>
								<a
									href="/browse/charts"
									class="shrink-0 text-[13px] font-semibold text-primary transition-opacity hover:opacity-80"
								>
									{t('mobile.viewAll')}
								</a>
							</div>

							<div role="table" aria-label={trendingHeading} class="flex flex-col gap-1">
								{#each trendingChartTracks as tr, idx (`${tr.id}:${idx}`)}
									<DesktopEditorialTrackRow
										track={tr}
										rank={idx + 1}
										coverSize={44}
										onplay={() => player.play(trendingChartTracks, idx)}
									/>
								{/each}
							</div>
						</section>
					{/if}
				</div>
			{/if}

			{#each extraExploreShelves as shelf, sIdx (`extra:${sIdx}:${shelf.title}`)}
				<section class="rise min-w-0 space-y-4">
					<div class="flex items-baseline justify-between gap-4">
						{#if shelf.tiles.length > 5 || (shelf.tracks?.length ?? 0) > 6}
							<button
								type="button"
								onclick={() => openShelfView(shelf)}
								class="group inline-flex min-w-0 items-center gap-1.5 text-left cursor-pointer outline-none focus-visible:text-primary"
							>
								<span class="truncate text-[21px] font-bold tracking-[-0.02em] text-on-surface">
									{shelf.title}
								</span>
								<ChevronRight size={18} class="shrink-0 text-on-surface-variant transition-transform duration-150 group-hover:translate-x-0.5" />
							</button>
						{:else}
							<h2 class="truncate text-[21px] font-bold tracking-[-0.02em] text-on-surface">
								{shelf.title}
							</h2>
						{/if}

						{#if shelf.tracks?.length}
							<button
								type="button"
								onclick={() => player.play(shelf.tracks ?? [], 0)}
								class="shrink-0 text-[13px] font-semibold text-primary transition-opacity hover:opacity-80 cursor-pointer"
							>
								{t('common.playAll')}
							</button>
						{:else if shelf.tiles.length > 5}
							<button
								type="button"
								onclick={() => openShelfView(shelf)}
								class="shrink-0 text-[13px] font-semibold text-primary transition-opacity hover:opacity-80 cursor-pointer"
							>
								{t('mobile.viewAll')}
							</button>
						{/if}
					</div>

					{#if shelf.tracks?.length}
						<div role="table" aria-label={shelf.title} class="grid grid-cols-1 gap-x-6 gap-y-1 lg:grid-cols-2">
							{#each shelf.tracks.slice(0, 8) as tr, tIdx (`${tr.id}:${tIdx}`)}
								<DesktopEditorialTrackRow
									track={tr}
									coverSize={48}
									onplay={() => player.play(shelf.tracks ?? [], tIdx)}
								/>
							{/each}
						</div>
					{:else}
						<div class="grid grid-cols-2 gap-5 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5">
							{#each shelf.tiles.slice(0, 5) as tile, tIdx (`${tile.kind}:${tile.id}:${tIdx}`)}
								<DesktopEditorialCard {tile} />
							{/each}
						</div>
					{/if}
				</section>
			{/each}

			{#if !hasContent && notableReleases.length === 0 && trendingChartTracks.length === 0 && !view.continuation}
				<div role="status" class="grid justify-items-center gap-4 py-12 text-center">
					<p class="text-body-lg text-on-surface-variant">{t('explore.mobileEmpty')}</p>
					<Button variant="tonal" onclick={onretry}>{t('common.retry')}</Button>
				</div>
			{/if}

			<InfiniteScroll hasMore={Boolean(view.continuation)} loading={loadingMore} error={moreError} {onloadmore} />
		{:else if status !== 'ready'}
			<PageState {status} {onretry} />
		{/if}
	{:else if activeTab === 'moods'}
		<!-- Editorial photographic mood & genre cards (zero rainbow SaaS chips) -->
		<section class="rise space-y-4">
			<h2 class="text-[21px] font-bold tracking-[-0.02em] text-on-surface">
				{t('explore.moods')}
			</h2>
			<div class="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-6">
				{#each moodCollectionCards as mood (mood.id)}
					<a
						href="/search?q={encodeURIComponent(mood.label)}"
						class="group relative flex h-[104px] items-end overflow-hidden rounded-[16px] bg-[#121218] p-4 ring-1 ring-on-surface/[0.08] [box-shadow:var(--seaow-shadow-floating)] outline-none transition-transform duration-200 hover:-translate-y-0.5 focus-visible:ring-2 focus-visible:ring-primary"
					>
						{#if mood.cover}
							{@const moodHdCover = hiResCover(mood.cover, 1200) ?? mood.cover}
							<div class="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden="true">
								<Cover
									hue={mood.hue}
									src={moodHdCover}
									px={544}
									class="size-full !rounded-none object-cover scale-[1.22] blur-[22px] saturate-[1.4] opacity-80 transition-transform duration-500 ease-out group-hover:scale-125"
								/>
							</div>
							<div class="pointer-events-none absolute top-2.5 right-2.5 z-10 size-12 overflow-hidden rounded-[10px] shadow-md ring-1 ring-white/14">
								<Cover hue={mood.hue} src={moodHdCover} px={256} class="size-full !rounded-[10px] object-cover" />
							</div>
						{/if}
						<span
							aria-hidden="true"
							class="pointer-events-none absolute inset-0"
							style="background: linear-gradient(180deg, rgba(10, 10, 14, 0.18) 0%, rgba(10, 10, 14, 0.84) 100%)"
						></span>
						<span class="relative z-10 truncate text-[15px] font-bold tracking-[-0.015em] text-white">
							{mood.label}
						</span>
					</a>
				{/each}
			</div>
		</section>
	{:else if activeSectionView}
		{#if activeSectionView.tracks.length > 0}
			<section class="rise space-y-4">
				<h2 class="text-[21px] font-bold tracking-[-0.02em] text-on-surface">
					{categoryTabs.find((c) => c.id === activeTab)?.label ?? t('search.tab.tracks')}
				</h2>
				<div role="table" aria-label={t('search.tab.tracks')} class="grid grid-cols-1 gap-x-6 gap-y-1 lg:grid-cols-2">
					{#each activeSectionView.tracks as tr, idx (`${tr.id}:${idx}`)}
						<DesktopEditorialTrackRow
							track={tr}
							rank={activeTab === 'charts' ? idx + 1 : undefined}
							coverSize={activeTab === 'charts' ? 44 : 48}
							onplay={() => player.play(activeSectionView?.tracks ?? [], idx)}
						/>
					{/each}
				</div>
			</section>
		{/if}

		{#each activeSectionView.shelves as shelf, sIdx (`tab:${activeTab}:${sIdx}:${shelf.title}`)}
			<section class="rise min-w-0 space-y-4">
				<div class="flex items-baseline justify-between gap-4">
					<h2 class="truncate text-[21px] font-bold tracking-[-0.02em] text-on-surface">
						{shelf.title}
					</h2>
					{#if shelf.tracks?.length}
						<button
							type="button"
							onclick={() => player.play(shelf.tracks ?? [], 0)}
							class="shrink-0 text-[13px] font-semibold text-primary transition-opacity hover:opacity-80 cursor-pointer"
						>
							{t('common.playAll')}
						</button>
					{:else if shelf.tiles.length > 10}
						<button
							type="button"
							onclick={() => openShelfView(shelf)}
							class="shrink-0 text-[13px] font-semibold text-primary transition-opacity hover:opacity-80 cursor-pointer"
						>
							{t('mobile.viewAll')}
						</button>
					{/if}
				</div>

				{#if shelf.tracks?.length}
					<div role="table" aria-label={shelf.title} class="grid grid-cols-1 gap-x-6 gap-y-1 lg:grid-cols-2">
						{#each shelf.tracks as tr, tIdx (`${tr.id}:${tIdx}`)}
							<DesktopEditorialTrackRow
								track={tr}
								rank={activeTab === 'charts' ? tIdx + 1 : undefined}
								coverSize={activeTab === 'charts' ? 44 : 48}
								onplay={() => player.play(shelf.tracks ?? [], tIdx)}
							/>
						{/each}
					</div>
				{:else}
					<div class="grid grid-cols-2 gap-5 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5">
						{#each shelf.tiles.slice(0, 10) as tile, tIdx (`${tile.kind}:${tile.id}:${tIdx}`)}
							<DesktopEditorialCard {tile} />
						{/each}
					</div>
				{/if}
			</section>
		{/each}
	{:else}
		<PageState status="loading" {onretry} />
	{/if}
</div>
