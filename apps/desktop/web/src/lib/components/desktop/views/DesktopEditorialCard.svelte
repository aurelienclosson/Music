<!--
  Desktop v3 borderless square editorial card (Penpot N01/D01/N02).
  Renders 16px rounded artwork, top-left download-done badge, bottom-right hover play CTA,
  and clean title/subtitle hierarchy directly on the page canvas.
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import { Play } from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import { api } from '#lib/shared/api.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { tileMenu } from '#lib/shared/menus.ts';
	import type { Tile } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';

	let {
		tile,
		playable = true,
		class: klass = ''
	}: {
		tile: Tile;
		playable?: boolean;
		class?: string;
	} = $props();

	const href = $derived(tileHref(tile));
	const round = $derived(tile.kind === 'artist');
	const isDownloaded = $derived(
		!round &&
			(tile.kind === 'track'
				? offline.isDownloaded(tile.id)
				: offline.collectionStatus(tile.id).state === 'downloaded')
	);
	const kindLabel = $derived(
		tile.kind === 'playlist' && /^(VL)?MPSP/.test(tile.id)
			? t('kind.podcast')
			: tile.kind === 'track' && /^MPED/.test(tile.id)
				? t('kind.episode')
				: t(`kind.${tile.kind}`)
	);

	const subtitleText = $derived.by(() => {
		const raw = tile.subtitle?.trim() ?? '';
		if (!raw) return kindLabel;
		return raw.replace(/\s*•\s*/g, ' · ');
	});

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
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	ondragstart={(e) => e.preventDefault()}
	oncontextmenu={(e) => menu.openAt(() => tileMenu(tile), e)}
	onpointerenter={handleEnter}
	onpointerleave={handleLeave}
	class={[
		'music-card group/card relative flex min-w-0 flex-col rounded-[16px] text-on-surface transition-transform duration-200 active:scale-[0.985]',
		klass
	]}
>
	<div class="relative min-w-0">
		<div
			class={[
				'overflow-hidden ring-1 ring-on-surface/[0.08] [box-shadow:var(--seaow-shadow-floating)]',
				round ? 'rounded-full' : 'rounded-[16px]'
			]}
		>
			<Cover
				hue={tile.hue}
				mosaic={tile.mosaic}
				src={tile.cover}
				px={320}
				{round}
				class="aspect-square w-full transition-transform duration-300 ease-[cubic-bezier(0.22,1,0.36,1)] group-hover/card:scale-[1.03] {round ? '' : 'rounded-[16px]'}"
			/>
		</div>

		{#if isDownloaded}
			<span
				aria-label={t('offline.downloaded')}
				title={t('offline.downloaded')}
				class="pointer-events-none absolute top-2.5 left-2.5 z-10 grid size-7 place-items-center rounded-full bg-white/92 shadow-xs backdrop-blur-md dark:bg-[#0A0A0E]/72"
			>
				<MobileStatusIcon kind="download-done" size={14} />
			</span>
		{/if}

		{#if playable && !round}
			<button
				type="button"
				onclick={() => void playTile(tile)}
				aria-label={t('common.playTitle', { title: tile.title })}
				title={t('common.playTitle', { title: tile.title })}
				class="absolute right-3 bottom-3 z-10 grid size-10 place-items-center rounded-full border border-white/16 bg-[#0A0A0E]/82 text-white opacity-0 shadow-md backdrop-blur-md transition-[opacity,transform,background-color] duration-200 ease-[cubic-bezier(0.22,1,0.36,1)] group-hover/card:opacity-100 group-focus-within/card:opacity-100 hover:scale-108 hover:bg-[#0A0A0E]/94 active:scale-94 cursor-pointer"
			>
				<Play size={16} fill="currentColor" class="translate-x-[1px]" />
			</button>
		{/if}
	</div>

	{#if href}
		<a
			{href}
			draggable="false"
			data-sveltekit-preload-code="viewport"
			data-sveltekit-preload-data="hover"
			aria-label="{tile.title} · {kindLabel}"
			title={tile.title}
			class={[
				'card-primary-link mt-2.5 block w-full truncate text-[14.5px] leading-snug font-bold tracking-[-0.01em] text-on-surface after:absolute after:inset-0 after:rounded-[16px]',
				round ? 'text-center' : 'text-left'
			]}
		>
			{tile.title}
		</a>
	{:else}
		<button
			type="button"
			onclick={() => void playTile(tile)}
			aria-label={t('common.playTitle', { title: tile.title })}
			title={tile.title}
			class={[
				'card-primary-link mt-2.5 block w-full truncate text-[14.5px] leading-snug font-bold tracking-[-0.01em] text-on-surface after:absolute after:inset-0 after:rounded-[16px] cursor-pointer',
				round ? 'text-center' : 'text-left'
			]}
		>
			{tile.title}
		</button>
	{/if}

	<p
		class={[
			'mt-0.5 truncate text-[12.5px] font-medium text-on-surface-variant',
			round ? 'text-center' : 'text-left'
		]}
		title={subtitleText}
	>
		{subtitleText}
	</p>
</div>

<style>
	.card-primary-link:focus-visible {
		outline: none;
	}

	.card-primary-link:focus-visible::after {
		outline: 2px solid var(--seaow-color-primary, #fa2d48);
		outline-offset: 3px;
	}
</style>
