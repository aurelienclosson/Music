<script lang="ts">
	import { untrack } from 'svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import MobileAccountAvatar from '#lib/components/mobile/ui/MobileAccountAvatar.svelte';
	import MobileQuickPlayCover from '#lib/components/mobile/ui/MobileQuickPlayCover.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { api, isAbort, type MoreView, type SearchResults } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { i18n, t, type Key } from '#lib/shared/i18n.svelte.ts';
	import { openMobileTileActions } from '#lib/mobile/tileActions.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import type { Tile, Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { recentSearches } from '#lib/shared/search.svelte.ts';
	import { kindLabel } from '#lib/shared/suggest.ts';

	type FilterTab = 'all' | 'tracks' | 'artists' | 'albums' | 'playlists' | 'podcasts' | 'episodes';

	let {
		q,
		status,
		results,
		onsearch,
		onretry
	}: {
		q: string;
		status: 'idle' | 'loading' | 'ready' | 'error';
		results: SearchResults | null;
		onsearch: (query: string) => void;
		onretry: () => void;
	} = $props();

	let draft = $state('');
	let focused = $state(false);
	let activeTab = $state<FilterTab>('all');
	let suggestions = $state.raw<string[]>([]);
	let lastSubmittedQuery: string | null = null;

	// Explore & Trending discovery state (Penpot D04 / N04 Explorer)
	let exploreView = $state.raw<MoreView | null>(api.getCached<MoreView>('browse:explore') ?? null);
	let newView = $state.raw<MoreView | null>(api.getCached<MoreView>('browse:new') ?? null);
	let chartsView = $state.raw<MoreView | null>(api.getCached<MoreView>('browse:charts') ?? null);
	let podcastsView = $state.raw<MoreView | null>(api.getCached<MoreView>('browse:podcasts') ?? null);
	let homeFallback = $state.raw<MoreView | null>(api.getCached<MoreView>('home') ?? null);
	let exploreLoading = $state(!api.getCached<MoreView>('browse:explore'));

	$effect(() => {
		const nextQ = q;
		draft = nextQ;
		if (lastSubmittedQuery !== null && nextQ !== lastSubmittedQuery) {
			if (!nextQ || lastSubmittedQuery !== '') {
				activeTab = 'all';
			}
		}
		lastSubmittedQuery = nextQ;
	});

	// Keep Explore + category covers + Trending shelf fresh when viewing idle Explorer
	$effect(() => {
		void i18n.locale;
		void auth.epoch;
		if (status !== 'idle') return;

		const ctl = new AbortController();
		const cachedExplore = api.getCached<MoreView>('browse:explore') ?? null;
		const cachedNew = api.getCached<MoreView>('browse:new') ?? null;
		const cachedCharts = api.getCached<MoreView>('browse:charts') ?? null;
		const cachedPodcasts = api.getCached<MoreView>('browse:podcasts') ?? null;
		const cachedHome = api.getCached<MoreView>('home') ?? null;

		untrack(() => {
			if (cachedExplore) exploreView = cachedExplore;
			if (cachedNew) newView = cachedNew;
			if (cachedCharts) chartsView = cachedCharts;
			if (cachedPodcasts) podcastsView = cachedPodcasts;
			if (cachedHome) homeFallback = cachedHome;
			exploreLoading = !cachedExplore && !cachedCharts && !cachedNew;
		});

		const unsubExplore = api.subscribe<MoreView>('browse:explore', (v) => {
			exploreView = v;
			exploreLoading = false;
		});
		const unsubNew = api.subscribe<MoreView>('browse:new', (v) => {
			newView = v;
		});
		const unsubCharts = api.subscribe<MoreView>('browse:charts', (v) => {
			chartsView = v;
			exploreLoading = false;
		});
		const unsubPodcasts = api.subscribe<MoreView>('browse:podcasts', (v) => {
			podcastsView = v;
		});
		const unsubHome = api.subscribe<MoreView>('home', (v) => {
			homeFallback = v;
		});

		const loadSection = (
			section: 'explore' | 'new' | 'charts' | 'podcasts',
			apply: (v: MoreView) => void
		) =>
			api
				.browse(section, ctl.signal)
				.then((v) => {
					if (!ctl.signal.aborted) apply(v);
				})
				.catch((e: unknown) => {
					if (!ctl.signal.aborted && !isAbort(e)) {
						// non-fatal: fallbacks cover remaining tiles
					}
				});

		void Promise.allSettled([
			loadSection('explore', (v) => {
				exploreView = v;
				exploreLoading = false;
			}),
			loadSection('charts', (v) => {
				chartsView = v;
				exploreLoading = false;
			}),
			loadSection('new', (v) => {
				newView = v;
			}),
			loadSection('podcasts', (v) => {
				podcastsView = v;
			})
		]).finally(() => {
			if (!ctl.signal.aborted) exploreLoading = false;
		});

		return () => {
			ctl.abort();
			unsubExplore();
			unsubNew();
			unsubCharts();
			unsubPodcasts();
			unsubHome();
		};
	});

	// Live search suggestions while editing
	$effect(() => {
		const text = draft.trim();
		if (!focused || !text || text === q) {
			suggestions = [];
			return;
		}
		const ctl = new AbortController();
		const timer = setTimeout(() => {
			api
				.suggest(text, ctl.signal)
				.then((list) => {
					if (!ctl.signal.aborted) suggestions = list.slice(0, 6);
				})
				.catch((e: unknown) => {
					if (!ctl.signal.aborted && !isAbort(e)) suggestions = [];
				});
		}, 160);
		return () => {
			clearTimeout(timer);
			ctl.abort();
		};
	});

	const filterTabs: { id: FilterTab; label: Key }[] = [
		{ id: 'all', label: 'search.tab.all' },
		{ id: 'tracks', label: 'search.tab.tracks' },
		{ id: 'artists', label: 'search.tab.artists' },
		{ id: 'albums', label: 'search.tab.albums' },
		{ id: 'playlists', label: 'search.tab.playlists' },
		{ id: 'podcasts', label: 'search.tab.podcasts' },
		{ id: 'episodes', label: 'search.tab.episodes' }
	];

	function pickCover(views: (MoreView | null)[], used: Set<string>): string | undefined {
		let fallback: string | undefined;
		for (const view of views) {
			if (!view) continue;
			for (const shelf of view.shelves) {
				for (const tile of shelf.tiles) {
					if (!tile.cover) continue;
					if (!fallback) fallback = tile.cover;
					if (!used.has(tile.cover)) {
						used.add(tile.cover);
						return tile.cover;
					}
				}
				for (const tr of shelf.tracks ?? []) {
					if (!tr.cover) continue;
					if (!fallback) fallback = tr.cover;
					if (!used.has(tr.cover)) {
						used.add(tr.cover);
						return tr.cover;
					}
				}
			}
			for (const tr of view.tracks) {
				if (!tr.cover) continue;
				if (!fallback) fallback = tr.cover;
				if (!used.has(tr.cover)) {
					used.add(tr.cover);
					return tr.cover;
				}
			}
		}
		return fallback;
	}

	function trackToTile(track: Track): Tile {
		return {
			id: track.id,
			kind: 'track',
			title: track.title,
			subtitle: track.artist,
			hue: track.hue,
			cover: track.cover,
			track
		};
	}

	const exploreCards = $derived.by(() => {
		const used = new Set<string>();
		const newCover = pickCover([newView, exploreView, homeFallback], used);
		const chartsCover = pickCover([chartsView, exploreView, homeFallback], used);
		const podcastsCover = pickCover([podcastsView, exploreView, homeFallback], used);
		return [
			{
				href: '/browse/new',
				label: 'explore.new' as Key,
				subtitle: 'mobile.explore.newSubtitle' as Key,
				cover: newCover,
				hue: 325
			},
			{
				href: '/browse/charts',
				label: 'explore.charts' as Key,
				subtitle: 'mobile.explore.chartsSubtitle' as Key,
				cover: chartsCover,
				hue: 24
			},
			{
				href: '/browse/podcasts',
				label: 'search.tab.podcasts' as Key,
				subtitle: 'mobile.explore.podcastsSubtitle' as Key,
				cover: podcastsCover,
				hue: 222
			}
		];
	});

	// Trending items for Penpot D04 / N04 "Tendances du moment" 3-card strip
	const trendingTiles = $derived.by((): Tile[] => {
		const out: Tile[] = [];
		const seen = new Set<string>();
		const pushTile = (tile: Tile) => {
			const key = `${tile.kind}:${tile.id}`;
			if (seen.has(key) || !tile.title) return;
			seen.add(key);
			out.push(tile);
		};

		// Prefer trending / top shelves from Explore or Charts, then New Releases, then Home fallback
		const sources = [exploreView, chartsView, newView, homeFallback];
		for (const src of sources) {
			if (!src) continue;
			for (const shelf of src.shelves) {
				if (shelf.tiles.length > 0) {
					for (const tile of shelf.tiles) {
						if (tile.kind !== 'artist') pushTile(tile);
						if (out.length >= 12) return out;
					}
				}
			}
			for (const shelf of src.shelves) {
				if (shelf.tracks?.length) {
					for (const tr of shelf.tracks) {
						pushTile(trackToTile(tr));
						if (out.length >= 12) return out;
					}
				}
			}
			for (const tr of src.tracks) {
				pushTile(trackToTile(tr));
				if (out.length >= 12) return out;
			}
		}
		return out;
	});

	// Secondary explore shelves below "Tendances du moment" (skipping the first already showcased shelf)
	const extraExploreShelves = $derived.by(() => {
		if (!exploreView) return [];
		const shownKeys = new Set(trendingTiles.map((tile) => `${tile.kind}:${tile.id}`));
		return exploreView.shelves
			.map((shelf) => ({
				title: shelf.title,
				tiles: shelf.tiles.filter((tile) => !shownKeys.has(`${tile.kind}:${tile.id}`))
			}))
			.filter((shelf) => shelf.title && shelf.tiles.length >= 2)
			.slice(0, 3);
	});

	const empty = $derived(
		status === 'ready' &&
			results !== null &&
			!results.top &&
			results.tracks.length === 0 &&
			results.artists.length === 0 &&
			results.albums.length === 0 &&
			results.playlists.length === 0 &&
			(results.podcasts?.length ?? 0) === 0 &&
			(results.episodes?.length ?? 0) === 0
	);

	const activeTabEmpty = $derived.by(() => {
		if (!results || activeTab === 'all') return false;
		if (activeTab === 'tracks') return results.tracks.length === 0;
		if (activeTab === 'artists') return results.artists.length === 0;
		if (activeTab === 'albums') return results.albums.length === 0;
		if (activeTab === 'playlists') return results.playlists.length === 0;
		if (activeTab === 'podcasts') return (results.podcasts?.length ?? 0) === 0;
		if (activeTab === 'episodes') return (results.episodes?.length ?? 0) === 0;
		return false;
	});

	function formatTopMeta(top: Tile): string {
		const kindText = top.id.startsWith('MPSP')
			? t('kind.podcast')
			: kindLabel(top.kind === 'artist' || top.kind === 'playlist' || top.kind === 'track' ? top.kind : 'album');
		const sub = top.subtitle?.trim();
		if (!sub) return kindText;
		if (sub.toLowerCase().startsWith(kindText.toLowerCase())) return sub;
		return `${kindText} · ${sub}`;
	}

	function submit(e: SubmitEvent) {
		e.preventDefault();
		const trimmed = draft.trim();
		focused = false;
		suggestions = [];
		onsearch(trimmed);
	}

	function pickQuery(query: string) {
		draft = query;
		focused = false;
		suggestions = [];
		onsearch(query);
	}

	function clearInput() {
		draft = '';
		suggestions = [];
		onsearch('');
	}
</script>

{#snippet tileCard(tile: Tile)}
	{@const href = tileHref(tile)}
	{@const round = tile.kind === 'artist'}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		data-mob-card
		oncontextmenu={(e) => openMobileTileActions(tile, e)}
		class="relative flex w-[144px] shrink-0 flex-col gap-2 rounded-[18px]"
	>
		{#if round}
			<Cover
				hue={tile.hue}
				mosaic={tile.mosaic}
				src={tile.cover}
				px={280}
				round
				class="size-[144px] rounded-full shadow-sm"
			/>
		{:else}
			<MobileQuickPlayCover
				hue={tile.hue}
				mosaic={tile.mosaic}
				src={tile.cover}
				px={280}
				downloaded={offline.collectionStatus(tile.id).state === 'downloaded'}
				playLabel={t('common.playTitle', { title: tile.title })}
				onquickplay={() => void playTile(tile)}
				class="size-[144px] rounded-[18px] shadow-sm"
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
				class="block truncate text-[14px] font-semibold text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[18px] after:content-[''] active:opacity-80 focus-visible:after:ring-2 focus-visible:after:ring-[var(--mob-accent-crimson)]"
			>
				{tile.title}
			</a>
			{#if tile.subtitle}
				<p class="mt-0.5 truncate text-[12px] text-[var(--mob-ink-secondary)]">{tile.subtitle}</p>
			{/if}
		</div>
	</div>
{/snippet}

{#snippet trendCard(tile: Tile)}
	{@const href = tileHref(tile)}
	{@const round = tile.kind === 'artist'}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		data-mob-card
		data-mobile-trend-card
		oncontextmenu={(e) => openMobileTileActions(tile, e)}
		class="relative flex w-[calc((100vw-32px-24px)/3)] min-w-[104px] max-w-[132px] shrink-0 flex-col gap-1.5 rounded-[14px]"
	>
		{#if round}
			<Cover
				hue={tile.hue}
				mosaic={tile.mosaic}
				src={tile.cover}
				px={260}
				round
				class="aspect-square w-full rounded-full shadow-sm"
			/>
		{:else}
			<MobileQuickPlayCover
				hue={tile.hue}
				mosaic={tile.mosaic}
				src={tile.cover}
				px={260}
				rounded="rounded-[14px]"
				downloaded={offline.collectionStatus(tile.id).state === 'downloaded'}
				playLabel={t('common.playTitle', { title: tile.title })}
				onquickplay={() => void playTile(tile)}
				class="w-full shadow-sm"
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
				class="block truncate text-[13px] leading-tight font-semibold text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[14px] after:content-[''] active:opacity-80 focus-visible:after:ring-2 focus-visible:after:ring-[var(--mob-accent-crimson)]"
			>
				{tile.title}
			</a>
			{#if tile.subtitle}
				<p class="mt-0.5 truncate text-[11.5px] leading-tight text-[var(--mob-ink-secondary)]">
					{tile.subtitle}
				</p>
			{/if}
		</div>
	</div>
{/snippet}

<div class="mob-page-in min-w-0 pb-6 text-[var(--mob-ink-primary)]" data-mobile-search>
	<!-- Validated Penpot Screen D04/N04 & D02/N02 Header: Recherche + Circular Avatar -->
	<header class="flex h-[54px] items-center justify-between px-4 pt-1">
		<h1 class="text-[26px] font-bold tracking-[-0.025em] text-[var(--mob-ink-primary)]">
			{t('search.heading')}
		</h1>
		<MobileAccountAvatar size={34} />
	</header>

	<!-- Search Field (46px, radius 14px) -->
	<form onsubmit={submit} class="px-4 pt-1">
		<div class="flex h-[46px] items-center gap-2.5 rounded-[14px] bg-[var(--mob-bg-surface)] px-3.5 focus-within:ring-2 focus-within:ring-[var(--mob-accent-crimson)]">
			<PhosphorIcon name="magnifying-glass-bold" size={18} class="shrink-0 text-[var(--mob-ink-muted)]" />
			<input
				type="search"
				value={draft}
				placeholder={t('mobile.search.placeholder')}
				aria-label={t('search.label')}
				onfocus={() => (focused = true)}
				onblur={() => setTimeout(() => (focused = false), 150)}
				oninput={(e) => (draft = (e.currentTarget as HTMLInputElement).value)}
				class="h-full min-w-0 flex-1 bg-transparent text-[14px] text-[var(--mob-ink-primary)] placeholder:text-[var(--mob-ink-muted)] outline-none"
			/>
			{#if draft}
				<button
					type="button"
					onmousedown={(e) => e.preventDefault()}
					onclick={clearInput}
					aria-label={t('search.clear')}
					class="grid size-11 -mr-2 shrink-0 place-items-center rounded-full text-[var(--mob-ink-muted)] active:scale-90"
				>
					<PhosphorIcon name="x-bold" size={16} />
				</button>
			{/if}
		</div>
	</form>

	<!-- Live Suggestions while typing -->
	{#if focused && suggestions.length > 0}
		<div class="mx-4 mt-2 overflow-hidden rounded-[16px] bg-[var(--mob-bg-subtle)] divide-y divide-[var(--mob-border-hairline)]">
			{#each suggestions as item (item)}
				<button
					type="button"
					onmousedown={(e) => e.preventDefault()}
					onclick={() => pickQuery(item)}
					class="flex h-12 w-full items-center gap-3 px-3.5 text-left text-[14px] text-[var(--mob-ink-primary)] active:bg-[var(--mob-bg-surface)]"
				>
					<PhosphorIcon name="magnifying-glass-bold" size={16} class="shrink-0 text-[var(--mob-ink-muted)]" />
					<span class="truncate">{item}</span>
				</button>
			{/each}
		</div>
	{/if}

	<!-- Minimalist Penpot Text Filter Tabs (D02/N02 Recherche results only — hidden on D04/N04 Explorer) -->
	{#if status !== 'idle'}
		<div
			role="tablist"
			aria-label={t('search.filters')}
			data-mobile-search-tabs
			class="mt-2 flex items-center gap-5 overflow-x-auto px-4 pb-1 no-scrollbar"
		>
			{#each filterTabs as ft (ft.id)}
				{@const selected = activeTab === ft.id}
				<button
					type="button"
					role="tab"
					aria-selected={selected}
					onclick={() => (activeTab = ft.id)}
					class={[
						'relative flex h-11 shrink-0 flex-col items-center justify-center text-[15px] transition-colors outline-none focus-visible:underline',
						selected ? 'font-bold text-[var(--mob-ink-primary)]' : 'font-medium text-[var(--mob-ink-muted)]'
					]}
				>
					<span>{t(ft.label)}</span>
					<span
						aria-hidden="true"
						class={[
							'mt-1 size-[5px] rounded-full transition-all duration-200',
							selected ? 'scale-100 bg-[var(--mob-accent-crimson)] opacity-100' : 'scale-50 opacity-0'
						]}
					></span>
				</button>
			{/each}
		</div>
	{/if}

	{#if status === 'idle'}
		<!-- Validated Penpot Screen D04/N04 Explorer -->
		<div class="mt-6 space-y-6" data-mobile-explorer-idle>
			<!-- Explorer 3 Square Illustrated Category Cards -->
			<section class="space-y-3 px-4">
				<h2 class="text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
					{t('nav.explore')}
				</h2>
				<div class="grid grid-cols-3 gap-[11px]">
					{#each exploreCards as card (card.href)}
						<a
							href={card.href}
							data-mob-card
							data-mobile-explore-tile
							class="relative block aspect-[112/104] overflow-hidden rounded-[16px] shadow-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
						>
							<Cover
								hue={card.hue}
								src={card.cover}
								px={260}
								class="size-full rounded-[16px]"
							/>
							<span
								aria-hidden="true"
								class="pointer-events-none absolute inset-0"
								style="background: linear-gradient(180deg, rgba(0, 0, 0, 0.06) 0%, rgba(0, 0, 0, 0.22) 45%, rgba(11, 11, 15, 0.86) 100%)"
							></span>
							<div class="pointer-events-none absolute inset-x-0 bottom-0 p-2.5 text-left">
								<p class="truncate text-[13.5px] leading-tight font-bold text-white drop-shadow-xs">
									{t(card.label)}
								</p>
								<p class="mt-0.5 truncate text-[10.5px] leading-tight font-medium text-white/80">
									{t(card.subtitle)}
								</p>
							</div>
						</a>
					{/each}
				</div>
			</section>

			<!-- Tendances du moment (Penpot D04/N04 3-card quick-play row) -->
			{#if trendingTiles.length > 0}
				<section class="space-y-3" data-mobile-explore-trending>
					<h2 class="px-4 text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('mobile.explore.trending')}
					</h2>
					<div class="flex gap-3 overflow-x-auto px-4 no-scrollbar">
						{#each trendingTiles as tile, i (`${tile.kind}:${tile.id}:${i}`)}
							{@render trendCard(tile)}
						{/each}
					</div>
				</section>
			{:else if exploreLoading}
				<section class="space-y-3" aria-label={t('common.loading')}>
					<h2 class="px-4 text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('mobile.explore.trending')}
					</h2>
					<div class="grid grid-cols-3 gap-3 px-4">
						{#each [0, 1, 2] as i (i)}
							<div class="space-y-2">
								<div class="aspect-square w-full animate-pulse rounded-[14px] bg-[var(--mob-bg-surface)]"></div>
								<div class="h-3 w-4/5 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
								<div class="h-2.5 w-3/5 animate-pulse rounded bg-[var(--mob-bg-subtle)]"></div>
							</div>
						{/each}
					</div>
				</section>
			{/if}

			<!-- Additional Explore Discovery Shelves -->
			{#each extraExploreShelves as shelf, sIdx (shelf.title + ':' + sIdx)}
				<section class="space-y-3">
					<h2 class="px-4 text-[18px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{shelf.title}
					</h2>
					<div class="flex gap-3 overflow-x-auto px-4 no-scrollbar">
						{#each shelf.tiles as tile, i (`${tile.kind}:${tile.id}:${i}`)}
							{@render trendCard(tile)}
						{/each}
					</div>
				</section>
			{/each}

			<!-- Recent Searches -->
			{#if recentSearches.items.length > 0}
				<section class="space-y-2.5 px-4">
					<div class="flex items-center justify-between">
						<h2 class="text-[17px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
							{t('search.recent')}
						</h2>
						<button
							type="button"
							onclick={() => recentSearches.clear()}
							class="inline-flex min-h-11 items-center px-2 text-[13px] font-semibold text-[var(--mob-accent-crimson)]"
						>
							{t('search.clearRecent')}
						</button>
					</div>
					<div class="divide-y divide-[var(--mob-border-hairline)]">
						{#each recentSearches.items as item (item)}
							<div class="flex min-h-12 items-center gap-2">
								<button
									type="button"
									onclick={() => pickQuery(item)}
									class="flex min-h-11 min-w-0 flex-1 items-center gap-3 text-left text-[14px] text-[var(--mob-ink-primary)]"
								>
									<PhosphorIcon name="clock-fill" size={16} class="shrink-0 text-[var(--mob-ink-muted)]" />
									<span class="truncate">{item}</span>
								</button>
								<button
									type="button"
									onclick={() => recentSearches.remove(item)}
									aria-label={t('search.removeRecent', { q: item })}
									class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-muted)] active:scale-90"
								>
									<PhosphorIcon name="x-bold" size={15} />
								</button>
							</div>
						{/each}
					</div>
				</section>
			{/if}
		</div>
	{:else if status === 'loading'}
		<div class="mt-5 space-y-3 px-4" role="status" aria-label={t('common.loading')}>
			<div class="h-[88px] animate-pulse rounded-[18px] bg-[var(--mob-bg-subtle)]"></div>
			{#each [0, 1, 2, 3, 4] as i (i)}
				<div class="flex h-14 items-center gap-3">
					<div class="size-10 animate-pulse rounded-[10px] bg-[var(--mob-bg-surface)]"></div>
					<div class="flex-1 space-y-1.5">
						<div class="h-3.5 w-2/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
						<div class="h-2.5 w-1/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
					</div>
				</div>
			{/each}
		</div>
	{:else if status === 'error'}
		<div class="flex flex-col items-center gap-3 px-6 py-16 text-center">
			<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('search.error.title')}</p>
			<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('search.error.hint')}</p>
			<button
				type="button"
				onclick={onretry}
				class="mt-1 h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
			>
				{t('common.retry')}
			</button>
		</div>
	{:else if empty || activeTabEmpty}
		<div class="flex flex-col items-center gap-2 px-6 py-16 text-center">
			<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('search.empty.title', { q })}</p>
			<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('search.empty.hint')}</p>
		</div>
	{:else if results}
		<div class="mt-5 space-y-6">
			<!-- Meilleur résultat -->
			{#if activeTab === 'all' && results.top}
				{@const top = results.top}
				{@const topLink = tileHref(top)}
				<section class="space-y-2.5 px-4">
					<h2 class="text-[17px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('search.top')}
					</h2>
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<div
						data-mob-card
						oncontextmenu={(e) => openMobileTileActions(top, e)}
						class="relative flex items-center gap-3 rounded-[18px] bg-[var(--mob-bg-subtle)] p-3"
					>
						<Cover
							hue={top.hue}
							mosaic={top.mosaic}
							src={top.cover}
							px={200}
							round={top.kind === 'artist'}
							class={`size-16 shrink-0 ${top.kind === 'artist' ? 'rounded-full' : 'rounded-[14px]'}`}
						/>
						<div class="min-w-0 flex-1">
							{#if topLink}
								<a href={topLink} class="block truncate text-[16px] font-bold text-[var(--mob-ink-primary)] after:absolute after:inset-0">
									{top.title}
								</a>
							{:else}
								<button
									type="button"
									onclick={() => void playTile(top)}
									class="block w-full truncate text-left text-[16px] font-bold text-[var(--mob-ink-primary)] after:absolute after:inset-0"
								>
									{top.title}
								</button>
							{/if}
							<p class="mt-0.5 truncate text-[13px] text-[var(--mob-ink-secondary)]">
								{formatTopMeta(top)}
							</p>
						</div>
						<button
							type="button"
							onclick={(e) => {
								e.stopPropagation();
								void playTile(top);
							}}
							aria-label={t('common.playTitle', { title: top.title })}
							class="relative z-10 grid size-11 shrink-0 place-items-center rounded-full bg-[var(--mob-play-cta-bg)] text-[var(--mob-play-cta-ink)] active:scale-90"
						>
							<PhosphorIcon name="play-fill" size={18} />
						</button>
					</div>
				</section>
			{/if}

			<!-- Tracks -->
			{#if (activeTab === 'all' || activeTab === 'tracks') && results.tracks.length > 0}
				{@const list = activeTab === 'all' ? results.tracks.slice(0, 6) : results.tracks}
				<section class="px-3">
					<h2 class="mb-1.5 px-1 text-[17px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('search.tab.tracks')}
					</h2>
					<div class="divide-y divide-[var(--mob-border-hairline)]">
						{#each list as track, i (track.id + ':' + i)}
							<MobileTrackRow
								{track}
								index={i}
								action="heart"
								onplay={() => player.play(list, i)}
							/>
						{/each}
					</div>
				</section>
			{/if}

			<!-- Episodes -->
			{#if (activeTab === 'all' || activeTab === 'podcasts' || activeTab === 'episodes') && (results.episodes?.length ?? 0) > 0}
				{@const eps = activeTab === 'all' ? results.episodes.slice(0, 5) : results.episodes}
				<section class="px-3">
					<h2 class="mb-1.5 px-1 text-[17px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('search.tab.episodes')}
					</h2>
					<div class="divide-y divide-[var(--mob-border-hairline)]">
						{#each eps as track, i (track.id + ':' + i)}
							<MobileTrackRow {track} index={i} action="more" onplay={() => player.play(eps, i)} />
						{/each}
					</div>
				</section>
			{/if}

			<!-- Artists -->
			{#if (activeTab === 'all' || activeTab === 'artists') && results.artists.length > 0}
				<section class="space-y-3">
					<h2 class="px-4 text-[17px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('search.tab.artists')}
					</h2>
					<div class="flex gap-3.5 overflow-x-auto px-4 no-scrollbar">
						{#each results.artists as tile, i (tile.id + ':' + i)}
							{@render tileCard(tile)}
						{/each}
					</div>
				</section>
			{/if}

			<!-- Albums -->
			{#if (activeTab === 'all' || activeTab === 'albums') && results.albums.length > 0}
				<section class="space-y-3">
					<h2 class="px-4 text-[17px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('search.tab.albums')}
					</h2>
					<div class="flex gap-3.5 overflow-x-auto px-4 no-scrollbar">
						{#each results.albums as tile, i (tile.id + ':' + i)}
							{@render tileCard(tile)}
						{/each}
					</div>
				</section>
			{/if}

			<!-- Playlists -->
			{#if (activeTab === 'all' || activeTab === 'playlists') && results.playlists.length > 0}
				<section class="space-y-3">
					<h2 class="px-4 text-[17px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('search.tab.playlists')}
					</h2>
					<div class="flex gap-3.5 overflow-x-auto px-4 no-scrollbar">
						{#each results.playlists as tile, i (tile.id + ':' + i)}
							{@render tileCard(tile)}
						{/each}
					</div>
				</section>
			{/if}

			<!-- Podcasts -->
			{#if (activeTab === 'all' || activeTab === 'podcasts') && (results.podcasts?.length ?? 0) > 0}
				<section class="space-y-3">
					<h2 class="px-4 text-[17px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('search.tab.podcasts')}
					</h2>
					<div class="flex gap-3.5 overflow-x-auto px-4 no-scrollbar">
						{#each results.podcasts as tile, i (tile.id + ':' + i)}
							{@render tileCard(tile)}
						{/each}
					</div>
				</section>
			{/if}
		</div>
	{/if}
</div>
