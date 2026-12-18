<script lang="ts">
	import { artistHref } from '#lib/shared/links.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { inTauri } from '#lib/shared/settings.ts';

	// The artists of a track: one link per credited artist, separated by commas and spaces.
	let {
		track,
		class: klass = '',
		onnavigate,
		tabindex
	}: { track: Pick<Track, 'artist' | 'artistId' | 'artists'>; class?: string; onnavigate?: () => void; tabindex?: number } = $props();

	const link = 'hover:text-on-surface hover:underline';
	const credits = $derived(track.artists?.length ? track.artists : [{ name: track.artist, id: track.artistId }]);

	function clean(s: string) {
		return (s || '').replace(/,([^\s\d])/g, ', $1');
	}
</script>

<span class={klass}>
	{#each credits as a, i (`${i}:${a.name}`)}
		{#if i}<span>,&nbsp;</span>{/if}
		{#if a.id?.trim() || (!inTauri && a.name.trim())}
			<a href={artistHref(a.name, a.id?.trim())} onclick={onnavigate} class={link} {tabindex}>{clean(a.name)}</a>
		{:else}
			<span>{clean(a.name)}</span>
		{/if}
	{/each}
</span>
