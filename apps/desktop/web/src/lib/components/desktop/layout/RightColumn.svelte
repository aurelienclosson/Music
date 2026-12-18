<script lang="ts">
	import LibraryPanel from './LibraryPanel.svelte';
	import { ui } from '#lib/shared/ui.svelte.ts';

	// The left library column ("Ma bibliothèque"). Only mobile (< 768px) uses its drawer variant.
	let { compact = false }: { compact?: boolean } = $props();
</script>

<svelte:window
	onkeydown={(e) => {
		if (compact && e.key === 'Escape' && ui.libraryOpen) {
			ui.libraryOpen = false;
		}
	}}
/>

<div class="flex h-full min-h-0 min-w-0 flex-col">
	<div
		class={[
			'flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden border border-outline-variant/65 bg-surface-container-low/95 backdrop-blur-2xl [box-shadow:var(--seaow-shadow-floating),var(--seaow-glass-inset)] transition-[border-radius] duration-160 ease-[cubic-bezier(0.2,0,0,1)] motion-reduce:transition-none',
			ui.libraryCompact && !compact ? 'rounded-[28px]' : 'rounded-[20px]',
			compact && 'bg-surface-container/96 border-outline-variant/80 [box-shadow:var(--seaow-shadow-dialog),var(--seaow-glass-inset)]'
		]}
	>
		<LibraryPanel drawer={compact} />
	</div>
</div>
