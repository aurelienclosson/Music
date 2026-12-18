<script lang="ts">
	import { TriangleAlert } from '#lib/icons/index.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';

	// What a page shows while its content loads, or when loading failed.
	let { status, onretry, round = false }: { status: 'loading' | 'error'; onretry: () => void; round?: boolean } = $props();
</script>

{#if status === 'loading'}
	<div role="status" aria-label={t('common.loading')}>
		<div class="mb-4 flex max-md:flex-col max-md:items-center items-end gap-7 max-md:gap-5 rounded-xl bg-surface-container-high p-7 max-md:p-5">
			<div class={['size-48 max-md:size-36 shrink-0 animate-pulse bg-surface-container-highest', round ? 'rounded-full' : 'rounded-lg']}></div>
			<div class="min-w-0 flex-1 max-md:w-full space-y-3 pb-1">
				<div class="h-4 w-16 animate-pulse rounded-full bg-surface-container-highest"></div>
				<div class="h-10 w-2/3 animate-pulse rounded-full bg-surface-container-highest"></div>
				<div class="h-4 w-1/3 animate-pulse rounded-full bg-surface-container-highest"></div>
			</div>
		</div>
		<div class="space-y-1">
			{#each [0, 1, 2, 3, 4, 5] as i (i)}
				<div class="flex h-[72px] items-center gap-4 px-4">
					<div class="size-10 animate-pulse rounded-md bg-surface-container-high"></div>
					<div class="flex-1 space-y-2">
						<div class="h-3.5 w-1/3 animate-pulse rounded-full bg-surface-container-high"></div>
						<div class="h-3 w-1/5 animate-pulse rounded-full bg-surface-container-high"></div>
					</div>
				</div>
			{/each}
		</div>
	</div>
{:else}
	<div class="grid justify-items-center gap-3 py-16 text-center">
		<TriangleAlert size={48} class="text-on-surface-variant" />
		<p class="text-title-md">{t('page.error.title')}</p>
		<p class="text-body-md text-on-surface-variant">{t('page.error.hint')}</p>
		<Button variant="tonal" onclick={onretry} class="mt-2">{t('common.retry')}</Button>
	</div>
{/if}
