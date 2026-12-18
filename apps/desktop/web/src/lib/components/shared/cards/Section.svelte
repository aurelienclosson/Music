<script lang="ts">
	import type { Snippet } from 'svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';

	// Zero-box editorial content section directly on canvas (validated Penpot Desktop UI).
	let { title, action, href, onopen, children }: { title: string; action?: Snippet; href?: string; onopen?: () => void; children: Snippet } = $props();
</script>

<section class="rise min-w-0">
	<div class="mb-3.5 flex min-h-8 flex-wrap items-center justify-between gap-x-3 gap-y-1.5">
		<h2 class="min-w-0 flex-1 basis-[min(100%,12rem)] truncate text-[20px] font-bold tracking-[-0.02em] text-on-surface" title={title}>
			{title}
		</h2>
		<div class="ml-auto flex shrink-0 items-center gap-3">
			{#if action}
				{@render action()}
			{/if}
			{#if href}
				<a
					{href}
					onclick={onopen}
					title={t('common.showAll')}
					class="text-[12.5px] font-semibold text-on-surface-variant transition-colors hover:text-on-surface focus-visible:text-primary"
				>
					{t('common.showAll')}
				</a>
			{/if}
		</div>
	</div>
	{@render children()}
</section>
