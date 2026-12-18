<script lang="ts">
	import { goto } from '$app/navigation';
	import { Play } from '#lib/icons/index.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import TileCard from '#lib/components/shared/cards/TileCard.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import { openMobileTileActions } from '#lib/mobile/tileActions.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { shelfPage } from '#lib/shared/shelfPage.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	// A row of the home page opened on a page of its own: everything it holds, not only what slides by.
	const shelf = $derived(shelfPage.shelf);

	// Nothing was opened (the window was refreshed in a way that lost it, or the address was typed): back home.
	$effect(() => {
		if (!shelf) void goto('/', { replaceState: true });
	});
</script>

{#if shelf}
{#if ui.mobile}
	<div class="mob-page-in min-w-0 space-y-4 pb-8 pt-2 text-[var(--mob-ink-primary)]" data-mobile-shelf>
		<div class="flex items-center justify-between gap-3 px-4">
			<h1 class="min-w-0 flex-1 text-[22px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)] break-words">
				{shelf.title}
			</h1>
			{#if shelf.tracks?.length}
				<button
					type="button"
					onclick={() => player.play(shelf.tracks ?? [], 0)}
					class="min-h-11 shrink-0 px-2 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
				>
					{t('common.playAll')}
				</button>
			{/if}
		</div>

		{#if shelf.tracks?.length}
			<div class="divide-y divide-[var(--mob-border-hairline)] px-3">
				{#each shelf.tracks as track, i (track.id + ':' + i)}
					<MobileTrackRow
						{track}
						index={i}
						action="heart"
						onplay={() => player.play(shelf.tracks ?? [], i)}
					/>
				{/each}
			</div>
		{:else if shelf.tiles.length}
			<div class="grid grid-cols-2 gap-3.5 px-4">
				{#each shelf.tiles as tile, i (`${i}:${tile.id}`)}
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
						class="flex min-w-0 flex-col gap-2 outline-none active:opacity-80"
					>
						<Cover
							hue={tile.hue}
							mosaic={tile.mosaic}
							src={tile.cover}
							px={280}
							{round}
							class={`aspect-square w-full ${round ? 'rounded-full' : 'rounded-[16px]'}`}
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
		{:else}
			<div role="status" class="flex flex-col items-center gap-3 px-6 py-14 text-center">
				<p class="text-[14px] text-[var(--mob-ink-secondary)]">{t('explore.mobileEmpty')}</p>
				<a
					href="/explore"
					class="inline-flex h-11 items-center rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
				>
					{t('nav.explore')}
				</a>
			</div>
		{/if}
	</div>
{:else}
	<div class="rise mb-6 flex flex-wrap items-center gap-4">
		<h1 class="min-w-0 flex-1 basis-[min(100%,14rem)] text-headline-md break-words">{shelf.title}</h1>
		{#if shelf.tracks?.length}
			<span class="ml-auto shrink-0">
				<Button variant="tonal" onclick={() => player.play(shelf.tracks ?? [], 0)}>
					{#snippet icon()}<Play size={18} fill="currentColor" />{/snippet}
					{t('common.playAll')}
				</Button>
			</span>
		{/if}
	</div>

	<div class="pb-6">
		{#if shelf.tracks?.length}
			<TrackList tracks={shelf.tracks} showAlbum />
		{:else if shelf.tiles.length}
			<div class="rise grid min-w-0 grid-cols-[repeat(auto-fill,minmax(min(100%,144px),1fr))] gap-2">
				{#each shelf.tiles as tile, i (`${i}:${tile.id}`)}
					<TileCard {tile} class="w-full" showMenu />
				{/each}
			</div>
		{:else}
			<div role="status" class="grid justify-items-center gap-4 py-12 text-center">
				<p class="text-body-lg text-on-surface-variant">{t('explore.mobileEmpty')}</p>
				<Button variant="tonal" href="/explore">{t('nav.explore')}</Button>
			</div>
		{/if}
	</div>
{/if}
{/if}
