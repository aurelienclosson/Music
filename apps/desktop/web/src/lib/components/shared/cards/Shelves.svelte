<script lang="ts">
	import Carousel from './Carousel.svelte';
	import Section from './Section.svelte';
	import TileCard from './TileCard.svelte';
	import TrackGrid from '#lib/components/shared/tracks/TrackGrid.svelte';
	import type { ShelfView } from '#lib/shared/api.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { shelfPage } from '#lib/shared/shelfPage.svelte.ts';

	// Rows of a home or artist page: zero-box editorial layout directly on canvas (Penpot Desktop UI).
	let { shelves }: { shelves: ShelfView[] } = $props();

	const more = (shelf: ShelfView) => (shelf.tracks?.length ? shelf.tracks.length > 6 : shelf.tiles.length > 1);
	const visibleShelves = $derived(shelves.filter((shelf) => (shelf.tracks?.length ?? 0) > 0 || shelf.tiles.length > 0));
</script>

{#snippet playAll(tracks: Track[])}
	<button
		type="button"
		onclick={() => player.play(tracks, 0)}
		class="text-[12.5px] font-semibold text-primary transition-opacity hover:opacity-80 cursor-pointer"
	>
		{t('common.playAll')}
	</button>
{/snippet}

{#each visibleShelves as shelf, i (`${i}:${shelf.title}`)}
	{#snippet action()}{#if shelf.tracks?.length}{@render playAll(shelf.tracks)}{/if}{/snippet}
	<Section title={shelf.title} {action} href={more(shelf) ? '/shelf' : undefined} onopen={() => shelfPage.open(shelf)}>
		{#if shelf.tracks?.length}
			<TrackGrid tracks={shelf.tracks} rows={3} />
		{:else}
			<Carousel class="-mx-1.5 -my-1 flex max-md:snap-x scroll-px-2 gap-4 overflow-x-auto px-1.5 py-1">
				{#each shelf.tiles as tile, j (`${j}:${tile.id}`)}
					<TileCard {tile} showMenu />
				{/each}
			</Carousel>
		{/if}
	</Section>
{/each}
