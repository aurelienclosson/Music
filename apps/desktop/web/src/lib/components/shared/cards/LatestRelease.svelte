<script lang="ts">
	import { Ellipsis, Play } from '#lib/icons/index.ts';
	import Cover from './Cover.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { tileMenu } from '#lib/shared/menus.ts';
	import type { Tile } from '#lib/shared/mock.ts';
	import { playTile } from '#lib/shared/play.ts';

	// The newest release of an artist, put forward at the top of their page. The whole card opens the
	// release through a stretched link; the play button sits above it.
	let { tile }: { tile: Tile } = $props();

	const href = $derived(tileHref(tile));
</script>

<div class="latest-release-frame min-w-0">
<!-- svelte-ignore a11y_no_static_element_interactions -->
<section
	oncontextmenu={(e) => menu.openAt(tileMenu(tile), e)}
	class="latest-release rise state relative flex min-w-0 items-center gap-5 rounded-xl bg-surface-container-low p-5"
>
	<div class="latest-artwork w-28 shrink-0">
		<Cover hue={tile.hue} mosaic={tile.mosaic} src={tile.cover} px={360} class="w-full rounded-lg" />
	</div>
	<div class="min-w-0 flex-1">
		<p class="text-label-lg text-primary">{t('artist.latest')}</p>
		{#if href}
			<a {href} title={tile.title} class="latest-link mt-1 block truncate text-headline-sm after:absolute after:inset-0 after:rounded-xl">{tile.title}</a>
		{:else}
			<button type="button" onclick={() => void playTile(tile)} aria-label={t('common.playTitle', { title: tile.title })} title={tile.title} class="latest-link mt-1 block max-w-full truncate text-left text-headline-sm after:absolute after:inset-0 after:rounded-xl">{tile.title}</button>
		{/if}
		<p class="mt-0.5 truncate text-body-md text-on-surface-variant" title={tile.subtitle}>{tile.subtitle}</p>
	</div>
	<button
		type="button"
		aria-label={t('common.moreOptions')}
		aria-haspopup="menu"
		onclick={(e) => menu.openFrom(tileMenu(tile), e.currentTarget)}
		class="state relative z-10 grid size-10 shrink-0 place-items-center rounded-full text-on-surface-variant hover:text-on-surface"
	>
		<Ellipsis size={20} />
	</button>
	<button
		type="button"
		onclick={() => void playTile(tile)}
		aria-label={t('common.playTitle', { title: tile.title })}
		class="latest-play state relative z-10 grid size-14 shrink-0 place-items-center rounded-lg bg-primary-container text-on-primary-container shadow-elevation-3"
	>
		<Play size={24} fill="currentColor" />
	</button>
</section>
</div>

<style>
	.latest-release-frame {
		container: latest-release / inline-size;
	}

	.latest-link:focus-visible {
		outline: none;
	}

	.latest-link:focus-visible::after {
		outline: 2px solid var(--color-primary, #fa2d48);
		outline-offset: -2px;
	}

	@container latest-release (max-width: 540px) {
		.latest-release {
			gap: 12px;
			padding: 16px;
		}

		.latest-artwork {
			width: 80px;
		}

		.latest-link {
			font-size: 1.25rem;
		}

		.latest-play {
			width: 44px;
			height: 44px;
		}
	}

	@container latest-release (max-width: 360px) {
		.latest-release {
			gap: 8px;
			padding: 12px;
		}

		.latest-artwork {
			width: 56px;
		}
	}
</style>
