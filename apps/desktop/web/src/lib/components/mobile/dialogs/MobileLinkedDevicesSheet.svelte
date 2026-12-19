<!--
  Mobile Linked Devices Sheet: provides QR scanner CTA, manual 6-char pairing input,
  compact share QR card with 4-module quiet zone, and linked device management list.
-->
<script lang="ts">
	import { untrack } from 'svelte';
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { qrSvgPath } from '#lib/mobile/qrSvg.ts';
	import { connect, extractPairCode, type LinkedDevice } from '#lib/shared/connect.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let codeInput = $state('');
	let nowMs = $state(Date.now());
	let inputEl = $state<HTMLInputElement | null>(null);

	// Trigger ONLY on open/close transitions (untrack store reads so failures never spin-loop).
	$effect(() => {
		if (!ui.mobileLinkedDevicesOpen) return;
		untrack(() => {
			connect.init();
			void connect.refreshLinkedDevices();
			void connect.ensureValidPairingCode();
			nowMs = Date.now();
		});
		const timer = setInterval(() => {
			nowMs = Date.now();
			// Smoothly auto-renew the displayed pairing code when it expires while sheet is open.
			if (!connect.busy && connect.pairCode && connect.pairExpiresAt > 0 && nowMs >= connect.pairExpiresAt - 5000) {
				void connect.ensureValidPairingCode();
			}
		}, 1000);
		return () => clearInterval(timer);
	});

	const qr = $derived(connect.pairQrUri ? qrSvgPath(connect.pairQrUri) : null);
	const remainingFormatted = $derived.by(() => {
		const sec = Math.max(0, Math.floor((connect.pairExpiresAt - nowMs) / 1000));
		const m = Math.floor(sec / 60);
		const s = sec % 60;
		return `${m}:${String(s).padStart(2, '0')}`;
	});
	const canSubmitCode = $derived(Boolean(extractPairCode(codeInput)) && !connect.busy);

	function close() {
		ui.mobileLinkedDevicesOpen = false;
	}

	function openScanner() {
		ui.mobileQrScannerOpen = true;
	}

	async function handleCopy() {
		if (!connect.pairCode) return;
		try {
			await navigator.clipboard.writeText(connect.pairCode);
			toast.show(t('toast.linkCopied'));
		} catch {
			toast.show(t('toast.copyFailed'));
		}
	}

	async function handleLink() {
		if (!canSubmitCode) return;
		const ok = await connect.claimPairingCode(codeInput);
		if (ok) {
			codeInput = '';
			toast.show(t('mobile.linked.linkedSuccess'));
			void connect.ensureValidPairingCode(true);
		} else {
			toast.show(connect.error === 'rate_limited' ? t('mobile.linked.rateLimited') : t('mobile.linked.invalidCode'));
		}
	}

	function platformIcon(platform: LinkedDevice['platform']) {
		return platform === 'android' ? 'device-mobile-fill' : 'laptop-fill';
	}
</script>

{#if ui.mobileLinkedDevicesOpen}
	<!-- Validated Penpot Screen 23 (D23 / N23): Appareils liés (Scanner QR CTA + manual code + compact share card + linked list) -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		class="fixed inset-0 z-[86] flex items-end justify-center bg-[var(--mob-scrim-modal)]"
		onclick={(e) => {
			if (e.target === e.currentTarget) close();
		}}
		onkeydown={(e) => {
			if (e.key === 'Escape') {
				e.preventDefault();
				e.stopPropagation();
				close();
			}
		}}
	>
		<div
			transition:fly={{ y: 360, duration: 260, easing: cubicOut }}
			use:swipeSheet={{ onClose: close, onSwipeRight: () => { close(); } }}
			role="dialog"
			aria-modal="true"
			aria-label={t('mobile.linked.title')}
			data-mobile-sheet="linked-devices"
			class="sheet-scroll max-h-[90dvh] w-full max-w-[480px] overflow-y-auto rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-5 pt-3 shadow-2xl"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 24px)"
		>
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--mob-ink-muted)]/35"></div>

			<div class="mb-4 flex items-center justify-between gap-3">
				<div class="min-w-0">
					<h2 class="text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('mobile.linked.title')}
					</h2>
					<p class="mt-0.5 text-[12.5px] text-[var(--mob-ink-secondary)]">
						{t('mobile.linked.scanHint')}
					</p>
				</div>
				<button
					type="button"
					onclick={close}
					aria-label={t('common.close')}
					class="grid size-10 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95"
				>
					<PhosphorIcon name="x-bold" size={16} />
				</button>
			</div>

			<!-- Primary CTA: Scanner un QR code -->
			<button
				type="button"
				data-mobile-scan-qr
				onclick={openScanner}
				class="flex min-h-12 w-full items-center justify-center gap-2.5 rounded-full bg-[var(--mob-play-cta-bg)] px-5 text-[14.5px] font-semibold text-[var(--mob-play-cta-ink)] shadow-sm transition-transform active:scale-[0.98]"
			>
				<svg viewBox="0 0 24 24" class="size-[18px] shrink-0" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
					<path d="M3 7V5a2 2 0 0 1 2-2h2" />
					<path d="M17 3h2a2 2 0 0 1 2 2v2" />
					<path d="M21 17v2a2 2 0 0 1-2 2h-2" />
					<path d="M7 21H5a2 2 0 0 1-2-2v-2" />
					<rect x="7" y="7" width="3" height="3" rx="0.5" />
					<rect x="14" y="7" width="3" height="3" rx="0.5" />
					<rect x="7" y="14" width="3" height="3" rx="0.5" />
					<path d="M14 14h3v3h-3z" />
				</svg>
				<span>{t('mobile.linked.scanQrCta')}</span>
			</button>

			<!-- Manual 6-char pairing input (CSP-safe div container) -->
			<div class="mt-3 flex min-h-12 items-center gap-2 rounded-full border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] py-1.5 pr-1.5 pl-4 focus-within:border-[var(--mob-accent-crimson)]">
				<input
					bind:this={inputEl}
					type="text"
					autocomplete="off"
					autocapitalize="characters"
					bind:value={codeInput}
					onkeydown={(e) => {
						if (e.key === 'Enter') {
							e.preventDefault();
							void handleLink();
						}
					}}
					placeholder={t('mobile.linked.inputPlaceholder')}
					class="min-w-0 flex-1 bg-transparent text-[14px] font-semibold tracking-[0.06em] text-[var(--mob-ink-primary)] uppercase outline-none placeholder:font-normal placeholder:tracking-normal placeholder:normal-case placeholder:text-[var(--mob-ink-muted)]"
				/>
				<button
					type="button"
					disabled={!canSubmitCode}
					onclick={() => void handleLink()}
					class="flex min-h-9 shrink-0 items-center justify-center rounded-full bg-[var(--mob-accent-soft)] px-4 text-[13.5px] font-semibold text-[var(--mob-accent-crimson)] transition-transform active:scale-95 disabled:opacity-40"
				>
					{t('mobile.linked.link')}
				</button>
			</div>

			<!-- PARTAGER CET APPAREIL (Compact QR + 6-char code card) -->
			<p class="mt-5 mb-2 px-1 text-[11px] font-bold tracking-[0.08em] text-[var(--mob-ink-muted)] uppercase">
				{t('mobile.linked.shareSection')}
			</p>

			<div class="flex items-center gap-3.5 rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] p-3.5">
				<div class="grid size-[106px] shrink-0 place-items-center overflow-hidden rounded-[14px] border border-black/5 bg-white p-1.5 shadow-xs">
					{#if qr}
						<svg
							xmlns="http://www.w3.org/2000/svg"
							class="size-full"
							viewBox={`-4 -4 ${qr.size + 8} ${qr.size + 8}`}
							shape-rendering="crispEdges"
							aria-label="QR Code"
						>
							<rect x="-4" y="-4" width={qr.size + 8} height={qr.size + 8} fill="#ffffff" />
							<path d={qr.path} fill="#0b0b0f" />
						</svg>
					{:else if connect.busy}
						<span class="size-5 animate-spin rounded-full border-2 border-[var(--mob-accent-crimson)]/30 border-t-[var(--mob-accent-crimson)]"></span>
					{:else}
						<PhosphorIcon name="qr-code-bold" size={34} class="text-[#0b0b0f]/35" />
					{/if}
				</div>

				<div class="flex min-w-0 flex-1 flex-col justify-between gap-2">
					{#if connect.error && !connect.pairCode}
						<p class="text-[12.5px] leading-snug font-medium text-[var(--mob-accent-crimson)]">
							{connect.error === 'rate_limited' ? t('mobile.linked.rateLimited') : t('mobile.linked.offlineNotice')}
						</p>
						<button
							type="button"
							disabled={connect.busy}
							onclick={() => void connect.createPairingCode()}
							class="inline-flex min-h-9 items-center justify-center rounded-full bg-[var(--mob-bg-surface-high)] px-4 text-[13px] font-semibold text-[var(--mob-ink-primary)] active:scale-95 disabled:opacity-50"
						>
							{t('mobile.linked.retry')}
						</button>
					{:else}
						<div>
							<p class="text-[22px] leading-tight font-bold tracking-[0.1em] tabular-nums text-[var(--mob-ink-primary)]">
								{connect.formattedPairCode || '--- ---'}
							</p>
							<p class="mt-0.5 text-[12px] font-medium text-[var(--mob-ink-muted)]">
								{t('mobile.linked.expiresIn', { time: remainingFormatted })}
							</p>
						</div>

						<div class="flex gap-2">
							<button
								type="button"
								disabled={!connect.pairCode}
								onclick={handleCopy}
								class="flex min-h-9 flex-1 items-center justify-center rounded-full bg-[var(--mob-bg-surface-high)] px-3 text-[13px] font-semibold text-[var(--mob-ink-primary)] active:scale-95 disabled:opacity-40"
							>
								{t('mobile.together.copy')}
							</button>
							<button
								type="button"
								disabled={connect.busy}
								onclick={() => void connect.createPairingCode()}
								class="flex min-h-9 flex-1 items-center justify-center rounded-full border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-canvas)] px-3 text-[13px] font-semibold text-[var(--mob-ink-primary)] active:scale-95 disabled:opacity-50"
							>
								{t('mobile.linked.refresh')}
							</button>
						</div>
					{/if}
				</div>
			</div>

			<!-- APPAREILS DÉJÀ LIÉS (N) -->
			<p class="mt-5 mb-2 px-1 text-[11px] font-bold tracking-[0.08em] text-[var(--mob-ink-muted)] uppercase">
				{t('mobile.linked.alreadyLinked', { n: connect.linkedDevices.length })}
			</p>

			<div class="flex flex-col gap-2">
				{#each connect.linkedDevices as dev (dev.deviceId)}
					{@const isSelf = dev.deviceId === connect.deviceId}
					<div class="flex min-h-[60px] items-center gap-3 rounded-[18px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-3.5 py-2.5">
						<div class="grid size-10 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface-high)] text-[var(--mob-ink-secondary)]">
							<PhosphorIcon name={platformIcon(dev.platform)} size={18} />
						</div>
						<div class="min-w-0 flex-1">
							<p class="truncate text-[14px] font-semibold text-[var(--mob-ink-primary)]">{dev.deviceName}</p>
							<p class="flex items-center gap-1.5 text-[12px] text-[var(--mob-ink-secondary)]">
								<span
									class={[
										'inline-block size-2 rounded-full',
										dev.online || isSelf ? 'bg-[var(--seaow-color-success,#22C55E)]' : 'bg-[var(--mob-ink-muted)]/40'
									]}
								></span>
								<span class="truncate">
									{isSelf
										? t('mobile.linked.thisDevice')
										: dev.online
											? dev.playback?.title
												? `${t('mobile.linked.online')} · ${dev.playback.title}`
												: t('mobile.linked.online')
											: t('mobile.linked.offline')}
								</span>
							</p>
						</div>
						{#if !isSelf}
							<button
								type="button"
								disabled={connect.busy}
								onclick={() => void connect.unlinkDevice(dev.deviceId)}
								class="flex min-h-9 shrink-0 items-center justify-center rounded-full bg-[var(--mob-accent-soft)] px-3.5 text-[12px] font-semibold text-[var(--mob-accent-crimson)] active:scale-95 disabled:opacity-50"
							>
								{t('mobile.linked.unlink')}
							</button>
						{/if}
					</div>
				{/each}
			</div>
		</div>
	</div>
{/if}
