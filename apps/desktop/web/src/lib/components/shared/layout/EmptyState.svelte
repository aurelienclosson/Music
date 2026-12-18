<script lang="ts">
	import type { Snippet } from 'svelte';

	let {
		title,
		description,
		icon,
		action
	}: {
		title: string;
		description: string;
		icon: Snippet;
		action?: Snippet;
	} = $props();
</script>

<section aria-label={title} class="grid min-h-64 content-center justify-items-center gap-3 px-5 py-12 text-center max-md:py-9">
	<div aria-hidden="true" class="mb-1 grid size-14 place-items-center rounded-2xl border border-on-surface/10 bg-surface-container-low text-on-surface-variant">
		{@render icon()}
	</div>
	<h2 class="max-w-lg text-title-md font-semibold text-on-surface">{title}</h2>
	<p class="max-w-md text-body-md text-on-surface-variant">{description}</p>
	{#if action}
		<div class="mt-2 flex max-w-full flex-wrap justify-center gap-2">{@render action()}</div>
	{/if}
</section>
