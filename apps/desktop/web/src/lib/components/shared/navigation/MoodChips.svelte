<script lang="ts">
	import { LayoutGrid } from '#lib/icons/index.ts';
	import Chip from '#lib/components/shared/ui/Chip.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { moods } from '#lib/shared/mock.ts';

	let { selected = $bindable('Tout') }: { selected?: string } = $props();
</script>

<div class="flex items-center gap-2">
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
