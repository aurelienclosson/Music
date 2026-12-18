<!--
  Desktop Downloads tab displaying pending offline download queue, downloaded collections grid,
  and downloaded track list. Extracted verbatim from `routes/library/+page.svelte`.
-->
<script lang="ts">
	import { ArrowDown, Ellipsis } from '#lib/icons/index.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import TileCard from '#lib/components/shared/cards/TileCard.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { collectionMenu } from '#lib/shared/menus.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { offline, type OfflineCollectionItem } from '#lib/shared/offline.svelte.ts';

	let {
		sortedDownloadedCollections,
		downloadedTrackList,
		orderedDownloadedTracks = $bindable([])
	}: {
		sortedDownloadedCollections: OfflineCollectionItem[];
		downloadedTrackList: Track[];
		orderedDownloadedTracks: Track[];
	} = $props();
</script>

{#if sortedDownloadedCollections.length === 0 && downloadedTrackList.length === 0 && offline.queueIds.length === 0}
	<EmptyState title={t('library.noDownloadsTitle')} description={t('library.noDownloadsHint')}>
		{#snippet icon()}<ArrowDown size={24} />{/snippet}
		{#snippet action()}<Button href="/explore">{t('empty.chooseDownloads')}</Button>{/snippet}
	</EmptyState>
{:else}
	{#if offline.queueIds.length > 0}
		<div role="status" class="mb-5 flex items-center gap-3 rounded-2xl border border-on-surface/10 bg-surface-container-low/75 px-4 py-3 text-body-md text-on-surface-variant">
			<span aria-hidden="true" class="size-5 shrink-0 animate-spin rounded-full border-2 border-primary/30 border-t-primary"></span>
			<span>{tn('library.mobilePendingDownloads', offline.queueIds.length)}</span>
		</div>
	{/if}
	{#if sortedDownloadedCollections.length > 0}
		<div class="music-library-grid grid w-full min-w-0 grid-cols-[repeat(auto-fill,minmax(min(var(--music-grid-card-min,158px),100%),1fr))] gap-4">
			{#each sortedDownloadedCollections as col (col.id)}
				{@const colTracks = col.trackIds.map((tid) => offline.getTrack(tid)).filter((tr): tr is Track => tr !== null)}
				<div class="group relative w-full min-w-0">
					<TileCard
						class="w-full"
						tile={{
							id: col.id,
							kind: col.kind === 'podcast' ? 'playlist' : col.kind,
							title: col.title,
							subtitle: col.subtitle || tn('collection.tracks', col.trackIds.length),
							hue: col.hue,
							cover: col.cover ?? undefined
						}}
					/>
					<button
						type="button"
						onclick={(e) => {
							e.preventDefault();
							e.stopPropagation();
							menu.openFrom(
								collectionMenu({
									id: col.id,
									title: col.title,
									subtitle: col.subtitle,
									hue: col.hue,
									cover: col.cover,
									tracks: colTracks,
									kind: col.kind
								}),
								e.currentTarget
							);
						}}
						aria-label={t('common.moreOptions')}
						aria-haspopup="menu"
						class="absolute top-4 right-4 z-10 grid size-8 max-md:size-11 place-items-center rounded-full border border-white/14 bg-black/50 text-white/90 backdrop-blur-md shadow-sm transition-transform duration-150 hover:scale-105 active:scale-92 md:opacity-0 md:group-hover:opacity-100 md:group-focus-within:opacity-100 focus-visible:opacity-100"
					>
						<Ellipsis size={16} />
					</button>
				</div>
			{/each}
		</div>
	{/if}
	{#if downloadedTrackList.length > 0}
		<div class={sortedDownloadedCollections.length > 0 ? 'mt-8' : ''}>
			<TrackList tracks={downloadedTrackList} showAlbum showArt toolbar warm={1} bind:ordered={orderedDownloadedTracks} />
		</div>
	{/if}
{/if}
