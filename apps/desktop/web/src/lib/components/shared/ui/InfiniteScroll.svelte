<script lang="ts">
	import Button from './Button.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';

	let {
		hasMore,
		loading,
		error = false,
		onloadmore
	}: {
		hasMore: boolean;
		loading: boolean;
		/** Pause automatic attempts until the user explicitly retries. */
		error?: boolean;
		onloadmore: () => void;
	} = $props();

	let sentinel = $state<HTMLDivElement>();

	$effect(() => {
		if (!sentinel || !hasMore || loading || error) return;
		const root = sentinel.closest('.overflow-y-auto') ?? null;
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries[0]?.isIntersecting && hasMore && !loading && !error) {
					onloadmore();
				}
			},
			{ root, rootMargin: '600px' }
		);
		observer.observe(sentinel);
		return () => observer.disconnect();
	});
</script>

{#if hasMore}
	<div bind:this={sentinel} class="flex flex-col items-center justify-center gap-3 py-6">
		{#if loading}
			<div role="status" aria-label={t('common.loading')} class="size-6 animate-spin rounded-full border-2 border-primary border-t-transparent"></div>
		{:else if error}
			<p role="status" class="text-center text-body-md text-on-surface-variant">{t('page.moreError')}</p>
			<Button variant="tonal" onclick={onloadmore}>{t('common.retry')}</Button>
		{/if}
	</div>
{/if}
