<script lang="ts">
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import Select from '#lib/components/shared/ui/Select.svelte';
	import Switch from '#lib/components/shared/ui/Switch.svelte';
	import { channel } from '#lib/desktop/channel.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { updater, type PostponeDelay } from '#lib/desktop/updater.svelte.ts';

	const delayOptions: { id: PostponeDelay; label: string }[] = $derived([
		{ id: '1h', label: t('update.delay1h') },
		{ id: '4h', label: t('update.delay4h') },
		{ id: '8h', label: t('update.delay8h') },
		{ id: '24h', label: t('update.delay24h') },
		{ id: 'never', label: t('update.delayNever') }
	]);

	function handleInstall() {
		void updater.install();
	}

	function handlePostpone() {
		updater.postpone(updater.selectedDelay, updater.autoInstallOnDue);
	}

	function handleClose() {
		if (updater.status === 'installing') return;
		updater.dialogOpen = false;
	}
</script>

<Dialog
	open={updater.dialogOpen}
	title={updater.status === 'installing' ? t('update.installingTitle') : t('update.availableTitle')}
	onclose={handleClose}
	busy={updater.status === 'installing'}
>
	<div class="space-y-4 pt-1">
		{#if updater.status === 'installing'}
			<div class="space-y-3 py-2 text-center">
				<div class="flex items-center justify-center gap-3">
					<span class="inline-block size-6 animate-spin rounded-full border-3 border-primary border-t-transparent"></span>
					<p class="text-body-lg font-medium text-on-surface">
						{t('update.downloading')}
						{#if updater.downloadPercent > 0}
							<span class="font-bold tabular-nums">({updater.downloadPercent}%)</span>
						{/if}
					</p>
				</div>
				<p class="text-body-md text-on-surface-variant">
					{t('update.restartHint')}
				</p>
			</div>
		{:else}
			<div>
				<p class="text-body-lg font-medium text-on-surface">
					{t('update.availableMessage', { v: updater.newVersion })}
				</p>
				<p class="text-body-sm text-on-surface-variant mt-0.5">
					{t('update.currentVersion', { v: channel.version })}
				</p>
			</div>

			{#if updater.releaseNotes}
				<div class="max-h-48 overflow-y-auto rounded-xl border border-outline-variant/30 bg-surface-container-low p-3.5 text-body-sm text-on-surface-variant leading-relaxed">
					<p class="font-semibold text-on-surface mb-1">{t('settings.releaseNotes')}</p>
					<div class="whitespace-pre-wrap">{updater.releaseNotes}</div>
				</div>
			{/if}

			<div class="rounded-2xl border border-outline-variant/20 bg-surface-container-low/70 p-4 space-y-3.5">
				<div class="flex flex-wrap items-center justify-between gap-3 sm:gap-4">
					<span class="min-w-0 text-body-md text-on-surface">{t('update.postponeDelay')}</span>
					<Select
						value={updater.selectedDelay}
						options={delayOptions}
						label={t('update.postponeDelay')}
						onchange={(v) => (updater.selectedDelay = v)}
					/>
				</div>

				{#if updater.selectedDelay !== 'never'}
					<div class="flex items-center justify-between gap-4 border-t border-outline-variant/15 pt-3">
						<div class="min-w-0 flex-1">
							<p class="text-body-md font-medium text-on-surface">{t('update.modeAuto')}</p>
							<p class="text-body-sm text-on-surface-variant">{t('update.autoInstallHint')}</p>
						</div>
						<Switch
							checked={updater.autoInstallOnDue}
							label={t('update.modeAuto')}
							onchange={(checked) => (updater.autoInstallOnDue = checked)}
						/>
					</div>
				{/if}
			</div>
		{/if}
	</div>

	{#snippet actions()}
		{#if updater.status !== 'installing'}
			<Button variant="outlined" onclick={handlePostpone}>
				{t('update.postpone')}
			</Button>
			<Button variant="filled" onclick={handleInstall}>
				{t('update.installNow')}
			</Button>
		{/if}
	{/snippet}
</Dialog>
