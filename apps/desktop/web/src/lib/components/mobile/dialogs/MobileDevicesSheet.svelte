<!--
  Mobile Devices Sheet (Appareils): prioritizes Bluetooth outputs above local speaker under
  SORTIE AUDIO, followed by divider, AUTRES APPAREILS direct-tap remote targets, and a clean
  button-triggered "+ Associer un appareil" pairing drawer (never auto-showing QR on open).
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

	const speakerActive = $derived(!connect.isRemoteMode && connect.speakerOutput.active);

	let pairingOpen = $state(false);
	let codeInput = $state('');
	let nowMs = $state(Date.now());

	$effect(() => {
		if (!ui.mobileDevicesOpen) {
			pairingOpen = false;
			codeInput = '';
			return;
		}
		untrack(() => {
			connect.init();
			connect.refreshAudioOutputs();
			void connect.refreshLinkedDevices();
		});
	});

	// Request & auto-renew pairing code strictly when the user explicitly expands "+ Associer un appareil".
	$effect(() => {
		if (!ui.mobileDevicesOpen || !pairingOpen) return;
		untrack(() => {
			void connect.ensureValidPairingCode();
			nowMs = Date.now();
		});
		const timer = setInterval(() => {
			nowMs = Date.now();
			if (
				!connect.busy &&
				connect.pairCode &&
				connect.pairExpiresAt > 0 &&
				nowMs >= connect.pairExpiresAt - 5000
			) {
				void connect.ensureValidPairingCode();
			}
		}, 1000);
		return () => clearInterval(timer);
	});

	const qr = $derived(pairingOpen && connect.pairQrUri ? qrSvgPath(connect.pairQrUri) : null);
	const remainingFormatted = $derived.by(() => {
		const sec = Math.max(0, Math.floor((connect.pairExpiresAt - nowMs) / 1000));
		const m = Math.floor(sec / 60);
		const s = sec % 60;
		return `${m}:${String(s).padStart(2, '0')}`;
	});
	const canSubmitCode = $derived(Boolean(extractPairCode(codeInput)) && !connect.busy);

	function close() {
		ui.mobileDevicesOpen = false;
	}

	function openLinkedDevices() {
		close();
		ui.mobileLinkedDevicesOpen = true;
	}

	function openScanner() {
		ui.mobileQrScannerOpen = true;
	}

	function platformIcon(platform: LinkedDevice['platform']) {
		return platform === 'android' ? 'device-mobile-fill' : 'laptop-fill';
	}

	function handleSelectLocalOutput(outputId: string) {
		const wasRemote = connect.isRemoteMode;
		connect.selectLocalOutput(outputId);
		if (wasRemote) close();
	}

	function handleSelectRemoteDevice(dev: LinkedDevice) {
		if (!dev.online) return;
		if (connect.selectRemoteDevice(dev)) {
			close();
		}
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
			pairingOpen = false;
			toast.show(t('mobile.linked.linkedSuccess'));
			void connect.refreshLinkedDevices();
		} else {
			toast.show(
				connect.error === 'rate_limited'
					? t('mobile.linked.rateLimited')
					: t('mobile.linked.invalidCode')
			);
		}
	}
</script>

{#if ui.mobileDevicesOpen}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		class="fixed inset-0 z-[83] flex items-end justify-center bg-[var(--mob-scrim-modal)]"
		onclick={(e) => {
			if (e.target === e.currentTarget) close();
		}}
		onkeydown={(e) => {
			if (e.key === 'Escape') {
				e.preventDefault();
				e.stopPropagation();
				if (pairingOpen) pairingOpen = false;
				else close();
			}
		}}
	>
		<div
			transition:fly={{ y: 340, duration: 260, easing: cubicOut }}
			use:swipeSheet={{ onClose: close }}
			role="dialog"
			aria-modal="true"
			aria-label={t('mobile.devices.title')}
			data-mobile-sheet="devices"
			class="sheet-scroll max-h-[88dvh] w-full max-w-[480px] overflow-y-auto rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-5 pt-3 shadow-2xl"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 22px)"
		>
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--mob-ink-muted)]/35"></div>

			<div class="mb-5 flex items-center justify-between">
				<h2 class="text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
					{t('mobile.devices.title')}
				</h2>
				<button
					type="button"
					onclick={close}
					aria-label={t('common.close')}
					class="grid size-10 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95"
				>
					<PhosphorIcon name="x-bold" size={16} />
				</button>
			</div>

			<!-- Section 1: SORTIE AUDIO (Bluetooth prioritized first, then This Phone / Speaker) -->
			<p class="mb-2.5 px-1 text-[11px] font-bold tracking-[0.08em] text-[var(--mob-ink-muted)] uppercase">
				{t('mobile.devices.audioOutput')}
			</p>

			<div class="flex flex-col gap-2">
				{#each connect.bluetoothOutputs as dev (dev.id)}
					{@const isLocalActive = !connect.isRemoteMode && dev.active}
					<button
						type="button"
						onclick={() => handleSelectLocalOutput(dev.id)}
						aria-pressed={isLocalActive}
						data-audio-output-id={dev.id}
						data-mob-press
						class={[
							'flex w-full items-center gap-3 rounded-[20px] border p-3.5 text-left outline-none transition-[transform,colors] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] active:scale-[0.985] focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
							isLocalActive
								? 'border-[var(--mob-accent-crimson)]/40 bg-[var(--mob-bg-surface)]'
								: 'border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)]'
						]}
					>
						<div
							class={[
								'grid size-10 shrink-0 place-items-center rounded-full transition-colors duration-200',
								isLocalActive
									? 'bg-[var(--mob-accent-soft)] text-[var(--mob-accent-crimson)]'
									: 'bg-[var(--mob-bg-surface-high)] text-[var(--mob-ink-secondary)]'
							]}
						>
							<PhosphorIcon name={dev.kind === 'bluetooth' ? 'bluetooth-bold' : 'headphones-bold'} size={18} />
						</div>
						<div class="min-w-0 flex-1">
							<p
								class={[
									'truncate text-[15px] font-semibold transition-colors duration-200',
									isLocalActive ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-primary)]'
								]}
							>
								{dev.name}
							</p>
							<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">
								{#if connect.isRemoteMode}
									{t('connect.tapToListenHere')}
								{:else}
									{dev.kind === 'bluetooth' ? t('mobile.devices.bluetooth') : t('mobile.devices.wired')}
								{/if}
							</p>
						</div>
						{#if connect.switchingOutputId === dev.id && !isLocalActive}
							<span
								aria-hidden="true"
								class="size-4 shrink-0 animate-spin rounded-full border-2 border-[var(--mob-accent-crimson)]/30 border-t-[var(--mob-accent-crimson)]"
							></span>
						{:else if isLocalActive}
							<PhosphorIcon name="check-bold" size={18} class="mob-check-pop shrink-0 text-[var(--mob-accent-crimson)]" />
						{/if}
					</button>
				{/each}

				<button
					type="button"
					onclick={() => handleSelectLocalOutput(connect.speakerOutput.id)}
					aria-pressed={speakerActive}
					data-audio-output-id={connect.speakerOutput.id}
					data-mob-press
					class={[
						'flex w-full items-center gap-3 rounded-[20px] border p-3.5 text-left outline-none transition-[transform,colors] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] active:scale-[0.985] focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
						speakerActive
							? 'border-[var(--mob-accent-crimson)]/40 bg-[var(--mob-bg-surface)]'
							: 'border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)]'
					]}
				>
					<div
						class={[
							'grid size-10 shrink-0 place-items-center rounded-full transition-colors duration-200',
							speakerActive
								? 'bg-[var(--mob-accent-soft)] text-[var(--mob-accent-crimson)]'
								: 'bg-[var(--mob-bg-surface-high)] text-[var(--mob-ink-secondary)]'
						]}
					>
						<PhosphorIcon name="device-mobile-fill" size={18} />
					</div>
					<div class="min-w-0 flex-1">
						<p
							class={[
								'truncate text-[15px] font-semibold transition-colors duration-200',
								speakerActive ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-primary)]'
							]}
						>
							{connect.speakerOutput.name && connect.speakerOutput.name !== t('mobile.devices.speaker')
								? connect.speakerOutput.name
								: t('mobile.devices.thisPhone')}
						</p>
						<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">
							{connect.isRemoteMode ? t('connect.tapToListenHere') : t('mobile.devices.speaker')}
						</p>
					</div>
					{#if connect.switchingOutputId === connect.speakerOutput.id && !speakerActive}
						<span
							aria-hidden="true"
							class="size-4 shrink-0 animate-spin rounded-full border-2 border-[var(--mob-accent-crimson)]/30 border-t-[var(--mob-accent-crimson)]"
						></span>
					{:else if speakerActive}
						<PhosphorIcon name="check-bold" size={18} class="mob-check-pop shrink-0 text-[var(--mob-accent-crimson)]" />
					{/if}
				</button>
			</div>

			<!-- Separator -->
			<div class="my-5 h-px bg-[var(--mob-border-hairline)]"></div>

			<!-- Section 2: AUTRES APPAREILS (direct-tap remote rows) -->
			<div class="mb-2.5 flex items-center justify-between px-1">
				<p class="text-[11px] font-bold tracking-[0.08em] text-[var(--mob-ink-muted)] uppercase">
					{t('mobile.devices.otherDevices')}
				</p>
				{#if connect.linkedDevices.length > 1}
					<button
						type="button"
						onclick={openLinkedDevices}
						class="text-[12px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-75"
					>
						{t('mobile.manage')}
					</button>
				{/if}
			</div>

			{#if connect.remoteDevices.length > 0}
				<div class="flex flex-col gap-2">
					{#each connect.remoteDevices as dev (dev.deviceId)}
						{@const isRemoteActive = connect.activeDeviceId === dev.deviceId && dev.online}
						<button
							type="button"
							disabled={!dev.online}
							onclick={() => handleSelectRemoteDevice(dev)}
							aria-pressed={isRemoteActive}
							data-connect-device-id={dev.deviceId}
							data-mob-press
							class={[
								'flex min-h-[62px] w-full items-center gap-3 rounded-[20px] border px-3.5 py-3 text-left outline-none transition-[transform,colors] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
								isRemoteActive
									? 'border-[var(--mob-accent-crimson)]/40 bg-[var(--mob-bg-surface)]'
									: dev.online
										? 'border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] active:scale-[0.985]'
										: 'border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)] opacity-55'
							]}
						>
							<div
								class={[
									'grid size-10 shrink-0 place-items-center rounded-full transition-colors duration-200',
									isRemoteActive
										? 'bg-[var(--mob-accent-soft)] text-[var(--mob-accent-crimson)]'
										: 'bg-[var(--mob-bg-surface-high)] text-[var(--mob-ink-secondary)]'
								]}
							>
								<PhosphorIcon name={platformIcon(dev.platform)} size={18} />
							</div>
							<div class="min-w-0 flex-1">
								<p
									class={[
										'truncate text-[15px] font-semibold transition-colors duration-200',
										isRemoteActive ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-primary)]'
									]}
								>
									{dev.deviceName}
								</p>
								<div class="mt-0.5 flex items-center gap-1.5">
									<span
										class={[
											'size-1.5 shrink-0 rounded-full',
											dev.online ? 'bg-[var(--seaow-color-success,#22C55E)]' : 'bg-[var(--mob-ink-muted)]/35'
										]}
									></span>
									<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">
										{#if isRemoteActive}
											{t('connect.playingHere')}{#if dev.playback?.title} · {dev.playback.title}{/if}
										{:else if dev.online}
											{t('mobile.linked.online')} · {t('connect.tapToListenHere')}
										{:else}
											{t('mobile.linked.offline')}
										{/if}
									</p>
								</div>
							</div>
							{#if isRemoteActive}
								<PhosphorIcon name="check-bold" size={18} class="mob-check-pop shrink-0 text-[var(--mob-accent-crimson)]" />
							{:else if dev.online}
								<PhosphorIcon name="caret-right-bold" size={15} class="shrink-0 text-[var(--mob-ink-muted)]" />
							{/if}
						</button>
					{/each}
				</div>
			{:else}
				<p class="rounded-[18px] bg-[var(--mob-bg-surface)] px-4 py-3.5 text-[13px] text-[var(--mob-ink-muted)]">
					{t('mobile.devices.noRemote')}
				</p>
			{/if}

			{#if !pairingOpen}
				<!-- Clean Button-Triggered Pairing CTA ("+ Associer un appareil", never auto-shows QR on open) -->
				<button
					type="button"
					data-mobile-pair-toggle
					aria-expanded="false"
					onclick={() => (pairingOpen = true)}
					class="mt-4 flex min-h-12 w-full items-center justify-center gap-2 rounded-full border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-4 text-[14px] font-semibold text-[var(--mob-ink-primary)] transition-transform active:scale-[0.98]"
				>
					<PhosphorIcon name="plus-bold" size={16} />
					<span>{t('desktop.devices.pairMobile')}</span>
				</button>
			{:else}
				<!-- Expanded Pairing Panel (QR Scanner + Manual 6-char Code + Share QR Card) -->
				<div
					data-mobile-pairing-panel
					class="mt-4 rounded-[22px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)] p-4"
				>
					<div class="mb-3 flex items-center justify-between gap-2">
						<p class="text-[13px] font-bold text-[var(--mob-ink-primary)]">
							{t('desktop.devices.pairMobile')}
						</p>
						<button
							type="button"
							onclick={() => (pairingOpen = false)}
							aria-label={t('common.close')}
							class="grid size-8 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95"
						>
							<PhosphorIcon name="caret-up-bold" size={14} />
						</button>
					</div>

					<button
						type="button"
						onclick={openScanner}
						class="flex min-h-11 w-full items-center justify-center gap-2 rounded-full bg-[var(--mob-play-cta-bg)] px-4 text-[14px] font-semibold text-[var(--mob-play-cta-ink)] shadow-xs transition-transform active:scale-[0.98]"
					>
						<PhosphorIcon name="qr-code-bold" size={17} />
						<span>{t('mobile.linked.scanQrCta')}</span>
					</button>

					<!-- CSP-safe div input container (zero <form>) -->
					<div class="mt-2.5 flex min-h-11 items-center gap-2 rounded-full border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] py-1 pr-1.5 pl-3.5 focus-within:border-[var(--mob-accent-crimson)]">
						<input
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
							class="min-w-0 flex-1 bg-transparent text-[13.5px] font-semibold tracking-[0.06em] text-[var(--mob-ink-primary)] uppercase outline-none placeholder:font-normal placeholder:tracking-normal placeholder:normal-case placeholder:text-[var(--mob-ink-muted)]"
						/>
						<button
							type="button"
							disabled={!canSubmitCode}
							onclick={() => void handleLink()}
							class="flex min-h-9 shrink-0 items-center justify-center rounded-full bg-[var(--mob-accent-soft)] px-3.5 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:scale-95 disabled:opacity-40"
						>
							{t('mobile.linked.link')}
						</button>
					</div>

					<div class="mt-3 flex items-center gap-3 rounded-[18px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] p-3">
						<div class="grid size-[88px] shrink-0 place-items-center overflow-hidden rounded-[12px] border border-black/5 bg-white p-1.5 shadow-xs">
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
								<span class="size-4 animate-spin rounded-full border-2 border-[var(--mob-accent-crimson)]/30 border-t-[var(--mob-accent-crimson)]"></span>
							{:else}
								<PhosphorIcon name="qr-code-bold" size={28} class="text-[#0b0b0f]/35" />
							{/if}
						</div>

						<div class="flex min-w-0 flex-1 flex-col justify-between gap-2">
							{#if connect.error && !connect.pairCode}
								<p class="text-[12px] leading-snug font-medium text-[var(--mob-accent-crimson)]">
									{connect.error === 'rate_limited' ? t('mobile.linked.rateLimited') : t('mobile.linked.offlineNotice')}
								</p>
								<button
									type="button"
									disabled={connect.busy}
									onclick={() => void connect.createPairingCode()}
									class="inline-flex min-h-9 items-center justify-center rounded-full bg-[var(--mob-bg-surface-high)] px-3.5 text-[12.5px] font-semibold text-[var(--mob-ink-primary)] active:scale-95 disabled:opacity-50"
								>
									{t('mobile.linked.retry')}
								</button>
							{:else}
								<div>
									<p class="text-[19px] leading-tight font-bold tracking-[0.1em] tabular-nums text-[var(--mob-ink-primary)]">
										{connect.formattedPairCode || '--- ---'}
									</p>
									<p class="mt-0.5 text-[11.5px] font-medium text-[var(--mob-ink-muted)]">
										{t('mobile.linked.expiresIn', { time: remainingFormatted })}
									</p>
								</div>
								<div class="flex gap-1.5">
									<button
										type="button"
										disabled={!connect.pairCode}
										onclick={handleCopy}
										class="flex min-h-8 flex-1 items-center justify-center rounded-full bg-[var(--mob-bg-surface-high)] px-2.5 text-[12px] font-semibold text-[var(--mob-ink-primary)] active:scale-95 disabled:opacity-40"
									>
										{t('mobile.together.copy')}
									</button>
									<button
										type="button"
										disabled={connect.busy}
										onclick={() => void connect.createPairingCode()}
										class="flex min-h-8 flex-1 items-center justify-center rounded-full border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-canvas)] px-2.5 text-[12px] font-semibold text-[var(--mob-ink-primary)] active:scale-95 disabled:opacity-50"
									>
										{t('mobile.linked.refresh')}
									</button>
								</div>
							{/if}
						</div>
					</div>
				</div>
			{/if}
		</div>
	</div>
{/if}
