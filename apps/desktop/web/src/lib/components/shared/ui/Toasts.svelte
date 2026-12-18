<script lang="ts">
	import { fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import { toast } from '#lib/shared/toast.svelte.ts';
</script>

<!-- Floating Seaow capsule notification toast -->
<div class="pointer-events-none fixed inset-x-0 bottom-36 md:bottom-28 z-[90] flex justify-center px-4" role="status" aria-live="polite" aria-atomic="true">
	{#if toast.message}
		<div
			transition:fly={{ y: 12, duration: 200, easing: cubicOut }}
			class="flex min-h-11 max-w-xl items-center gap-2.5 rounded-full border border-on-surface/12 bg-surface-container-highest/90 px-5 py-2.5 text-body-md font-medium text-on-surface shadow-[var(--seaow-shadow-floating),var(--seaow-glass-inset)] backdrop-blur-2xl will-change-[transform,opacity]"
		>
			<span aria-hidden="true" class="size-2 shrink-0 rounded-full bg-primary shadow-[0_0_8px_var(--accent)]"></span>
			<span class="min-w-0 flex-1 break-words [overflow-wrap:anywhere]">{toast.message}</span>
		</div>
	{/if}
</div>
