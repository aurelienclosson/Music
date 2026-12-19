<!--
  Desktop Expanded Sanctuary Player symmetric 2-tab bottom pill (`Paroles · File d'attente`).
  Renders equal-width `50% / 50%` (`grid-cols-2`) optically centered tabs with a smooth
  `cubic-bezier(0.32, 0.72, 0, 1)` sliding capsule indicator.
-->
<script lang="ts">
	import { ListMusic, MicVocal } from '#lib/icons/index.ts';
	import { computeDesktopPillCapsule } from '#lib/components/shared/player/nowPlayingLayout.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';

	let {
		tab,
		onselecttab
	}: {
		tab: 'lyrics' | 'next';
		onselecttab: (next: 'lyrics' | 'next') => void;
	} = $props();

	const capsule = $derived(computeDesktopPillCapsule(tab));
	const lyricsActive = $derived(tab === 'lyrics');
	const queueActive = $derived(tab === 'next');
</script>

<div
	role="tablist"
	aria-label={t('player.nowPlaying')}
	data-desktop-sanctuary-pill
	class="relative grid h-[44px] w-full max-w-[324px] grid-cols-2 items-center gap-1 rounded-full border border-[var(--seaow-v3-pill-border)] bg-[var(--seaow-v3-pill-bg)] p-1 shadow-elevation-3 backdrop-blur-2xl select-none"
>
	<!-- Sliding 50% active capsule -->
	<span
		aria-hidden="true"
		style:left={capsule.left}
		style:width={capsule.width}
		class="pointer-events-none absolute inset-y-1 rounded-full border border-on-surface/[0.08] bg-[var(--seaow-v3-pill-thumb)] shadow-xs transition-[left,width] duration-300 ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none"
	></span>

	<!-- Tab 1: Paroles -->
	<button
		type="button"
		role="tab"
		data-desktop-tab="lyrics"
		aria-selected={lyricsActive}
		onclick={() => onselecttab('lyrics')}
		class={[
			'relative z-10 inline-flex h-full min-w-0 items-center justify-center gap-2 rounded-full px-3.5 text-[12.5px] leading-none tracking-[-0.01em] transition-colors duration-200 cursor-pointer',
			lyricsActive
				? 'font-bold text-on-surface'
				: 'font-medium text-on-surface-variant hover:text-on-surface'
		]}
	>
		<MicVocal size={15} class="shrink-0" />
		<span class="truncate">{t('player.lyrics')}</span>
	</button>

	<!-- Tab 2: File d'attente -->
	<button
		type="button"
		role="tab"
		data-desktop-tab="next"
		aria-selected={queueActive}
		onclick={() => onselecttab('next')}
		class={[
			'relative z-10 inline-flex h-full min-w-0 items-center justify-center gap-2 rounded-full px-3.5 text-[12.5px] leading-none tracking-[-0.01em] transition-colors duration-200 cursor-pointer',
			queueActive
				? 'font-bold text-on-surface'
				: 'font-medium text-on-surface-variant hover:text-on-surface'
		]}
	>
		<ListMusic size={15} class="shrink-0" />
		<span class="truncate">{t('mobile.queueTab')}</span>
	</button>
</div>
