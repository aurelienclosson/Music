<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { api, isAbort, sectionKeys, type MoreView, type Section } from '#lib/shared/api.ts';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import Shelves from '#lib/components/shared/cards/Shelves.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import { openMobileTileActions } from '#lib/mobile/tileActions.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	// New releases, charts and podcasts: rows of cards (and songs/episodes) under a title.
	const section = $derived<Section | null>(
		page.params.section === 'new' || page.params.section === 'charts' || page.params.section === 'podcasts'
			? page.params.section
			: null
	);

	const initial = page.params.section ? api.getCached<MoreView>(`browse:${page.params.section}`) : null;
	let status = $state<'loading' | 'ready' | 'error'>(initial ? 'ready' : 'loading');
	let view = $state.raw<MoreView | null>(initial ?? null);
	let attempt = $state(0);
	let loadingMore = $state(false);
	let moreError = $state(false);
	let moreController: AbortController | null = null;
	const hasContent = $derived(Boolean(view && (view.tracks.length > 0 || view.shelves.some((shelf) => (shelf.tracks?.length ?? 0) > 0 || shelf.tiles.length > 0))));

	function retryBrowse() {
		if (!section) return;
		api.invalidate(`browse:${section}`);
		view = null;
		status = 'loading';
		attempt++;
	}

	$effect(() => {
		void attempt;
		const which = section;
		if (!which) return;
		moreError = false;
		untrack(() => {
			const cached = api.getCached<MoreView>(`browse:${which}`);
			if (cached) {
				view = cached;
				status = 'ready';
			} else {
				view = null;
				status = 'loading';
			}
		});

		const unsub = api.subscribe<MoreView>(`browse:${which}`, (fresh) => {
			view = fresh;
			status = 'ready';
		});

		const ctl = new AbortController();
		api
			.browse(which, ctl.signal)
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
		if (!section || !view?.continuation || loadingMore) return;
		const which = section;
		const previous = view;
		const ctl = new AbortController();
		moreController = ctl;
		loadingMore = true;
		moreError = false;
		try {
			const next = await api.more(previous.continuation!, ctl.signal);
			if (ctl.signal.aborted || section !== which || view !== previous) return;
			const seen = new Set(previous.tracks.map((track) => track.id));
			const extra = next.tracks.filter((track) => {
				if (seen.has(track.id)) return false;
				seen.add(track.id);
				return true;
			});
			view = { ...next, tracks: [...previous.tracks, ...extra], shelves: [...previous.shelves, ...next.shelves] };
			moreError = next.continuation === previous.continuation;
			api.setCached(`browse:${which}`, view);
		} catch (e) {
			if (!ctl.signal.aborted && !isAbort(e) && section === which && view === previous) moreError = true;
		} finally {
			if (moreController === ctl) {
				moreController = null;
				loadingMore = false;
			}
		}
	}
</script>

{#if ui.mobile}
	<div class="mob-page-in min-w-0 space-y-6 pb-8 pt-2 text-[var(--mob-ink-primary)]" data-mobile-browse>
		{#if !section}
			<div role="status" class="flex flex-col items-center gap-3 px-6 py-16 text-center">
				<p class="text-[14px] text-[var(--mob-ink-secondary)]">{t('explore.mobileEmpty')}</p>
				<a
					href="/explore"
					class="inline-flex h-11 items-center rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
				>
					{t('nav.explore')}
				</a>
			</div>
		{:else if status === 'ready' && view}
			{#if view.tracks.length > 0}
				<section class="px-3">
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
						<div class={view.shelves.length === 1 ? 'grid grid-cols-2 gap-3.5 px-4' : 'flex gap-3 overflow-x-auto px-4 no-scrollbar'}>
							{#each shelf.tiles as tile, tIdx (tile.kind + ':' + tile.id + ':' + tIdx)}
								{@const href = tileHref(tile)}
								{@const round = tile.kind === 'artist'}
								<a
									href={href ?? '#'}
									onclick={(e) => {
										if (!href) {
											e.preventDefault();
											void playTile(tile);
										}
									}}
									oncontextmenu={(e) => openMobileTileActions(tile, e)}
									class={[
										'flex flex-col gap-2 outline-none active:opacity-80',
										view.shelves.length === 1 ? 'min-w-0' : 'w-[122px] shrink-0'
									]}
								>
									<Cover
										hue={tile.hue}
										mosaic={tile.mosaic}
										src={tile.cover}
										px={280}
										{round}
										class={[
											view.shelves.length === 1 ? 'aspect-square w-full' : 'size-[122px]',
											round ? 'rounded-full' : 'rounded-[16px]'
										].join(' ')}
									/>
									<div class={['min-w-0 px-0.5', round && 'text-center']}>
										<p class="truncate text-[13px] font-semibold text-[var(--mob-ink-primary)]">{tile.title}</p>
										{#if tile.subtitle}
											<p class="mt-0.5 truncate text-[11px] text-[var(--mob-ink-secondary)]">{tile.subtitle}</p>
										{/if}
									</div>
								</a>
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
						onclick={retryBrowse}
						class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
					>
						{t('common.retry')}
					</button>
				</div>
			{/if}
			<InfiniteScroll hasMore={Boolean(view.continuation)} loading={loadingMore} error={moreError} onloadmore={loadMore} />
		{:else if status === 'error'}
			<div class="flex flex-col items-center gap-3 px-6 py-16 text-center">
				<p class="text-[16px] font-bold">{t('page.error.title')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('page.error.hint')}</p>
				<button
					type="button"
					onclick={retryBrowse}
					class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
				>
					{t('common.retry')}
				</button>
			</div>
		{:else}
			<div class="grid grid-cols-2 gap-3.5 px-4" role="status" aria-label={t('common.loading')}>
				{#each [0, 1, 2, 3] as i (i)}
					<div class="aspect-square animate-pulse rounded-[16px] bg-[var(--mob-bg-surface)]"></div>
				{/each}
			</div>
		{/if}
	</div>
{:else}
<h1 class="rise mb-6 text-headline-lg">{section ? t(sectionKeys[section]) : t('nav.explore')}</h1>

<div class="space-y-10 pb-6">
	{#if !section}
		<div role="status" class="grid justify-items-center gap-4 py-12 text-center">
			<p class="text-body-lg text-on-surface-variant">{t('explore.mobileEmpty')}</p>
			<Button variant="tonal" href="/explore">{t('nav.explore')}</Button>
		</div>
	{:else if status === 'ready' && view}
		{#if view.tracks.length}<TrackList tracks={view.tracks} showAlbum />{/if}
		<Shelves shelves={view.shelves} />
		{#if !hasContent && !view.continuation}
			<div role="status" class="grid justify-items-center gap-4 py-12 text-center">
				<p class="text-body-lg text-on-surface-variant">{t('explore.mobileEmpty')}</p>
				<Button variant="tonal" onclick={retryBrowse}>{t('common.retry')}</Button>
			</div>
		{/if}
		<InfiniteScroll hasMore={Boolean(view.continuation)} loading={loadingMore} error={moreError} onloadmore={loadMore} />
	{:else if status !== 'ready'}
		<PageState {status} onretry={retryBrowse} />
	{/if}
</div>
{/if}
