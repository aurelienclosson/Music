<script lang="ts">
	import { Check, Copy, ExternalLink, RotateCcw } from '#lib/icons/index.ts';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import { channel } from '#lib/desktop/channel.svelte.ts';
	import { demoSeaowLogs, parseSeaowLogs, type SeaowLogsSnapshot } from '#lib/mobile/seaowLogs.ts';
	import { diagnosticReport, openLogFolder } from '#lib/shared/diagnostics.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let loading = $state(false);
	let copied = $state(false);
	let snapshot = $state.raw<SeaowLogsSnapshot | null>(null);

	async function loadLogs() {
		loading = true;
		try {
			if (!inTauri) {
				const demo = demoSeaowLogs(channel.version);
				snapshot = { ...demo, platform: 'Desktop', plainText: demo.plainText.replace('Android', 'Desktop') };
				return;
			}
			const raw = await diagnosticReport();
			snapshot = parseSeaowLogs(raw, channel.version, 'Desktop');
		} catch {
			const demo = demoSeaowLogs(channel.version);
			snapshot = { ...demo, platform: 'Desktop', entries: [], plainText: `Seaow Music ${channel.version} (Desktop · seaow-core)\nUnable to read runtime log buffer.` };
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		if (!ui.desktopLogsOpen) {
			copied = false;
			return;
		}
		void loadLogs();
	});

	async function copyLogs() {
		if (!snapshot) return;
		try {
			await navigator.clipboard.writeText(snapshot.plainText);
			copied = true;
			toast.show('System logs copied');
			setTimeout(() => (copied = false), 1800);
		} catch {
			toast.show('Failed to copy logs');
		}
	}

	function levelBadgeClass(level: 'INFO' | 'WARN' | 'ERR'): string {
		if (level === 'ERR') return 'bg-error/15 text-error border-error/30';
		if (level === 'WARN') return 'bg-amber-500/15 text-amber-500 border-amber-500/30';
		return 'bg-[var(--seaow-color-success-soft)] text-[var(--seaow-color-success)] border-[var(--seaow-color-success)]/25';
	}
</script>

<Dialog open={ui.desktopLogsOpen} title="System Logs" onclose={() => (ui.desktopLogsOpen = false)} wide>
	<div class="space-y-4 pt-3">
		<!-- Metadata strip -->
		<div class="flex flex-wrap items-center justify-between gap-3">
			<div class="min-w-0 space-y-1">
				<div class="flex flex-wrap items-center gap-2">
					<span class="inline-flex h-6 items-center rounded-full border border-outline-variant/65 bg-surface-container-highest/80 px-2.5 font-mono text-[11px] font-semibold text-on-surface tabular-nums">
						v{snapshot?.appVersion ?? channel.version}
					</span>
					<span class="inline-flex h-6 items-center rounded-full border border-outline-variant/55 bg-surface-container-low px-2.5 text-[11px] font-medium text-on-surface-variant">
						{snapshot?.platform ?? 'Desktop'} · seaow-core
					</span>
				</div>
				<p class="text-[12px] text-on-surface-variant">
					Opened from Settings &gt; Version. Sensitive tokens and account identifiers are scrubbed automatically.
				</p>
			</div>

			<button
				type="button"
				onclick={() => void loadLogs()}
				disabled={loading}
				class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full border border-outline-variant/65 bg-surface-container-low px-3 text-[12px] font-semibold text-on-surface transition-colors hover:bg-surface-container-high disabled:opacity-50 cursor-pointer"
			>
				<RotateCcw size={13} class={[loading && 'animate-spin']} />
				<span>Refresh</span>
			</button>
		</div>

		<!-- Monospace Console -->
		<div class="max-h-[420px] min-h-[240px] overflow-y-auto rounded-[16px] border border-outline-variant/65 bg-surface-container-lowest/95 p-3 font-mono text-[11.5px] leading-relaxed">
			{#if loading && !snapshot}
				<p class="py-12 text-center text-on-surface-variant">Loading runtime logs…</p>
			{:else if !snapshot || snapshot.entries.length === 0}
				<p class="py-12 text-center text-on-surface-variant">No runtime log entries recorded yet.</p>
			{:else}
				<div class="divide-y divide-outline-variant/30">
					{#each snapshot.entries as entry (entry.id)}
						<div class="flex items-start gap-2.5 py-2">
							<span class="w-[62px] shrink-0 pt-0.5 text-[10.5px] tabular-nums text-on-surface-variant/75">
								{entry.time}
							</span>
							<span class={['inline-flex w-[44px] shrink-0 items-center justify-center rounded-md border px-1.5 py-0.5 text-[10px] font-bold', levelBadgeClass(entry.level)]}>
								{entry.level}
							</span>
							<span class="shrink-0 pt-0.5 text-[11px] font-semibold text-primary">
								{entry.module}
							</span>
							<span class="min-w-0 flex-1 break-words pt-0.5 text-on-surface/90">
								{entry.message}
							</span>
						</div>
					{/each}
				</div>
			{/if}
		</div>
	</div>

	{#snippet actions()}
		<button
			type="button"
			onclick={() => void copyLogs()}
			disabled={!snapshot}
			class="inline-flex h-9 items-center gap-1.5 rounded-full border border-outline-variant/65 bg-surface-container-low px-4 text-[12.5px] font-semibold text-on-surface transition-colors hover:bg-surface-container-high disabled:opacity-45 cursor-pointer"
		>
			{#if copied}
				<Check size={14} class="text-[var(--seaow-color-success)]" />
				<span>Copied</span>
			{:else}
				<Copy size={14} />
				<span>Copy Logs</span>
			{/if}
		</button>
		{#if inTauri}
			<button
				type="button"
				onclick={() => void openLogFolder().catch(() => toast.show('Unable to open log folder'))}
				class="inline-flex h-9 items-center gap-1.5 rounded-full border border-outline-variant/65 bg-surface-container-low px-4 text-[12.5px] font-semibold text-on-surface transition-colors hover:bg-surface-container-high cursor-pointer"
			>
				<ExternalLink size={14} />
				<span>Open Log Folder</span>
			</button>
		{/if}
		<button
			type="button"
			onclick={() => (ui.desktopLogsOpen = false)}
			class="inline-flex h-9 items-center justify-center rounded-full bg-[var(--seaow-play-cta-bg)] px-5 text-[12.5px] font-bold text-[var(--seaow-play-cta-ink)] shadow-xs transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] cursor-pointer"
		>
			Close
		</button>
	{/snippet}
</Dialog>
