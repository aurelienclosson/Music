<script lang="ts">
	import { onDestroy } from 'svelte';
	import { Ellipsis, Play } from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import Cover from './Cover.svelte';
	import { api } from '#lib/shared/api.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { tileMenu } from '#lib/shared/menus.ts';
	import type { Tile } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';

	// Zero-box editorial card directly on canvas (validated Penpot Desktop UI):
	// Clean 1:1 rounded artwork + circular bottom-right QuickPlay + top-right green download-done badge when offline.
	let {
		tile,
		playable = true,
		showMenu = false,
		oncontextmenu,
		class: klass = ''
	}: { tile: Tile; playable?: boolean; showMenu?: boolean; oncontextmenu?: (e: MouseEvent) => void; class?: string } = $props();

	const href = $derived(tileHref(tile));
	const round = $derived(tile.kind === 'artist');
	const isDownloaded = $derived(!round && offline.collectionStatus(tile.id).state === 'downloaded');
	const kindLabel = $derived(
		tile.kind === 'playlist' && /^(VL)?MPSP/.test(tile.id)
			? t('kind.podcast')
			: tile.kind === 'track' && /^MPED/.test(tile.id)
				? t('kind.episode')
				: t(`kind.${tile.kind}`)
	);
	const label = $derived(
		[
			'tile-link col-start-1 row-start-2 mt-2.5 block w-full truncate text-[13.5px] font-semibold leading-snug text-on-surface after:absolute after:inset-0 after:rounded-[14px]',
			round ? 'text-center' : 'text-left'
		].join(' ')
	);

	let hoverTimer: ReturnType<typeof setTimeout> | undefined;
	function handleEnter() {
		clearTimeout(hoverTimer);
		hoverTimer = setTimeout(() => {
			if (href) api.prefetchRoute(href);
			else if (tile.track) player.prefetch([tile.track]);
		}, 60);
	}
	function handleLeave() {
		clearTimeout(hoverTimer);
	}
	onDestroy(handleLeave);
	function handleContextMenu(e: MouseEvent) {
		if (oncontextmenu) oncontextmenu(e);
		else menu.openAt(() => tileMenu(tile), e);
	}
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	ondragstart={(e) => e.preventDefault()}
	oncontextmenu={handleContextMenu}
	onpointerenter={handleEnter}
	onpointerleave={handleLeave}
	class={[
		'music-card group/tile relative grid min-w-0 grid-cols-1 rounded-[14px] text-on-surface transition-transform duration-200 active:scale-[0.985]',
		klass || 'w-36 md:w-[var(--music-card-width,11.25rem)] shrink-0 snap-start'
	]}
>
	<div class="relative col-start-1 row-start-1 min-w-0">
		<div class="overflow-hidden {round ? 'rounded-full' : 'rounded-[14px]'} ring-1 ring-on-surface/8 shadow-elevation-1">
			<Cover
				hue={tile.hue}
				mosaic={tile.mosaic}
				src={tile.cover}
				px={240}
				{round}
				class="aspect-square w-full transition-transform duration-300 ease-[cubic-bezier(0.22,1,0.36,1)] group-hover/tile:scale-[1.03] {round ? '' : 'rounded-[14px]'}"
			/>
		</div>
		{#if isDownloaded}
			<span
				aria-label={t('offline.downloaded')}
				title={t('offline.downloaded')}
				class="pointer-events-none absolute top-2 right-2 z-10 grid size-6.5 place-items-center rounded-full bg-black/68 backdrop-blur-md shadow-xs"
			>
				<MobileStatusIcon kind="download-done" size={14} />
			</span>
		{/if}
	</div>
	{#if href}
		<a {href} draggable="false" data-sveltekit-preload-code="viewport" data-sveltekit-preload-data="hover" aria-label="{tile.title} · {kindLabel}" title={tile.title} class={label}>{tile.title}</a>
	{:else}
		<button type="button" onclick={() => void playTile(tile)} aria-label={t('common.playTitle', { title: tile.title })} title={tile.title} class={label}>{tile.title}</button>
	{/if}
	<p class={['col-start-1 row-start-3 mt-0.5 truncate pb-0.5 text-[12px] text-on-surface-variant', round && 'text-center']} title={tile.subtitle}>{tile.subtitle}</p>
	{#if playable && !round}
		<div class="relative col-start-1 row-start-1 mr-2.5 mb-2.5 self-end justify-self-end z-10 transition-[transform,opacity] duration-200 ease-[cubic-bezier(0.34,1.45,0.64,1)] group-hover/tile:scale-105 will-change-transform">
			<button
				type="button"
				onclick={() => void playTile(tile)}
				aria-label={t('common.playTitle', { title: tile.title })}
				title={t('common.playTitle', { title: tile.title })}
				class="grid size-9 place-items-center rounded-full border border-white/18 bg-[#111116]/78 text-white backdrop-blur-md shadow-lg transition-[transform,background-color] duration-200 hover:scale-110 hover:bg-[#111116]/92 active:scale-92 cursor-pointer"
			>
				<Play size={15} fill="currentColor" class="translate-x-[1px]" />
			</button>
		</div>
	{/if}
	{#if showMenu}
		<button
			type="button"
			aria-label="{t('common.moreOptions')} · {tile.title}"
			title={t('common.moreOptions')}
			aria-haspopup="menu"
			onclick={(e) => menu.openFrom(() => tileMenu(tile), e.currentTarget)}
			class="state absolute top-2 left-2 z-10 grid size-7.5 place-items-center rounded-full border border-white/15 bg-black/58 text-white shadow-sm backdrop-blur-md md:opacity-0 transition-opacity group-hover/tile:opacity-100 group-focus-within/tile:opacity-100 cursor-pointer"
		>
			<Ellipsis size={15} />
		</button>
	{/if}
</div>

<style>
	.tile-link:focus-visible {
		outline: none;
	}

	.tile-link:focus-visible::after {
		outline: 2px solid var(--color-primary, #fa2d48);
		outline-offset: 2px;
	}
</style>
