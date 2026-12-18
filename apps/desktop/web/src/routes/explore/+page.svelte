<script lang="ts">
	import { untrack } from 'svelte';
	import { ChartNoAxesColumn, ChevronRight, MicVocal, Smile, Sparkles } from '#lib/icons/index.ts';
	import { api, isAbort, type MoreView } from '#lib/shared/api.ts';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import Section from '#lib/components/shared/cards/Section.svelte';
	import Shelves from '#lib/components/shared/cards/Shelves.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import TrackGrid from '#lib/components/shared/tracks/TrackGrid.svelte';
	import { t, type Key } from '#lib/shared/i18n.svelte.ts';
	import { moods } from '#lib/shared/mock.ts';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import MobileQuickPlayCover from '#lib/components/mobile/ui/MobileQuickPlayCover.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import { openMobileTileActions } from '#lib/mobile/tileActions.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	// Moods and genres are not wired to the service yet: they stay a demo-only block.
	const entries: { label: Key; icon: typeof Sparkles; hue: number; href: string }[] = [
		{ label: 'explore.new', icon: Sparkles, hue: 350, href: '/browse/new' },
		{ label: 'explore.charts', icon: ChartNoAxesColumn, hue: 265, href: '/browse/charts' },
		{ label: 'search.tab.podcasts', icon: MicVocal, hue: 195, href: '/browse/podcasts' },
		...(inTauri ? [] : [{ label: 'explore.moods' as Key, icon: Smile, hue: 145, href: '#explore-moods' }])
	];

	const moodKeys: Record<string, Key> = {
		Podcasts: 'explore.mood.podcasts',
		'Détente': 'explore.mood.chill',
		Sommeil: 'explore.mood.sleep',
		Triste: 'explore.mood.sad',
		'Énergie': 'explore.mood.energy',
		'Bonne humeur': 'explore.mood.feelGood',
		'Fête': 'explore.mood.party',
		'Pour la route': 'explore.mood.commute',
		Romance: 'explore.mood.romance',
		Concentration: 'explore.mood.focus',
		Sport: 'explore.mood.workout'
	};
	const genreKeys: Key[] = [
		'explore.genre.pop',
		'explore.genre.frenchRap',
		'explore.genre.electronic',
		'explore.genre.rnb',
		'explore.genre.rock',
		'explore.genre.jazz',
		'explore.genre.classical',
		'explore.genre.indie',
		'explore.genre.afro',
		'explore.genre.kpop',
		'explore.genre.lofi',
		'explore.genre.metal'
	];
	const tags = $derived(
		[
			...moods.filter((m) => m !== 'Tout').map((m) => (moodKeys[m] ? t(moodKeys[m]) : m)),
			...genreKeys.map((key) => t(key))
		].map((label, i) => ({
			id: i,
			label,
			hue: (i * 47 + 10) % 360
		}))
	);

	const cached = api.getCached<MoreView>('browse:explore');
	let status = $state<'loading' | 'ready' | 'error'>(cached ? 'ready' : 'loading');
	let view = $state.raw<MoreView | null>(cached ?? null);
	let attempt = $state(0);
	let loadingMore = $state(false);
	let moreError = $state(false);
	let moreController: AbortController | null = null;
	const hasContent = $derived(Boolean(view && (view.tracks.length > 0 || view.shelves.some((s) => (s.tracks?.length ?? 0) > 0 || s.tiles.length > 0))));

	function retryExplore() {
		api.invalidate('browse:explore');
		view = null;
		status = 'loading';
		attempt++;
	}

	$effect(() => {
		void attempt;
		moreError = false;
		const ctl = new AbortController();
		if (!untrack(() => view)) status = 'loading';
		const unsub = api.subscribe<MoreView>('browse:explore', (fresh) => {
			view = fresh;
			status = 'ready';
		});
		api
			.browse('explore', ctl.signal)
			.then((v) => {
				if (ctl.signal.aborted) return;
				view = v;
				status = 'ready';
			})
			.catch((e: unknown) => {
				if (!ctl.signal.aborted && !isAbort(e) && !untrack(() => view)) status = 'error';
			});
		return () => {
			ctl.abort();
			unsub();
			moreController?.abort();
			moreController = null;
			loadingMore = false;
		};
	});

	async function loadMore() {
		if (!view?.continuation || loadingMore) return;
		const previous = view;
		const ctl = new AbortController();
		moreController = ctl;
		loadingMore = true;
		moreError = false;
		try {
			const next = await api.more(previous.continuation!, ctl.signal);
			if (ctl.signal.aborted || view !== previous) return;
			const seen = new Set(previous.tracks.map((track) => track.id));
			const extra = next.tracks.filter((track) => {
				if (seen.has(track.id)) return false;
				seen.add(track.id);
				return true;
			});
			view = { ...next, tracks: [...previous.tracks, ...extra], shelves: [...previous.shelves, ...next.shelves] };
			moreError = next.continuation === previous.continuation;
			api.setCached('browse:explore', view);
		} catch (e) {
			if (!ctl.signal.aborted && !isAbort(e) && view === previous) moreError = true;
		} finally {
			if (moreController === ctl) {
				moreController = null;
				loadingMore = false;
			}
		}
	}

	const card =
		'group relative flex h-20 min-w-0 items-center gap-4 overflow-hidden rounded-2xl border border-on-surface/8 bg-surface-container-low/75 px-5 text-left backdrop-blur-xl [box-shadow:var(--seaow-shadow-floating),var(--seaow-glass-inset)] transition-[transform,border-color,background-color] duration-200 hover:-translate-y-0.5 hover:border-primary/35 hover:bg-surface-container/85 focus-visible:border-primary/60 focus-visible:bg-surface-container/85 active:scale-[0.99]';
	function pickExploreCover(srcView: MoreView | null | undefined, used: Set<string>): string | undefined {
		if (!srcView) return undefined;
		for (const shelf of srcView.shelves) {
			for (const tile of shelf.tiles) {
				if (tile.cover && !used.has(tile.cover)) {
					used.add(tile.cover);
					return tile.cover;
				}
			}
			for (const tr of shelf.tracks ?? []) {
				if (tr.cover && !used.has(tr.cover)) {
					used.add(tr.cover);
					return tr.cover;
				}
			}
		}
		for (const tr of srcView.tracks) {
			if (tr.cover && !used.has(tr.cover)) {
				used.add(tr.cover);
				return tr.cover;
			}
		}
		return undefined;
	}
	const mobileCards = $derived.by(() => {
		const used = new Set<string>();
		const newCover = pickExploreCover(api.getCached<MoreView>('browse:new'), used) ?? pickExploreCover(view, used);
		const chartsCover = pickExploreCover(api.getCached<MoreView>('browse:charts'), used) ?? pickExploreCover(view, used);
		const podcastsCover = pickExploreCover(api.getCached<MoreView>('browse:podcasts'), used) ?? pickExploreCover(view, used);
		return [
			{ href: '/browse/new', label: 'explore.new' as Key, subtitle: 'mobile.explore.newSubtitle' as Key, cover: newCover, hue: 325 },
			{ href: '/browse/charts', label: 'explore.charts' as Key, subtitle: 'mobile.explore.chartsSubtitle' as Key, cover: chartsCover, hue: 24 },
			{ href: '/browse/podcasts', label: 'search.tab.podcasts' as Key, subtitle: 'mobile.explore.podcastsSubtitle' as Key, cover: podcastsCover, hue: 222 }
		];
	});
</script>

{#if ui.mobile}
	<div class="mob-page-in min-w-0 space-y-6 pb-8 pt-2 text-[var(--mob-ink-primary)]" data-mobile-explore>
		<div class="grid grid-cols-3 gap-[11px] px-4">
			{#each mobileCards as mCard (mCard.href)}
				<a
					href={mCard.href}
					data-mob-card
					class="relative block aspect-[112/104] overflow-hidden rounded-[16px] shadow-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
				>
					<Cover hue={mCard.hue} src={mCard.cover} px={260} class="size-full rounded-[16px]" />
					<span
						aria-hidden="true"
						class="pointer-events-none absolute inset-0"
						style="background: linear-gradient(180deg, rgba(0, 0, 0, 0.06) 0%, rgba(0, 0, 0, 0.22) 45%, rgba(11, 11, 15, 0.86) 100%)"
					></span>
					<div class="pointer-events-none absolute inset-x-0 bottom-0 p-2.5 text-left">
						<p class="truncate text-[13.5px] leading-tight font-bold text-white drop-shadow-xs">{t(mCard.label)}</p>
						<p class="mt-0.5 truncate text-[10.5px] leading-tight font-medium text-white/80">{t(mCard.subtitle)}</p>
					</div>
				</a>
			{/each}
		</div>

		{#if !inTauri}
			<section class="space-y-3">
				<h2 class="px-4 text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
					{t('explore.moods')}
				</h2>
				<div class="flex flex-wrap gap-2 px-4">
					{#each tags as tag (tag.id)}
						<a
							href="/search?q={encodeURIComponent(tag.label)}"
							class="inline-flex h-10 items-center gap-2 rounded-full bg-[var(--mob-bg-surface)] px-3.5 text-[13px] font-medium text-[var(--mob-ink-primary)] active:opacity-80"
						>
							<span class="size-2 shrink-0 rounded-full" style="background: hsl({tag.hue} 80% 58%)"></span>
							<span>{tag.label}</span>
						</a>
					{/each}
				</div>
			</section>
		{/if}

		{#if status === 'ready' && view}
			{#if view.tracks.length > 0}
				<section class="px-3">
					<h2 class="mb-1.5 px-1 text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('search.tab.tracks')}
					</h2>
					<div class="divide-y divide-[var(--mob-border-hairline)]">
						{#each view.tracks as track, i (track.id + ':' + i)}
							<MobileTrackRow
								{track}
								index={i}
								action="heart"
								onplay={() => player.play(view?.tracks ?? [], i)}
							/>
						{/each}
					</div>
				</section>
			{/if}

			{#each view.shelves as shelf, sIdx (shelf.title + ':' + sIdx)}
				{#if shelf.tracks?.length}
					<section class="px-3">
						<h2 class="mb-1.5 px-1 text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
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
											class="block truncate text-[13px] leading-tight font-semibold text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[14px] after:content-[''] active:opacity-80"
										>
											{tile.title}
										</a>
										{#if tile.subtitle}
											<p class="mt-0.5 truncate text-[11.5px] leading-tight text-[var(--mob-ink-secondary)]">{tile.subtitle}</p>
										{/if}
									</div>
								</div>
							{/each}
						</div>
					</section>
				{/if}
			{/each}

			{#if !hasContent && !view.continuation}
				<div role="status" class="flex flex-col items-center gap-3 px-6 py-12 text-center">
					<p class="text-[14px] text-[var(--mob-ink-secondary)]">{t('explore.mobileEmpty')}</p>
					<button
						type="button"
						onclick={retryExplore}
						class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
					>
						{t('common.retry')}
					</button>
				</div>
			{/if}
			<InfiniteScroll hasMore={Boolean(view.continuation)} loading={loadingMore} error={moreError} onloadmore={loadMore} />
		{:else if status === 'error'}
			<div class="flex flex-col items-center gap-3 px-6 py-14 text-center">
				<p class="text-[16px] font-bold">{t('page.error.title')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('page.error.hint')}</p>
				<button
					type="button"
					onclick={retryExplore}
					class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
				>
					{t('common.retry')}
				</button>
			</div>
		{:else}
			<div class="space-y-4 px-4" role="status" aria-label={t('common.loading')}>
				<div class="flex gap-3 overflow-hidden">
					{#each [0, 1, 2] as i (i)}
						<div class="size-[122px] shrink-0 animate-pulse rounded-[16px] bg-[var(--mob-bg-surface)]"></div>
					{/each}
				</div>
			</div>
		{/if}
	</div>
{:else}
<div class="rise mb-6">
	<h1 class="text-[28px] leading-tight font-extrabold tracking-[-0.03em] text-on-surface md:text-[30px]">
		{t('desktop.explore.heading')}
	</h1>
</div>

<div class="space-y-8 pb-6">
	<div class="grid grid-cols-1 gap-4 sm:grid-cols-3">
		{#each mobileCards as mCard (mCard.href)}
			<a
				href={mCard.href}
				class="group relative block h-[108px] overflow-hidden rounded-[18px] border border-outline-variant/65 shadow-sm outline-none transition-[transform,border-color] duration-200 hover:-translate-y-0.5 hover:border-primary/40 focus-visible:ring-2 focus-visible:ring-primary/50"
			>
				<div class="pointer-events-none absolute inset-0">
					<Cover hue={mCard.hue} src={mCard.cover} px={420} class="size-full rounded-[18px] transition-transform duration-500 ease-out group-hover:scale-105" />
				</div>
				<span
					aria-hidden="true"
					class="pointer-events-none absolute inset-0"
					style="background: linear-gradient(135deg, rgba(10, 10, 14, 0.25) 0%, rgba(10, 10, 14, 0.72) 55%, rgba(10, 10, 14, 0.88) 100%);"
				></span>
				<div class="relative z-10 flex h-full items-end justify-between gap-3 p-4 text-left">
					<div class="min-w-0">
						<span class="block truncate text-[16px] leading-tight font-bold text-white drop-shadow-xs">{t(mCard.label)}</span>
						<span class="mt-0.5 block truncate text-[12px] font-medium text-white/80">{t(mCard.subtitle)}</span>
					</div>
					<span class="grid size-8 shrink-0 place-items-center rounded-full bg-white/14 text-white backdrop-blur-md transition-transform duration-200 group-hover:translate-x-0.5 group-hover:bg-white/22">
						<ChevronRight size={16} />
					</span>
				</div>
			</a>
		{/each}
	</div>

	{#if !inTauri}
		<div id="explore-moods" class="scroll-mt-4">
		<Section title={t('explore.moods')}>
			<div class="flex flex-wrap gap-2">
				{#each tags as tag (tag.id)}
					<a
						href="/search?q={encodeURIComponent(tag.label)}"
						class="inline-flex h-10 items-center gap-2.5 rounded-full border border-outline-variant/60 bg-surface-container-low/90 px-4 text-left text-[13px] font-medium text-on-surface transition-colors hover:border-outline-variant hover:bg-surface-container-high"
					>
						<span class="size-2 shrink-0 rounded-full" style="background: hsl({tag.hue} 80% 58%)"></span>
						<span class="truncate">{tag.label}</span>
					</a>
				{/each}
			</div>
		</Section>
		</div>
	{/if}

	{#if status === 'ready' && view}
		{#if view.tracks.length > 0}
			<Section title={t('search.tab.tracks')}><TrackGrid tracks={view.tracks} /></Section>
		{/if}
		<Shelves shelves={view.shelves} />
		{#if !hasContent && !view.continuation}
			<div role="status" class="grid justify-items-center gap-4 py-12 text-center">
				<p class="text-body-lg text-on-surface-variant">{t('explore.mobileEmpty')}</p>
				<Button variant="tonal" onclick={retryExplore}>{t('common.retry')}</Button>
			</div>
		{/if}
		<InfiniteScroll hasMore={Boolean(view.continuation)} loading={loadingMore} error={moreError} onloadmore={loadMore} />
	{:else if status !== 'ready'}
		<PageState {status} onretry={retryExplore} />
	{/if}
</div>
{/if}
