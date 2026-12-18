<script lang="ts">
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import ProgressRing from '#lib/components/shared/ui/ProgressRing.svelte';
	import { mobileUiUpdater, getMobileUiUpdateCopy, mobileUiUpdateErrorMessage } from '#lib/mobile/uiUpdater.svelte.ts';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { i18n } from '#lib/shared/i18n.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';

	const copy = $derived(getMobileUiUpdateCopy(i18n.locale));
	const colon = $derived(i18n.locale === 'fr' ? ' : ' : ': ');
	const phase = $derived(mobileUiUpdater.phase);
	const title = $derived(phase === 'ready' ? copy.ready : phase === 'applying' ? copy.applying : phase === 'error' ? copy.failed : copy.title);
	const status = $derived(phase === 'checking' ? copy.checking : phase === 'available' ? copy.available
		: phase === 'downloading' ? mobileUiUpdater.verifying ? copy.verifying : copy.downloading
		: phase === 'ready' ? copy.readyHint : phase === 'applying' ? copy.applyingHint
		: phase === 'error' ? mobileUiUpdater.restartRequired ? copy.restart : mobileUiUpdateErrorMessage(mobileUiUpdater.error, i18n.locale)
		: mobileUiUpdater.checked ? copy.idle : copy.hint);
	const showProgress = $derived(['downloading', 'ready', 'applying'].includes(phase) || mobileUiUpdater.state.downloadedBytes > 0);
	$effect(() => {
		if (isAndroid && mobileUiUpdater.supported && mobileUiUpdater.dialogOpen) return registerMobileOverlay(() => mobileUiUpdater.close());
	});
	function bytes(value: number) {
		return `${new Intl.NumberFormat(i18n.locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(value / 1_000_000)} ${i18n.locale === 'fr' ? 'Mo' : 'MB'}`;
	}
</script>

{#if isAndroid && mobileUiUpdater.supported}
	<div class="mobile-ui-update-flow">
		<Dialog open={mobileUiUpdater.dialogOpen} {title} busy={mobileUiUpdater.activating} onclose={() => mobileUiUpdater.close()}>
			<div class="space-y-4 pt-1">
				<p class="text-body-md leading-relaxed text-on-surface-variant" aria-live="polite">{status}</p>
				<div class="text-body-sm text-on-surface-variant">
					<p>{copy.current}{colon}{mobileUiUpdater.state.currentUiVersion === 'embedded' ? (mobileUiUpdater.state.nativeVersion || copy.embedded) : mobileUiUpdater.state.currentUiVersion}</p>
					{#if mobileUiUpdater.state.available}<p class="mt-1 font-medium text-on-surface">{copy.section}{colon}{mobileUiUpdater.state.available.version}</p>{/if}
					<p class="mt-1">{copy.native}{colon}{mobileUiUpdater.state.nativeVersion}</p>
				</div>
				{#if showProgress}
					<div class="rounded-2xl border border-outline-variant/20 bg-surface-container-low/70 p-4">
						<div class="flex items-center gap-4" role="progressbar" aria-label={status} aria-valuemin={0} aria-valuemax={100} aria-valuenow={mobileUiUpdater.verifying || phase === 'applying' ? undefined : mobileUiUpdater.percent}>
							<ProgressRing size={40} percent={mobileUiUpdater.percent} indeterminate={mobileUiUpdater.verifying || phase === 'applying'} class="shrink-0 text-primary" />
							<div class="min-w-0 flex-1 text-body-sm tabular-nums text-on-surface-variant">
								<p class="font-semibold text-on-surface">{mobileUiUpdater.percent}%</p>
								<p>{bytes(mobileUiUpdater.state.downloadedBytes)} / {bytes(mobileUiUpdater.totalBytes)}</p>
								<p>{copy.files(mobileUiUpdater.state.completedFiles, mobileUiUpdater.totalFiles)}</p>
							</div>
						</div>
					</div>
				{/if}
				{#if mobileUiUpdater.apkBusy}<p class="text-body-sm text-on-surface-variant">{copy.apkBusy}</p>{/if}
				{#if mobileUiUpdater.accountBusy}<p class="text-body-sm text-on-surface-variant">{copy.accountBusy}</p>{/if}
			</div>
			{#snippet actions()}
				<div class="flex w-full flex-col gap-2">
					{#if phase === 'available'}
						<Button variant="filled" class="h-auto min-h-12 w-full whitespace-normal py-3" disabled={mobileUiUpdater.apkBusy || mobileUiUpdater.accountBusy || mobileUiUpdater.busy} onclick={() => void mobileUiUpdater.download()}>{copy.download}</Button>
					{:else if phase === 'ready'}
						<Button variant="filled" class="h-auto min-h-12 w-full whitespace-normal py-3" disabled={mobileUiUpdater.apkBusy || mobileUiUpdater.accountBusy || mobileUiUpdater.busy} onclick={() => void mobileUiUpdater.activate()}>{copy.activate}</Button>
					{:else if phase === 'error' && !mobileUiUpdater.restartRequired}
						<Button variant="filled" class="h-auto min-h-12 w-full whitespace-normal py-3" disabled={mobileUiUpdater.apkBusy || mobileUiUpdater.accountBusy || mobileUiUpdater.busy} onclick={() => void mobileUiUpdater.retry()}>{copy.retry}</Button>
					{:else if phase === 'idle'}
						<Button variant="outlined" class="h-auto min-h-12 w-full whitespace-normal py-3" disabled={mobileUiUpdater.apkBusy || mobileUiUpdater.accountBusy} onclick={() => void mobileUiUpdater.check(true)}>{copy.check}</Button>
					{/if}
					{#if ['checking', 'downloading', 'ready'].includes(phase)}
						<Button variant="outlined" class="h-auto min-h-12 w-full whitespace-normal py-3" disabled={mobileUiUpdater.cancelling || mobileUiUpdater.activating} onclick={() => void mobileUiUpdater.cancel()}>{mobileUiUpdater.cancelling ? copy.cancelling : copy.cancel}</Button>
					{/if}
					{#if !mobileUiUpdater.restartRequired}<Button variant="text" class="h-auto min-h-12 w-full whitespace-normal py-3" disabled={mobileUiUpdater.activating} onclick={() => mobileUiUpdater.close()}>{copy.close}</Button>{/if}
				</div>
			{/snippet}
		</Dialog>
	</div>
{/if}

<style>
	.mobile-ui-update-flow { display: contents; }
	.mobile-ui-update-flow :global(.dialog-scrim) { align-items: end; }
</style>
