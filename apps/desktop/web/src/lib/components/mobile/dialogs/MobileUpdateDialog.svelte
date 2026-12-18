<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { channel } from '#lib/desktop/channel.svelte.ts';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { mobileUiUpdater } from '#lib/mobile/uiUpdater.svelte.ts';
	import { mobileUpdater } from '#lib/mobile/updater.svelte.ts';
	import { getMobileUpdateCopy, getUpdateGuidance } from '#lib/mobile/updateGuidance.ts';
	import { i18n, t } from '#lib/shared/i18n.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';

	const currentVersion = $derived.by(() => {
		if (mobileUiUpdater.supported && mobileUiUpdater.state.nativeVersion) {
			return mobileUiUpdater.state.nativeVersion;
		}
		if (isAndroid && typeof window !== 'undefined') {
			try {
				const info = JSON.parse(window.__SEAOW_ANDROID__?.getAppBuildInfo?.() ?? '{}');
				if (typeof info.versionName === 'string' && info.versionName) return info.versionName;
			} catch {
				// ignore bridge parse failure
			}
		}
		return mobileUiUpdater.state.nativeVersion || channel.version;
	});
	const copy = $derived(getMobileUpdateCopy(i18n.locale));
	const guidance = $derived(
		getUpdateGuidance({
			stage: mobileUpdater.stage,
			errorReason: mobileUpdater.errorReason,
			installerStatus: mobileUpdater.installerStatus
		})
	);
	const storeManaged = $derived(
		mobileUpdater.isStoreManaged || !mobileUpdater.allowsApkSideload || guidance.kind === 'store'
	);

	// Auto-acknowledge a persisted `completed` snapshot from a previous update so native state
	// and overlayOpen never stay stuck and silently block subsequent APK or OTA UI update checks.
	$effect(() => {
		if (isAndroid && mobileUpdater.overlayOpen && mobileUpdater.stage === 'completed') {
			mobileUpdater.dismissResult();
		}
	});

	// Unbypassable whenever a newer native Android release is available or an install workflow is active
	const modalOpen = $derived(
		isAndroid &&
			!(mobileUpdater.stage === 'completed' && !mobileUpdater.newVersion) &&
			(mobileUpdater.dialogOpen ||
				mobileUpdater.overlayOpen ||
				(Boolean(mobileUpdater.newVersion) &&
					['available', 'installing', 'failed'].includes(mobileUpdater.status)))
	);

	const targetVersion = $derived(mobileUpdater.newVersion || currentVersion);

	// Current visual step index (1..3 for direct APK, 1..2 for authorized store)
	const activeStep = $derived.by(() => {
		if (storeManaged) {
			return mobileUpdater.overlayOpen || mobileUpdater.stage === 'installing' ? 2 : 1;
		}
		if (mobileUpdater.overlayOpen || mobileUpdater.status === 'installing') {
			switch (mobileUpdater.stage) {
				case 'preparing':
				case 'downloading':
					return 1;
				case 'ready':
				case 'permission':
					return 2;
				case 'confirmation':
				case 'installing':
				case 'completed':
					return 3;
				case 'error':
					if (guidance.kind === 'permission') return 2;
					if (guidance.kind === 'aborted' || guidance.kind === 'blocked' || guidance.kind === 'unknown') return 3;
					return 1;
				case 'cancelled':
					return mobileUpdater.downloadPercent >= 100 ? 3 : 1;
			}
		}
		return 1;
	});

	const totalSteps = $derived(storeManaged ? 2 : 3);

	const step1Done = $derived(!storeManaged && activeStep > 1);
	const step2Done = $derived(!storeManaged && activeStep > 2);

	const isDownloading = $derived(
		!storeManaged &&
			mobileUpdater.overlayOpen &&
			(mobileUpdater.stage === 'preparing' || mobileUpdater.stage === 'downloading')
	);

	const isInstalling = $derived(
		!storeManaged &&
			mobileUpdater.overlayOpen &&
			(mobileUpdater.stage === 'installing' || mobileUpdater.confirmingInstall)
	);

	function megabytes(bytes: number): string {
		return `${new Intl.NumberFormat(i18n.locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(bytes / 1_000_000)} ${t('update.mobileMegabytes')}`;
	}

	const formattedSize = $derived(
		mobileUpdater.downloadTotal
			? megabytes(mobileUpdater.downloadTotal)
			: mobileUpdater.downloadBytes > 0
				? megabytes(mobileUpdater.downloadBytes)
				: ''
	);

	const step1Description = $derived.by(() => {
		if (step1Done) {
			return formattedSize
				? t('mobile.guidedUpdate.step1DoneSize', { v: targetVersion, size: formattedSize })
				: t('mobile.guidedUpdate.step1Done', { v: targetVersion });
		}
		if (isDownloading && mobileUpdater.downloadBytes > 0) {
			return mobileUpdater.downloadTotal
				? t('update.mobileDownloadedBytes', {
						got: megabytes(mobileUpdater.downloadBytes),
						total: megabytes(mobileUpdater.downloadTotal)
					})
				: t('update.mobileDownloadedUnknown', { got: megabytes(mobileUpdater.downloadBytes) });
		}
		return t('mobile.guidedUpdate.step1Desc', { v: targetVersion });
	});

	const progressPercent = $derived.by(() => {
		if (storeManaged) return activeStep === 2 ? 65 : 25;
		if (isDownloading) {
			return Math.max(6, Math.min(34, Math.round(mobileUpdater.downloadPercent * 0.34)));
		}
		if (activeStep === 1) return 10;
		if (activeStep === 2) return 67;
		if (mobileUpdater.stage === 'installing') {
			const p = mobileUpdater.installationPercent ?? 50;
			return Math.max(75, Math.min(99, Math.round(67 + p * 0.33)));
		}
		return 88;
	});

	const progressStatusLabel = $derived.by(() => {
		if (isDownloading) return t('mobile.guidedUpdate.statusDownloading');
		if (isInstalling) return t('mobile.guidedUpdate.statusInstalling');
		if (activeStep >= 2) return t('mobile.guidedUpdate.statusReady');
		return t('mobile.guidedUpdate.statusWaiting');
	});

	const errorHint = $derived.by(() => {
		if (mobileUpdater.stage === 'error') {
			return guidance.kind ? copy.guidance[guidance.kind].hint : t('update.mobileFailedHint');
		}
		if (mobileUpdater.stage === 'cancelled') {
			return t('update.mobileCancelledHint');
		}
		if (mobileUpdater.stage === 'ready' && mobileUpdater.errorReason === 'revalidation_failed') {
			return t('update.mobileRecheckFailed');
		}
		return '';
	});

	const ctaState = $derived.by(() => {
		if (storeManaged) {
			return {
				label: copy.openStoreAction(mobileUpdater.storeName),
				disabled: false,
				action: () => {
					mobileUpdater.openStoreListing();
				}
			};
		}
		if (isDownloading) {
			const pct = mobileUpdater.downloadPercent;
			return {
				label: pct > 0 ? `${t('update.downloading')} (${pct} %)` : t('update.preparing'),
				disabled: true,
				action: () => {}
			};
		}
		if (isInstalling) {
			return {
				label: t('mobile.guidedUpdate.ctaInstalling'),
				disabled: true,
				action: () => {}
			};
		}
		if (mobileUpdater.overlayOpen && mobileUpdater.stage === 'ready') {
			return {
				label: t('mobile.guidedUpdate.ctaInstall'),
				disabled: mobileUpdater.confirmingInstall,
				action: () => void mobileUpdater.confirmInstall()
			};
		}
		if (
			mobileUpdater.overlayOpen &&
			(mobileUpdater.stage === 'permission' || mobileUpdater.stage === 'confirmation') &&
			mobileUpdater.supportsPreparedInstall
		) {
			return {
				label: t('mobile.guidedUpdate.ctaContinue'),
				disabled: mobileUpdater.requestingConfirmation,
				action: () => mobileUpdater.retryConfirmation()
			};
		}
		if (mobileUpdater.stage === 'error') {
			return {
				label:
					guidance.retry === 'redownload'
						? copy.redownloadAction
						: t('mobile.guidedUpdate.ctaRetry'),
				disabled: false,
				action: () => void mobileUpdater.install()
			};
		}
		if (mobileUpdater.stage === 'cancelled') {
			return {
				label: t('mobile.guidedUpdate.ctaContinue'),
				disabled: false,
				action: () => void mobileUpdater.install()
			};
		}
		return {
			label: t('mobile.guidedUpdate.ctaDownload'),
			disabled: false,
			action: () => void mobileUpdater.install()
		};
	});

	// Absorb Android hardware Back button so the guided update cannot be bypassed
	$effect(() => {
		if (!modalOpen) return;
		return registerMobileOverlay(() => {
			// Intentionally non-dismissible until the update completes
		});
	});

	function trapKey(e: KeyboardEvent) {
		if (!modalOpen) return;
		if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
		}
	}
</script>

<svelte:window onkeydowncapture={trapKey} />

{#if modalOpen}
	<!-- Validated Penpot Screen D27/N27: Mise à jour guidée (non-dismissible, sober Apple/Seaow tone) -->
	<div
		transition:fade={{ duration: 200 }}
		class="fixed inset-0 z-[120] flex items-end justify-center bg-black/72 backdrop-blur-md"
		data-mobile-guided-update-backdrop
	>
		<div
			transition:fly={{ y: 380, duration: 320, easing: cubicOut }}
			role="alertdialog"
			aria-modal="true"
			aria-label={t('mobile.guidedUpdate.title')}
			data-mobile-guided-update
			class="flex max-h-[94dvh] w-full max-w-[480px] flex-col overflow-hidden rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] text-[var(--mob-ink-primary)] shadow-2xl"
		>
			<div
				class="sheet-scroll flex min-h-0 flex-1 flex-col items-center gap-4 overflow-y-auto px-5 pt-6"
				style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 22px)"
			>
				<!-- Hero: Pulsing Update Emblem + Version Pill + Sober Heading -->
				<div class="flex w-full flex-col items-center gap-2.5 text-center">
					<div class="mob-upd-halo grid size-16 place-items-center rounded-full bg-[var(--mob-accent-soft)]">
						<div class="grid size-[46px] place-items-center rounded-full bg-[var(--mob-accent-crimson)] text-white shadow-md">
							<span class={[isDownloading && 'mob-upd-arrow-bob']}>
								<PhosphorIcon name="download-simple-fill" size={22} />
							</span>
						</div>
					</div>

					<span
						data-mobile-update-version-pill
						class="inline-flex h-6 items-center justify-center rounded-full bg-[var(--mob-bg-surface)] px-3.5 text-[11.5px] font-semibold tabular-nums text-[var(--mob-accent-crimson)]"
					>
						v{currentVersion} &nbsp;→&nbsp; v{targetVersion}
					</span>

					<h2 class="text-[22px] font-bold leading-tight tracking-[-0.025em] text-[var(--mob-ink-primary)]">
						{t('mobile.guidedUpdate.title')}
					</h2>

					<p class="max-w-[330px] text-[13px] leading-relaxed text-[var(--mob-ink-secondary)]">
						{t('mobile.guidedUpdate.subtitle', { v: targetVersion })}
					</p>
				</div>

				<!-- Animated Step-by-Step Guide Card -->
				<div
					data-mobile-update-steps
					class="w-full overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)] divide-y divide-[var(--mob-border-hairline)]"
				>
					{#if storeManaged}
						<!-- Store-managed 2-step flow -->
						<div class={['flex items-start gap-3 p-3.5 transition-colors', activeStep === 1 && 'bg-[var(--mob-accent-crimson)]/[0.06]']}>
							<span
								class={[
									'grid size-7 shrink-0 place-items-center rounded-full text-[12px] font-bold transition-all',
									activeStep > 1
										? 'mob-check-pop bg-[var(--mob-accent-success)] text-white'
										: 'mob-upd-step-pulse bg-[var(--mob-accent-crimson)] text-white'
								]}
							>
								{#if activeStep > 1}
									<PhosphorIcon name="check-bold" size={14} />
								{:else}
									1
								{/if}
							</span>
							<div class="min-w-0 flex-1 space-y-1">
								<p class="text-[14px] font-semibold text-[var(--mob-ink-primary)]">
									{t('mobile.guidedUpdate.storeStep1Title', { store: mobileUpdater.storeName })}
								</p>
								<p class="text-[12px] leading-snug text-[var(--mob-ink-secondary)]">
									{t('mobile.guidedUpdate.storeStep1Desc', { store: mobileUpdater.storeName })}
								</p>
							</div>
						</div>

						<div class={['flex items-start gap-3 p-3.5 transition-colors', activeStep === 2 && 'bg-[var(--mob-accent-crimson)]/[0.06]']}>
							<span
								class={[
									'grid size-7 shrink-0 place-items-center rounded-full text-[12px] font-bold transition-all',
									activeStep === 2
										? 'mob-upd-step-pulse bg-[var(--mob-accent-crimson)] text-white'
										: 'bg-[var(--mob-bg-surface)] text-[var(--mob-ink-muted)]'
								]}
							>
								2
							</span>
							<div class="min-w-0 flex-1 space-y-1">
								<p class={['text-[14px] font-semibold', activeStep === 2 ? 'text-[var(--mob-ink-primary)]' : 'text-[var(--mob-ink-muted)]']}>
									{t('mobile.guidedUpdate.storeStep2Title')}
								</p>
								<p class={['text-[12px] leading-snug', activeStep === 2 ? 'text-[var(--mob-ink-secondary)]' : 'text-[var(--mob-ink-muted)]']}>
									{t('mobile.guidedUpdate.storeStep2Desc')}
								</p>
							</div>
						</div>
					{:else}
						<!-- Direct Android APK 3-step animated flow -->
						<!-- Step 1: Secure Download -->
						<div class={['flex items-start gap-3 p-3.5 transition-colors', activeStep === 1 && 'bg-[var(--mob-accent-crimson)]/[0.06]']}>
							<span
								class={[
									'grid size-7 shrink-0 place-items-center rounded-full text-[12px] font-bold transition-all',
									step1Done
										? 'mob-check-pop bg-[var(--mob-accent-success)] text-white'
										: 'mob-upd-step-pulse bg-[var(--mob-accent-crimson)] text-white'
								]}
							>
								{#if step1Done}
									<PhosphorIcon name="check-bold" size={14} />
								{:else}
									1
								{/if}
							</span>
							<div class="min-w-0 flex-1 space-y-1.5">
								<p class={['text-[14px] leading-snug', activeStep === 1 ? 'font-bold text-[var(--mob-ink-primary)]' : 'font-semibold text-[var(--mob-ink-primary)]']}>
									{t('mobile.guidedUpdate.step1Title')}
								</p>
								<p class="text-[12px] leading-snug tabular-nums text-[var(--mob-ink-secondary)]">
									{step1Description}
								</p>
								{#if isDownloading}
									<div class="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-[var(--mob-bg-surface-high)]">
										<div
											class="h-full rounded-full bg-[var(--mob-accent-crimson)] transition-[width] duration-200"
											style:width="{Math.max(8, mobileUpdater.downloadPercent)}%"
										></div>
									</div>
								{/if}
							</div>
						</div>

						<!-- Step 2: Allow Installation (with animated Android switch visual cue) -->
						<div class={['flex items-start gap-3 p-3.5 transition-colors', activeStep === 2 && 'bg-[var(--mob-accent-crimson)]/[0.06]']}>
							<span
								class={[
									'grid size-7 shrink-0 place-items-center rounded-full text-[12px] font-bold transition-all',
									step2Done
										? 'mob-check-pop bg-[var(--mob-accent-success)] text-white'
										: activeStep === 2
											? 'mob-upd-step-pulse bg-[var(--mob-accent-crimson)] text-white'
											: 'bg-[var(--mob-bg-surface)] text-[var(--mob-ink-muted)]'
								]}
							>
								{#if step2Done}
									<PhosphorIcon name="check-bold" size={14} />
								{:else}
									2
								{/if}
							</span>
							<div class="min-w-0 flex-1 space-y-2">
								<div class="space-y-1">
									<p class={['text-[14px] leading-snug', activeStep === 2 ? 'font-bold text-[var(--mob-ink-primary)]' : step2Done ? 'font-semibold text-[var(--mob-ink-primary)]' : 'font-semibold text-[var(--mob-ink-muted)]']}>
										{t('mobile.guidedUpdate.step2Title')}
									</p>
									<p class={['text-[12px] leading-snug', activeStep >= 2 ? 'text-[var(--mob-ink-secondary)]' : 'text-[var(--mob-ink-muted)]']}>
										{t('mobile.guidedUpdate.step2Desc')}
									</p>
								</div>

								{#if activeStep === 2}
									<!-- Animated visual hint of Android's "Allow from this source" toggle -->
									<div
										aria-hidden="true"
										class="flex h-[38px] w-full items-center justify-between gap-2 rounded-[12px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-canvas)] px-3"
									>
										<span class="truncate text-[11.5px] font-semibold text-[var(--mob-ink-primary)]">
											{t('mobile.guidedUpdate.step2Switch')}
										</span>
										<span class="mob-upd-switch-track relative inline-flex h-[22px] w-[38px] shrink-0 items-center rounded-full p-0.5">
											<span class="mob-upd-switch-thumb block size-[18px] rounded-full bg-white shadow-sm"></span>
										</span>
									</div>
								{/if}
							</div>
						</div>

						<!-- Step 3: Confirm on Android (with animated tap visual cue when active) -->
						<div class={['flex items-start gap-3 p-3.5 transition-colors', activeStep === 3 && 'bg-[var(--mob-accent-crimson)]/[0.06]']}>
							<span
								class={[
									'grid size-7 shrink-0 place-items-center rounded-full text-[12px] font-bold transition-all',
									activeStep === 3
										? 'mob-upd-step-pulse bg-[var(--mob-accent-crimson)] text-white'
										: 'bg-[var(--mob-bg-surface)] text-[var(--mob-ink-muted)]'
								]}
							>
								3
							</span>
							<div class="min-w-0 flex-1 space-y-2">
								<div class="space-y-1">
									<p class={['text-[14px] leading-snug', activeStep === 3 ? 'font-bold text-[var(--mob-ink-primary)]' : 'font-semibold text-[var(--mob-ink-muted)]']}>
										{t('mobile.guidedUpdate.step3Title')}
									</p>
									<p class={['text-[12px] leading-snug', activeStep === 3 ? 'text-[var(--mob-ink-secondary)]' : 'text-[var(--mob-ink-muted)]']}>
										{t('mobile.guidedUpdate.step3Desc')}
									</p>
								</div>

								{#if activeStep === 3}
									<div
										aria-hidden="true"
										class="flex h-[38px] w-full items-center justify-between gap-2 rounded-[12px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-canvas)] px-3"
									>
										<span class="truncate text-[11.5px] font-medium text-[var(--mob-ink-secondary)]">
											Seaow Music {targetVersion}
										</span>
										<span class="mob-upd-tap-pill inline-flex h-6 items-center justify-center rounded-full bg-[var(--mob-accent-crimson)] px-3 text-[11px] font-bold text-white">
											{t('mobile.guidedUpdate.step3Button')}
										</span>
									</div>
								{/if}
							</div>
						</div>
					{/if}
				</div>

				<!-- Calm inline error hint when Android aborted or network failed -->
				{#if errorHint}
					<p
						role="alert"
						class="w-full rounded-[14px] bg-[var(--mob-accent-soft)] px-3.5 py-2.5 text-[12px] leading-relaxed text-[var(--mob-accent-crimson)]"
					>
						{errorHint}
					</p>
				{/if}

				<!-- Overall Guided Progress Bar -->
				<div class="w-full space-y-1.5">
					<div class="flex items-center justify-between gap-2 text-[11.5px]">
						<span class="truncate font-medium text-[var(--mob-ink-secondary)]">
							{t('mobile.guidedUpdate.progressStep', {
								step: activeStep,
								total: totalSteps,
								status: progressStatusLabel
							})}
						</span>
						<span class="shrink-0 font-semibold tabular-nums text-[var(--mob-accent-crimson)]">
							{progressPercent} %
						</span>
					</div>
					<div
						role="progressbar"
						aria-label={t('mobile.guidedUpdate.title')}
						aria-valuemin={0}
						aria-valuemax={100}
						aria-valuenow={progressPercent}
						class="h-[5px] w-full overflow-hidden rounded-full bg-[var(--mob-bg-surface)]"
					>
						<div
							class="h-full rounded-full bg-[var(--mob-accent-crimson)] transition-[width] duration-300 ease-out"
							style:width="{progressPercent}%"
						></div>
					</div>
				</div>

				<!-- Single Unbypassable Full-Width Primary CTA -->
				<button
					type="button"
					disabled={ctaState.disabled}
					onclick={ctaState.action}
					data-mobile-update-cta
					class="flex h-[52px] w-full shrink-0 items-center justify-center rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[15px] font-bold text-[var(--mob-play-cta-ink)] shadow-lg transition-transform disabled:opacity-65 active:scale-[0.98]"
				>
					{ctaState.label}
				</button>

				<!-- Calm Reassurance Footnote -->
				<p class="px-2 text-center text-[11px] font-medium text-[var(--mob-ink-muted)]">
					{t('mobile.guidedUpdate.reassurance')}
				</p>
			</div>
		</div>
	</div>
{/if}

<style>
	@keyframes mob-upd-halo-pulse {
		0%, 100% { transform: scale(1); opacity: 1; }
		50% { transform: scale(1.07); opacity: 0.88; }
	}

	@keyframes mob-upd-arrow-bob {
		0%, 100% { transform: translateY(-1.5px); }
		50% { transform: translateY(2.5px); }
	}

	@keyframes mob-upd-step-ring {
		0%, 100% { box-shadow: 0 0 0 0 color-mix(in srgb, var(--mob-accent-crimson) 42%, transparent); }
		60% { box-shadow: 0 0 0 7px color-mix(in srgb, var(--mob-accent-crimson) 0%, transparent); }
	}

	@keyframes mob-upd-switch-track {
		0%, 28% { background-color: var(--mob-bg-surface-high); }
		46%, 86% { background-color: var(--mob-accent-crimson); }
		100% { background-color: var(--mob-bg-surface-high); }
	}

	@keyframes mob-upd-switch-thumb {
		0%, 28% { transform: translateX(0); }
		46%, 86% { transform: translateX(16px); }
		100% { transform: translateX(0); }
	}

	@keyframes mob-upd-tap-cue {
		0%, 35%, 100% { transform: scale(1); box-shadow: 0 0 0 0 color-mix(in srgb, var(--mob-accent-crimson) 45%, transparent); }
		52% { transform: scale(0.92); box-shadow: 0 0 0 8px color-mix(in srgb, var(--mob-accent-crimson) 0%, transparent); }
		70% { transform: scale(1.03); }
	}

	.mob-upd-halo {
		animation: mob-upd-halo-pulse 2.4s ease-in-out infinite;
	}

	.mob-upd-arrow-bob {
		display: inline-flex;
		animation: mob-upd-arrow-bob 1.1s ease-in-out infinite;
	}

	.mob-upd-step-pulse {
		animation: mob-upd-step-ring 2s ease-out infinite;
	}

	.mob-upd-switch-track {
		animation: mob-upd-switch-track 2.8s cubic-bezier(0.22, 1, 0.36, 1) infinite;
	}

	.mob-upd-switch-thumb {
		animation: mob-upd-switch-thumb 2.8s cubic-bezier(0.22, 1, 0.36, 1) infinite;
	}

	.mob-upd-tap-pill {
		animation: mob-upd-tap-cue 2.4s ease-in-out infinite;
	}

	@media (prefers-reduced-motion: reduce) {
		.mob-upd-halo,
		.mob-upd-arrow-bob,
		.mob-upd-step-pulse,
		.mob-upd-switch-track,
		.mob-upd-switch-thumb,
		.mob-upd-tap-pill {
			animation: none;
		}
		.mob-upd-switch-track {
			background-color: var(--mob-accent-crimson);
		}
		.mob-upd-switch-thumb {
			transform: translateX(16px);
		}
	}
</style>
