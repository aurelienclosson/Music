<script lang="ts">
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';

	// Once the account is fine, the track that was refused starts.
	$effect(() => {
		if (auth.gate && auth.allowed) {
			auth.gate = null;
			player.retry();
		}
	});

	function close() {
		auth.gate = null;
	}

	function switchAccount() {
		if (isAndroid && auth.busy) return;
		if (!isAndroid) close();
		void auth.switchAccount();
	}
</script>

<Dialog open={auth.gate !== null} title={auth.gate === 'premium' ? t('gate.premium.title') : t('gate.signin.title')} onclose={close}>
	<p class="text-body-md text-on-surface-variant">
		{auth.gate === 'premium' ? t('gate.premium.body', { name: auth.name }) : t('gate.signin.body')}
	</p>
	{#snippet actions()}
		<Button variant="text" onclick={close}>{t('common.close')}</Button>
		{#if auth.gate === 'premium'}
			<Button variant="filled" onclick={switchAccount} disabled={auth.busy}>
				{auth.switching ? t('account.switching') : t('gate.switch')}
			</Button>
		{:else}
			<Button variant="filled" onclick={() => auth.login()} disabled={auth.busy}>
				{auth.busy ? t('account.signingIn') : t('account.signIn')}
			</Button>
		{/if}
	{/snippet}
</Dialog>
