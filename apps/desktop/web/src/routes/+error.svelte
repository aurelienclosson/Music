<script lang="ts">
	import { page } from '$app/state';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { House, RotateCcw, TriangleAlert } from '#lib/icons/index.ts';

	const missing = $derived(page.status === 404);

	function retry() {
		window.location.reload();
	}
</script>

<div class="flex min-h-[400px] flex-col items-center justify-center p-8 text-center select-none">
	<div class="mb-4 grid size-16 place-items-center rounded-full bg-error-container text-on-error-container shadow-elevation-1">
		<TriangleAlert size={32} />
	</div>
	<p class="mb-2 text-label-lg tabular-nums text-on-surface-variant">{page.status || 500}</p>
	<h1 class="text-headline-md font-bold text-on-surface">{t(missing ? 'page.notFound.title' : 'page.error.title')}</h1>
	<p class="mt-2 max-w-md text-body-lg text-on-surface-variant">
		{t(missing ? 'page.notFound.hint' : 'page.error.hint')}
	</p>
	<div class="mt-6 flex flex-wrap justify-center gap-3">
		{#if !missing}
			<Button variant="filled" onclick={retry}>
				{#snippet icon()}<RotateCcw size={18} />{/snippet}
				{t('common.retry')}
			</Button>
		{/if}
		<Button variant={missing ? 'filled' : 'tonal'} href="/">
			{#snippet icon()}<House size={18} />{/snippet}
			{t('nav.home')}
		</Button>
	</div>
</div>
