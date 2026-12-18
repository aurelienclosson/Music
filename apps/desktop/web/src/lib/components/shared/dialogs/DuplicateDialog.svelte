<script lang="ts">
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import { duplicatePrompt } from '#lib/shared/duplicate.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
</script>

<Dialog open={!!duplicatePrompt.pending} title={t('duplicate.title')} onclose={() => duplicatePrompt.answer(false)}>
	{#if duplicatePrompt.pending}
		<p class="break-words text-body-md text-on-surface-variant">{t('duplicate.message', { song: duplicatePrompt.pending.song, name: duplicatePrompt.pending.playlist })}</p>
	{/if}
	{#snippet actions()}
		<Button variant="text" onclick={() => duplicatePrompt.answer(false)}>{t('common.cancel')}</Button>
		<Button variant="filled" onclick={() => duplicatePrompt.answer(true)}>{t('duplicate.add')}</Button>
	{/snippet}
</Dialog>
