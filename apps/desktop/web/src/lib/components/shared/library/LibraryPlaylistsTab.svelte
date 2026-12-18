<!--
  Desktop Playlists tab with drag-and-drop reordering, hidden-playlist opacity states,
  Create Playlist card, and portal-mounted drag ghost.
  Extracted verbatim from `routes/library/+page.svelte` with identical scoped styles and DOM attributes.
-->
<script lang="ts">
	import { flip } from 'svelte/animate';
	import { cubicOut } from 'svelte/easing';
	import { Ellipsis, EyeOff, ListMusic, Plus } from '#lib/icons/index.ts';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import TileCard from '#lib/components/shared/cards/TileCard.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import type { PlaylistDragState } from '#lib/shared/libraryDrag.ts';
	import type { Collection } from '#lib/shared/mock.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		sortedPlaylists,
		drag,
		playlistGridEl = $bindable(null),
		mountGhost,
		onPlaylistPointerDown,
		onPlaylistClickCapture,
		onPlaylistContextMenu,
		onPlaylistMenu
	}: {
		sortedPlaylists: Collection[];
		drag: PlaylistDragState | null;
		playlistGridEl: HTMLElement | null;
		mountGhost: (node: HTMLElement) => { destroy(): void };
		onPlaylistPointerDown: (e: PointerEvent, pl: Collection) => void;
		onPlaylistClickCapture: (e: MouseEvent) => void;
		onPlaylistContextMenu: (e: MouseEvent, pl: Collection) => void;
		onPlaylistMenu: (e: MouseEvent, pl: Collection) => void;
	} = $props();
</script>

{#if library.isLoading && library.playlists.length === 0}
	<PageState status="loading" onretry={() => {}} />
{:else if library.loadError && library.playlists.length === 0}
	<PageState status="error" onretry={() => void library.retry()} />
{:else}
	{#if library.isLoading}
		<p role="status" class="mb-4 flex items-center gap-2 text-body-md text-on-surface-variant">
			<span aria-hidden="true" class="size-4 animate-spin rounded-full border-2 border-primary/30 border-t-primary"></span>
			{t('common.loading')}
		</p>
	{:else if library.loadError}
		<div class="mb-4 flex flex-wrap items-center gap-3 rounded-2xl border border-on-surface/10 bg-surface-container-low/75 px-4 py-3">
			<p role="status" class="min-w-0 flex-1 basis-56 text-body-md text-on-surface-variant">{t('library.refreshError')}</p>
			<Button variant="tonal" onclick={() => void library.retry()}>{t('common.retry')}</Button>
		</div>
	{/if}
	{#if sortedPlaylists.length === 0}
		<EmptyState
			title={t(library.playlists.length > 0 ? 'empty.hiddenTitle' : 'empty.playlistsTitle')}
			description={t(library.playlists.length > 0 ? 'empty.hiddenHint' : 'empty.playlistsHint')}
		>
			{#snippet icon()}
				{#if library.playlists.length > 0}<EyeOff size={24} />{:else}<ListMusic size={24} />{/if}
			{/snippet}
			{#snippet action()}
				{#if library.playlists.length > 0}
					<Button onclick={() => (library.showHidden = true)}>{t('library.showHidden')}</Button>
				{:else}
					<Button onclick={() => { ui.newPlaylistTrack = null; ui.newPlaylistOpen = true; }}>
						{#snippet icon()}<Plus size={18} />{/snippet}
						{t('library.newPlaylist')}
					</Button>
				{/if}
			{/snippet}
		</EmptyState>
	{:else}
		<div
			bind:this={playlistGridEl}
			data-dragging={drag ? 'true' : undefined}
			class="playlist-grid music-library-grid relative grid w-full min-w-0 grid-cols-[repeat(auto-fill,minmax(min(var(--music-grid-card-min,158px),100%),1fr))] gap-4 select-none"
		>
			{#each sortedPlaylists as pl (pl.id)}
				{@const isDragged = drag?.id === pl.id}
				{@const isHidden = library.isHidden(pl.id)}
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<div
					animate:flip={{ duration: isDragged ? 0 : 200, easing: cubicOut }}
					data-playlist-id={pl.id}
					onpointerdown={(e) => onPlaylistPointerDown(e, pl)}
					onclickcapture={onPlaylistClickCapture}
					oncontextmenu={(e) => onPlaylistContextMenu(e, pl)}
					class="group relative w-full min-w-0 transition-opacity duration-150 {isDragged
						? 'opacity-25'
						: isHidden
							? 'opacity-45'
							: ''}"
				>
					<TileCard
						class="w-full {isDragged ? 'ring-2 ring-primary/50' : ''}"
						tile={{
							id: pl.id,
							kind: 'playlist',
							title: pl.title,
							subtitle: pl.subtitle ?? (pl.count ? tn('collection.tracks', pl.count) : ''),
							hue: pl.hue,
							mosaic: pl.mosaic,
							cover: library.customCover(pl.id) ?? pl.cover
						}}
						oncontextmenu={(e) => onPlaylistContextMenu(e, pl)}
					/>
					<div
						data-playlist-card-menu
						class="absolute top-4 right-4 z-10 flex items-center gap-1.5"
					>
						<button
							type="button"
							onclick={(e) => {
								e.preventDefault();
								e.stopPropagation();
								onPlaylistMenu(e, pl);
							}}
							aria-label={t('common.moreOptions')}
							aria-haspopup="menu"
							class="grid size-8 max-md:size-11 place-items-center rounded-full border border-white/14 bg-black/50 text-white/90 backdrop-blur-md shadow-sm transition-[transform,opacity,background-color] duration-150 hover:scale-105 hover:bg-black/70 active:scale-92 md:opacity-0 md:group-hover:opacity-100 md:group-focus-within:opacity-100 focus-visible:opacity-100 cursor-pointer"
						>
							<Ellipsis size={16} />
						</button>
					</div>
				</div>
			{/each}

			<!-- Create Playlist Card -->
			<button
				type="button"
				onclick={() => {
					ui.newPlaylistOpen = true;
					ui.newPlaylistTrack = null;
				}}
				class="state group relative flex w-full flex-col rounded-lg border-2 border-dashed border-outline-variant/60 bg-surface-container-low/40 p-2 text-left transition-[border-color,background-color] duration-150 hover:border-primary hover:bg-surface-container-high/60 focus-visible:border-primary focus-visible:ring-2 focus-visible:ring-primary/60"
			>
				<div class="flex aspect-square w-full items-center justify-center rounded-md bg-surface-container/60 transition-colors group-hover:bg-primary/10">
					<div class="grid size-12 place-items-center rounded-full bg-primary/10 text-primary transition-colors group-hover:bg-primary group-hover:text-on-primary">
						<Plus size={24} />
					</div>
				</div>
				<span class="mt-3 block w-full truncate px-1 text-title-sm font-medium text-on-surface">
					{t('library.newPlaylist')}
				</span>
				<p class="truncate px-1 pb-1 text-body-sm text-on-surface-variant">&nbsp;</p>
			</button>
		</div>
	{/if}

	{#if drag}
		<div
			use:mountGhost
			style="width: {drag.width}px; transform: translate3d({drag.initialX}px, {drag.initialY}px, 0) scale(1.03);"
			class="pointer-events-none fixed top-0 left-0 z-[200] origin-center rounded-2xl border border-primary/45 bg-surface-container-high p-2.5 text-on-surface [box-shadow:var(--seaow-shadow-floating,0_16px_40px_-8px_rgb(15_23_42/0.22))] ring-1 ring-on-surface/12 will-change-transform"
		>
			<div class="relative overflow-hidden rounded-xl">
				<Cover
					hue={drag.pl.hue}
					mosaic={drag.pl.mosaic}
					src={library.customCover(drag.pl.id) ?? drag.pl.cover}
					px={220}
					class="aspect-square w-full rounded-xl ring-1 ring-on-surface/10"
				/>
			</div>
			<span class="mt-2.5 block w-full truncate px-1 text-left text-title-sm font-semibold text-on-surface">
				{drag.pl.title}
			</span>
			<p class="mt-0.5 truncate px-1 pb-0.5 text-body-sm text-on-surface-variant">
				{drag.pl.subtitle ?? (drag.pl.count ? tn('collection.tracks', drag.pl.count) : '')}
			</p>
		</div>
	{/if}
{/if}

<style>
	.playlist-grid[data-dragging='true'] :global([data-playlist-id] *) {
		pointer-events: none !important;
	}

	.playlist-grid[data-dragging='true'] [data-playlist-card-menu] {
		opacity: 0 !important;
	}

	.playlist-grid[data-dragging='true'] :global([data-playlist-id] button) {
		backdrop-filter: none !important;
		-webkit-backdrop-filter: none !important;
	}
</style>
