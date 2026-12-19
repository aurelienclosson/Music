<script lang="ts">
	/**
	 * Desktop Settings dialog (`SettingsDialog.svelte`).
	 * Split macOS-inspired settings view with Google Account `Prénom Nom` card,
	 * Nocturne/Daylight appearance, 10-band audio/crossfade, Discord & Last.fm (zero API key fields),
	 * encrypted `.seao` offline management, and PC-only `À propos` update check & System Logs.
	 */
	import { untrack, type Snippet } from 'svelte';
	import {
		ArrowDown,
		ChevronRight,
		Disc3,
		ExternalLink,
		Link,
		Monitor,
		Settings,
		Sparkles,
		Volume2
	} from '#lib/icons/index.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import Logo from '#lib/components/shared/ui/Logo.svelte';
	import SegmentedButton from '#lib/components/shared/ui/SegmentedButton.svelte';
	import Select from '#lib/components/shared/ui/Select.svelte';
	import Slider from '#lib/components/shared/ui/Slider.svelte';
	import Switch from '#lib/components/shared/ui/Switch.svelte';
	import TextField from '#lib/components/shared/ui/TextField.svelte';
	import { audio } from '#lib/shared/audio.svelte.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { CROSSFADE_MAX, CROSSFADE_MIN, QUALITIES, type Quality } from '#lib/shared/audio.ts';
	import { channel } from '#lib/desktop/channel.svelte.ts';
	import { discord } from '#lib/desktop/presence.svelte.ts';
	import { i18n, locales, t, type Key } from '#lib/shared/i18n.svelte.ts';
	import { lastfm } from '#lib/shared/lastfm.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { openExternal } from '#lib/shared/open.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { theme, type Mode } from '#lib/shared/theme.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import { updater } from '#lib/desktop/updater.svelte.ts';

	type TabId = 'appearance' | 'sound' | 'connections' | 'system' | 'offline' | 'about';

	const navTabs: { id: TabId; label: Key; icon: typeof Settings }[] = [
		{ id: 'appearance', label: 'settings.appearance', icon: Sparkles },
		{ id: 'sound', label: 'settings.sound', icon: Volume2 },
		{ id: 'connections', label: 'settings.connections', icon: Link },
		{ id: 'system', label: 'desktop.settings.windowTab', icon: Monitor },
		{ id: 'offline', label: 'desktop.settings.offlineTab', icon: ArrowDown },
		{ id: 'about', label: 'desktop.settings.aboutLogsTab', icon: Settings }
	];

	const modes: { id: Mode; label: Key }[] = [
		{ id: 'system', label: 'settings.system' },
		{ id: 'light', label: 'settings.light' },
		{ id: 'dark', label: 'settings.dark' }
	];
	const modeOptions = $derived(modes.map((m) => ({ id: m.id, label: t(m.label) })));
	const densityOptions = $derived([
		{ id: 'compact' as const, label: t('settings.densityCompact') },
		{ id: 'comfortable' as const, label: t('settings.densityComfortable') }
	]);

	const qualityLabels: Record<Quality, Key> = { low: 'settings.qualityLow', normal: 'settings.qualityNormal', high: 'settings.qualityHigh' };
	const qualityOptions = $derived(QUALITIES.map((q) => ({ id: q, label: t(qualityLabels[q]) })));
	const languageOptions = $derived(locales.map((l) => ({ id: l.id, label: l.label })));

	let lfmAccount = $state('');
	let lfmPassword = $state('');
	let lfmConnecting = $state(false);
	let confirmOfflineClear = $state(false);
	let clearingOffline = $state(false);

	const accountName = $derived(
		auth.name.trim() || ui.displayName.trim() || (auth.signedIn ? t('account.label') : t('account.guest'))
	);
	const initial = $derived(accountName[0]?.toUpperCase() || '•');

	$effect(() => {
		const u = lastfm.username;
		untrack(() => {
			if (u && !lfmAccount) lfmAccount = u;
		});
	});

	$effect(() => {
		if (!ui.settingsOpen) {
			confirmOfflineClear = false;
			lfmPassword = '';
		}
	});

	function openSound() {
		ui.openFromSettings('sound');
	}
	function openCard() {
		ui.openFromSettings('discord');
	}
	function openCss() {
		ui.openFromSettings('css');
	}
	function openLogs() {
		ui.desktopLogsOpen = true;
	}

	async function handleLastfmConnect() {
		if (lfmConnecting) return;
		if (!lfmAccount.trim() || !lfmPassword) {
			toast.show(t('lastfm.connectHint'));
			return;
		}
		lfmConnecting = true;
		try {
			const ok = await lastfm.connectWithCredentials(lfmAccount, lfmPassword);
			if (ok) {
				lfmPassword = '';
			}
		} finally {
			lfmConnecting = false;
		}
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

	function installAvailableUpdate() {
		ui.settingsOpen = false;
		void updater.install();
	}
</script>

{#snippet row(title: string, hint: string, control: Snippet)}
	<div class="flex flex-col sm:flex-row sm:items-center justify-between gap-3 sm:gap-5 px-4 py-3.5">
		<div class="min-w-0 flex-1">
			<p class="text-[14px] font-semibold text-on-surface">{title}</p>
			<p class="mt-0.5 text-[12.5px] leading-snug text-on-surface-variant">{hint}</p>
		</div>
		<div class="min-w-0 max-sm:w-full shrink-0 sm:w-auto">
			{@render control()}
		</div>
	</div>
{/snippet}

<Dialog
	open={ui.settingsOpen}
	title={t('settings.title')}
	onclose={() => {
		ui.settingsOpen = false;
		ui.returnToSettings = false;
	}}
	extraWide
	flush
>
	<!-- Left Split Sidebar (macOS Settings aesthetic — Penpot 11_settings_nocturne / 11_settings_daylight) -->
	<aside class="flex w-full shrink-0 flex-col justify-between gap-3 border-b border-outline-variant/55 bg-surface-container-low/85 p-3 md:w-[236px] md:border-r md:border-b-0">
		<div class="space-y-3">
			<!-- Account Mini Card -->
			<div class="flex items-center gap-2.5 rounded-[14px] border border-outline-variant/50 bg-surface-container/75 px-3 py-2.5">
				{#if auth.avatar}
					<img src={auth.avatar} alt="" referrerpolicy="no-referrer" class="size-9 shrink-0 rounded-full object-cover ring-1 ring-on-surface/12" />
				{:else}
					<span class="grid size-9 shrink-0 place-items-center rounded-full bg-primary/15 text-[13px] font-bold text-primary">
						{initial}
					</span>
				{/if}
				<div class="min-w-0 flex-1">
					<p class="truncate text-[13px] font-bold text-on-surface">{accountName}</p>
					<p class="truncate text-[11px] text-on-surface-variant">{t('mobile.settings.yourAccount')}</p>
				</div>
			</div>

			<!-- Navigation Tabs -->
			<div class="flex gap-1 overflow-x-auto pb-1 no-scrollbar md:flex-col md:overflow-visible md:pb-0" role="tablist" aria-label={t('settings.title')}>
				{#each navTabs as item (item.id)}
					{@const active = ui.settingsTab === item.id}
					{@const Icon = item.icon}
					<button
						type="button"
						role="tab"
						aria-selected={active}
						onclick={() => (ui.settingsTab = item.id)}
						class={[
							'relative flex h-9 shrink-0 items-center gap-2.5 rounded-[11px] px-3 text-left text-[13px] transition-colors cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-primary/50 md:w-full',
							active
								? 'bg-surface-container-highest font-semibold text-on-surface shadow-xs'
								: 'font-medium text-on-surface-variant hover:bg-on-surface/[0.06] hover:text-on-surface'
						]}
					>
						{#if active}
							<span aria-hidden="true" class="hidden md:block absolute top-1.5 bottom-1.5 left-0 w-[3px] rounded-r-full bg-primary"></span>
						{/if}
						<Icon size={16} class={active ? 'text-primary' : 'text-on-surface-variant'} />
						<span class="truncate">{t(item.label)}</span>
					</button>
				{/each}
			</div>
		</div>

		<!-- Bottom Version Pill -> Opens English System Logs (zero brand text outside About tab) -->
		<button
			type="button"
			data-desktop-version-row
			onclick={openLogs}
			class="hidden md:flex w-full items-center justify-between gap-2 rounded-[14px] border border-outline-variant/55 bg-surface-container/75 px-3 py-2.5 text-left transition-colors hover:border-primary/35 hover:bg-surface-container-high cursor-pointer"
		>
			<div class="min-w-0">
				<p class="truncate text-[12px] font-bold text-on-surface tabular-nums">
					{t('settings.version', { v: channel.version })}
				</p>
				<p class="truncate text-[11px] text-primary font-medium">{t('desktop.settings.viewLogs')}</p>
			</div>
			<ChevronRight size={15} class="shrink-0 text-on-surface-variant" />
		</button>
	</aside>

	<!-- Right Scrollable Content Pane -->
	<main class="min-h-0 min-w-0 flex-1 overflow-y-auto overflow-x-hidden p-5 sm:p-6">
		{#if ui.settingsTab === 'appearance'}
			<div class="space-y-4">
				<div>
					<h3 class="text-[18px] font-extrabold tracking-[-0.02em] text-on-surface">
						{t('desktop.settings.appearanceAndGeneral')}
					</h3>
				</div>

				<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/80 divide-y divide-outline-variant/45">
					{@render row(t('settings.displayName'), t('settings.displayNameHint'), nameField)}
					{@render row(t('desktop.settings.langShort'), t('settings.languageHint'), languagePicker)}
					{@render row(t('desktop.settings.themeLabel'), t('desktop.settings.themeHint'), modePicker)}
					{@render row(t('settings.density'), t('settings.densityHint'), densityPicker)}
					{@render row(t('desktop.settings.cssShort'), t('settings.cssCustomizeHint'), cssButton)}
				</div>
			</div>
		{:else if ui.settingsTab === 'sound'}
			<div class="space-y-4">
				<div>
					<h3 class="text-[18px] font-extrabold tracking-[-0.02em] text-on-surface">
						{t('settings.sound')}
					</h3>
				</div>

				<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/80 divide-y divide-outline-variant/45">
					{@render row(t('settings.quality'), t('settings.qualityHint'), qualityPicker)}
					{@render row(t('settings.normalize'), t('settings.normalizeHint'), normalizeSwitch)}
					{@render row(t('settings.equalizer'), t('settings.customizeSoundHint'), soundButton)}
					{@render row(t('settings.crossfade'), t('settings.crossfadeHint'), crossfadeSwitch)}

					{#if audio.crossfade}
						<div class="space-y-3 bg-surface-container/60 px-4 py-3.5">
							<div class="flex items-center justify-between gap-4">
								<p class="text-[13px] font-semibold text-on-surface">{t('settings.crossfadeSeconds')}</p>
								<span class="rounded-full bg-primary/14 px-2.5 py-0.5 text-[11.5px] font-bold text-primary tabular-nums">
									{t('settings.seconds', { n: audio.crossfadeSeconds })}
								</span>
							</div>
							<div class="flex items-center gap-3 text-[11.5px] font-medium text-on-surface-variant tabular-nums">
								<span>{t('settings.seconds', { n: CROSSFADE_MIN })}</span>
								<Slider
									class="flex-1"
									label={t('settings.crossfadeSeconds')}
									value={audio.crossfadeSeconds}
									min={CROSSFADE_MIN}
									max={CROSSFADE_MAX}
									oninput={(v) => (audio.crossfadeSeconds = v)}
									onchange={(v) => audio.setCrossfadeSeconds(v)}
								/>
								<span>{t('settings.seconds', { n: CROSSFADE_MAX })}</span>
							</div>
						</div>
					{/if}
				</div>
			</div>
		{:else if ui.settingsTab === 'connections'}
			<div class="space-y-5">
				<div>
					<p class="text-[11px] font-bold tracking-[0.08em] uppercase text-on-surface-variant">
						{t('desktop.settings.connectionsHeader')}
					</p>
					<h3 class="mt-0.5 text-[18px] font-extrabold tracking-[-0.02em] text-on-surface">
						{t('settings.connections')}
					</h3>
				</div>

				<!-- Discord Rich Presence -->
				<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/80 divide-y divide-outline-variant/45">
					{@render row(t('settings.discordPresence'), t('settings.discordHint'), presenceSwitch)}
					{@render row(t('settings.discordCardTitle'), t('settings.discordCustomizeHint'), cardButton)}
				</div>

				<!-- Last.fm Scrobbling (Zero User API Key / Secret / Session Key Fields) -->
				<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/80 divide-y divide-outline-variant/45">
					{#if lastfm.connected}
						<div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5">
							<div class="flex min-w-0 items-center gap-3">
								<span class="grid size-10 shrink-0 place-items-center rounded-full bg-primary/14 text-primary">
									<Disc3 size={20} />
								</span>
								<div class="min-w-0">
									<p class="truncate text-[14px] font-bold text-on-surface">{t('lastfm.title')}</p>
									<p class="truncate text-[12px] text-on-surface-variant">
										{t('desktop.settings.scrobbleActive', { user: lastfm.username })}
									</p>
								</div>
							</div>
							<div class="flex flex-wrap items-center gap-2">
								<button
									type="button"
									onclick={() => openExternal(`https://www.lastfm.com/user/${encodeURIComponent(lastfm.username)}`)}
									class="inline-flex h-8 items-center gap-1.5 rounded-full border border-outline-variant/65 bg-surface-container px-3 text-[12px] font-semibold text-on-surface hover:bg-surface-container-high cursor-pointer"
								>
									<span>{t('lastfm.openProfile')}</span>
									<ExternalLink size={13} class="text-on-surface-variant" />
								</button>
								<Button variant="outlined" class="h-8 !px-3.5 !text-[12px]" onclick={() => lastfm.disconnect()}>
									{t('lastfm.disconnect')}
								</Button>
							</div>
						</div>
						{@render row(t('lastfm.enableScrobble'), t('lastfm.enableScrobbleHint'), lastfmScrobbleSwitch)}
						{@render row(t('lastfm.nowPlaying'), t('lastfm.nowPlayingHint'), lastfmNowPlayingSwitch)}
					{:else}
						<div class="space-y-3.5 p-4">
							<div class="flex items-center gap-3">
								<span class="grid size-9 shrink-0 place-items-center rounded-full bg-primary/14 text-primary">
									<Disc3 size={18} />
								</span>
								<div>
									<p class="text-[14px] font-semibold text-on-surface">{t('lastfm.connectTitle')}</p>
									<p class="text-[12.5px] text-on-surface-variant">{t('lastfm.connectHint')}</p>
								</div>
							</div>
							<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
								<TextField
									type="text"
									label={t('lastfm.username')}
									placeholder={t('lastfm.username')}
									value={lfmAccount}
									oninput={(v) => (lfmAccount = v)}
								/>
								<TextField
									type="password"
									label={t('lastfm.password')}
									placeholder="••••••••"
									value={lfmPassword}
									oninput={(v) => (lfmPassword = v)}
								/>
							</div>
							<div class="flex justify-end">
								<button
									type="button"
									disabled={lfmConnecting || !lfmAccount.trim() || !lfmPassword}
									onclick={() => void handleLastfmConnect()}
									class="inline-flex h-9 items-center justify-center rounded-full bg-[var(--seaow-play-cta-bg)] px-5 text-[12.5px] font-bold text-[var(--seaow-play-cta-ink)] shadow-xs transition-transform hover:scale-[1.02] active:scale-[0.98] disabled:pointer-events-none disabled:opacity-45 cursor-pointer"
								>
									{lfmConnecting ? t('lastfm.connecting') : t('lastfm.connect')}
								</button>
							</div>
						</div>
					{/if}
				</div>
			</div>
		{:else if ui.settingsTab === 'system'}
			<div class="space-y-4">
				<div>
					<p class="text-[11px] font-bold tracking-[0.08em] uppercase text-on-surface-variant">
						{t('desktop.settings.windowOfflineHeader')}
					</p>
					<h3 class="mt-0.5 text-[18px] font-extrabold tracking-[-0.02em] text-on-surface">
						{t('desktop.settings.windowTab')}
					</h3>
				</div>

				<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/80 divide-y divide-outline-variant/45">
					{@render row(t('settings.closeToTray'), t('settings.closeToTrayHint'), trayswitch)}
					{@render row(t('settings.launchAtStartup'), t('settings.launchAtStartupHint'), startupSwitch)}
					{#if ui.launchAtStartup}
						{@render row(t('settings.startMinimized'), t('settings.startMinimizedHint'), minimizedSwitch)}
					{/if}
				</div>
			</div>
		{:else if ui.settingsTab === 'offline'}
			<div class="space-y-4">
				<div>
					<h3 class="text-[18px] font-extrabold tracking-[-0.02em] text-on-surface">
						{t('settings.offline')}
					</h3>
				</div>

				<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/80 p-4 space-y-4">
					<div class="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
						<div class="min-w-0 flex-1">
							<p class="text-[14px] font-semibold text-on-surface">{t('settings.offline')}</p>
							<p class="mt-0.5 text-[12.5px] text-on-surface-variant">{t('settings.offlineHint')}</p>
							<p class="mt-2 inline-flex items-center gap-1.5 rounded-full bg-[var(--seaow-color-success-soft)] px-3 py-1 text-[12px] font-semibold text-[var(--seaow-color-success)] tabular-nums">
								{t('desktop.settings.offlineEncrypted', { n: offline.tracks.length, size: offline.formatBytes(offline.totalBytes) })}
							</p>
						</div>
						<Button
							variant="outlined"
							disabled={clearingOffline || (offline.tracks.length === 0 && offline.collections.length === 0 && offline.queueIds.length === 0)}
							onclick={() => (confirmOfflineClear = true)}
						>
							{t('desktop.settings.clearAllShort')}
						</Button>
					</div>

					{#if confirmOfflineClear}
						<div class="rounded-[14px] border border-error/25 bg-error/8 p-3.5 space-y-3" role="group" aria-label={t('settings.mobileOfflineConfirm')}>
							<div>
								<p class="text-[13.5px] font-semibold text-on-surface">{t('settings.mobileOfflineConfirm')}</p>
								<p class="mt-0.5 text-[12px] text-on-surface-variant">{t('settings.mobileOfflineConfirmHint')}</p>
							</div>
							<div class="flex justify-end gap-2">
								<Button variant="text" disabled={clearingOffline} onclick={() => (confirmOfflineClear = false)}>
									{t('common.cancel')}
								</Button>
								<Button variant="outlined" disabled={clearingOffline} onclick={() => void clearOfflineDownloads()}>
									{clearingOffline ? t('settings.mobileOfflineClearing') : t('desktop.settings.clearAllShort')}
								</Button>
							</div>
						</div>
					{/if}
				</div>
			</div>
		{:else}
			<div class="space-y-4">
				<div>
					<h3 class="text-[18px] font-extrabold tracking-[-0.02em] text-on-surface">
						{t('desktop.settings.aboutLogsTab')}
					</h3>
				</div>

				<!-- App Identity + Clickable Version Card (opens English System Logs) -->
				<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/80 divide-y divide-outline-variant/45">
					<button
						type="button"
						onclick={openLogs}
						class="flex w-full items-center justify-between gap-4 px-4 py-4 text-left transition-colors hover:bg-on-surface/[0.04] cursor-pointer"
					>
						<div class="flex min-w-0 items-center gap-3.5">
							<Logo class="size-10 shrink-0" />
							<div class="min-w-0">
								<div class="flex items-center gap-2">
									<p class="text-[15px] font-bold text-on-surface">Seaow Music</p>
									{#if channel.name.includes('PTB')}
										<span class="rounded-full bg-surface-container-highest px-2 py-0.5 text-[10.5px] font-semibold text-on-surface-variant">PTB</span>
									{:else if channel.name.includes('Canary')}
										<span class="rounded-full bg-surface-container-highest px-2 py-0.5 text-[10.5px] font-semibold text-on-surface-variant">Canary</span>
									{/if}
								</div>
								<p class="text-[12px] text-on-surface-variant">{t('settings.copyright')}</p>
							</div>
						</div>
						<div class="flex shrink-0 items-center gap-2">
							<span class="rounded-full border border-outline-variant/65 bg-surface-container-highest px-3 py-1 font-mono text-[12px] font-bold text-on-surface tabular-nums">
								v{channel.version}
							</span>
							<ChevronRight size={16} class="text-on-surface-variant" />
						</div>
					</button>

					<!-- Desktop-Only Updates Status & Explicit Check Action (never rendered on Mobile) -->
					{#if !ui.mobile && !isAndroid}
						<div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5" data-desktop-update-check-row>
							<div class="min-w-0 flex-1">
								<p class="text-[14px] font-semibold text-on-surface">{t('desktop.settings.bgUpdatesTitle')}</p>
								<p class="mt-0.5 text-[12.5px] text-on-surface-variant">
									{#if updater.status === 'checking'}
										{t('settings.updateChecking')}
									{:else if updater.status === 'available'}
										{t('settings.updateAvailable', { v: updater.newVersion })}
									{:else if updater.status === 'installing'}
										{t('settings.updateInstalling')}{#if updater.downloadPercent > 0} ({updater.downloadPercent}%){/if}
									{:else if updater.status === 'failed'}
										{t('settings.updateFailed')}
									{:else}
										{t('desktop.settings.bgUpdatesHint', { channel: channel.name })}
									{/if}
								</p>
							</div>
							<div class="flex flex-wrap items-center gap-2">
								{#if updater.status === 'available'}
									<button
										type="button"
										onclick={installAvailableUpdate}
										class="inline-flex h-8 items-center justify-center rounded-full bg-[var(--seaow-play-cta-bg)] px-4 text-[12px] font-bold text-[var(--seaow-play-cta-ink)] shadow-xs cursor-pointer"
									>
										{t('settings.updateInstall')}
									</button>
								{/if}
								<Button
									variant="outlined"
									class="h-8 !px-3.5 !text-[12px]"
									disabled={updater.status === 'checking' || updater.status === 'installing'}
									onclick={() => void updater.check(true)}
								>
									{updater.status === 'checking' ? t('settings.updateChecking') : t('settings.checkUpdates')}
								</Button>
							</div>
						</div>
					{/if}

					<!-- System Logs Shortcut -->
					<div class="flex items-center justify-between gap-4 px-4 py-3.5">
						<div class="min-w-0 flex-1">
							<p class="text-[14px] font-semibold text-on-surface">System Logs</p>
							<p class="mt-0.5 text-[12.5px] text-on-surface-variant">
								{t('desktop.settings.viewLogs')}
							</p>
						</div>
						<Button variant="outlined" class="h-8 !px-3.5 !text-[12px]" onclick={openLogs}>
							{t('desktop.settings.viewLogs')}
						</Button>
					</div>
				</div>

				<p class="px-1 text-[11.5px] leading-relaxed text-on-surface-variant/85">
					{t('settings.disclaimer')}
				</p>
			</div>
		{/if}
	</main>
</Dialog>

{#snippet nameField()}
	<div class="w-full sm:w-60" onchangecapture={(e) => ui.setDisplayName((e.target as HTMLElement & { value: string }).value)}>
		<TextField
			type="text"
			maxlength={40}
			value={ui.displayName}
			placeholder={auth.name || t('settings.displayNamePlaceholder')}
			label={t('settings.displayName')}
			oninput={(v) => (ui.displayName = v)}
		/>
	</div>
{/snippet}

{#snippet modePicker()}
	<SegmentedButton value={theme.mode} options={modeOptions} label={t('settings.mode')} onchange={(m) => theme.set(m)} />
{/snippet}

{#snippet densityPicker()}
	<SegmentedButton value={ui.displayDensity} options={densityOptions} label={t('settings.density')} onchange={(d) => ui.setDisplayDensity(d)} />
{/snippet}

{#snippet languagePicker()}
	<Select value={i18n.locale} options={languageOptions} label={t('settings.interfaceLanguage')} onchange={(l) => i18n.set(l)} />
{/snippet}

{#snippet qualityPicker()}
	<SegmentedButton value={audio.quality} options={qualityOptions} label={t('settings.quality')} onchange={(q) => audio.setQuality(q)} />
{/snippet}

{#snippet normalizeSwitch()}<Switch checked={audio.normalize} label={t('settings.normalize')} onchange={(on) => audio.setNormalize(on)} />{/snippet}
{#snippet soundButton()}<Button variant="outlined" class="h-9 !px-4 !text-[12.5px]" onclick={openSound}>{t('settings.customizeSound')}</Button>{/snippet}
{#snippet cssButton()}<Button variant="outlined" class="h-9 !px-4 !text-[12.5px]" onclick={openCss}>{t('desktop.settings.openEditor')}</Button>{/snippet}
{#snippet crossfadeSwitch()}<Switch checked={audio.crossfade} label={t('settings.crossfade')} onchange={(on) => audio.setCrossfade(on)} />{/snippet}
{#snippet presenceSwitch()}<Switch checked={discord.enabled} label={t('settings.discordPresence')} onchange={(on) => discord.set(on)} />{/snippet}
{#snippet cardButton()}<Button variant="outlined" class="h-9 !px-4 !text-[12.5px]" onclick={openCard}>{t('settings.discordCustomize')}</Button>{/snippet}
{#snippet startupSwitch()}<Switch checked={ui.launchAtStartup} label={t('settings.launchAtStartup')} onchange={(on) => ui.setLaunchAtStartup(on)} />{/snippet}
{#snippet minimizedSwitch()}<Switch checked={ui.startMinimized} label={t('settings.startMinimized')} onchange={(on) => ui.setStartMinimized(on)} />{/snippet}
{#snippet trayswitch()}<Switch checked={ui.closeToTray} label={t('settings.closeToTray')} onchange={(on) => ui.setCloseToTray(on)} />{/snippet}
{#snippet lastfmScrobbleSwitch()}<Switch checked={lastfm.enabled} label={t('lastfm.enableScrobble')} onchange={(on) => lastfm.setEnabled(on)} />{/snippet}
{#snippet lastfmNowPlayingSwitch()}<Switch checked={lastfm.nowPlaying} label={t('lastfm.nowPlaying')} onchange={(on) => lastfm.setNowPlaying(on)} />{/snippet}
