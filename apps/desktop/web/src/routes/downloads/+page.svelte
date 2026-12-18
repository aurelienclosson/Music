<script lang="ts">
	import { ArrowDown } from '#lib/icons/index.ts';
	import MobileDownloadsView from '#lib/components/mobile/views/MobileDownloadsView.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const downloadedTracks = $derived(offline.tracks.map((item) => item.track));
</script>

{#if ui.mobile}
	<MobileDownloadsView />
{:else}
	<div class="rise mb-6 flex flex-wrap items-center justify-between gap-4">
		<div>
			<h1 class="text-headline-md font-bold tracking-tight text-on-surface">{t('library.downloads')}</h1>
			<p class="mt-1 text-body-md text-on-surface-variant tabular-nums">
				{tn('collection.tracks', downloadedTracks.length)} · {offline.formatBytes(offline.totalBytes)}
			</p>
		</div>
		{#if downloadedTracks.length > 0}
			<div class="flex items-center gap-2">
				<Button variant="filled" onclick={() => { player.shuffle = false; player.play(downloadedTracks, 0); }}>
					{t('common.playAll')}
				</Button>
				<Button variant="tonal" onclick={() => player.playShuffled(downloadedTracks)}>
					{t('collection.shuffle')}
				</Button>
			</div>
		{/if}
	</div>

	{#if offline.collections.length > 0}
		<section class="mb-8 space-y-3">
			<h2 class="text-title-lg font-semibold text-on-surface">{t('offline.collections')}</h2>
			<div class="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-3">
				{#each offline.collections as col (col.id)}
					<a
						href={col.kind === 'album' ? `/album/${encodeURIComponent(col.id)}` : `/playlist/${encodeURIComponent(col.id)}`}
						class="flex flex-col gap-2 rounded-2xl border border-on-surface/8 bg-surface-container-low/75 p-2.5 transition-colors hover:bg-surface-container"
					>
						<Cover hue={col.hue} src={col.cover} px={240} class="aspect-square w-full rounded-xl" />
						<p class="truncate text-title-sm font-semibold text-on-surface">{col.title}</p>
						<p class="truncate text-body-sm text-on-surface-variant">{tn('collection.tracks', col.downloadedCount)}</p>
					</a>
				{/each}
			</div>
		</section>
	{/if}

	{#if downloadedTracks.length > 0}
		<TrackList tracks={downloadedTracks} showAlbum toolbar />
	{:else if offline.collections.length === 0}
		<EmptyState title={t('library.noDownloadsTitle')} description={t('library.noDownloadsHint')}>
			{#snippet icon()}<ArrowDown size={24} />{/snippet}
			{#snippet action()}
				<Button href="/explore">{t('nav.explore')}</Button>
			{/snippet}
		</EmptyState>
	{/if}
{/if}
