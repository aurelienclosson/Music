<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import CollectionHeader from '#lib/components/shared/navigation/CollectionHeader.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import Shelves from '#lib/components/shared/cards/Shelves.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { PageLoader } from '#lib/shared/page.svelte.ts';
	import { filterRank, pageSearch } from '#lib/shared/search.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import MobileCollectionView from '#lib/components/mobile/views/MobileCollectionView.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';

	const id = $derived(page.params.id ?? '');
	const loader = new PageLoader('album', page.params.id);
	let attempt = $state(0);
	$effect(() => {
		void attempt;
		return loader.load('album', id);
	});

	// The top-bar search filters and ranks this album while the page is open.
	$effect(() => pageSearch.use('album:' + id, t('album.fallback')));

	const v = $derived(loader.view);
	const needle = $derived(pageSearch.query.trim());
	const shown = $derived(filterRank(v?.tracks ?? [], needle, (t) => [t.title, t.artist]));
	let orderedTracks = $state.raw<typeof shown>([]);
	const playableTracks = $derived(orderedTracks.length > 0 ? orderedTracks : shown);
</script>

{#if loader.status === 'ready' && v}
	{#if ui.mobile}
		<MobileCollectionView
			kind="album"
			id={v.id}
			title={v.title}
			byline={v.byline}
			bylineHref={v.bylineHref}
			subtitle={v.subtitle}
			stats={v.stats}
			description={v.description}
			hue={v.hue}
			cover={v.cover}
			audioPlaylistId={v.audioPlaylistId}
			inLibrary={v.inLibrary}
			tracks={playableTracks}
			allTracks={v.tracks}
			count={v.count}
			{needle}
			shelves={v.shelves}
			onplay={() => {
				if (playableTracks.length) {
					player.shuffle = false;
					player.play(playableTracks, 0);
				}
			}}
			onshuffle={() => {
				if (playableTracks.length) player.playShuffled(playableTracks);
			}}
		/>
	{:else}
		<CollectionHeader id={v.id} kind={t('kind.album')} title={v.title} byline={v.byline} bylineHref={v.bylineHref} hue={v.hue} cover={v.cover} tracks={v.tracks} playbackTracks={playableTracks} stats={v.stats} description={v.description} />
		{#key v.id}
			<TrackList tracks={shown} showArt={false} toolbar warm={2} bind:ordered={orderedTracks} />
		{/key}
		{#if needle && shown.length === 0}
			<p class="py-10 text-center text-body-lg text-on-surface-variant">{t('page.noMatch', { q: needle })}</p>
		{:else if v.tracks.length === 0}
			<p role="status" class="py-10 text-center text-body-lg text-on-surface-variant">{t('collection.mobileEmpty')}</p>
		{/if}
		{#if v.shelves.length}
			<div class="mt-10 space-y-10 pb-6"><Shelves shelves={v.shelves} /></div>
		{/if}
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
				<div class="size-44 animate-pulse rounded-[20px] bg-[var(--mob-bg-surface)]"></div>
				<div class="h-6 w-48 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
				<div class="h-4 w-32 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
			</div>
		{/if}
	</div>
{:else}
	<PageState status={loader.status === 'error' ? 'error' : 'loading'} onretry={() => attempt++} />
{/if}
