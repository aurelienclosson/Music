<script lang="ts">
	import { untrack } from 'svelte';
	import type { Track } from '#lib/shared/mock.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { pageSearch } from '#lib/shared/search.svelte.ts';
	import Carousel from '#lib/components/shared/cards/Carousel.svelte';
	import TrackRow from './TrackRow.svelte';

	// Tracks laid out in columns of four, numbered down each column. Columns stretch to fill the
	// width; when they no longer fit the grid slides sideways and snaps to a column.
	let { tracks, queue, rows = 4 }: { tracks: Track[]; queue?: Track[]; rows?: number } = $props();

	let anchorEl = $state<HTMLElement>();
	let suggestionOffset = $state(0);

	$effect(() => {
		const bottom = pageSearch.suggestionsBottom;
		const query = pageSearch.query;
		const anchor = anchorEl;
		untrack(() => {
			if (bottom <= 0 || !anchor) {
				suggestionOffset = 0;
				return;
			}
			const firstAnchor = document.querySelector('main [data-tracklist-anchor]');
			if (firstAnchor && firstAnchor !== anchor) {
				suggestionOffset = 0;
				return;
			}
			const anchorTop = anchor.getBoundingClientRect().top;
			if (anchorTop < bottom + 12 && anchorTop >= 0) {
				suggestionOffset = Math.max(0, Math.round(bottom - anchorTop + 14));
			} else {
				void query;
				suggestionOffset = 0;
			}
		});
	});
</script>

<div bind:this={anchorEl} data-tracklist-anchor class="pointer-events-none h-0 w-full" aria-hidden="true"></div>
<div
	style:margin-top="{suggestionOffset}px"
	class={suggestionOffset > 0
		? 'track-grid-frame transition-[margin-top] duration-[460ms] ease-[cubic-bezier(0.34,1.56,0.64,1)]'
		: 'track-grid-frame transition-[margin-top] duration-300 ease-[cubic-bezier(0.22,1,0.36,1)]'}
>
	<Carousel
		class="track-grid-columns -mx-2 grid snap-x snap-mandatory scroll-px-2 grid-flow-col gap-x-4 overflow-x-auto px-2 pb-1"
		style="grid-template-rows: repeat({rows}, auto)"
	>
		{#each tracks as t, i (`${i}:${t.id}`)}
			<div class={['min-w-0', i % rows === 0 && 'snap-start']}>
				<TrackRow track={t} rank={i + 1} onplay={() => player.play(queue ?? tracks, i)} />
			</div>
		{/each}
	</Carousel>
</div>

<style>
	.track-grid-frame {
		container-type: inline-size;
	}

	.track-grid-frame :global(.track-grid-columns) {
		grid-auto-columns: minmax(clamp(268px, 82cqi, 320px), 1fr);
	}
</style>
