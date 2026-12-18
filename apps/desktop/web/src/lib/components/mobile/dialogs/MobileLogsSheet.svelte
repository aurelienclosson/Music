<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { demoSeaowLogs, parseSeaowLogs, type SeaowLogsSnapshot } from '#lib/mobile/seaowLogs.ts';
	import { mobileUiUpdater } from '#lib/mobile/uiUpdater.svelte.ts';
	import { channel } from '#lib/desktop/channel.svelte.ts';
	import { diagnosticReport } from '#lib/shared/diagnostics.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { inTauri, isAndroid } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let loading = $state(false);
	let snapshot = $state.raw<SeaowLogsSnapshot | null>(null);
	let loadGen = 0;

	const fallbackVersion = $derived.by(() => {
		if (
			mobileUiUpdater.supported &&
			mobileUiUpdater.state.currentUiVersion &&
			mobileUiUpdater.state.currentUiVersion !== 'embedded'
		) {
			return mobileUiUpdater.state.currentUiVersion;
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

	async function refreshLogs() {
		const gen = ++loadGen;
		loading = true;
		try {
			if (!inTauri) {
				snapshot = demoSeaowLogs(fallbackVersion);
				return;
			}
			const raw = await diagnosticReport();
			if (gen !== loadGen) return;
			snapshot = parseSeaowLogs(raw, fallbackVersion, isAndroid ? 'Android' : 'Seaow');
		} catch {
			if (gen !== loadGen) return;
			snapshot = parseSeaowLogs('', fallbackVersion, isAndroid ? 'Android' : 'Seaow');
		} finally {
			if (gen === loadGen) loading = false;
		}
	}

	function close() {
		ui.mobileLogsOpen = false;
	}

	async function copyLogs() {
		const text = snapshot?.plainText;
		if (!text) return;
		try {
			await navigator.clipboard.writeText(text);
			toast.show(t('mobile.logs.copied'));
		} catch {
			toast.show(t('toast.copyFailed'));
		}
	}

	$effect(() => {
		if (!ui.mobileLogsOpen) return;
		void refreshLogs();
		return registerMobileOverlay(close);
	});

	function onKey(e: KeyboardEvent) {
		if (!ui.mobileLogsOpen || e.defaultPrevented || e.key !== 'Escape') return;
		e.preventDefault();
		close();
	}
</script>

<svelte:window onkeydown={onKey} />

{#if ui.mobileLogsOpen}
	<!-- Validated Penpot Screen D26/N26: Journal système (100% Seaow-branded English logs) -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 160 }}
		class="fixed inset-0 z-[90] flex items-end justify-center bg-[var(--mob-scrim-modal)]"
		onclick={(e) => {
			if (e.target === e.currentTarget) close();
		}}
		onkeydown={onKey}
	>
		<div
			transition:fly={{ y: 360, duration: 260, easing: cubicOut }}
			use:swipeSheet={{ onClose: close, onSwipeRight: () => { close(); } }}
			role="dialog"
			aria-modal="true"
			aria-label={t('mobile.logs.title')}
			data-mobile-sheet
			data-mobile-logs-sheet
			class="flex max-h-[88dvh] w-full max-w-[480px] flex-col overflow-hidden rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] text-[var(--mob-ink-primary)] shadow-2xl"
		>
			<!-- Drag handle -->
			<div data-sheet-handle class="mx-auto mt-3 mb-2 h-1 w-10 shrink-0 rounded-full bg-[var(--mob-ink-muted)]/35" aria-hidden="true"></div>

			<!-- Header -->
			<header class="flex shrink-0 items-center justify-between gap-3 px-5 pb-3">
				<div class="min-w-0">
					<h2 class="truncate text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('mobile.logs.title')}
					</h2>
					<p class="mt-0.5 truncate text-[12px] text-[var(--mob-ink-secondary)]">
						{t('mobile.logs.subtitle')}
					</p>
				</div>
				<button
					type="button"
					onclick={close}
					aria-label={t('common.close')}
					class="grid size-10 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
				>
					<PhosphorIcon name="x-bold" size={16} />
				</button>
			</header>

			<!-- Build Meta & Action Pills -->
			<div class="flex shrink-0 items-center justify-between gap-3 px-5 pb-3">
				<div class="min-w-0">
					<p class="truncate text-[13px] font-semibold tabular-nums text-[var(--mob-ink-primary)]">
						Seaow Music {snapshot?.appVersion ?? fallbackVersion}
					</p>
					<p class="truncate text-[11px] font-medium text-[var(--mob-ink-muted)]">
						seaow-core · {snapshot?.platform ?? (isAndroid ? 'Android' : 'Seaow')}
					</p>
				</div>
				<div class="flex shrink-0 items-center gap-2">
					<button
						type="button"
						disabled={loading}
						onclick={() => void refreshLogs()}
						class="inline-flex h-9 items-center justify-center rounded-full bg-[var(--mob-bg-surface)] px-3.5 text-[12px] font-semibold text-[var(--mob-ink-primary)] disabled:opacity-50 active:scale-95"
					>
						{t('mobile.logs.refresh')}
					</button>
					<button
						type="button"
						disabled={!snapshot}
						onclick={() => void copyLogs()}
						data-mobile-logs-copy
						class="inline-flex h-9 items-center justify-center rounded-full bg-[var(--mob-play-cta-bg)] px-3.5 text-[12px] font-semibold text-[var(--mob-play-cta-ink)] disabled:opacity-50 active:scale-95"
					>
						{t('mobile.logs.copy')}
					</button>
				</div>
			</div>

			<!-- Seaow Core Log Console -->
			<div
				class="sheet-scroll min-h-0 flex-1 overflow-y-auto px-5"
				style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 24px)"
			>
				<div
					data-mobile-logs-console
					class="overflow-hidden rounded-[18px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)] divide-y divide-[var(--mob-border-hairline)]"
				>
					{#if loading && !snapshot}
						{#each [0, 1, 2, 3, 4] as i (i)}
							<div class="space-y-2 px-3.5 py-3">
								<div class="h-3 w-36 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
								<div class="h-3.5 w-4/5 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
							</div>
						{/each}
					{:else if snapshot && snapshot.entries.length > 0}
						{#each snapshot.entries as entry (entry.id)}
							<div class="space-y-1 px-3.5 py-2.5 select-text" data-mobile-log-row>
								<div class="flex items-center gap-1.5 text-[11px]">
									<span
										class={[
											'inline-flex h-[18px] min-w-[38px] items-center justify-center rounded-[6px] px-1.5 text-[9.5px] font-bold tracking-[0.04em]',
											entry.level === 'ERR'
												? 'bg-[var(--mob-accent-soft)] text-[var(--mob-accent-crimson)]'
												: entry.level === 'WARN'
													? 'bg-amber-500/18 text-amber-600 dark:text-amber-400'
													: 'bg-[var(--mob-bg-surface-high)] text-[var(--mob-ink-secondary)]'
										]}
									>
										{entry.level}
									</span>
									<span
										class={[
											'truncate font-semibold',
											entry.level === 'WARN'
												? 'text-amber-600 dark:text-amber-400'
												: 'text-[var(--mob-accent-crimson)]'
										]}
									>
										{entry.module}
									</span>
									<span class="shrink-0 font-medium tabular-nums text-[var(--mob-ink-muted)]">
										· {entry.time}
									</span>
								</div>
								<p class="break-words text-[12.5px] leading-snug text-[var(--mob-ink-primary)]">
									{entry.message}
								</p>
							</div>
						{/each}
					{:else}
						<p class="px-4 py-10 text-center text-[13px] text-[var(--mob-ink-secondary)]">
							{t('mobile.logs.empty')}
						</p>
					{/if}
				</div>
			</div>
		</div>
	</div>
{/if}
