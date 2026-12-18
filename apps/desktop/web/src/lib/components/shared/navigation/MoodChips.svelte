<!--
  Shared mood filter strip: preserves compact mobile (< 768px) touch chips while
  rendering pure typographic Desktop v3 mood tabs with a crimson active dot on >= 768px.
-->
<script lang="ts">
	import { LayoutGrid } from '#lib/icons/index.ts';
	import Chip from '#lib/components/shared/ui/Chip.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { moods } from '#lib/shared/mock.ts';

	let { selected = $bindable('Tout') }: { selected?: string } = $props();
</script>

<!-- Mobile (< 768px) touch chip strip preserved 100% intact -->
<div class="flex items-center gap-2 md:hidden">
	<a
		href="/search"
		aria-label={t('home.allCategories')}
		title={t('home.allCategories')}
		class="state grid size-8 shrink-0 place-items-center rounded-sm border border-outline text-on-surface-variant"
	>
		<LayoutGrid size={18} />
	</a>
	<div class="fade-x -mr-8 flex min-w-0 flex-1 gap-2 overflow-x-auto pr-8 no-scrollbar" role="group" aria-label={t('home.moods')}>
		{#each moods as m (m)}
			<Chip selected={selected === m} onclick={() => (selected = m)}>{m}</Chip>
		{/each}
	</div>
</div>

<!-- Desktop (>= 768px) pure typographic mood tabs with crimson active dot -->
<div class="hidden md:flex items-center gap-6 overflow-x-auto pb-1 no-scrollbar" role="tablist" aria-label={t('home.moods')}>
	{#each moods as m (m)}
		{@const active = selected === m}
		<button
			type="button"
			role="tab"
			aria-selected={active}
			onclick={() => (selected = m)}
			class={[
				'relative shrink-0 pb-2 text-[14px] leading-none tracking-[-0.01em] transition-colors duration-150 cursor-pointer outline-none focus-visible:text-on-surface',
				active ? 'font-bold text-on-surface' : 'font-medium text-on-surface-variant hover:text-on-surface'
			]}
		>
			<span>{m}</span>
			{#if active}
				<span aria-hidden="true" class="pointer-events-none absolute bottom-0 left-1/2 size-[5px] -translate-x-1/2 rounded-full bg-primary"></span>
			{/if}
		</button>
	{/each}
</div>
