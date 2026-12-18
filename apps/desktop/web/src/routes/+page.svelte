<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { Compass } from '#lib/icons/index.ts';
	import { api, isAbort, type MoreView } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import Hero from '#lib/components/shared/navigation/Hero.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import Shelves from '#lib/components/shared/cards/Shelves.svelte';
	import MobileHomeView from '#lib/components/mobile/views/MobileHomeView.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';

	let cached = api.getCached<MoreView>('home');
	let status = $state<'loading' | 'ready' | 'error'>(cached ? 'ready' : 'loading');
	let view = $state.raw<MoreView | null>(cached ?? null);
	let loadingMore = $state(false);
	let moreError = $state(false);
	let moreController: AbortController | null = null;
	let attempt = $state(0);
	let lastEpoch = auth.epoch;
	let wasSwitching = false;

	let hour = $state(new Date().getHours());
	onMount(() => {
		const timer = setInterval(() => { hour = new Date().getHours(); }, 60_000);
		return () => clearInterval(timer);
	});
	const greeting = $derived(hour >= 5 && hour < 12 ? t('home.morning') : hour >= 12 && hour < 18 ? t('home.afternoon') : t('home.evening'));
	const who = $derived(ui.displayName.trim() || (auth.signedIn ? auth.name : ''));

	// The language is part of the request, so changing it reloads the page.
	// When auth.epoch changes or account switching completes, reset completely and re-fetch.
	$effect(() => {
		void attempt;
		const currentEpoch = auth.epoch;
		const switching = auth.switching;

		// While account switching is in progress, immediately reset view and show loading state
		if (switching) {
			wasSwitching = true;
			view = null;
			status = 'loading';
			api.invalidate('home');
			return;
		}

		// When auth.epoch changes or switching completes, clear cache and force clean reload
		const epochChanged = currentEpoch !== lastEpoch;
		const forceReload = epochChanged || wasSwitching;
		if (forceReload) {
			lastEpoch = currentEpoch;
			wasSwitching = false;
			view = null;
			status = 'loading';
			api.invalidate('home');
		}

		const ctl = new AbortController();
		moreError = false;
		if (!untrack(() => view) || (isAndroid && attempt > 0)) status = 'loading';
		const unsub = api.subscribe<MoreView>('home', (fresh) => {
			view = fresh;
			status = 'ready';
		});
		api
			.home(ctl.signal, forceReload || (isAndroid && attempt > 0))
			.then((v) => {
				if (ctl.signal.aborted) return;
				view = v;
				status = 'ready';
			})
			.catch((e: unknown) => {
				if (!ctl.signal.aborted && !isAbort(e) && (!untrack(() => view) || (isAndroid && attempt > 0))) status = 'error';
			});
		return () => {
			ctl.abort();
			unsub();
			moreController?.abort();
			moreController = null;
			loadingMore = false;
		};
	});

	// The card at the top: the first playlist or album of the home page, else its first song.
	const featured = $derived.by((): { title: string; subtitle: string; hue: number; mosaic?: number[]; cover?: string; href?: string | null; play: () => void } | null => {
		const shelves = view?.shelves ?? [];
		for (const shelf of shelves) {
			const tile = shelf.tiles.find((x) => x.kind === 'playlist' || x.kind === 'album');
			if (tile) return { title: tile.title, subtitle: tile.subtitle, hue: tile.hue, mosaic: tile.mosaic, cover: tile.cover, href: tileHref(tile), play: () => void playTile(tile) };
		}
		const song = (isAndroid ? view?.tracks[0] : undefined) ?? shelves.find((x) => x.tracks?.length)?.tracks?.[0];
		if (!song) return null;
		return { title: song.title, subtitle: song.artist, hue: song.hue, mosaic: undefined, cover: song.cover, href: null, play: () => player.play([song], 0) };
	});

	const homeShelves = $derived.by(() => {
		const shelves = isAndroid && view?.tracks.length
			? [{ title: t('home.quick'), tiles: [], tracks: view.tracks }, ...view.shelves]
			: view?.shelves ?? [];
		return shelves.map((shelf) => {
			const lower = shelf.title.toLowerCase();
			const isLibraryShelf = lower.includes('bibliothèque') || lower.includes('bibliotheque') || lower.includes('from your library') || lower.includes('de votre');
			if (isLibraryShelf && shelf.tiles.length > 10) {
				return { ...shelf, tiles: shelf.tiles.slice(0, 10) };
			}
			return shelf;
		});
	});

	let desktopCategory = $state<'popular' | 'tracks' | 'albums' | 'artists' | 'podcasts'>('popular');
	const desktopCategories: { id: 'popular' | 'tracks' | 'albums' | 'artists' | 'podcasts'; label: Parameters<typeof t>[0] }[] = [
		{ id: 'popular', label: 'mobile.tab.popular' },
		{ id: 'tracks', label: 'search.tab.tracks' },
		{ id: 'albums', label: 'search.tab.albums' },
		{ id: 'artists', label: 'search.tab.artists' },
		{ id: 'podcasts', label: 'search.tab.podcasts' }
	];

	const desktopShelves = $derived.by(() => {
		if (desktopCategory === 'popular') return homeShelves;
		if (desktopCategory === 'tracks') {
			const withTracks = homeShelves.filter((s) => (s.tracks?.length ?? 0) > 0 || s.tiles.some((x) => x.kind === 'track'));
			return withTracks.length > 0 ? withTracks : homeShelves;
		}
		if (desktopCategory === 'albums') {
			const albums = homeShelves
				.map((s) => ({ ...s, tracks: null, tiles: s.tiles.filter((x) => x.kind === 'album') }))
				.filter((s) => s.tiles.length > 0);
			return albums.length > 0 ? albums : homeShelves;
		}
		if (desktopCategory === 'artists') {
			const artists = homeShelves
				.map((s) => ({ ...s, tracks: null, tiles: s.tiles.filter((x) => x.kind === 'artist') }))
				.filter((s) => s.tiles.length > 0);
			return artists.length > 0 ? artists : homeShelves;
		}
		const podcasts = homeShelves
			.map((s) => ({
				...s,
				tracks: null,
				tiles: s.tiles.filter((x) => x.id.startsWith('MPSP') || s.title.toLowerCase().includes('podcast'))
			}))
			.filter((s) => s.tiles.length > 0);
		return podcasts;
	});

	async function more() {
		const v = view;
		if (!v?.continuation || loadingMore) return;
		const ctl = new AbortController();
		moreController = ctl;
		loadingMore = true;
		moreError = false;
		try {
			const next = await api.more(v.continuation, ctl.signal);
			if (ctl.signal.aborted || view !== v) return;
			const seen = new Set(v.tracks.map((track) => track.id));
			const extra = next.tracks.filter((track) => {
				if (seen.has(track.id)) return false;
				seen.add(track.id);
				return true;
			});
			view = { tracks: isAndroid || ui.mobile ? [...v.tracks, ...extra] : [], shelves: [...v.shelves, ...next.shelves], continuation: next.continuation };
			if (isAndroid) moreError = next.continuation === v.continuation && next.shelves.length === 0 && extra.length === 0;
			api.setCached('home', view);
		} catch (error) {
			if (!ctl.signal.aborted && !isAbort(error) && view === v) moreError = true;
		} finally {
			if (moreController === ctl) {
				moreController = null;
				loadingMore = false;
			}
		}
	}
</script>

{#if ui.mobile}
	<MobileHomeView
		{view}
		{status}
		{loadingMore}
		moreError={isAndroid && moreError}
		onretry={() => attempt++}
		onloadmore={more}
	/>
{:else}
	<div class="min-w-0 space-y-6 pb-4">
		<header class="rise flex flex-col gap-3">
			<h1 class="truncate text-[28px] leading-tight font-extrabold tracking-[-0.03em] text-on-surface md:text-[30px]">
				{who ? `${greeting}, ${who}` : greeting}
			</h1>
			<div
				class="flex items-center gap-6 overflow-x-auto pb-1 no-scrollbar"
				role="tablist"
				aria-label={t('nav.home')}
			>
				{#each desktopCategories as cat (cat.id)}
					{@const active = desktopCategory === cat.id}
					<button
						type="button"
						role="tab"
						aria-selected={active}
						onclick={() => (desktopCategory = cat.id)}
						class={[
							'relative shrink-0 pb-2 text-[14px] tracking-[-0.01em] transition-colors duration-150 cursor-pointer outline-none focus-visible:text-on-surface',
							active ? 'font-bold text-on-surface' : 'font-medium text-on-surface-variant hover:text-on-surface'
						]}
					>
						<span>{t(cat.label)}</span>
						{#if active}
							<span
								aria-hidden="true"
								class="pointer-events-none absolute bottom-0 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"
							></span>
						{/if}
					</button>
				{/each}
			</div>
		</header>

		{#if status === 'ready' && view && featured && desktopCategory === 'popular'}
			<Hero
				title={featured.title}
				subtitle={featured.subtitle}
				hue={featured.hue}
				mosaic={featured.mosaic}
				cover={featured.cover}
				href={featured.href}
				onplay={featured.play}
			/>
		{/if}

		{#if status === 'ready' && view}
			{#if desktopCategory === 'podcasts' && desktopShelves.length === 0}
				<EmptyState title={t('search.tab.podcasts')} description={t('empty.podcastsHint')}>
					{#snippet icon()}<Compass size={24} />{/snippet}
					{#snippet action()}
						<Button href="/browse/podcasts">{t('library.browsePodcasts')}</Button>
					{/snippet}
				</EmptyState>
			{:else}
				<Shelves shelves={desktopShelves} />
				{#if !desktopShelves.some((shelf) => shelf.tiles.length || shelf.tracks?.length) && !view.continuation}
					<EmptyState title={t('home.empty.title')} description={t('home.empty.hint')}>
						{#snippet icon()}<Compass size={24} />{/snippet}
						{#snippet action()}
							<Button variant="tonal" onclick={() => attempt++}>{t('common.retry')}</Button>
							<Button href="/explore">{t('nav.explore')}</Button>
						{/snippet}
					</EmptyState>
				{/if}
			{/if}
			<InfiniteScroll hasMore={Boolean(view.continuation)} loading={loadingMore} error={isAndroid && moreError} onloadmore={more} />
		{:else if status !== 'ready'}
			<PageState {status} onretry={() => attempt++} />
		{/if}
	</div>
{/if}
