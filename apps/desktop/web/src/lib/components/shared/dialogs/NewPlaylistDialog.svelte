<script lang="ts">
	import { goto } from '$app/navigation';
	import { onDestroy } from 'svelte';
	import type { NewPlaylist } from '#lib/shared/api.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import SegmentedButton from '#lib/components/shared/ui/SegmentedButton.svelte';
	import TextField from '#lib/components/shared/ui/TextField.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';

	const privacies: { id: NewPlaylist['privacy']; label: string }[] = [
		{ id: 'PRIVATE', label: 'privacy.private' },
		{ id: 'UNLISTED', label: 'privacy.unlisted' },
		{ id: 'PUBLIC', label: 'privacy.public' }
	];
	const privacyOptions = $derived(privacies.map((p) => ({ id: p.id, label: t(p.label as 'privacy.private') })));

	let title = $state('');
	let description = $state('');
	let privacy = $state<NewPlaylist['privacy']>('PRIVATE');
	let busy = $state(false);
	let error = $state(false);
	let generation = 0;
	const value = $derived(title.trim());
	$effect(() => {
		const open = ui.newPlaylistOpen;
		void ui.newPlaylistTrack;
		void auth.epoch;
		generation += 1;
		busy = false;
		error = false;
		if (!open) {
			title = '';
			description = '';
			privacy = 'PRIVATE';
		}
	});
	onDestroy(() => { generation += 1; });

	function close() {
		if (busy) return;
		ui.newPlaylistOpen = false;
		ui.newPlaylistTrack = null;
		title = '';
		description = '';
		privacy = 'PRIVATE';
	}

	async function submit(e?: Event) {
		e?.preventDefault();
		if (!value || busy || auth.switching) return;
		busy = true;
		error = false;
		const owner = generation;
		const account = auth.epoch;
		const input = { title: value, description, privacy };
		const track = ui.newPlaylistTrack;
		const current = () => owner === generation && account === auth.epoch && !auth.switching && ui.newPlaylistOpen;
		try {
			const pl = await library.make(input, track, () => {
				if (!current()) throw new DOMException('Creation no longer belongs to this dialog', 'AbortError');
			});
			if (!current()) return;
			toast.show(t('toast.playlistCreated', { name: input.title }));
			busy = false;
			close();
			// With a song inside the user stays where they are; an empty playlist is opened to fill it.
			if (!track) void goto(`/playlist/${pl.id}`);
		} catch {
			if (current()) error = true;
		} finally {
			if (owner === generation) busy = false;
		}
	}
</script>

<Dialog open={ui.newPlaylistOpen} {busy} title={t('menu.newPlaylist')} onclose={close}>
	<form onsubmit={submit} class="space-y-4 pt-1">
		<fieldset disabled={busy} class="min-w-0 space-y-4 border-0 p-0">
		<TextField bind:value={title} label={t('newPlaylist.title')} placeholder={t('newPlaylist.placeholder')} maxlength={150} onkeydown={(e) => e.key === 'Enter' && !e.isComposing && e.keyCode !== 229 && !e.repeat && submit(e)} />
		<TextField bind:value={description} type="textarea" rows={3} label={t('newPlaylist.description')} maxlength={5000} />
		<div class="space-y-2">
			<p class="text-title-sm text-primary">{t('newPlaylist.privacy')}</p>
			<SegmentedButton value={privacy} options={privacyOptions} label={t('newPlaylist.privacy')} onchange={(v) => (privacy = v)} />
		</div>
		{#if ui.newPlaylistTrack}
			<p class="text-body-md text-on-surface-variant">{t('newPlaylist.withTrack', { title: ui.newPlaylistTrack.title })}</p>
		{/if}
		</fieldset>
		{#if error}<p role="alert" class="text-body-md text-error">{t('toast.playlistCreateFailed')}</p>{/if}
	</form>
	{#snippet actions()}
		<Button variant="text" disabled={busy} onclick={close}>{t('common.cancel')}</Button>
		<Button variant="filled" disabled={!value || busy || auth.switching} onclick={() => submit()}>{busy ? t('common.creating') : t('common.create')}</Button>
	{/snippet}
</Dialog>
