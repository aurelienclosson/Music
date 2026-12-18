<!--
  Desktop Browse tab for Library Albums, Artists, Profiles, and Podcasts.
  Handles loading, error, empty states, tile grid, tracks list, and infinite scroll pagination.
-->
<script lang="ts">
	import { Disc3, MicVocal, User } from '#lib/icons/index.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import TileCard from '#lib/components/shared/cards/TileCard.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import type { Tile, Track } from '#lib/shared/mock.ts';

	let {
		tab,
		hasSection,
		browseLoading,
		browseError,
		activeBrowseTiles,
		sortedBrowseTiles,
		activeBrowseTracks,
		hasMore,
		loadingMoreBrowse,
		moreBrowseError,
		onretry,
		onloadmore
	}: {
		tab: string;
		hasSection: boolean;
		browseLoading: boolean;
		browseError: boolean;
		activeBrowseTiles: Tile[];
		sortedBrowseTiles: Tile[];
		activeBrowseTracks: Track[];
		hasMore: boolean;
		loadingMoreBrowse: boolean;
		moreBrowseError: boolean;
		onretry: () => void;
		onloadmore: () => void;
	} = $props();
</script>

{#if browseLoading && activeBrowseTiles.length === 0 && activeBrowseTracks.length === 0}
	<PageState status="loading" onretry={() => {}} />
{:else if browseError && activeBrowseTiles.length === 0 && activeBrowseTracks.length === 0}
	<PageState status="error" {onretry} />
{:else if activeBrowseTiles.length === 0 && activeBrowseTracks.length === 0 && (!hasSection || !hasMore)}
	<EmptyState
		title={t(tab === 'albums' ? 'empty.albumsTitle' : tab === 'artists' ? 'empty.artistsTitle' : tab === 'profiles' ? 'empty.profilesTitle' : 'empty.podcastsTitle')}
		description={t(tab === 'albums' ? 'empty.albumsHint' : tab === 'artists' ? 'empty.artistsHint' : tab === 'profiles' ? 'empty.profilesHint' : 'empty.podcastsHint')}
	>
		{#snippet icon()}
			{#if tab === 'albums'}<Disc3 size={24} />{:else if tab === 'podcasts'}<MicVocal size={24} />{:else}<User size={24} />{/if}
		{/snippet}
		{#snippet action()}
			{#if tab === 'podcasts'}
				<Button href="/browse/podcasts">{t('library.browsePodcasts')}</Button>
			{:else}
				<Button href="/explore">{t('nav.explore')}</Button>
			{/if}
		{/snippet}
	</EmptyState>
{:else}
	{#if sortedBrowseTiles.length > 0}
		<div class="music-library-grid grid w-full min-w-0 grid-cols-[repeat(auto-fill,minmax(min(var(--music-grid-card-min,158px),100%),1fr))] gap-4">
			{#each sortedBrowseTiles as tile, i (`${i}:${tile.id}`)}
				<TileCard class="w-full" {tile} />
			{/each}
		</div>
	{/if}
	{#if activeBrowseTracks.length > 0}
		<div class={sortedBrowseTiles.length > 0 ? 'mt-8' : ''}>
			<TrackList tracks={activeBrowseTracks} showAlbum showArt warm={2} />
		</div>
	{/if}
	{#if hasSection}
		<InfiniteScroll {hasMore} loading={loadingMoreBrowse} error={moreBrowseError} {onloadmore} />
	{/if}
{/if}
