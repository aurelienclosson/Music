<!--
  Desktop v3 Home View ("Think Different · Le Sanctuaire Sonore" — Penpot N01 v3 Nocturne & D01 v3 Daylight).
  Implements the editorial greeting + typographic mood tabs, ~58%/~42% asymmetric Hero + "En rotation"
  quick-pick showcase, 5-column "Écoutés récemment ›" square artwork grid, and borderless YTM shelves.
-->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { ChevronRight, Compass } from '#lib/icons/index.ts';
	import DesktopEditorialCard from '#lib/components/desktop/views/DesktopEditorialCard.svelte';
	import DesktopEditorialTrackRow from '#lib/components/desktop/views/DesktopEditorialTrackRow.svelte';
	import DesktopMoodTabs, { type DesktopTabItem } from '#lib/components/desktop/views/DesktopMoodTabs.svelte';
	import { extractFirstName } from '#lib/components/desktop/views/immersiveArtwork.ts';
	import Hero from '#lib/components/shared/navigation/Hero.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import { api, type MoreView, type PageView, type ShelfView } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { i18n, t } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
	import type { Tile, Track } from '#lib/shared/mock.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player, shuffle } from '#lib/shared/player.svelte.ts';
	import { shelfPage } from '#lib/shared/shelfPage.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';

	type HomeMoodId = 'forYou' | 'chill' | 'focus' | 'night' | 'podcasts';

	interface SpotlightSlide {
		id: string;
		title: string;
		subtitle: string;
		hue: number;
		mosaic?: number[];
		cover?: string | null;
		href: string | null;
		tile?: Tile;
		track?: Track;
	}

	let {
		view,
		status,
		greeting,
		who,
		shelves,
		loadingMore = false,
		moreError = false,
		onretry,
		onloadmore
	}: {
		view: MoreView | null;
		status: 'loading' | 'ready' | 'error';
		greeting: string;
		who: string;
		shelves: ShelfView[];
		loadingMore?: boolean;
		moreError?: boolean;
		onretry: () => void;
		onloadmore: () => void;
	} = $props();

	let activeMood = $state<HomeMoodId>('forYou');
	let activeSlide = $state(0);
	let fallbackTracks = $state.raw<Track[]>([]);

	const moodTabs = $derived<DesktopTabItem<HomeMoodId>[]>([
		{ id: 'forYou', label: i18n.locale === 'fr' ? 'Pour vous' : 'For you' },
		{ id: 'chill', label: t('explore.mood.chill') },
		{ id: 'focus', label: t('mobile.focus') },
		{ id: 'night', label: t('desktop.eq.preset.night') },
		{ id: 'podcasts', label: t('search.tab.podcasts') }
	]);

	const rotationLabel = $derived(i18n.locale === 'fr' ? 'En rotation' : 'On rotation');
	const greetingFirstName = $derived(extractFirstName(who));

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

	// Extract direct tracks from the Home payload for the 4-row "En rotation" quick-pick column.
	const feedTracks = $derived.by(() => {
		const raw: Track[] = [...(view?.tracks ?? [])];
		for (const shelf of shelves) {
			if (shelf.tracks?.length) raw.push(...shelf.tracks);
			for (const tl of shelf.tiles) {
				if (tl.track) raw.push(tl.track);
			}
		}
		return dedupeTracks(raw);
	});

	// Hydrate supplemental quick-pick tracks from history / liked / charts when a Home feed only returns card shelves.
	$effect(() => {
		if (status !== 'ready' || feedTracks.length >= 4) {
			fallbackTracks = [];
			return;
		}
		const cachedCharts = api.getCached<MoreView>('browse:charts');
		const cachedLiked = auth.signedIn ? api.getCached<PageView>('page:playlist:LM') : undefined;
		const immediate = dedupeTracks([
			...(cachedLiked?.tracks ?? []),
			...(cachedCharts?.tracks ?? []),
			...(cachedCharts?.shelves.flatMap((s) => s.tracks ?? []) ?? [])
		]);
		if (immediate.length >= 4) {
			fallbackTracks = immediate.slice(0, 12);
			return;
		}

		const ctl = new AbortController();
		const jobs: Promise<Track[]>[] = [];
		if (auth.signedIn) {
			jobs.push(
				api
					.history(ctl.signal)
					.then((h) => h.flatMap((s) => s.tracks ?? []))
					.catch(() => [])
			);
		}
		jobs.push(
			api
				.browse('charts', ctl.signal)
				.then((c) => [...c.tracks, ...c.shelves.flatMap((s) => s.tracks ?? [])])
				.catch(() => [])
		);
		void Promise.all(jobs).then((lists) => {
			if (ctl.signal.aborted) return;
			fallbackTracks = dedupeTracks([...immediate, ...lists.flat()]).slice(0, 12);
		});
		return () => ctl.abort();
	});

	const rotationPool = $derived(dedupeTracks([...feedTracks, ...fallbackTracks]));
	const rotationRows = $derived(rotationPool.slice(0, 4));

	// Build up to 4 photographic Hero spotlight slides from featured playlists/albums.
	const spotlightSlides = $derived.by((): SpotlightSlide[] => {
		const candidates: Tile[] = [];
		for (const shelf of shelves) {
			for (const tl of shelf.tiles) {
				if (tl.kind === 'playlist' || tl.kind === 'album') {
					candidates.push(tl);
				}
			}
		}
		const unique = dedupeTiles(candidates);
		const withArt = unique.filter((tl) => Boolean(tl.cover) || Boolean(tl.mosaic?.length));
		const chosen = (withArt.length > 0 ? withArt : unique).slice(0, 4);

		if (chosen.length > 0) {
			return chosen.map((tl) => {
				const ownPl =
					tl.kind === 'playlist'
						? library.playlists.find((p) => library.normId(p.id) === library.normId(tl.id))
						: undefined;
				let subtitle = tl.subtitle?.trim() ?? '';
				if (!subtitle && ownPl?.subtitle) subtitle = ownPl.subtitle;
				if (!subtitle && who && ownPl) {
					subtitle = i18n.locale === 'fr' ? `Par ${who}` : `By ${who}`;
				}
				return {
					id: `${tl.kind}:${tl.id}`,
					title: tl.title,
					subtitle,
					hue: tl.hue,
					mosaic: tl.mosaic,
					cover: tl.cover ?? (tl.kind === 'playlist' ? library.getCover(tl.id) : null),
					href: tileHref(tl) ?? null,
					tile: tl
				};
			});
		}

		const firstSong = rotationPool[0];
		if (!firstSong) return [];
		return [
			{
				id: `track:${firstSong.id}`,
				title: firstSong.title,
				subtitle: firstSong.artist,
				hue: firstSong.hue,
				cover: firstSong.cover,
				href: null,
				track: firstSong
			}
		];
	});

	const clampedSlideIdx = $derived(
		spotlightSlides.length === 0 ? 0 : Math.min(activeSlide, spotlightSlides.length - 1)
	);
	const currentSlide = $derived(spotlightSlides[clampedSlideIdx] ?? null);

	async function playSpotlight(slide: SpotlightSlide, shuffled: boolean) {
		if (slide.track) {
			player.shuffle = false;
			player.play([slide.track], 0);
			return;
		}
		const tile = slide.tile;
		if (!tile) return;
		if (shuffled || tile.kind === 'artist' || tile.kind === 'track') {
			await playTile(tile);
			return;
		}
		const initialAccount = auth.epoch;
		try {
			const kind = tile.kind === 'playlist' ? 'playlist' : 'album';
			const pageData = await api.page(kind, tile.id);
			if (auth.epoch !== initialAccount) return;
			const reconciled =
				kind === 'playlist'
					? membership.reconcile(tile.id, pageData.tracks, pageData.addedOrder)
					: pageData.tracks;
			const ordered =
				kind === 'playlist' && pageData.addedOrder === 'oldest-first'
					? [...reconciled].reverse()
					: reconciled;
			if (ordered.length === 0) {
				toast.show(t('toast.nothingToPlay'));
				return;
			}
			player.shuffle = false;
			player.play(ordered, 0);
			const qv = player.queueVersion;
			if (kind === 'playlist' && pageData.continuation) {
				const plKey = playlistKey(tile.id);
				void api
					.playlistTracks(plKey)
					.then((fullRaw) => {
						if (auth.epoch !== initialAccount) return;
						const fullRec = membership.reconcile(plKey, fullRaw, pageData.addedOrder);
						const fullOrd =
							pageData.addedOrder === 'oldest-first' ? [...fullRec].reverse() : fullRec;
						if (player.queueVersion === qv && fullOrd.length > ordered.length && player.current) {
							player.setOriginalQueue(fullOrd);
							if (player.shuffle) {
								const curId = player.current.id;
								const rest = fullOrd.filter((tr, idx) => idx !== fullOrd.findIndex((x) => x.id === curId));
								player.setQueue([player.current, ...shuffle(rest)], 0);
							} else {
								const curIdx = fullOrd.findIndex((tr) => tr.id === player.current?.id);
								player.setQueue(fullOrd, curIdx >= 0 ? curIdx : player.index);
							}
						}
					})
					.catch(() => {});
			}
		} catch {
			if (auth.epoch === initialAccount) toast.show(t('toast.loadFailed'));
		}
	}

	function openShelfView(shelf: ShelfView) {
		shelfPage.open(shelf);
		void goto('/shelf');
	}

	function openRotationAll() {
		if (rotationPool.length === 0) return;
		openShelfView({ title: rotationLabel, tiles: [], tracks: rotationPool });
	}

	const moodKeywords: Record<Exclude<HomeMoodId, 'forYou' | 'podcasts'>, RegExp> = {
		chill: /détente|detente|chill|relax|calme|calm|doux|soft|acoustic|acoustique|ambient|ambiant|lo-?fi|peace/i,
		focus: /focus|concentr|study|étude|etude|work|travail|piano|instrument|deep|flow|zen/i,
		night: /nuit|night|soir|evening|midnight|minuit|sleep|sommeil|nocturn|lune|moon|dream|rêve/i
	};

	// Identify the primary "Écoutés récemment" shelf for the signature 5-column showcase below Hero.
	const recentShelfIndex = $derived.by(() => {
		const byTitle = shelves.findIndex((s) =>
			s.tiles.length > 0 &&
			/écoutés récemment|ecoutes recemment|recently played|listen again|à réécouter|a reecouter|bibliothèque|library/i.test(
				s.title
			)
		);
		if (byTitle >= 0) return byTitle;
		return shelves.findIndex((s) => s.tiles.length > 0);
	});

	const recentShelf = $derived(recentShelfIndex >= 0 ? shelves[recentShelfIndex] : null);

	// Skip the single quick-picks track shelf that already feeds "En rotation" so it isn't duplicated immediately below.
	const primaryTrackShelfIndex = $derived(
		shelves.findIndex((s) => (s.tracks?.length ?? 0) > 0 && s.tiles.length === 0)
	);

	const remainingForYouShelves = $derived(
		shelves.filter(
			(s, idx) =>
				idx !== recentShelfIndex &&
				idx !== primaryTrackShelfIndex &&
				((s.tracks?.length ?? 0) > 0 || s.tiles.length > 0)
		)
	);

	const filteredMoodShelves = $derived.by((): ShelfView[] => {
		if (activeMood === 'forYou') return [];
		if (activeMood === 'podcasts') {
			return shelves
				.map((s) => ({
					...s,
					tracks: null,
					tiles: s.tiles.filter(
						(x) =>
							/^(VL)?MPSP/.test(x.id) ||
							/podcast|émission|episode|épisode/i.test(`${s.title} ${x.subtitle}`)
					)
				}))
				.filter((s) => s.tiles.length > 0);
		}
		const pattern = moodKeywords[activeMood];
		const matchedShelves: ShelfView[] = [];
		const matchedTiles: Tile[] = [];
		for (const s of shelves) {
			if (pattern.test(s.title)) {
				matchedShelves.push(s);
			} else {
				for (const tl of s.tiles) {
					if (pattern.test(`${tl.title} ${tl.subtitle}`)) matchedTiles.push(tl);
				}
			}
		}
		const uniqueMatchedTiles = dedupeTiles(matchedTiles);
		if (uniqueMatchedTiles.length > 0) {
			const label = moodTabs.find((m) => m.id === activeMood)?.label ?? '';
			matchedShelves.unshift({ title: label, tiles: uniqueMatchedTiles, tracks: null });
		}
		if (matchedShelves.length > 0) return matchedShelves;
		// Graceful fallback when live titles don't carry literal mood words: surface collection shelves cleanly.
		return shelves.filter((s) => s.tiles.length > 0);
	});
</script>

<div class="min-w-0 space-y-9 pb-24">
	<header class="rise flex flex-wrap items-baseline justify-between gap-x-8 gap-y-3 pt-1">
		<h1 class="min-w-0 truncate pb-[0.05em] text-[30px] lg:text-[32px] leading-[1.22] font-extrabold tracking-[-0.03em] text-on-surface">
			{greetingFirstName ? `${greeting}, ${greetingFirstName}` : greeting}
		</h1>

		<DesktopMoodTabs
			tabs={moodTabs}
			active={activeMood}
			ariaLabel={t('nav.home')}
			onselect={(id) => (activeMood = id as HomeMoodId)}
		/>
	</header>

	{#if status === 'ready' && view}
		{#if activeMood === 'forYou'}
			{#if currentSlide || rotationRows.length > 0}
				<div class="grid grid-cols-1 items-stretch gap-7 lg:grid-cols-[minmax(0,1.38fr)_minmax(0,1fr)]">
					{#if currentSlide}
						<Hero
							title={currentSlide.title}
							subtitle={currentSlide.subtitle}
							hue={currentSlide.hue}
							mosaic={currentSlide.mosaic}
							cover={currentSlide.cover}
							href={currentSlide.href}
							slideCount={spotlightSlides.length}
							activeSlide={clampedSlideIdx}
							onplay={() => void playSpotlight(currentSlide, false)}
							onshuffle={currentSlide.tile ? () => void playSpotlight(currentSlide, true) : undefined}
							onslide={(idx) => (activeSlide = idx)}
						/>
					{/if}

					{#if rotationRows.length > 0}
						<section class="rise flex min-w-0 flex-col">
							<div class="mb-3 flex h-7 items-center justify-between gap-3 px-1">
								<h2 class="truncate text-[20px] leading-[1.25] font-bold tracking-[-0.02em] text-on-surface">
									{rotationLabel}
								</h2>
								{#if rotationPool.length > 4}
									<button
										type="button"
										onclick={openRotationAll}
										class="shrink-0 text-[13px] leading-none font-semibold text-primary transition-opacity hover:opacity-80 cursor-pointer"
									>
										{t('mobile.viewAll')}
									</button>
								{/if}
							</div>

							<div role="table" aria-label={rotationLabel} class="flex flex-1 flex-col justify-between gap-1">
								{#each rotationRows as tr, idx (`${tr.id}:${idx}`)}
									<DesktopEditorialTrackRow
										track={tr}
										coverSize={48}
										onplay={() => player.play(rotationPool, idx)}
									/>
								{/each}
							</div>
						</section>
					{/if}
				</div>
			{/if}

			{#if recentShelf && recentShelf.tiles.length > 0}
				<section class="rise min-w-0 space-y-4">
					<div class="flex items-baseline justify-between gap-4">
						<button
							type="button"
							onclick={() => openShelfView(recentShelf)}
							class="group inline-flex min-w-0 items-center gap-1.5 text-left cursor-pointer outline-none focus-visible:text-primary"
						>
							<span class="truncate text-[22px] font-extrabold tracking-[-0.025em] text-on-surface">
								{t('mobile.home.recentlyPlayed')}
							</span>
							<ChevronRight size={18} class="shrink-0 text-on-surface-variant transition-transform duration-150 group-hover:translate-x-0.5" />
						</button>

						{#if recentShelf.tiles.length > 5}
							<button
								type="button"
								onclick={() => openShelfView(recentShelf)}
								class="shrink-0 text-[13px] font-semibold text-primary transition-opacity hover:opacity-80 cursor-pointer"
							>
								{t('mobile.viewAll')}
							</button>
						{/if}
					</div>

					<div class="grid grid-cols-2 gap-5 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5">
						{#each recentShelf.tiles.slice(0, 5) as tile, idx (`${tile.kind}:${tile.id}:${idx}`)}
							<DesktopEditorialCard {tile} />
						{/each}
					</div>
				</section>
			{/if}

			{#each remainingForYouShelves as shelf, sIdx (`${sIdx}:${shelf.title}`)}
				<section class="rise min-w-0 space-y-4">
					<div class="flex items-baseline justify-between gap-4">
						{#if (shelf.tiles.length > 5) || ((shelf.tracks?.length ?? 0) > 6)}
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

						<div class="flex shrink-0 items-center gap-4">
							{#if shelf.tracks?.length}
								<button
									type="button"
									onclick={() => player.play(shelf.tracks ?? [], 0)}
									class="text-[13px] font-semibold text-primary transition-opacity hover:opacity-80 cursor-pointer"
								>
									{t('common.playAll')}
								</button>
							{:else if shelf.tiles.length > 5}
								<button
									type="button"
									onclick={() => openShelfView(shelf)}
									class="text-[13px] font-semibold text-primary transition-opacity hover:opacity-80 cursor-pointer"
								>
									{t('mobile.viewAll')}
								</button>
							{/if}
						</div>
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

			{#if !currentSlide && rotationRows.length === 0 && !recentShelf && remainingForYouShelves.length === 0 && !view.continuation}
				<EmptyState title={t('home.empty.title')} description={t('home.empty.hint')}>
					{#snippet icon()}<Compass size={24} />{/snippet}
					{#snippet action()}
						<Button variant="tonal" onclick={onretry}>{t('common.retry')}</Button>
						<Button href="/explore">{t('nav.explore')}</Button>
					{/snippet}
				</EmptyState>
			{/if}
		{:else if activeMood === 'podcasts' && filteredMoodShelves.length === 0}
			<EmptyState title={t('search.tab.podcasts')} description={t('empty.podcastsHint')}>
				{#snippet icon()}<Compass size={24} />{/snippet}
				{#snippet action()}
					<Button href="/browse/podcasts">{t('library.browsePodcasts')}</Button>
				{/snippet}
			</EmptyState>
		{:else}
			{#each filteredMoodShelves as shelf, sIdx (`mood:${activeMood}:${sIdx}:${shelf.title}`)}
				<section class="rise min-w-0 space-y-4">
					<div class="flex items-baseline justify-between gap-4">
						<h2 class="truncate text-[21px] font-bold tracking-[-0.02em] text-on-surface">
							{shelf.title}
						</h2>
						{#if shelf.tiles.length > 10}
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
							{#each shelf.tracks.slice(0, 10) as tr, tIdx (`${tr.id}:${tIdx}`)}
								<DesktopEditorialTrackRow
									track={tr}
									coverSize={48}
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
		{/if}

		<InfiniteScroll hasMore={Boolean(view.continuation)} loading={loadingMore} error={moreError} {onloadmore} />
	{:else if status !== 'ready'}
		<PageState {status} {onretry} />
	{/if}
</div>
