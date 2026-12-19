<!--
  Artist catalog route (`/artist/[id]`): delegates mobile (< 768px or height < 500px) to MobileArtistView
  and renders the Desktop v3 uncropped HD wallpaper header + popular tracks & discography shelves.
-->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { Flame } from '#lib/icons/index.ts';
	import CollectionHeader from '#lib/components/shared/navigation/CollectionHeader.svelte';
	import LatestRelease from '#lib/components/shared/cards/LatestRelease.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import Section from '#lib/components/shared/cards/Section.svelte';
	import Shelves from '#lib/components/shared/cards/Shelves.svelte';
	import TrackGrid from '#lib/components/shared/tracks/TrackGrid.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { api, type ShelfView } from '#lib/shared/api.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { PageLoader } from '#lib/shared/page.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { filterRank, pageSearch } from '#lib/shared/search.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import MobileArtistView from '#lib/components/mobile/views/MobileArtistView.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';

	const id = $derived(page.params.id ?? '');
	const loader = new PageLoader('artist', page.params.id);
	let attempt = $state(0);
	let extraTracks = $state<Track[] | null>(null);
	$effect(() => {
		void attempt;
		extraTracks = null;
		return loader.load('artist', id);
	});

	// The top-bar search filters and ranks this artist's titles and albums while the page is open.
	$effect(() => pageSearch.use('artist:' + id, t('artist.fallback')));

	const v = $derived(loader.view);
	const allTracks = $derived(extraTracks ?? v?.tracks ?? []);
	const hasMore = $derived(Boolean(v?.continuation && v?.songsPlaylistId && !extraTracks));
	const needle = $derived(pageSearch.query.trim());
	const popular = $derived(needle ? filterRank(allTracks, needle, (t) => [t.title, t.album]) : allTracks.slice(0, 6));
	const playbackTracks = $derived(needle ? popular : allTracks);
	// A filtered queue must not expand later to the artist's entire catalog.
	function playFiltered(shuffled = false) {
		if (!popular.length) return;
		if (shuffled) player.playShuffled(popular);
		else {
			player.shuffle = false;
			player.play(popular, 0);
		}
	}
	// The service gives a release's year, not its date ("Single • 2025"): that is what puts the newest first.
	const yearOf = (subtitle: string) => Number(/\b(?:19|20)\d{2}\b/.exec(subtitle)?.[0] ?? 0);
	const releases = (s: ShelfView) => !s.tracks && s.tiles.length > 0 && s.tiles.every((x) => x.kind === 'album');
	const ordered = $derived((v?.shelves ?? []).map((s) => (releases(s) ? { ...s, tiles: [...s.tiles].sort((a, b) => yearOf(b.subtitle) - yearOf(a.subtitle)) } : s)));
	/**
	 * The one release put forward: the newest, single or album. The service gives a year, not a date, and
	 * lists each row newest first, so the top of every row of releases is a candidate. When several share
	 * the newest year, a single or EP wins over an album: they come out more often, so they are the
	 * likelier to be the freshest.
	 */
	const latest = $derived.by(() => {
		if (needle) return null;
		const tops = ordered.flatMap((s) => (releases(s) ? [s.tiles[0]] : []));
		const year = Math.max(0, ...tops.map((x) => yearOf(x.subtitle)));
		if (!year) return null;
		const isAlbum = (x: (typeof tops)[number]) => !x.subtitle.trim() || /^(album|\d{4}$)/i.test(x.subtitle.trim());
		const newest = tops.filter((x) => yearOf(x.subtitle) === year);
		return newest.find((x) => !isAlbum(x)) ?? newest[0];
	});
	const shelves = $derived(
		ordered
			.map((s) => ({ ...s, tiles: filterRank(s.tiles, needle, (x) => [x.title, x.subtitle]), tracks: s.tracks ? filterRank(s.tracks, needle, (x) => [x.title, x.album]) : null }))
			.filter((s) => (s.tracks ? s.tracks.length : s.tiles.length) > 0)
	);
	function loadAllArtistTracks() {
		if (!v?.songsPlaylistId || extraTracks) return;
		const targetId = v.id;
		const targetView = v;
		void api
			.playlistTracks(v.songsPlaylistId)
			.then((all) => {
				if (loader.view?.id !== targetId || all.length === 0) return;
				extraTracks = all;
				api.setCached(`page:artist:${targetId}`, { ...targetView, tracks: all, continuation: null });
			})
			.catch(() => {});
	}
</script>

{#if loader.status === 'ready' && v}
	{#if ui.mobile}
		<MobileArtistView
			id={v.id}
			title={v.title}
			stats={v.stats}
			description={v.description}
			hue={v.hue}
			cover={v.cover}
			subscribed={v.subscribed}
			tracks={playbackTracks}
			{shelves}
			{needle}
			{hasMore}
			songsPlaylistId={v.songsPlaylistId}
			onplay={() => {
				if (playbackTracks.length) {
					player.shuffle = false;
					player.play(playbackTracks, 0);
				}
			}}
			onshuffle={() => {
				if (playbackTracks.length) player.playShuffled(playbackTracks);
			}}
			onloadall={loadAllArtistTracks}
		/>
	{:else}
		<CollectionHeader
			id={v.id}
			kind={t('kind.artist')}
			title={v.title}
			byline={t('kind.artist')}
			stats={v.stats}
			hue={v.hue}
			cover={v.cover}
			tracks={allTracks}
			{playbackTracks}
			onplay={needle ? () => playFiltered() : undefined}
			onshuffle={needle ? () => playFiltered(true) : undefined}
			description={v.description}
			showCount={false}
			round
			hasMore={hasMore}
			playlistId={v.songsPlaylistId ?? undefined}
			onalltracksloaded={(all) => {
				extraTracks = all;
				api.setCached(`page:artist:${v.id}`, { ...v, tracks: all, continuation: null });
			}}
		/>

		<div class="space-y-10 pb-24">
			{#if latest}
				<LatestRelease tile={latest} />
			{/if}

			{#if popular.length}
				<Section title={t('artist.popular')}>
					<TrackGrid tracks={popular} queue={needle ? popular : allTracks} rows={3} />
				</Section>
			{/if}

			<Shelves {shelves} />

			{#if needle && !popular.length && !shelves.length}
				<p class="py-10 text-center text-body-lg text-on-surface-variant">{t('artist.noMatch', { q: needle })}</p>
			{:else if !popular.length && !shelves.length}
				<p role="status" class="py-10 text-center text-body-lg text-on-surface-variant">{t('collection.mobileEmpty')}</p>
			{/if}
		</div>
	{/if}
{:else if ui.mobile}
	<div class="min-h-full bg-[var(--mob-bg-canvas)] px-4 pt-[max(0.25rem,env(safe-area-inset-top,0px))] pb-8 text-[var(--mob-ink-primary)]">
		<div class="flex h-[44px] items-center">
			<button
				type="button"
				onclick={() => {
					if (typeof history !== 'undefined' && history.length > 1) history.back();
					else void goto('/');
				}}
				aria-label={t('nav.back')}
				class="grid size-11 -ml-2 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90"
			>
				<PhosphorIcon name="caret-left-bold" size={20} />
			</button>
		</div>
		{#if loader.status === 'error'}
			<div class="flex flex-col items-center gap-3 py-20 text-center">
				<p class="text-[16px] font-bold">{t('page.error.title')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('page.error.hint')}</p>
				<button
					type="button"
					onclick={() => attempt++}
					class="mt-1 h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
				>
					{t('common.retry')}
				</button>
			</div>
		{:else}
			<div class="flex flex-col items-center gap-4 pt-12" role="status" aria-label={t('common.loading')}>
				<div class="size-40 animate-pulse rounded-full bg-[var(--mob-bg-surface)]"></div>
				<div class="h-6 w-44 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
				<div class="h-4 w-28 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
			</div>
		{/if}
	</div>
{:else}
	<PageState status={loader.status === 'error' ? 'error' : 'loading'} onretry={() => attempt++} round />
{/if}
