<script lang="ts">
	import { untrack } from 'svelte';
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import { Check, Copy, RotateCcw, Trash2, X } from '#lib/icons/index.ts';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { qrSvgPath } from '#lib/mobile/qrSvg.ts';
	import { connect, extractPairCode, type LinkedDevice } from '#lib/shared/connect.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let panelEl = $state<HTMLElement | null>(null);
	let showManualPair = $state(false);
	let manualCode = $state('');
	let copied = $state(false);
	let nowMs = $state(Date.now());

	const qr = $derived(connect.pairQrUri || connect.pairCode ? qrSvgPath(connect.pairQrUri || connect.pairCode) : null);
	const canSubmitManual = $derived(Boolean(extractPairCode(manualCode)) && !connect.busy);
	const speakerActive = $derived(!connect.isRemoteMode && connect.speakerOutput.active);
	const remainingFormatted = $derived.by(() => {
		const sec = Math.max(0, Math.floor((connect.pairExpiresAt - nowMs) / 1000));
		const m = Math.floor(sec / 60);
		const s = sec % 60;
		return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
	});

	// Run ONLY when ui.desktopDevicesOpen flips; untrack store reads so errors never cause retry loops.
	$effect(() => {
		if (!ui.desktopDevicesOpen) {
			untrack(() => {
				showManualPair = false;
				manualCode = '';
				copied = false;
			});
			return;
		}
		untrack(() => {
			connect.init();
			connect.refreshAudioOutputs();
			void connect.refreshLinkedDevices();
			void connect.ensureValidPairingCode();
			nowMs = Date.now();
		});
		const timer = setInterval(() => {
			nowMs = Date.now();
			// Automatically renew the Desktop QR / 6-char code right before expiry so users never type a dead code.
			if (!connect.busy && connect.pairCode && connect.pairExpiresAt > 0 && nowMs >= connect.pairExpiresAt - 5000) {
				void connect.ensureValidPairingCode();
			}
		}, 1000);
		return () => clearInterval(timer);
	});

	$effect(() => {
		if (!ui.desktopDevicesOpen) return;
		const onPointerDown = (e: PointerEvent) => {
			const target = e.target as HTMLElement | null;
			if (!target || panelEl?.contains(target)) return;
			if (target.closest('[data-desktop-devices-trigger]')) return;
			ui.desktopDevicesOpen = false;
		};
		const onKeyDown = (e: KeyboardEvent) => {
			if (e.key === 'Escape') {
				e.preventDefault();
				ui.desktopDevicesOpen = false;
			}
		};
		const timer = setTimeout(() => {
			window.addEventListener('pointerdown', onPointerDown, true);
			window.addEventListener('keydown', onKeyDown);
		}, 10);
		return () => {
			clearTimeout(timer);
			window.removeEventListener('pointerdown', onPointerDown, true);
			window.removeEventListener('keydown', onKeyDown);
		};
	});

	async function copyPairCode() {
		if (!connect.pairCode) return;
		try {
			await navigator.clipboard.writeText(connect.pairCode);
			copied = true;
			toast.show(t('together.copied'));
			setTimeout(() => (copied = false), 1800);
		} catch {
			toast.show(t('toast.copyFailed'));
		}
	}

	async function claimManualCode() {
		if (!canSubmitManual) return;
		const ok = await connect.claimPairingCode(manualCode);
		if (ok) {
			manualCode = '';
			showManualPair = false;
			toast.show(t('mobile.linked.linkedSuccess'));
			void connect.ensureValidPairingCode(true);
		} else {
			toast.show(connect.error === 'rate_limited' ? t('mobile.linked.rateLimited') : t('mobile.linked.invalidCode'));
		}
	}

	function handleSelectLocalOutput(outputId: string) {
		const wasRemote = connect.isRemoteMode;
		connect.selectLocalOutput(outputId);
		if (wasRemote) ui.desktopDevicesOpen = false;
	}

	function handleSelectRemoteDevice(dev: LinkedDevice) {
		if (!dev.online) return;
		if (connect.selectRemoteDevice(dev)) {
			ui.desktopDevicesOpen = false;
		}
	}

	function openDeviceContextMenu(dev: LinkedDevice, e: MouseEvent) {
		e.preventDefault();
		menu.openAt(
			[
				{
					label: t('mobile.linked.unlink'),
					icon: Trash2,
					onselect: () => void connect.unlinkDevice(dev.deviceId)
				}
			],
			e
		);
	}
</script>

{#if ui.desktopDevicesOpen}
	<!-- Validated Penpot D14 / N14: Clean Desktop Appareils & Seaow Connect Popover (no inline volume slider, direct-click device rows) -->
	<div
		bind:this={panelEl}
		role="dialog"
		aria-label={t('desktop.rail.devices')}
		data-desktop-devices-popover
		in:fly={{ y: 10, duration: 180, easing: cubicOut }}
		out:fade={{ duration: 120 }}
		class="fixed right-5 bottom-[106px] z-[85] max-h-[min(82dvh,680px)] w-[372px] max-w-[calc(100vw-2rem)] overflow-y-auto rounded-[22px] border border-outline-variant/70 bg-surface-container-low/96 p-4 text-on-surface shadow-2xl backdrop-blur-2xl"
	>
		<!-- Header -->
		<div class="mb-3.5 flex items-center justify-between gap-2">
			<h2 class="px-1 text-[16px] font-bold tracking-[-0.02em] text-on-surface">
				{t('mobile.devices.title')}
			</h2>
			<button
				type="button"
				onclick={() => (ui.desktopDevicesOpen = false)}
				aria-label={t('common.close')}
				class="grid size-7 place-items-center rounded-full bg-surface-container-high/80 text-on-surface-variant transition-colors hover:bg-on-surface/10 hover:text-on-surface cursor-pointer"
			>
				<X size={14} />
			</button>
		</div>

		<!-- Section 1: SORTIE AUDIO -->
		<div class="space-y-2">
			<p class="px-1 text-[10.5px] font-bold tracking-[0.08em] uppercase text-on-surface-variant">
				{t('mobile.devices.audioOutput')}
			</p>

			{#each connect.bluetoothOutputs as out (out.id)}
				{@const isLocalActive = !connect.isRemoteMode && out.active}
				<button
					type="button"
					onclick={() => handleSelectLocalOutput(out.id)}
					aria-pressed={isLocalActive}
					class={[
						'flex w-full items-center gap-3 rounded-[15px] border px-3 py-2.5 text-left transition-colors cursor-pointer',
						isLocalActive
							? 'border-primary/40 bg-primary/12 text-on-surface'
							: 'border-outline-variant/50 bg-surface-container/70 text-on-surface hover:bg-surface-container-high/80'
					]}
				>
					<span class={['grid size-9 shrink-0 place-items-center rounded-full', isLocalActive ? 'bg-primary/18 text-primary' : 'bg-surface-container-highest text-on-surface-variant']}>
						<PhosphorIcon name={out.kind === 'bluetooth' ? 'bluetooth-bold' : 'headphones-bold'} size={16} />
					</span>
					<div class="min-w-0 flex-1">
						<p class={['truncate text-[13px] font-semibold', isLocalActive ? 'text-primary' : 'text-on-surface']}>{out.name}</p>
						<p class="truncate text-[11px] text-on-surface-variant">
							{#if connect.isRemoteMode}
								{t('connect.clickToListenHere')}
							{:else if isLocalActive}
								{out.kind === 'bluetooth' ? t('mobile.devices.bluetooth') : t('mobile.devices.wired')} · {t('desktop.devices.playingNow')}
							{:else}
								{t('desktop.devices.systemOutput')}
							{/if}
						</p>
					</div>
					{#if isLocalActive}
						<PhosphorIcon name="check-bold" size={15} class="shrink-0 text-primary" />
					{/if}
				</button>
			{/each}

			<!-- System Speakers / Desktop Output (no inline volume slider; PlayerBar owns Desktop app volume) -->
			<button
				type="button"
				onclick={() => handleSelectLocalOutput(connect.speakerOutput.id)}
				aria-pressed={speakerActive}
				class={[
					'flex w-full items-center gap-3 rounded-[15px] border px-3 py-2.5 text-left transition-colors cursor-pointer',
					speakerActive
						? 'border-primary/40 bg-primary/12 text-on-surface'
						: 'border-outline-variant/50 bg-surface-container/70 text-on-surface hover:bg-surface-container-high/80'
				]}
			>
				<span class={['grid size-9 shrink-0 place-items-center rounded-full', speakerActive ? 'bg-primary/18 text-primary' : 'bg-surface-container-highest text-on-surface-variant']}>
					<PhosphorIcon name="laptop-fill" size={16} />
				</span>
				<div class="min-w-0 flex-1">
					<p class={['truncate text-[13px] font-semibold', speakerActive ? 'text-primary' : 'text-on-surface']}>
						{connect.deviceName || t('desktop.devices.pcSpeakers')}
					</p>
					<p class="truncate text-[11px] text-on-surface-variant">
						{#if connect.isRemoteMode}
							{t('connect.clickToListenHere')}
						{:else if speakerActive}
							{t('desktop.devices.playingNow')}
						{:else}
							{t('desktop.devices.systemOutput')}
						{/if}
					</p>
				</div>
				{#if speakerActive}
					<PhosphorIcon name="check-bold" size={15} class="shrink-0 text-primary" />
				{/if}
			</button>
		</div>

		<!-- Hairline Divider -->
		<div class="my-3.5 h-px w-full bg-outline-variant/55"></div>

		<!-- Section 2: AUTRES APPAREILS (Direct-click Seaow Connect rows + QR Pairing) -->
		<div class="space-y-2.5">
			<div class="flex items-center justify-between px-1">
				<p class="text-[10.5px] font-bold tracking-[0.08em] uppercase text-on-surface-variant">
					{t('mobile.devices.otherDevices')}
				</p>
				<span class="inline-flex items-center gap-1.5 text-[10.5px] font-medium text-on-surface-variant">
					<span class={['size-1.5 rounded-full', connect.connected ? 'bg-[var(--seaow-color-success,#22C55E)]' : 'bg-on-surface-variant/45']}></span>
					<span>Seaow Connect</span>
				</span>
			</div>

			{#if connect.remoteDevices.length > 0}
				<div class="space-y-1.5">
					{#each connect.remoteDevices as dev (dev.deviceId)}
						{@const isRemoteActive = connect.activeDeviceId === dev.deviceId && dev.online}
						<button
							type="button"
							disabled={!dev.online}
							onclick={() => handleSelectRemoteDevice(dev)}
							oncontextmenu={(e) => openDeviceContextMenu(dev, e)}
							aria-pressed={isRemoteActive}
							data-connect-device-id={dev.deviceId}
							class={[
								'flex w-full items-center gap-3 rounded-[15px] border px-3 py-2.5 text-left transition-colors',
								isRemoteActive
									? 'border-primary/40 bg-primary/12 cursor-pointer'
									: dev.online
										? 'border-outline-variant/50 bg-surface-container/75 hover:bg-surface-container-high/85 cursor-pointer'
										: 'border-outline-variant/40 bg-surface-container/50 opacity-55 cursor-not-allowed'
							]}
						>
							<span class={['grid size-9 shrink-0 place-items-center rounded-full', isRemoteActive ? 'bg-primary/18 text-primary' : 'bg-surface-container-highest text-on-surface']}>
								<PhosphorIcon name={dev.platform === 'android' ? 'device-mobile-fill' : 'laptop-fill'} size={16} />
							</span>
							<div class="min-w-0 flex-1">
								<p class={['truncate text-[13px] font-semibold', isRemoteActive ? 'text-primary' : 'text-on-surface']}>
									{dev.deviceName}
								</p>
								<div class="mt-0.5 flex items-center gap-1.5">
									<span class={['size-1.5 shrink-0 rounded-full', dev.online ? 'bg-[var(--seaow-color-success,#22C55E)]' : 'bg-on-surface-variant/40']}></span>
									<p class="truncate text-[11px] text-on-surface-variant">
										{#if isRemoteActive}
											{t('connect.playingHere')}{#if dev.playback?.title} · {dev.playback.title}{/if}
										{:else if dev.online}
											{t('mobile.linked.online')} · {t('connect.clickToListenHere')}
										{:else}
											{t('mobile.linked.offline')}
										{/if}
									</p>
								</div>
							</div>
							{#if isRemoteActive}
								<PhosphorIcon name="check-bold" size={15} class="shrink-0 text-primary" />
							{:else if dev.online}
								<PhosphorIcon name="caret-right-bold" size={14} class="shrink-0 text-on-surface-variant" />
							{/if}
						</button>
					{/each}
				</div>
			{/if}

			<!-- Inline Mobile Pairing Card (Validated Penpot D14 / N14: centered crisp QR with quiet zone + 6-char code + countdown + auto-renew) -->
			<div class="rounded-[18px] border border-outline-variant/55 bg-surface-container/80 p-3.5">
				<div>
					<p class="text-[13px] font-bold text-on-surface">{t('desktop.devices.pairMobile')}</p>
					<p class="mt-0.5 text-[11px] leading-snug text-on-surface-variant">{t('desktop.devices.pairHint')}</p>
				</div>

				<div class="my-3 flex justify-center">
					<div class="grid size-[124px] place-items-center overflow-hidden rounded-[14px] border border-black/8 bg-white p-1.5 shadow-xs">
						{#if qr}
							<svg
								viewBox={`-4 -4 ${qr.size + 8} ${qr.size + 8}`}
								class="size-full"
								shape-rendering="crispEdges"
								aria-label={t('desktop.devices.pairMobile')}
							>
								<rect x="-4" y="-4" width={qr.size + 8} height={qr.size + 8} fill="#ffffff" />
								<path d={qr.path} fill="#0b0b0f" />
							</svg>
						{:else if connect.busy}
							<span class="size-5 animate-spin rounded-full border-2 border-primary/30 border-t-primary"></span>
						{:else}
							<PhosphorIcon name="qr-code-bold" size={34} class="text-[#0b0b0f]/35" />
						{/if}
					</div>
				</div>

				{#if connect.error && !connect.pairCode}
					<div class="flex flex-col items-center gap-2 py-1 text-center">
						<p class="text-[11.5px] font-medium text-primary">
							{connect.error === 'rate_limited' ? t('mobile.linked.rateLimited') : t('mobile.linked.offlineNotice')}
						</p>
						<button
							type="button"
							disabled={connect.busy}
							onclick={() => void connect.createPairingCode()}
							class="inline-flex h-8 items-center justify-center rounded-[10px] border border-outline-variant/65 bg-surface-container-low px-3.5 text-[11.5px] font-semibold text-on-surface hover:bg-surface-container-high cursor-pointer disabled:opacity-45"
						>
							{t('mobile.linked.retry')}
						</button>
					</div>
				{:else}
					<div class="flex items-center gap-1.5">
						<code class="flex h-9 flex-1 items-center justify-center truncate rounded-[11px] border border-outline-variant/55 bg-surface-container-lowest/95 px-3 font-mono text-[14px] font-bold tracking-[0.16em] text-on-surface">
							{connect.formattedPairCode || '--- ---'}
						</code>
						<button
							type="button"
							onclick={() => void copyPairCode()}
							disabled={!connect.pairCode}
							aria-label={t('mobile.logs.copy')}
							title={t('mobile.logs.copy')}
							class="grid size-9 shrink-0 place-items-center rounded-[11px] border border-outline-variant/55 bg-surface-container-low text-on-surface-variant hover:text-on-surface disabled:opacity-40 cursor-pointer"
						>
							{#if copied}
								<Check size={14} class="text-[var(--seaow-color-success,#22C55E)]" />
							{:else}
								<Copy size={14} />
							{/if}
						</button>
						<button
							type="button"
							onclick={() => void connect.createPairingCode()}
							disabled={connect.busy}
							aria-label={t('mobile.linked.refresh')}
							title={t('mobile.linked.refresh')}
							class="grid size-9 shrink-0 place-items-center rounded-[11px] border border-outline-variant/55 bg-surface-container-low text-on-surface-variant hover:text-on-surface disabled:opacity-40 cursor-pointer"
						>
							<RotateCcw size={14} class={[connect.busy && 'animate-spin']} />
						</button>
					</div>

					<p class="mt-2 text-center text-[10.5px] font-medium text-on-surface-variant/85 tabular-nums">
						{t('mobile.linked.expiresIn', { time: remainingFormatted })} · {t('mobile.linked.autoRenew')}
					</p>
				{/if}

				<div class="mt-2.5 border-t border-outline-variant/45 pt-2.5">
					{#if !showManualPair}
						<button
							type="button"
							onclick={() => (showManualPair = true)}
							class="w-full text-center text-[11.5px] font-semibold text-primary hover:underline cursor-pointer"
						>
							{t('desktop.devices.enterRemoteCode')}
						</button>
					{:else}
						<div class="flex items-center gap-1.5">
							<input
								type="text"
								bind:value={manualCode}
								onkeydown={(e) => {
									if (e.key === 'Enter') {
										e.preventDefault();
										void claimManualCode();
									}
								}}
								placeholder={t('mobile.linked.inputPlaceholder')}
								class="h-8 min-w-0 flex-1 rounded-[10px] border border-outline-variant/65 bg-surface-container-lowest px-2.5 font-mono text-[12px] uppercase tracking-widest text-on-surface outline-none focus:border-primary"
							/>
							<button
								type="button"
								disabled={!canSubmitManual}
								onclick={() => void claimManualCode()}
								class="inline-flex h-8 items-center justify-center rounded-[10px] bg-[var(--seaow-play-cta-bg)] px-3 text-[11.5px] font-bold text-[var(--seaow-play-cta-ink)] disabled:opacity-45 cursor-pointer"
							>
								{t('mobile.linked.link')}
							</button>
							<button
								type="button"
								onclick={() => {
									showManualPair = false;
									manualCode = '';
								}}
								aria-label={t('common.cancel')}
								class="grid size-8 shrink-0 place-items-center rounded-[10px] text-on-surface-variant hover:bg-on-surface/8 hover:text-on-surface cursor-pointer"
							>
								<X size={13} />
							</button>
						</div>
					{/if}
				</div>
			</div>
		</div>
	</div>
{/if}
