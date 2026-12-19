<script lang="ts">
	/**
	 * Mobile Settings rounded bottom sheet (`MobileSettingsView.svelte`).
	 * Displays the signed-in Google Account `Prénom Nom` (`auth.name`), Nocturne/Daylight theme,
	 * language, 10-band Sound & EQ sheet trigger, offline downloads, linked devices, Last.fm, and app version/logs.
	 */
	import { goto } from '$app/navigation';
	import { untrack } from 'svelte';
	import { fade, fly, slide } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { mobileUiUpdater } from '#lib/mobile/uiUpdater.svelte.ts';
	import { audio } from '#lib/shared/audio.svelte.ts';
	import { PRESETS, type Quality } from '#lib/shared/audio.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { channel } from '#lib/desktop/channel.svelte.ts';
	import { i18n, locales, t, tn, type Key } from '#lib/shared/i18n.svelte.ts';
	import { lastfm } from '#lib/shared/lastfm.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { openExternal } from '#lib/shared/open.ts';
	import { inTauri, isAndroid } from '#lib/shared/settings.ts';
	import { theme, type Mode } from '#lib/shared/theme.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	type ExpandedSection = null | 'account' | 'theme' | 'language' | 'downloads' | 'lastfm';
	let expanded = $state<ExpandedSection>(null);
	let confirmOfflineClear = $state(false);
	let clearingOffline = $state(false);
	let androidVersion = $state('');
	let imgFailed = $state(false);

	// Last.fm form fields (zero user API key/secret fields — Penpot invariant)
	let lfmAccount = $state('');
	let lfmPassword = $state('');
	let lfmConnecting = $state(false);

	$effect(() => { void auth.avatar; imgFailed = false; });

	$effect(() => {
		if (!ui.settingsOpen) {
			expanded = null;
			confirmOfflineClear = false;
			lfmPassword = '';
			return;
		}
		connect.init();
		void connect.refreshLinkedDevices();
		menu.close();
		if (isAndroid) {
			try {
				const info = JSON.parse(window.__SEAOW_ANDROID__?.getAppBuildInfo?.() ?? '{}');
				if (typeof info.versionName === 'string') androidVersion = info.versionName;
			} catch {}
		}
	});

	$effect(() => {
		if (!ui.settingsOpen || !expanded) return;
		return registerMobileOverlay(() => { expanded = null; confirmOfflineClear = false; });
	});

	$effect(() => {
		const u = lastfm.username;
		untrack(() => { if (u && !lfmAccount) lfmAccount = u; });
	});

	const accountName = $derived(auth.name.trim() || ui.displayName.trim());
	const avatarInitial = $derived(accountName ? accountName[0].toUpperCase() : '');

	const themeLabel = $derived(
		theme.mode === 'light' ? t('mobile.settings.themeLightLabel') : theme.mode === 'dark' ? t('mobile.settings.themeDarkLabel') : t('settings.system')
	);
	const languageLabel = $derived(locales.find((l) => l.id === i18n.locale)?.label ?? i18n.locale);
	const qualityKeys: Record<Quality, Key> = { low: 'settings.qualityLow', normal: 'settings.qualityNormal', high: 'settings.qualityHigh' };
	const qualityLabel = $derived(t(qualityKeys[audio.quality]));
	const eqPresetKeys: Record<'flat' | 'bass' | 'treble' | 'vocal', Key> = { flat: 'sound.preset.flat', bass: 'sound.preset.bass', treble: 'sound.preset.treble', vocal: 'sound.preset.vocal' };
	const eqPresetLabel = $derived.by(() => {
		const match = PRESETS.find((p) => p.bands.every((g, i) => Math.abs((audio.bands[i] ?? 0) - g) < 0.01));
		return match ? t(eqPresetKeys[match.id]) : t('mobile.eqCustom');
	});
	const offlineSummary = $derived(offline.tracks.length > 0 ? `${tn('collection.tracks', offline.tracks.length)} · ${t('mobile.manage')}` : t('mobile.manage'));

	const unifiedVersion = $derived(
		mobileUiUpdater.supported && mobileUiUpdater.state.currentUiVersion && mobileUiUpdater.state.currentUiVersion !== 'embedded'
			? mobileUiUpdater.state.currentUiVersion
			: androidVersion || mobileUiUpdater.state.nativeVersion || channel.version
	);

	function toggleSection(section: Exclude<ExpandedSection, null>) {
		expanded = expanded === section ? null : section;
	}

	function closeSettings() {
		ui.settingsOpen = false;
		ui.returnToSettings = false;
	}

	function handleSettingsSwipeRight(): boolean | void {
		if (confirmOfflineClear) { confirmOfflineClear = false; return true; }
		if (expanded !== null) { expanded = null; return true; }
	}

	function openDownloadsView() {
		closeSettings();
		void goto('/downloads');
	}

	function handleKey(e: KeyboardEvent) {
		if (!ui.settingsOpen || ui.soundOpen || ui.togetherOpen || ui.hasOpenMobileSheet || e.defaultPrevented || e.key !== 'Escape') return;
		e.preventDefault();
		if (expanded) { expanded = null; confirmOfflineClear = false; }
		else closeSettings();
	}

	async function clearOfflineDownloads() {
		if (clearingOffline) return;
		clearingOffline = true;
		try {
			await offline.clearAll();
		} finally {
			clearingOffline = false;
			confirmOfflineClear = false;
		}
	}

	async function handleLastfmConnect() {
		if (lfmConnecting) return;
		if (!lfmAccount.trim() || !lfmPassword) {
			toast.show(t('lastfm.connectHint'));
			return;
		}
		lfmConnecting = true;
		try {
			const ok = await lastfm.connectWithCredentials(lfmAccount, lfmPassword, '', '');
			if (ok) {
				lfmPassword = '';
			}
		} finally {
			lfmConnecting = false;
		}
	}

	const themeOptions: { id: Mode; label: Key }[] = [
		{ id: 'light', label: 'mobile.settings.themeDaylight' },
		{ id: 'dark', label: 'mobile.settings.themeNocturne' },
		{ id: 'system', label: 'settings.system' }
	];
</script>

<svelte:window onkeydown={handleKey} />

{#if ui.settingsOpen}
	<!-- Validated Penpot Screen D06/N06: Paramètres Rounded Bottom Sheet -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		class="fixed inset-0 z-[80] flex items-end justify-center bg-[var(--mob-scrim-modal)]"
		onclick={(e) => {
			if (e.target === e.currentTarget) closeSettings();
		}}
		onkeydown={handleKey}
	>
		<div
			transition:fly={{ y: 380, duration: 260, easing: cubicOut }}
			use:swipeSheet={{ onClose: closeSettings, onSwipeRight: handleSettingsSwipeRight, scrollSelector: '.sheet-scroll' }}
			role="dialog"
			aria-modal="true"
			aria-label={t('settings.title')}
			data-mobile-settings
			class="flex max-h-[92dvh] w-full max-w-[480px] flex-col overflow-hidden rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] text-[var(--mob-ink-primary)] shadow-2xl"
		>
			<!-- Drag handle + header (guaranteed vertical & horizontal gesture hit area) -->
			<div data-sheet-handle class="flex w-full shrink-0 flex-col">
				<div class="mx-auto mt-3 mb-2 h-1 w-10 shrink-0 rounded-full bg-[var(--mob-ink-muted)]/35" aria-hidden="true"></div>

				<!-- Header: Paramètres left + × right -->
				<header class="flex h-[48px] shrink-0 items-center justify-between px-5 pb-1">
					<h1 class="truncate py-0.5 text-[22px] font-bold leading-snug tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('settings.title')}
					</h1>
					<button
						type="button"
						onclick={closeSettings}
						aria-label={t('common.close')}
						class="grid size-10 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] transition-transform active:scale-95 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<PhosphorIcon name="x-bold" size={16} />
					</button>
				</header>
			</div>

			<!-- Scrollable Settings Content -->
			<div
				class="sheet-scroll min-h-0 flex-1 overflow-y-auto px-5 pt-2 space-y-5"
				style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 28px)"
			>
				<!-- Account Card -->
				<section class="overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)]">
					{#if auth.signedIn}
						<button
							type="button"
							onclick={() => toggleSection('account')}
							aria-expanded={expanded === 'account'}
							class="flex min-h-[68px] w-full items-center gap-3.5 px-4 py-3 text-left outline-none active:bg-[var(--mob-bg-surface)]"
						>
							<span class="relative grid size-11 shrink-0 place-items-center overflow-hidden rounded-full bg-[var(--mob-bg-surface)] ring-1 ring-[var(--mob-border-hairline)]">
								{#if auth.avatar && !imgFailed}
									<img
										src={auth.avatar}
										alt=""
										referrerpolicy="no-referrer"
										draggable="false"
										onerror={() => (imgFailed = true)}
										class="size-full object-cover"
									/>
								{:else}
									<span class="text-[16px] font-bold text-[var(--mob-ink-primary)]">
										{avatarInitial || '•'}
									</span>
								{/if}
							</span>
							<div class="min-w-0 flex-1">
								<p class="truncate text-[15px] font-semibold text-[var(--mob-ink-primary)]">
									{accountName || t('account.label')}
								</p>
								<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">
									{t('mobile.settings.yourAccount')}
								</p>
							</div>
							<PhosphorIcon
								name={expanded === 'account' ? 'caret-down-bold' : 'caret-right-bold'}
								size={15}
								class="text-[var(--mob-ink-muted)]"
							/>
						</button>

						{#if expanded === 'account'}
							<div
								transition:slide={{ duration: 220, easing: cubicOut }}
								data-mobile-account-expanded
								class="border-t border-[var(--mob-border-hairline)] divide-y divide-[var(--mob-border-hairline)]"
							>
								<div class="px-4 py-3.5">
									<label for="mob-display-name" class="block text-[12px] font-medium text-[var(--mob-ink-secondary)] mb-1.5">
										{t('settings.displayName')}
									</label>
									<input
										id="mob-display-name"
										type="text"
										value={ui.displayName}
										placeholder={auth.name || t('settings.displayNamePlaceholder')}
										oninput={(e) => ui.setDisplayName((e.currentTarget as HTMLInputElement).value)}
										class="h-11 w-full rounded-[12px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-canvas)] px-3.5 text-[14px] text-[var(--mob-ink-primary)] placeholder:text-[var(--mob-ink-muted)] outline-none focus:border-[var(--mob-accent-crimson)]"
									/>
								</div>

								<button
									type="button"
									onclick={() => {
										closeSettings();
										void goto('/history');
									}}
									class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)]"
								>
									<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('mobile.history')}</span>
									<PhosphorIcon name="caret-right-bold" size={14} class="shrink-0 text-[var(--mob-ink-muted)]" />
								</button>

								<button
									type="button"
									onclick={() => openExternal('https://www.tunemymusic.com/transfer?mode=youtubemusic')}
									class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)]"
								>
									<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('mobile.transferPlaylists')}</span>
									<PhosphorIcon name="caret-right-bold" size={14} class="shrink-0 text-[var(--mob-ink-muted)]" />
								</button>

								{#if inTauri}
									<button
										type="button"
										disabled={auth.busy}
										onclick={() => void auth.switchAccount()}
										class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)] disabled:opacity-50"
									>
										<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">
											{auth.switching ? t('account.switching') : t('account.switchAccount')}
										</span>
										<PhosphorIcon name="caret-right-bold" size={14} class="shrink-0 text-[var(--mob-ink-muted)]" />
									</button>

									<button
										type="button"
										disabled={auth.busy}
										onclick={() => void auth.logout()}
										class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)] disabled:opacity-50"
									>
										<span class="text-[15px] font-semibold text-[var(--mob-accent-crimson)]">{t('account.signOut')}</span>
										<PhosphorIcon name="caret-right-bold" size={14} class="shrink-0 text-[var(--mob-accent-crimson)] opacity-80" />
									</button>
								{/if}
							</div>
						{/if}
					{:else}
						<button
							type="button"
							disabled={auth.busy}
							onclick={() => void auth.login()}
							data-mobile-add-account
							class="flex min-h-[68px] w-full items-center gap-3.5 px-4 py-3 text-left outline-none active:bg-[var(--mob-bg-surface)] disabled:opacity-60"
						>
							<span class="grid size-11 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-primary)]">
								<PhosphorIcon name="plus-bold" size={20} />
							</span>
							<div class="min-w-0 flex-1">
								<p class="truncate text-[15px] font-semibold text-[var(--mob-ink-primary)]">
									{auth.busy ? t('account.signingIn') : t('account.addAccount')}
								</p>
								<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">
									{t('mobile.settings.connectGoogle')}
								</p>
							</div>
							<PhosphorIcon name="caret-right-bold" size={15} class="text-[var(--mob-ink-muted)]" />
						</button>

						{#if auth.loginError}
							<div class="flex items-center justify-between gap-3 border-t border-[var(--mob-border-hairline)] bg-[var(--mob-accent-soft)] px-4 py-3">
								<p class="text-[12px] font-medium text-[var(--mob-accent-crimson)]">
									{t('login.mobileFailed')}
								</p>
								<button
									type="button"
									onclick={() => void auth.login()}
									class="min-h-10 shrink-0 rounded-full bg-[var(--mob-accent-crimson)] px-4 text-[12px] font-semibold text-white active:scale-95"
								>
									{t('common.retry')}
								</button>
							</div>
						{/if}
					{/if}
				</section>

				<!-- APPARENCE -->
				<section>
					<h2 class="mb-2 px-1 text-[11px] font-bold uppercase tracking-[0.08em] text-[var(--mob-ink-muted)]">
						{t('mobile.settings.sectionAppearance')}
					</h2>
					<div class="overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)] divide-y divide-[var(--mob-border-hairline)]">
						<div>
							<button
								type="button"
								onclick={() => toggleSection('theme')}
								aria-expanded={expanded === 'theme'}
								data-mobile-theme-row
								class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)]"
							>
								<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('mobile.settings.theme')}</span>
								<span class="flex items-center gap-1.5 text-[14px] text-[var(--mob-ink-secondary)]">
									<span>{themeLabel}</span>
									<PhosphorIcon name={expanded === 'theme' ? 'caret-down-bold' : 'caret-right-bold'} size={14} class="text-[var(--mob-ink-muted)]" />
								</span>
							</button>
							{#if expanded === 'theme'}
								<div transition:slide={{ duration: 200, easing: cubicOut }} class="grid grid-cols-3 gap-2 border-t border-[var(--mob-border-hairline)] px-3.5 py-3">
									{#each themeOptions as opt (opt.id)}
										<button
											type="button"
											onclick={() => theme.set(opt.id)}
											aria-pressed={theme.mode === opt.id}
											class={[
												'flex h-10 items-center justify-center rounded-full text-center text-[13px] font-semibold transition-colors active:scale-95',
												theme.mode === opt.id
													? 'bg-[var(--mob-play-cta-bg)] text-[var(--mob-play-cta-ink)]'
													: 'bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)]'
											]}
										>
											{t(opt.label)}
										</button>
									{/each}
								</div>
							{/if}
						</div>

						<div>
							<button
								type="button"
								onclick={() => toggleSection('language')}
								aria-expanded={expanded === 'language'}
								class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)]"
							>
								<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('settings.language')}</span>
								<span class="flex items-center gap-1.5 text-[14px] text-[var(--mob-ink-secondary)]">
									<span>{languageLabel}</span>
									<PhosphorIcon name={expanded === 'language' ? 'caret-down-bold' : 'caret-right-bold'} size={14} class="text-[var(--mob-ink-muted)]" />
								</span>
							</button>
							{#if expanded === 'language'}
								<div transition:slide={{ duration: 200, easing: cubicOut }} class="grid grid-cols-2 gap-2 border-t border-[var(--mob-border-hairline)] px-3.5 py-3">
									{#each locales as loc (loc.id)}
										<button
											type="button"
											onclick={() => i18n.set(loc.id)}
											aria-pressed={i18n.locale === loc.id}
											class={[
												'flex h-10 items-center justify-center rounded-full text-center text-[13px] font-semibold transition-colors active:scale-95',
												i18n.locale === loc.id
													? 'bg-[var(--mob-play-cta-bg)] text-[var(--mob-play-cta-ink)]'
													: 'bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)]'
											]}
										>
											{loc.label}
										</button>
									{/each}
								</div>
							{/if}
						</div>
					</div>
				</section>

				<!-- AUDIO (Validated Penpot N06: single clean Son & Égaliseur row opening N09 bottom sheet) -->
				<section>
					<h2 class="mb-2 px-1 text-[11px] font-bold uppercase tracking-[0.08em] text-[var(--mob-ink-muted)]">
						{t('mobile.settings.sectionAudio')}
					</h2>
					<div class="overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)]">
						<button
							type="button"
							onclick={() => (ui.soundOpen = true)}
							data-mobile-open-eq
							class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)]"
						>
							<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('mobile.soundEqTitle')}</span>
							<span class="flex items-center gap-1.5 text-[14px] text-[var(--mob-ink-secondary)]">
								<span>{eqPresetLabel} · {qualityLabel}</span>
								<PhosphorIcon name="caret-right-bold" size={14} class="text-[var(--mob-ink-muted)]" />
							</span>
						</button>
					</div>
				</section>

				<!-- SERVICES & APPAREILS -->
				<section>
					<h2 class="mb-2 px-1 text-[11px] font-bold uppercase tracking-[0.08em] text-[var(--mob-ink-muted)]">
						{t('mobile.settings.sectionServices')}
					</h2>
					<div class="overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)] divide-y divide-[var(--mob-border-hairline)]">
						<div>
							<button
								type="button"
								onclick={() => toggleSection('downloads')}
								aria-expanded={expanded === 'downloads'}
								class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)]"
							>
								<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('library.downloads')}</span>
								<span class="flex items-center gap-1.5 text-[13px] text-[var(--mob-ink-secondary)] tabular-nums">
									<span>{offlineSummary}</span>
									<PhosphorIcon name={expanded === 'downloads' ? 'caret-down-bold' : 'caret-right-bold'} size={14} class="text-[var(--mob-ink-muted)]" />
								</span>
							</button>
							{#if expanded === 'downloads'}
								<div transition:slide={{ duration: 200, easing: cubicOut }} class="border-t border-[var(--mob-border-hairline)] px-4 py-3.5 space-y-3">
									<p class="text-[12px] leading-relaxed text-[var(--mob-ink-secondary)]">
										{t('mobile.settings.offlineCount', {
											tracks: tn('collection.tracks', offline.tracks.length),
											size: offline.formatBytes(offline.totalBytes)
										})}
									</p>
									<div class="flex flex-wrap gap-2">
										<button
											type="button"
											onclick={openDownloadsView}
											class="inline-flex h-10 items-center justify-center rounded-full bg-[var(--mob-bg-surface)] px-4 text-[13px] font-semibold text-[var(--mob-ink-primary)] active:scale-95"
										>
											{t('mobile.downloadsTitle')}
										</button>
										{#if (offline.tracks.length > 0 || offline.collections.length > 0 || offline.queueIds.length > 0) && !confirmOfflineClear}
											<button
												type="button"
												onclick={() => (confirmOfflineClear = true)}
												class="inline-flex h-10 items-center justify-center rounded-full bg-[var(--mob-accent-soft)] px-4 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:scale-95"
											>
												{t('settings.offlineClearAll')}
											</button>
										{/if}
									</div>
									{#if confirmOfflineClear}
										<div class="rounded-[14px] bg-[var(--mob-bg-surface)] p-3 space-y-2.5">
											<p class="text-[13px] font-semibold text-[var(--mob-ink-primary)]">{t('settings.mobileOfflineConfirm')}</p>
											<p class="text-[12px] text-[var(--mob-ink-secondary)]">{t('settings.mobileOfflineConfirmHint')}</p>
											<div class="flex gap-2">
												<button
													type="button"
													disabled={clearingOffline}
													onclick={() => (confirmOfflineClear = false)}
													class="h-10 flex-1 rounded-full bg-[var(--mob-bg-canvas)] text-[13px] font-semibold text-[var(--mob-ink-primary)]"
												>
													{t('common.cancel')}
												</button>
												<button
													type="button"
													disabled={clearingOffline}
													onclick={() => void clearOfflineDownloads()}
													class="h-10 flex-1 rounded-full bg-[var(--mob-accent-crimson)] text-[13px] font-semibold text-white"
												>
													{clearingOffline ? t('settings.mobileOfflineClearing') : t('settings.offlineClearAll')}
												</button>
											</div>
										</div>
									{/if}
								</div>
							{/if}
						</div>

						<!-- Appareils liés (opens Penpot Screen 23) -->
						<button
							type="button"
							onclick={() => (ui.mobileLinkedDevicesOpen = true)}
							data-mobile-open-linked-devices
							class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)]"
						>
							<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('mobile.settings.linkedDevices')}</span>
							<span class="flex items-center gap-1.5 text-[14px] text-[var(--mob-ink-secondary)]">
								<span>{tn('mobile.linked.count', Math.max(1, connect.linkedDevices.length))}</span>
								<PhosphorIcon name="caret-right-bold" size={14} class="text-[var(--mob-ink-muted)]" />
							</span>
						</button>

						<div>
							<button
								type="button"
								onclick={() => toggleSection('lastfm')}
								aria-expanded={expanded === 'lastfm'}
								class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)]"
							>
								<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('settings.lastfm')}</span>
								<span class="flex items-center gap-1.5 text-[14px] text-[var(--mob-ink-secondary)]">
									<span>{lastfm.connected ? t('mobile.settings.connected') : t('mobile.settings.notConnected')}</span>
									<PhosphorIcon name={expanded === 'lastfm' ? 'caret-down-bold' : 'caret-right-bold'} size={14} class="text-[var(--mob-ink-muted)]" />
								</span>
							</button>
							{#if expanded === 'lastfm'}
								<div transition:slide={{ duration: 200, easing: cubicOut }} class="border-t border-[var(--mob-border-hairline)] px-4 py-3.5 space-y-3">
									{#if lastfm.connected}
										<div class="flex items-center justify-between gap-2">
											<p class="truncate text-[14px] font-semibold text-[var(--mob-ink-primary)]">
												{t('lastfm.connectedAs', { user: lastfm.username })}
											</p>
											<button
												type="button"
												onclick={() => openExternal(`https://www.lastfm.com/user/${encodeURIComponent(lastfm.username)}`)}
												class="min-h-10 px-2 text-[12px] font-semibold text-[var(--mob-accent-crimson)]"
											>
												{t('lastfm.openProfile')}
											</button>
										</div>
										<div class="flex items-center justify-between gap-3">
											<span class="text-[14px] text-[var(--mob-ink-primary)]">{t('lastfm.enableScrobble')}</span>
											<button
												type="button"
												role="switch"
												aria-checked={lastfm.enabled}
												aria-label={t('lastfm.enableScrobble')}
												onclick={() => lastfm.setEnabled(!lastfm.enabled)}
												class="relative inline-flex h-10 w-12 shrink-0 items-center justify-center outline-none"
											>
												<span
													class={[
														'inline-flex h-6 w-11 items-center rounded-full p-0.5 transition-colors',
														lastfm.enabled ? 'bg-[var(--mob-accent-crimson)]' : 'bg-[var(--mob-bg-surface-high)]'
													]}
												>
													<span class={['block size-5 rounded-full bg-white shadow-sm transition-transform', lastfm.enabled ? 'translate-x-5' : 'translate-x-0']}></span>
												</span>
											</button>
										</div>
										<div class="flex items-center justify-between gap-3">
											<span class="text-[14px] text-[var(--mob-ink-primary)]">{t('lastfm.nowPlaying')}</span>
											<button
												type="button"
												role="switch"
												aria-checked={lastfm.nowPlaying}
												aria-label={t('lastfm.nowPlaying')}
												onclick={() => lastfm.setNowPlaying(!lastfm.nowPlaying)}
												class="relative inline-flex h-10 w-12 shrink-0 items-center justify-center outline-none"
											>
												<span
													class={[
														'inline-flex h-6 w-11 items-center rounded-full p-0.5 transition-colors',
														lastfm.nowPlaying ? 'bg-[var(--mob-accent-crimson)]' : 'bg-[var(--mob-bg-surface-high)]'
													]}
												>
													<span class={['block size-5 rounded-full bg-white shadow-sm transition-transform', lastfm.nowPlaying ? 'translate-x-5' : 'translate-x-0']}></span>
												</span>
											</button>
										</div>
										<button
											type="button"
											onclick={() => lastfm.disconnect()}
											class="h-10 w-full rounded-full bg-[var(--mob-accent-soft)] text-[13px] font-semibold text-[var(--mob-accent-crimson)]"
										>
											{t('lastfm.disconnect')}
										</button>
									{:else}
										<p class="text-[12px] text-[var(--mob-ink-secondary)]">{t('lastfm.connectHint')}</p>
										<input
											type="text"
											placeholder={t('lastfm.username')}
											value={lfmAccount}
											oninput={(e) => (lfmAccount = (e.currentTarget as HTMLInputElement).value)}
											class="h-11 w-full rounded-[14px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-canvas)] px-3.5 text-[14px] text-[var(--mob-ink-primary)] outline-none focus:border-[var(--mob-accent-crimson)]"
										/>
										<input
											type="password"
											placeholder={t('lastfm.password')}
											value={lfmPassword}
											oninput={(e) => (lfmPassword = (e.currentTarget as HTMLInputElement).value)}
											class="h-11 w-full rounded-[14px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-canvas)] px-3.5 text-[14px] text-[var(--mob-ink-primary)] outline-none focus:border-[var(--mob-accent-crimson)]"
										/>
										<button
											type="button"
											disabled={lfmConnecting || lastfm.connecting}
											onclick={() => void handleLastfmConnect()}
											class="h-11 w-full rounded-full bg-[var(--mob-play-cta-bg)] text-[14px] font-semibold text-[var(--mob-play-cta-ink)] disabled:opacity-50"
										>
											{lfmConnecting || lastfm.connecting ? t('lastfm.connecting') : t('lastfm.connect')}
										</button>
									{/if}
								</div>
							{/if}
						</div>
					</div>
				</section>

				<!-- APPLICATION -->
				<section>
					<h2 class="mb-2 px-1 text-[11px] font-bold uppercase tracking-[0.08em] text-[var(--mob-ink-muted)]">
						{t('mobile.settings.sectionApp')}
					</h2>
					<div class="overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)]">
						<button
							type="button"
							data-mobile-version-row
							onclick={() => (ui.mobileLogsOpen = true)}
							class="flex h-[52px] w-full items-center justify-between gap-3 px-4 text-left active:bg-[var(--mob-bg-surface)]"
						>
							<span class="text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('mobile.settings.version')}</span>
							<span class="flex items-center gap-1.5 text-[14px] font-medium tabular-nums text-[var(--mob-ink-secondary)]">
								<span>{unifiedVersion}</span>
								<PhosphorIcon name="caret-right-bold" size={14} class="text-[var(--mob-ink-muted)]" />
							</span>
						</button>
					</div>
				</section>

				<!-- Penpot N06 Legal Disclaimer -->
				<p class="px-2 pt-1 text-center text-[11px] leading-relaxed text-[var(--mob-ink-muted)]">
					{t('mobile.settings.disclaimer')}
				</p>
			</div>
		</div>
	</div>
{/if}
