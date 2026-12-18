<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onDestroy } from 'svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';

	let busy = $state(false);
	let error = $state(false);
	let generation = 0;
	$effect(() => {
		void ui.deleteDialog.open;
		void ui.deleteDialog.playlistId;
		void auth.epoch;
		generation += 1;
		busy = false;
		error = false;
	});
	onDestroy(() => { generation += 1; });

	function close() {
		if (busy) return;
		ui.deleteDialog = { open: false, playlistId: '', playlistTitle: '' };
	}

	async function confirm() {
		const id = ui.deleteDialog.playlistId;
		if (!id || busy || auth.switching) return;
		busy = true;
		error = false;
		const target = ui.deleteDialog;
		const owner = generation;
		const account = auth.epoch;
		const current = () => owner === generation && account === auth.epoch && !auth.switching && ui.deleteDialog === target && target.open;
		try {
			await library.delete(id, () => {
				if (!current()) throw new DOMException('Deletion no longer belongs to this dialog', 'AbortError');
			});
			if (!current()) return;
			toast.show(t('library.playlistDeleted'));
			if (page.url.pathname === `/playlist/${id}`) {
				void goto('/library');
			}
			busy = false;
			close();
		} catch {
			if (current()) error = true;
		} finally {
			if (owner === generation) busy = false;
		}
	}
</script>

<Dialog open={ui.deleteDialog.open} {busy} title={t('library.deleteConfirmTitle')} onclose={close}>
	<p class="break-words text-body-md text-on-surface-variant">
		{t('library.deleteConfirmMessage', { title: ui.deleteDialog.playlistTitle })}
	</p>
	{#if error}<p role="alert" class="mt-3 text-body-md text-error">{t('toast.playlistEditFailed', { name: ui.deleteDialog.playlistTitle })}</p>{/if}
	{#snippet actions()}
		<Button variant="text" disabled={busy} onclick={close}>{t('common.cancel')}</Button>
		<Button variant="filled" disabled={busy || auth.switching} onclick={confirm} class="bg-error text-on-error hover:bg-error/90">
			{busy ? t('common.deleting') : t('library.deletePlaylist')}
		</Button>
	{/snippet}
</Dialog>
