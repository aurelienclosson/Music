<script lang="ts">
	import { untrack } from 'svelte';
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { connect, type LinkedDevice } from '#lib/shared/connect.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const speakerActive = $derived(!connect.isRemoteMode && connect.speakerOutput.active);

	$effect(() => {
		if (!ui.mobileDevicesOpen) return;
		untrack(() => {
			connect.init();
			connect.refreshAudioOutputs();
			void connect.refreshLinkedDevices();
		});
	});

	function close() {
		ui.mobileDevicesOpen = false;
	}

	function openLinkedDevices() {
		close();
		ui.mobileLinkedDevicesOpen = true;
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
</script>

{#if ui.mobileDevicesOpen}
	<!-- Validated Penpot Screen 22 (D22/N22): Appareils — direct-tap Spotify Connect rows, zero inline volume slider, zero action button clutter -->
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
				close();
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
			class="sheet-scroll max-h-[86dvh] w-full max-w-[480px] overflow-y-auto rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-5 pt-3 shadow-2xl"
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

			<!-- Section 1: SORTIE AUDIO (Bluetooth prioritized first, then This Phone / Speaker; hardware buttons own volume) -->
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

				<!-- Ce téléphone / Haut-parleur -->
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

			<!-- Section 2: AUTRES APPAREILS (Seaow Connect direct-tap Spotify Connect rows) -->
			<p class="mb-2.5 px-1 text-[11px] font-bold tracking-[0.08em] text-[var(--mob-ink-muted)] uppercase">
				{t('mobile.devices.otherDevices')}
			</p>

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

			<button
				type="button"
				onclick={openLinkedDevices}
				class="mt-4 flex min-h-12 w-full items-center justify-center gap-2 rounded-full border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-4 text-[14px] font-semibold text-[var(--mob-ink-primary)] active:scale-[0.98]"
			>
				<PhosphorIcon name="qr-code-bold" size={18} />
				<span>{t('mobile.devices.manageLinked')}</span>
			</button>
		</div>
	</div>
{/if}
