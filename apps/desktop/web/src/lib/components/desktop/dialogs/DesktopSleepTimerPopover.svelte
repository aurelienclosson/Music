<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import { ChevronDown, ChevronUp, X } from '#lib/icons/index.ts';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { sleepTimer } from '#lib/mobile/sleepTimer.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let panelEl = $state<HTMLElement | null>(null);
	let hours = $state(0);
	let minutes = $state(30);
	let seconds = $state(0);

	const totalCustomSeconds = $derived(hours * 3600 + minutes * 60 + seconds);
	const customLabel = $derived.by(() => {
		const parts: string[] = [];
		if (hours > 0) parts.push(`${hours} h`);
		if (minutes > 0 || (hours === 0 && seconds === 0)) parts.push(`${minutes} min`);
		if (seconds > 0) parts.push(`${seconds} s`);
		return parts.join(' ');
	});
	const trackRemainingSeconds = $derived(
		player.current && player.length > player.elapsed ? Math.max(1, Math.ceil(player.length - player.elapsed)) : 0
	);

	const quickPresets = [
		{ id: '15m', label: '15 min', sec: 15 * 60 },
		{ id: '30m', label: '30 min', sec: 30 * 60 },
		{ id: '45m', label: '45 min', sec: 45 * 60 },
		{ id: '1h', label: '1 h', sec: 60 * 60 }
	] as const;

	$effect(() => {
		if (!ui.desktopTimerOpen) return;
		const onPointerDown = (e: PointerEvent) => {
			const target = e.target as HTMLElement | null;
			if (!target || panelEl?.contains(target)) return;
			if (target.closest('[data-desktop-timer-trigger]')) return;
			ui.desktopTimerOpen = false;
		};
		const onKeyDown = (e: KeyboardEvent) => {
			if (e.key === 'Escape') {
				e.preventDefault();
				ui.desktopTimerOpen = false;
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

	function startSeconds(totalSec: number) {
		if (totalSec <= 0) return;
		const h = Math.floor(totalSec / 3600);
		const m = Math.floor((totalSec % 3600) / 60);
		const s = totalSec % 60;
		sleepTimer.start(h, m, s);
		toast.show(`${t('mobile.sleepTimer.title')} · ${sleepTimer.formattedRemaining}`);
		ui.desktopTimerOpen = false;
	}

	function stepHours(delta: number) {
		hours = Math.max(0, Math.min(12, hours + delta));
	}
	function stepMinutes(delta: number) {
		minutes = (minutes + delta + 60) % 60;
	}
	function stepSeconds(delta: number) {
		seconds = (seconds + delta + 60) % 60;
	}
</script>

{#if ui.desktopTimerOpen}
	<div
		bind:this={panelEl}
		role="dialog"
		aria-label={t('desktop.timer.title')}
		in:fly={{ y: 10, duration: 180, easing: cubicOut }}
		out:fade={{ duration: 120 }}
		class="fixed right-5 bottom-[106px] z-[85] w-[336px] max-w-[calc(100vw-2rem)] rounded-[22px] border border-outline-variant/70 bg-surface-container-low/96 p-4 text-on-surface shadow-2xl backdrop-blur-2xl"
	>
		<!-- Header -->
		<div class="mb-3.5 flex items-center justify-between gap-2">
			<div class="flex items-center gap-2">
				<span class="grid size-7 place-items-center rounded-full bg-primary/14 text-primary">
					<PhosphorIcon name="timer-bold" size={14} />
				</span>
				<h2 class="text-[14px] font-bold tracking-[-0.015em] text-on-surface">
					{t('desktop.timer.title')}
				</h2>
			</div>
			<button
				type="button"
				onclick={() => (ui.desktopTimerOpen = false)}
				aria-label={t('common.close')}
				class="grid size-7 place-items-center rounded-full text-on-surface-variant transition-colors hover:bg-on-surface/10 hover:text-on-surface cursor-pointer"
			>
				<X size={15} />
			</button>
		</div>

		<!-- Active Countdown Banner -->
		{#if sleepTimer.active}
			<div class="mb-3.5 flex items-center justify-between gap-3 rounded-[15px] border border-primary/35 bg-primary/12 px-3.5 py-2.5">
				<div>
					<p class="text-[10.5px] font-bold tracking-[0.06em] uppercase text-primary">{t('mobile.sleepTimer.title')}</p>
					<p class="font-mono text-[20px] font-extrabold tabular-nums text-on-surface">
						{sleepTimer.formattedRemaining}
					</p>
				</div>
				<button
					type="button"
					onclick={() => {
						sleepTimer.cancel();
						toast.show(t('mobile.sleepTimer.stop'));
					}}
					class="inline-flex h-8 items-center justify-center rounded-full border border-primary/35 bg-surface-container-low/80 px-3 text-[12px] font-semibold text-primary hover:bg-primary/15 cursor-pointer"
				>
					{t('mobile.sleepTimer.stop')}
				</button>
			</div>
		{/if}

		<!-- Quick Durations -->
		<div class="space-y-2">
			<p class="px-0.5 text-[10.5px] font-bold tracking-[0.08em] uppercase text-on-surface-variant">
				{t('desktop.timer.quick')}
			</p>
			<div class="flex flex-wrap gap-1.5">
				{#each quickPresets as preset (preset.id)}
					<button
						type="button"
						onclick={() => startSeconds(preset.sec)}
						class="inline-flex h-8 items-center justify-center rounded-full border border-outline-variant/60 bg-surface-container/80 px-3 text-[12px] font-semibold text-on-surface transition-colors hover:border-primary/40 hover:bg-primary/10 hover:text-primary cursor-pointer"
					>
						{preset.label}
					</button>
				{/each}
				<button
					type="button"
					disabled={trackRemainingSeconds <= 0}
					onclick={() => startSeconds(trackRemainingSeconds)}
					class="inline-flex h-8 items-center justify-center rounded-full border border-outline-variant/60 bg-surface-container/80 px-3 text-[12px] font-semibold text-on-surface transition-colors hover:border-primary/40 hover:bg-primary/10 hover:text-primary disabled:pointer-events-none disabled:opacity-40 cursor-pointer"
				>
					{t('desktop.timer.endOfTrack')}
				</button>
			</div>
		</div>

		<!-- Custom H / Min / S Picker -->
		<div class="mt-4 space-y-2.5 border-t border-outline-variant/50 pt-3.5">
			<p class="px-0.5 text-[10.5px] font-bold tracking-[0.08em] uppercase text-on-surface-variant">
				{t('desktop.timer.custom')}
			</p>

			<div class="grid grid-cols-3 gap-2">
				{#each [
					{ label: t('mobile.sleepTimer.hours'), value: hours, step: stepHours, max: 12, set: (v: number) => (hours = Math.max(0, Math.min(12, v))) },
					{ label: t('mobile.sleepTimer.minutes'), value: minutes, step: stepMinutes, max: 59, set: (v: number) => (minutes = Math.max(0, Math.min(59, v))) },
					{ label: t('mobile.sleepTimer.seconds'), value: seconds, step: stepSeconds, max: 59, set: (v: number) => (seconds = Math.max(0, Math.min(59, v))) }
				] as col (col.label)}
					<div class="flex flex-col items-center rounded-[14px] border border-outline-variant/55 bg-surface-container/85 py-1.5">
						<button
							type="button"
							onclick={() => col.step(1)}
							aria-label={`+1 ${col.label}`}
							class="grid size-7 place-items-center rounded-full text-on-surface-variant hover:bg-on-surface/8 hover:text-on-surface cursor-pointer"
						>
							<ChevronUp size={15} />
						</button>
						<input
							type="number"
							min="0"
							max={col.max}
							value={col.value}
							oninput={(e) => {
								const parsed = parseInt(e.currentTarget.value || '0', 10);
								if (Number.isFinite(parsed)) col.set(parsed);
							}}
							aria-label={col.label}
							class="w-12 bg-transparent text-center font-mono text-[20px] font-bold tabular-nums text-on-surface outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
						/>
						<span class="text-[10.5px] font-medium text-on-surface-variant">{col.label}</span>
						<button
							type="button"
							onclick={() => col.step(-1)}
							aria-label={`-1 ${col.label}`}
							class="mt-0.5 grid size-7 place-items-center rounded-full text-on-surface-variant hover:bg-on-surface/8 hover:text-on-surface cursor-pointer"
						>
							<ChevronDown size={15} />
						</button>
					</div>
				{/each}
			</div>

			<button
				type="button"
				disabled={totalCustomSeconds <= 0}
				onclick={() => startSeconds(totalCustomSeconds)}
				class="mt-1 inline-flex h-10 w-full items-center justify-center rounded-full bg-[var(--seaow-play-cta-bg)] px-4 text-[13px] font-bold text-[var(--seaow-play-cta-ink)] shadow-sm transition-transform duration-150 hover:scale-[1.01] active:scale-[0.98] disabled:pointer-events-none disabled:opacity-40 cursor-pointer"
			>
				{t('desktop.timer.startWith', { time: customLabel })}
			</button>
		</div>
	</div>
{/if}
