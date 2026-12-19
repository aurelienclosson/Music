<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { Disc3, Ellipsis, ListMusic, Music2, Play, SearchX, TriangleAlert, User } from '#lib/icons/index.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import Section from '#lib/components/shared/cards/Section.svelte';
	import TileCard from '#lib/components/shared/cards/TileCard.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import { api, isAbort, type SearchResults } from '#lib/shared/api.ts';
	import { i18n, t, type Key } from '#lib/shared/i18n.svelte.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { tileMenu } from '#lib/shared/menus.ts';
	import type { Tile } from '#lib/shared/mock.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { kindLabel } from '#lib/shared/suggest.ts';
	import { recentSearches, searchResultsCache } from '#lib/shared/search.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import MobileSearchView from '#lib/components/mobile/views/MobileSearchView.svelte';

	type Tab = 'all' | 'tracks' | 'artists' | 'albums' | 'playlists' | 'podcasts' | 'episodes';

	const q = $derived(page.url.searchParams.get('q')?.trim() ?? '');

	let status = $state<'idle' | 'loading' | 'ready' | 'error'>('idle');
	let results = $state.raw<SearchResults | null>(null);
	let tab = $state<Tab>('all');
	let attempt = $state(0);

	let lastQuery = '';

	function warmResults(r: SearchResults) {
		const tracksToWarm = [
			...(r.top?.track ? [r.top.track] : []),
			...r.tracks.slice(0, 2),
			...(r.episodes?.slice(0, 2) ?? [])
		];
		if (tracksToWarm.length > 0) player.prefetch(tracksToWarm);
		if (r.top && r.top.kind !== 'track') {
			const href = tileHref(r.top);
			if (href) api.prefetchRoute(href);
		}
	}

	// One request per query; a newer query (or leaving the page) cancels the previous one.
	$effect(() => {
		const query = q;
		// Results follow the active account and language on every platform, like the API page cache.
		const cacheKey = `${i18n.locale}:${auth.epoch}:${query}`;
		// Always subscribe to retries, including the first request for a new query.
		const requestedAttempt = attempt;
		const isNewQuery = cacheKey !== lastQuery;
		const curAttempt = isNewQuery ? 0 : requestedAttempt;
		return untrack(() => {
			if (isNewQuery) {
				lastQuery = cacheKey;
				attempt = 0;
			}
			tab = 'all';
			if (!query) {
				status = 'idle';
				results = null;
				return;
			}

			// Instant cache hit: back/forward navigation or re-searching identical queries renders immediately
			if (curAttempt === 0) {
				const cached = searchResultsCache.get(cacheKey);
				if (cached) {
					results = cached;
					status = 'ready';
					warmResults(cached);
					return;
				}
			} else {
				searchResultsCache.delete(cacheKey);
			}

			status = 'loading';
			const ctl = new AbortController();
			api
				.search(query, ctl.signal)
				.then((r) => {
					if (ctl.signal.aborted) return;
					searchResultsCache.set(cacheKey, r);
					results = r;
					status = 'ready';
					warmResults(r);
				})
				.catch((e: unknown) => {
					if (!ctl.signal.aborted && !isAbort(e)) status = 'error';
				});
			return () => ctl.abort();
		});
	});

	const counts = $derived({
		tracks: results?.tracks.length ?? 0,
		artists: results?.artists.length ?? 0,
		albums: results?.albums.length ?? 0,
		playlists: results?.playlists.length ?? 0,
		podcasts: results?.podcasts?.length ?? 0,
		episodes: results?.episodes?.length ?? 0
	});
	const empty = $derived(status === 'ready' && Object.values(counts).every((n) => n === 0) && !results?.top);
	const tabs = $derived(
		(['all', 'tracks', 'artists', 'albums', 'playlists', 'podcasts', 'episodes'] as const).filter((id) => id === 'all' || counts[id] > 0)
	);
	const labels: Record<Tab, Key> = {
		all: 'search.tab.all',
		tracks: 'search.tab.tracks',
		artists: 'search.tab.artists',
		albums: 'search.tab.albums',
		playlists: 'search.tab.playlists',
		podcasts: 'search.tab.podcasts',
		episodes: 'search.tab.episodes'
	};

	const icons = { track: Music2, artist: User, album: Disc3, playlist: ListMusic };
	const topKind = (tile: Tile) => (tile.kind === 'artist' || tile.kind === 'playlist' || tile.kind === 'track' ? tile.kind : 'album');
	const cards = 'fade-x -mx-2 -my-1.5 flex max-md:snap-x scroll-px-2 gap-4 overflow-x-auto px-2 py-1.5 no-scrollbar';

	function searchRecent(query: string) {
		if (!query) {
			void goto('/search');
			return;
		}
		recentSearches.add(query);
		void goto(`/search?q=${encodeURIComponent(query)}`);
	}
</script>

{#if ui.mobile}
	<MobileSearchView
		{q}
		{status}
		{results}
		onsearch={searchRecent}
		onretry={() => attempt++}
	/>
{:else}
<h1 class="rise mb-5 text-[28px] leading-tight font-extrabold tracking-[-0.03em] text-on-surface md:text-[30px] max-md:break-words">
	{q ? t('search.title', { q }) : t('search.heading')}
</h1>

{#if status === 'idle'}
	<p class="py-16 text-center text-body-lg text-on-surface-variant">{t('search.idle')}</p>
	{#if recentSearches.items.length}
		<section class="md:hidden space-y-3" aria-label={t('search.recent')}>
			<h2 class="text-title-lg">{t('search.recent')}</h2>
			<div class="flex flex-wrap gap-2">
				{#each recentSearches.items as recent (recent)}
					<Button variant="tonal" class="max-w-full" onclick={() => searchRecent(recent)}><span class="truncate">{recent}</span></Button>
				{/each}
			</div>
		</section>
	{/if}
{:else if status === 'loading'}
	<div class="space-y-6" role="status" aria-label={t('common.loading')}>
		<div class="flex gap-4">
			{#each [0, 1, 2, 3] as i (i)}<div class="h-6 w-20 animate-pulse rounded-full bg-surface-container-high"></div>{/each}
		</div>
		<div>
			{#each [0, 1, 2, 3, 4] as i (i)}
				<div class="flex h-14 items-center gap-4 px-4">
					<div class="size-10 animate-pulse rounded-[8px] bg-surface-container-high"></div>
					<div class="flex-1 space-y-2">
						<div class="h-3 w-1/3 animate-pulse rounded-xs bg-surface-container-high"></div>
						<div class="h-2.5 w-1/5 animate-pulse rounded-xs bg-surface-container-high"></div>
					</div>
				</div>
			{/each}
		</div>
	</div>
{:else if status === 'error'}
	<div class="grid justify-items-center gap-3 py-16 text-center">
		<TriangleAlert size={48} class="text-on-surface-variant" />
		<p class="text-title-md">{t('search.error.title')}</p>
		<p class="text-body-md text-on-surface-variant">{t('search.error.hint')}</p>
		<Button variant="tonal" onclick={() => attempt++}>{t('common.retry')}</Button>
	</div>
{:else if empty}
	<div class="grid justify-items-center gap-2 py-16 text-center">
		<SearchX size={48} class="text-on-surface-variant" />
		<p class="text-title-md">{t('search.empty.title', { q })}</p>
		<p class="text-body-md text-on-surface-variant">{t('search.empty.hint')}</p>
	</div>
{:else if results}
	<div class="rise mb-6 flex flex-wrap max-md:flex-nowrap max-md:overflow-x-auto max-md:py-1 no-scrollbar gap-6" role="tablist" aria-label={t('search.filters')}>
		{#each tabs as id (id)}
			{@const selected = tab === id}
			<button
				type="button"
				role="tab"
				aria-selected={selected}
				onclick={() => (tab = id)}
				class={[
					'relative shrink-0 pb-2 text-[14px] tracking-[-0.01em] transition-colors duration-150 cursor-pointer outline-none focus-visible:text-on-surface',
					selected ? 'font-bold text-on-surface' : 'font-medium text-on-surface-variant hover:text-on-surface'
				]}
			>
				<span>{t(labels[id])}</span>
				{#if selected}
					<span aria-hidden="true" class="pointer-events-none absolute bottom-0 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
				{/if}
			</button>
		{/each}
	</div>

	<div class="space-y-9 pb-6">
		{#if tab === 'all' && results.top}
			{@const top = results.top}
			{@const kind = topKind(top)}
			{@const Icon = icons[kind]}
			{@const topLink = tileHref(top)}
			<div class={counts.tracks ? 'grid grid-cols-1 items-start gap-6 lg:grid-cols-[340px_minmax(0,1fr)]' : ''}>
				<section class="rise min-w-0">
					<h2 class="mb-3.5 text-[20px] font-bold tracking-[-0.02em] text-on-surface">{t('search.top')}</h2>
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<div
						oncontextmenu={(e) => menu.openAt(() => tileMenu(top), e)}
						class="group relative flex flex-col gap-4 rounded-[18px] border border-outline-variant/65 bg-surface-container-low/95 p-5 transition-colors hover:border-outline-variant hover:bg-surface-container-high/70"
					>
						<div class="flex items-start justify-between gap-3">
							<Cover hue={top.hue} mosaic={top.mosaic} src={top.cover} px={360} round={top.kind === 'artist'} class="size-24 shrink-0 shadow-md" />
							<button
								type="button"
								aria-label={t('common.moreOptions')}
								aria-haspopup="menu"
								onclick={(e) => menu.openFrom(() => tileMenu(top), e.currentTarget)}
								class="relative z-10 grid size-9 place-items-center rounded-full text-on-surface-variant opacity-0 transition-opacity hover:bg-on-surface/8 hover:text-on-surface group-hover:opacity-100 focus-visible:opacity-100 cursor-pointer"
							>
								<Ellipsis size={18} />
							</button>
						</div>
						<div class="flex items-end justify-between gap-3">
							<div class="min-w-0 flex-1">
								{#if topLink}
									<a href={topLink} class="block truncate pb-[0.04em] text-[22px] leading-[1.24] font-extrabold tracking-[-0.025em] text-on-surface after:absolute after:inset-0 after:rounded-[18px]">{top.title}</a>
								{:else}
									<button
										type="button"
										onclick={() => void playTile(top)}
										class="block w-full truncate pb-[0.04em] text-left text-[22px] leading-[1.24] font-extrabold tracking-[-0.025em] text-on-surface after:absolute after:inset-0 after:rounded-[18px] cursor-pointer"
									>
										{top.title}
									</button>
								{/if}
								{#if top.subtitle}<p class="mt-1 truncate text-[13px] text-on-surface-variant">{top.subtitle}</p>{/if}
								<span class="mt-2.5 inline-flex h-6 items-center gap-1.5 rounded-full bg-surface-container-highest/90 px-2.5 text-[11px] font-semibold text-on-surface-variant">
									<Icon size={13} />
									{top.id.startsWith('MPSP') ? t('kind.podcast') : kindLabel(kind)}
								</span>
							</div>
							<button
								type="button"
								onclick={() => void playTile(top)}
								aria-label={t('common.playTitle', { title: top.title })}
								class="relative z-10 grid size-12 shrink-0 place-items-center rounded-full bg-[var(--seaow-play-cta-bg)] text-[var(--seaow-play-cta-ink)] shadow-lg transition-transform duration-150 hover:scale-105 active:scale-95 cursor-pointer"
							>
								<Play size={20} fill="currentColor" class="translate-x-[1px]" />
							</button>
						</div>
					</div>
				</section>

				{#if counts.tracks}
					<Section title={t('desktop.explore.matchingTracks')}>
						<TrackList tracks={results.tracks.slice(0, 5)} showAlbum warm={2} />
					</Section>
				{/if}
			</div>
		{:else if (tab === 'all' || tab === 'tracks') && counts.tracks}
			<Section title={t('search.tab.tracks')}>
				<TrackList tracks={tab === 'all' ? results.tracks.slice(0, 6) : results.tracks} showAlbum warm={2} />
			</Section>
		{/if}

		{#if (tab === 'all' || tab === 'episodes') && counts.episodes}
			<Section title={t('search.tab.episodes')}>
				<TrackList tracks={tab === 'all' ? results.episodes.slice(0, 6) : results.episodes} showAlbum warm={2} />
			</Section>
		{/if}

		{#if (tab === 'all' || tab === 'podcasts') && counts.podcasts}
			<Section title={t('search.tab.podcasts')}>
				<div class={cards}>
					{#each tab === 'all' ? results.podcasts.slice(0, 8) : results.podcasts as tl, i (i + tl.id)}
						<TileCard tile={tl} />
					{/each}
				</div>
			</Section>
		{/if}

		{#if (tab === 'all' || tab === 'artists') && counts.artists}
			<Section title={t('search.tab.artists')}>
				<div class={cards}>
					{#each tab === 'all' ? results.artists.slice(0, 8) : results.artists as tl, i (i + tl.id)}
						<TileCard tile={tl} />
					{/each}
				</div>
			</Section>
		{/if}

		{#if (tab === 'all' || tab === 'albums') && counts.albums}
			<Section title={t('search.tab.albums')}>
				<div class={cards}>
					{#each tab === 'all' ? results.albums.slice(0, 8) : results.albums as tl, i (i + tl.id)}
						<TileCard tile={tl} />
					{/each}
				</div>
			</Section>
		{/if}

		{#if (tab === 'all' || tab === 'playlists') && counts.playlists}
			<Section title={t('search.tab.playlists')}>
				<div class={cards}>
					{#each tab === 'all' ? results.playlists.slice(0, 8) : results.playlists as tl, i (i + tl.id)}
						<TileCard tile={tl} />
					{/each}
				</div>
			</Section>
		{/if}
	</div>
{/if}
{/if}
