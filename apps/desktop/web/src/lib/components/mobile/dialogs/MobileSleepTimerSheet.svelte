<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { sleepTimer } from '#lib/mobile/sleepTimer.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const ITEM_HEIGHT = 44;
	const HOURS = Array.from({ length: 24 }, (_, i) => i);
	const SIXTY = Array.from({ length: 60 }, (_, i) => i);

	let hours = $state(0);
	let minutes = $state(30);
	let seconds = $state(0);

	let hourEl = $state<HTMLDivElement | null>(null);
	let minEl = $state<HTMLDivElement | null>(null);
	let secEl = $state<HTMLDivElement | null>(null);

	type Unit = 'h' | 'm' | 's';
	const programmaticTarget: Record<Unit, { value: number; timer: ReturnType<typeof setTimeout> | null } | null> = {
		h: null,
		m: null,
		s: null
	};

	const canStart = $derived(hours > 0 || minutes > 0 || seconds > 0);

	function wheelElement(unit: Unit): HTMLDivElement | null {
		return unit === 'h' ? hourEl : unit === 'm' ? minEl : secEl;
	}

	function maxFor(unit: Unit): number {
		return unit === 'h' ? 23 : 59;
	}

	function valueFor(unit: Unit): number {
		return unit === 'h' ? hours : unit === 'm' ? minutes : seconds;
	}

	function setUnit(unit: Unit, value: number) {
		const clamped = Math.max(0, Math.min(maxFor(unit), value));
		if (unit === 'h') hours = clamped;
		else if (unit === 'm') minutes = clamped;
		else seconds = clamped;
	}

	function clearProgrammatic(unit: Unit) {
		const active = programmaticTarget[unit];
		if (!active) return;
		if (active.timer !== null) clearTimeout(active.timer);
		programmaticTarget[unit] = null;
	}

	function scrollUnitTo(unit: Unit, value: number, behavior: ScrollBehavior = 'smooth') {
		const el = wheelElement(unit);
		if (!el) return;
		const clamped = Math.max(0, Math.min(maxFor(unit), value));
		const top = clamped * ITEM_HEIGHT;
		clearProgrammatic(unit);
		if (behavior === 'smooth' && Math.abs(el.scrollTop - top) > 1) {
			programmaticTarget[unit] = {
				value: clamped,
				timer: setTimeout(() => {
					programmaticTarget[unit] = null;
				}, 450)
			};
		}
		if (typeof el.scrollTo === 'function') {
			el.scrollTo({ top, behavior });
		} else {
			el.scrollTop = top;
		}
	}

	function selectUnit(unit: Unit, value: number) {
		setUnit(unit, value);
		scrollUnitTo(unit, value, 'smooth');
	}

	function onWheelScroll(unit: Unit, e: Event) {
		const el = e.currentTarget as HTMLDivElement;
		const idx = Math.max(0, Math.min(maxFor(unit), Math.round(el.scrollTop / ITEM_HEIGHT)));
		const target = programmaticTarget[unit];
		if (target) {
			if (idx === target.value) {
				clearProgrammatic(unit);
			}
			return;
		}
		if (idx !== valueFor(unit)) {
			setUnit(unit, idx);
		}
	}

	function onWheelScrollEnd(unit: Unit, e: Event) {
		const el = e.currentTarget as HTMLDivElement;
		clearProgrammatic(unit);
		const idx = Math.max(0, Math.min(maxFor(unit), Math.round(el.scrollTop / ITEM_HEIGHT)));
		if (idx !== valueFor(unit)) {
			setUnit(unit, idx);
		}
	}

	function onWheelKeydown(unit: Unit, e: KeyboardEvent) {
		const cur = valueFor(unit);
		const max = maxFor(unit);
		if (e.key === 'ArrowUp') {
			e.preventDefault();
			selectUnit(unit, Math.max(0, cur - 1));
		} else if (e.key === 'ArrowDown') {
			e.preventDefault();
			selectUnit(unit, Math.min(max, cur + 1));
		} else if (e.key === 'PageUp') {
			e.preventDefault();
			selectUnit(unit, Math.max(0, cur - 5));
		} else if (e.key === 'PageDown') {
			e.preventDefault();
			selectUnit(unit, Math.min(max, cur + 5));
		} else if (e.key === 'Home') {
			e.preventDefault();
			selectUnit(unit, 0);
		} else if (e.key === 'End') {
			e.preventDefault();
			selectUnit(unit, max);
		}
	}

	$effect(() => {
		if (!ui.mobileSleepTimerOpen) {
			clearProgrammatic('h');
			clearProgrammatic('m');
			clearProgrammatic('s');
			return;
		}
		const frame = requestAnimationFrame(() => {
			scrollUnitTo('h', hours, 'instant');
			scrollUnitTo('m', minutes, 'instant');
			scrollUnitTo('s', seconds, 'instant');
		});
		return () => {
			cancelAnimationFrame(frame);
			clearProgrammatic('h');
			clearProgrammatic('m');
			clearProgrammatic('s');
		};
	});

	function close() {
		ui.mobileSleepTimerOpen = false;
	}

	function handleStart() {
		if (!canStart) return;
		sleepTimer.start(hours, minutes, seconds);
		close();
	}

	function handleStop() {
		sleepTimer.cancel();
		close();
	}
</script>

{#if ui.mobileSleepTimerOpen}
	<!-- Validated Penpot Screen 21: Minuteur (touch-scrollable scroll-snap h · min · sec wheel picker) -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		class="fixed inset-0 z-[85] flex items-end justify-center bg-[var(--mob-scrim-modal)]"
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
			aria-label={t('mobile.sleepTimer.title')}
			data-mobile-sheet="sleep-timer"
			class="sheet-scroll max-h-[88dvh] w-full max-w-[460px] overflow-y-auto rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-5 pt-3 shadow-2xl"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 22px)"
		>
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--mob-ink-muted)]/35"></div>

			<header class="mb-5 flex items-center justify-between">
				<h2 class="text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
					{t('mobile.sleepTimer.title')}
				</h2>
				<button
					type="button"
					onclick={close}
					aria-label={t('common.close')}
					class="grid size-10 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
				>
					<PhosphorIcon name="x-bold" size={16} />
				</button>
			</header>

			{#if sleepTimer.active}
				<div class="mb-4 rounded-[22px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-4 py-5 text-center">
					<p class="text-[36px] font-bold tracking-[-0.03em] tabular-nums text-[var(--mob-accent-crimson)]">
						{sleepTimer.formattedRemaining}
					</p>
					<button
						type="button"
						onclick={handleStop}
						class="mt-3.5 inline-flex min-h-11 items-center justify-center rounded-full bg-[var(--mob-accent-soft)] px-6 text-[14px] font-semibold text-[var(--mob-accent-crimson)] active:scale-95"
					>
						{t('mobile.sleepTimer.stop')}
					</button>
				</div>
			{/if}

			<!-- 3-column touch-scrollable scroll-snap wheel picker (h · min · sec) -->
			<div
				class="rounded-[22px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-3 pt-3 pb-2.5"
				data-mobile-wheel-picker
			>
				<div class="relative grid grid-cols-3 gap-1">
					<!-- Horizontal center selection band spanning all 3 columns -->
					<div
						aria-hidden="true"
						data-wheel-selection-band
						class="pointer-events-none absolute inset-x-1 top-1/2 z-0 h-11 -translate-y-1/2 rounded-[14px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface-high)]/80"
					></div>

					<!-- Hours wheel -->
					<div
						bind:this={hourEl}
						role="listbox"
						tabindex="0"
						aria-label={t('mobile.sleepTimer.hours')}
						aria-activedescendant="sleep-wheel-h-{hours}"
						data-wheel-col="h"
						onpointerdown={() => clearProgrammatic('h')}
						ontouchstart={() => clearProgrammatic('h')}
						onwheel={() => clearProgrammatic('h')}
						onscroll={(e) => onWheelScroll('h', e)}
						onscrollend={(e) => onWheelScrollEnd('h', e)}
						onkeydown={(e) => onWheelKeydown('h', e)}
						class="wheel-col relative z-10 h-[132px] overflow-y-auto overscroll-y-contain rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<div class="py-[44px]">
							{#each HOURS as n (n)}
								<button
									id="sleep-wheel-h-{n}"
									type="button"
									role="option"
									tabindex="-1"
									aria-selected={hours === n}
									onclick={() => selectUnit('h', n)}
									class={[
										'wheel-item flex h-11 w-full items-center justify-center tabular-nums transition-all',
										hours === n
											? 'text-[24px] font-bold text-[var(--mob-ink-primary)]'
											: Math.abs(hours - n) === 1
												? 'text-[18px] font-medium text-[var(--mob-ink-muted)] opacity-60'
												: 'text-[16px] font-medium text-[var(--mob-ink-muted)] opacity-35'
									]}
								>
									{String(n).padStart(2, '0')}
								</button>
							{/each}
						</div>
					</div>

					<!-- Minutes wheel -->
					<div
						bind:this={minEl}
						role="listbox"
						tabindex="0"
						aria-label={t('mobile.sleepTimer.minutes')}
						aria-activedescendant="sleep-wheel-m-{minutes}"
						data-wheel-col="m"
						onpointerdown={() => clearProgrammatic('m')}
						ontouchstart={() => clearProgrammatic('m')}
						onwheel={() => clearProgrammatic('m')}
						onscroll={(e) => onWheelScroll('m', e)}
						onscrollend={(e) => onWheelScrollEnd('m', e)}
						onkeydown={(e) => onWheelKeydown('m', e)}
						class="wheel-col relative z-10 h-[132px] overflow-y-auto overscroll-y-contain rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<div class="py-[44px]">
							{#each SIXTY as n (n)}
								<button
									id="sleep-wheel-m-{n}"
									type="button"
									role="option"
									tabindex="-1"
									aria-selected={minutes === n}
									onclick={() => selectUnit('m', n)}
									class={[
										'wheel-item flex h-11 w-full items-center justify-center tabular-nums transition-all',
										minutes === n
											? 'text-[24px] font-bold text-[var(--mob-ink-primary)]'
											: Math.abs(minutes - n) === 1
												? 'text-[18px] font-medium text-[var(--mob-ink-muted)] opacity-60'
												: 'text-[16px] font-medium text-[var(--mob-ink-muted)] opacity-35'
									]}
								>
									{String(n).padStart(2, '0')}
								</button>
							{/each}
						</div>
					</div>

					<!-- Seconds wheel -->
					<div
						bind:this={secEl}
						role="listbox"
						tabindex="0"
						aria-label={t('mobile.sleepTimer.seconds')}
						aria-activedescendant="sleep-wheel-s-{seconds}"
						data-wheel-col="s"
						onpointerdown={() => clearProgrammatic('s')}
						ontouchstart={() => clearProgrammatic('s')}
						onwheel={() => clearProgrammatic('s')}
						onscroll={(e) => onWheelScroll('s', e)}
						onscrollend={(e) => onWheelScrollEnd('s', e)}
						onkeydown={(e) => onWheelKeydown('s', e)}
						class="wheel-col relative z-10 h-[132px] overflow-y-auto overscroll-y-contain rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
					>
						<div class="py-[44px]">
							{#each SIXTY as n (n)}
								<button
									id="sleep-wheel-s-{n}"
									type="button"
									role="option"
									tabindex="-1"
									aria-selected={seconds === n}
									onclick={() => selectUnit('s', n)}
									class={[
										'wheel-item flex h-11 w-full items-center justify-center tabular-nums transition-all',
										seconds === n
											? 'text-[24px] font-bold text-[var(--mob-ink-primary)]'
											: Math.abs(seconds - n) === 1
												? 'text-[18px] font-medium text-[var(--mob-ink-muted)] opacity-60'
												: 'text-[16px] font-medium text-[var(--mob-ink-muted)] opacity-35'
									]}
								>
									{String(n).padStart(2, '0')}
								</button>
							{/each}
						</div>
					</div>
				</div>

				<!-- Optically centered unit captions -->
				<div class="mt-2 grid grid-cols-3 gap-1 text-center text-[12px] font-semibold text-[var(--mob-ink-muted)]">
					<span>{t('mobile.sleepTimer.hours')}</span>
					<span>{t('mobile.sleepTimer.minutes')}</span>
					<span>{t('mobile.sleepTimer.seconds')}</span>
				</div>
			</div>

			<div class="mt-5 grid grid-cols-2 gap-3">
				<button
					type="button"
					onclick={close}
					class="flex min-h-12 items-center justify-center rounded-full bg-[var(--mob-bg-surface)] text-[15px] font-semibold text-[var(--mob-ink-primary)] active:scale-95"
				>
					{t('common.cancel')}
				</button>
				<button
					type="button"
					disabled={!canStart}
					onclick={handleStart}
					class="flex min-h-12 items-center justify-center rounded-full bg-[var(--mob-play-cta-bg)] text-[15px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-95 disabled:opacity-40"
				>
					{t('mobile.sleepTimer.start')}
				</button>
			</div>
		</div>
	</div>
{/if}

<style>
	.wheel-col {
		scroll-snap-type: y mandatory;
		-webkit-overflow-scrolling: touch;
		scrollbar-width: none;
		mask-image: linear-gradient(to bottom, transparent 0%, #000 26%, #000 74%, transparent 100%);
		-webkit-mask-image: linear-gradient(to bottom, transparent 0%, #000 26%, #000 74%, transparent 100%);
	}
	.wheel-item {
		scroll-snap-align: center;
	}
</style>
