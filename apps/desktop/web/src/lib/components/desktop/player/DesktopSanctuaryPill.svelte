<!--
  Desktop v3 Sanctuary & Focus symmetric 3-tab bottom pill (Penpot N06 v3 & N07 v3).
  Renders equal 1/3 tabs (`Paroles · Focus · File d'attente`) so `Focus` stays optically centered
  beneath `Pause`, with a smooth sliding capsule indicator (`cubic-bezier(0.32, 0.72, 0, 1)`).
-->
<script lang="ts">
	import { ListMusic, MicVocal } from '#lib/icons/index.ts';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { computeDesktopPillCapsule } from '#lib/components/shared/player/nowPlayingLayout.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		tab,
		focusMode = false,
		onselecttab,
		ontogglefocus
	}: {
		tab: 'lyrics' | 'next';
		focusMode?: boolean;
		onselecttab: (next: 'lyrics' | 'next') => void;
		ontogglefocus: () => void;
	} = $props();

	const capsule = $derived(computeDesktopPillCapsule(tab, focusMode));
	const lyricsActive = $derived(!focusMode && tab === 'lyrics');
	const queueActive = $derived(!focusMode && tab === 'next');
</script>

<div
	role="tablist"
	aria-label={t('player.nowPlaying')}
	data-desktop-sanctuary-pill
	class="relative grid h-[54px] w-full max-w-[384px] grid-cols-3 items-center rounded-full border border-[var(--seaow-v3-pill-border)] bg-[var(--seaow-v3-pill-bg)] p-1 shadow-elevation-3 backdrop-blur-2xl select-none"
>
	<!-- Sliding 1/3 active capsule -->
	<span
		aria-hidden="true"
		style:left={capsule.left}
		style:width={capsule.width}
		class={[
			'pointer-events-none absolute inset-y-1 rounded-full border transition-[left,width,background-color,border-color] duration-320 ease-[cubic-bezier(0.32,0.72,0,1)] motion-reduce:transition-none',
			capsule.focusActive
				? 'border-[var(--seaow-v3-pill-focus-border)] bg-[var(--seaow-v3-pill-focus-bg)]'
				: 'border-on-surface/[0.07] bg-[var(--seaow-v3-pill-thumb)] shadow-xs'
		]}
	></span>

	<!-- Tab 1: Paroles -->
	<button
		type="button"
		role="tab"
		data-desktop-tab="lyrics"
		aria-selected={lyricsActive}
		onclick={() => {
			if (focusMode) ui.setFocusMode(false);
			onselecttab('lyrics');
		}}
		class={[
			'relative z-10 flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-2 text-[11px] leading-tight transition-colors duration-200 cursor-pointer',
			lyricsActive ? 'font-bold text-on-surface' : 'font-medium text-on-surface-variant hover:text-on-surface'
		]}
	>
		<MicVocal size={15} />
		<span class="max-w-full truncate">{t('player.lyrics')}</span>
	</button>

	<!-- Tab 2: Focus (strictly centered 1/3 column) -->
	<button
		type="button"
		role="tab"
		data-desktop-tab="focus"
		aria-selected={focusMode}
		onclick={ontogglefocus}
		class={[
			'relative z-10 flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-2 text-[11px] leading-tight transition-colors duration-200 cursor-pointer',
			focusMode
				? 'font-bold text-on-surface'
				: 'font-semibold text-primary/90 hover:text-primary'
		]}
	>
		<PhosphorIcon name="crosshair-fill" size={15} class="text-primary" />
		<span class="max-w-full truncate">{t('mobile.focus')}</span>
	</button>

	<!-- Tab 3: File d'attente -->
	<button
		type="button"
		role="tab"
		data-desktop-tab="next"
		aria-selected={queueActive}
		onclick={() => {
			if (focusMode) ui.setFocusMode(false);
			onselecttab('next');
		}}
		class={[
			'relative z-10 flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-2 text-[11px] leading-tight transition-colors duration-200 cursor-pointer',
			queueActive ? 'font-bold text-on-surface' : 'font-medium text-on-surface-variant hover:text-on-surface'
		]}
	>
		<ListMusic size={15} />
		<span class="max-w-full truncate">{t('mobile.queueTab')}</span>
	</button>
</div>
