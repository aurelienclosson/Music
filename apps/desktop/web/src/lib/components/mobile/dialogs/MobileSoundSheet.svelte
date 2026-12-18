<script lang="ts">
	import { fade, fly, slide } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import MobileSlider from '#lib/components/mobile/ui/MobileSlider.svelte';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { audio } from '#lib/shared/audio.svelte.ts';
	import {
		BANDS,
		CROSSFADE_MAX,
		CROSSFADE_MIN,
		MAX_GAIN,
		PRESETS,
		QUALITIES,
		type Quality
	} from '#lib/shared/audio.ts';
	import { t, type Key } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const presetKeys: Record<'flat' | 'bass' | 'treble' | 'vocal', Key> = {
		flat: 'sound.preset.flat',
		bass: 'sound.preset.bass',
		treble: 'sound.preset.treble',
		vocal: 'sound.preset.vocal'
	};

	const qualityKeys: Record<Quality, Key> = {
		low: 'settings.qualityLow',
		normal: 'settings.qualityNormal',
		high: 'settings.qualityHigh'
	};

	const firstRow = [0, 1, 2, 3, 4];
	const secondRow = [5, 6, 7, 8, 9];

	let qualityExpanded = $state(false);
	let crossfadePreview = $state<number | null>(null);
	let activeDragIndex = $state<number | null>(null);
	let activePointerId: number | null = null;
	let activeTrackEl: HTMLElement | null = null;

	const qualityLabel = $derived(t(qualityKeys[audio.quality]));

	$effect(() => {
		if (!ui.soundOpen) {
			qualityExpanded = false;
			return;
		}
		menu.close();
		return registerMobileOverlay(() => ui.closeSubDialog('sound'));
	});

	function close() {
		ui.closeSubDialog('sound');
	}

	function handleWindowKey(e: KeyboardEvent) {
		if (!ui.soundOpen || e.defaultPrevented || e.key !== 'Escape') return;
		e.preventDefault();
		close();
	}

	function shortHz(freq: number): string {
		return freq >= 1000 ? `${freq / 1000}K` : `${freq}`;
	}

	function shortDb(gain: number): string {
		const rounded = Math.round(gain * 2) / 2;
		if (rounded === 0) return '0';
		return `${rounded > 0 ? '+' : ''}${Number.isInteger(rounded) ? rounded : rounded.toFixed(1)}`;
	}

	function isPresetActive(bands: number[]): boolean {
		return bands.every((g, i) => Math.abs((audio.bands[i] ?? 0) - g) < 0.01);
	}

	function gainFromPointer(el: HTMLElement, clientY: number): number {
		const rect = el.getBoundingClientRect();
		if (rect.height <= 0) return 0;
		const ratio = Math.max(0, Math.min(1, (clientY - rect.top) / rect.height));
		const raw = MAX_GAIN - ratio * (MAX_GAIN * 2);
		return Math.round(raw * 2) / 2;
	}

	function onBandDown(index: number, e: PointerEvent) {
		if (e.button !== 0 || !e.isPrimary) return;
		const el = e.currentTarget as HTMLElement;
		activeDragIndex = index;
		activePointerId = e.pointerId;
		activeTrackEl = el;
		try {
			el.setPointerCapture(e.pointerId);
		} catch {
			// Ignore capture errors on synthetic events
		}
		audio.setBand(index, gainFromPointer(el, e.clientY));
	}

	function onBandMove(index: number, e: PointerEvent) {
		if (activeDragIndex !== index || activePointerId !== e.pointerId || !activeTrackEl) return;
		audio.setBand(index, gainFromPointer(activeTrackEl, e.clientY));
	}

	function endBandDrag(e: PointerEvent) {
		if (activePointerId !== e.pointerId) return;
		if (activeTrackEl?.hasPointerCapture?.(e.pointerId)) {
			try {
				activeTrackEl.releasePointerCapture(e.pointerId);
			} catch {
				// Ignore
			}
		}
		activeDragIndex = null;
		activePointerId = null;
		activeTrackEl = null;
	}

	function onBandKey(index: number, e: KeyboardEvent) {
		const cur = audio.bands[index] ?? 0;
		if (e.key === 'ArrowUp' || e.key === 'ArrowRight') {
			e.preventDefault();
			audio.setBand(index, Math.min(MAX_GAIN, cur + 1));
		} else if (e.key === 'ArrowDown' || e.key === 'ArrowLeft') {
			e.preventDefault();
			audio.setBand(index, Math.max(-MAX_GAIN, cur - 1));
		} else if (e.key === 'Home') {
			e.preventDefault();
			audio.setBand(index, -MAX_GAIN);
		} else if (e.key === 'End') {
			e.preventDefault();
			audio.setBand(index, MAX_GAIN);
		} else if (e.key === '0') {
			e.preventDefault();
			audio.setBand(index, 0);
		}
	}

	function thumbTopPct(gain: number): number {
		return ((MAX_GAIN - gain) / (MAX_GAIN * 2)) * 100;
	}
</script>

<svelte:window onkeydown={handleWindowKey} />

{#snippet bandColumn(index: number)}
	{@const gain = audio.bands[index] ?? 0}
	{@const topPct = thumbTopPct(gain)}
	{@const fillTop = Math.min(50, topPct)}
	{@const fillHeight = Math.abs(topPct - 50)}
	<div class="flex min-w-0 flex-col items-center gap-1">
		<button
			type="button"
			onclick={() => audio.setBand(index, 0)}
			aria-label={t('sound.band', { hz: shortHz(BANDS[index]), db: `${shortDb(gain)} dB` })}
			class={[
				'flex h-7 min-w-10 items-center justify-center rounded-lg px-1 text-center text-[11px] font-semibold leading-none tabular-nums transition-colors active:bg-[var(--mob-bg-surface)]',
				gain !== 0 ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-secondary)]'
			]}
		>
			{shortDb(gain)}
		</button>

		<div
			role="slider"
			tabindex="0"
			aria-orientation="vertical"
			aria-label="{shortHz(BANDS[index])} Hz"
			aria-valuemin={-MAX_GAIN}
			aria-valuemax={MAX_GAIN}
			aria-valuenow={gain}
			aria-valuetext="{shortDb(gain)} dB"
			onpointerdown={(e) => onBandDown(index, e)}
			onpointermove={(e) => onBandMove(index, e)}
			onpointerup={endBandDrag}
			onpointercancel={endBandDrag}
			onlostpointercapture={endBandDrag}
			onkeydown={(e) => onBandKey(index, e)}
			class="relative flex h-[92px] w-11 touch-none select-none items-center justify-center rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
		>
			<!-- Vertical track rail -->
			<div class="relative h-full w-1.5 rounded-full bg-[var(--mob-bg-surface-high)]">
				<!-- Center 0 dB reference tick -->
				<div class="absolute left-1/2 top-1/2 h-[2px] w-3 -translate-x-1/2 -translate-y-1/2 rounded-full bg-[var(--mob-border-hairline)]"></div>
				<!-- Active crimson bar fill from center -->
				<div
					class="absolute inset-x-0 rounded-full bg-[var(--mob-accent-crimson)]"
					style:top="{fillTop}%"
					style:height="{fillHeight}%"
				></div>
				<!-- Crisp crimson-ringed thumb -->
				<div
					class={[
						'absolute left-1/2 size-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-[var(--mob-bg-modal)] ring-2 ring-[var(--mob-accent-crimson)] shadow-sm transition-transform',
						activeDragIndex === index && 'scale-125'
					]}
					style:top="{topPct}%"
				></div>
			</div>
		</div>

		<span class="text-center text-[11px] font-semibold leading-none tabular-nums text-[var(--mob-ink-muted)]">
			{shortHz(BANDS[index])}
		</span>
	</div>
{/snippet}

{#if ui.soundOpen}
	<!-- Validated Penpot Screen D09/N09: Son & Égaliseur Bottom Sheet (z-[84] above MobileSettingsView z-[80]) -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		class="fixed inset-0 z-[84] flex items-end justify-center bg-[var(--mob-scrim-modal)]"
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
			aria-label={t('mobile.soundEqTitle')}
			data-mobile-sheet="sound"
			data-mobile-sound-eq
			class="sheet-scroll max-h-[88dvh] w-full max-w-[480px] overflow-y-auto rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-5 pt-3 text-[var(--mob-ink-primary)] shadow-2xl"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 22px)"
		>
			<!-- Drag handle -->
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--mob-ink-muted)]/35"></div>

			<!-- Header: Son & Égaliseur + × -->
			<header class="mb-4 flex items-center justify-between gap-2">
				<h2 class="truncate py-0.5 text-[20px] font-bold leading-snug tracking-[-0.02em] text-[var(--mob-ink-primary)]">
					{t('mobile.soundEqTitle')}
				</h2>
				<button
					type="button"
					onclick={close}
					aria-label={t('common.close')}
					class="grid size-10 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
				>
					<PhosphorIcon name="x-bold" size={16} />
				</button>
			</header>

			<!-- 4 Equal-Width Optically Centered Preset Pills: Plat · Basses · Aigus · Voix -->
			<div class="mb-4 grid grid-cols-4 gap-2" role="group" aria-label={t('sound.presets')} data-mobile-eq-presets>
				{#each PRESETS as preset (preset.id)}
					{@const active = isPresetActive(preset.bands)}
					<button
						type="button"
						onclick={() => audio.setBands(preset.bands)}
						aria-pressed={active}
						class={[
							'flex h-10 min-w-0 items-center justify-center rounded-full px-1.5 text-center text-[13px] font-semibold leading-normal transition-colors active:scale-95 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
							active
								? 'bg-[var(--mob-play-cta-bg)] text-[var(--mob-play-cta-ink)]'
								: 'bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)]'
						]}
					>
						<span class="truncate py-0.5">{t(presetKeys[preset.id])}</span>
					</button>
				{/each}
			</div>

			<!-- 10-Band EQ: 2 rows × 5 crisp vertical crimson EQ bars (31–500 and 1K–16K) -->
			<section class="mb-4 rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)] px-2 py-3.5 space-y-3.5" data-mobile-eq-bands>
				<div class="grid grid-cols-5 gap-1">
					{#each firstRow as idx (idx)}
						{@render bandColumn(idx)}
					{/each}
				</div>
				<div class="grid grid-cols-5 gap-1 border-t border-[var(--mob-border-hairline)] pt-3">
					{#each secondRow as idx (idx)}
						{@render bandColumn(idx)}
					{/each}
				</div>
			</section>

			<!-- Summary Rows: Qualité audio, Équilibrer le volume, Fondu enchaîné -->
			<section class="overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-subtle)] divide-y divide-[var(--mob-border-hairline)]" data-mobile-sound-summary>
				<!-- Qualité audio -->
				<div>
					<button
						type="button"
						onclick={() => (qualityExpanded = !qualityExpanded)}
						aria-expanded={qualityExpanded}
						class="flex min-h-[50px] w-full items-center justify-between gap-3 px-4 py-2.5 text-left active:bg-[var(--mob-bg-surface)]"
					>
						<span class="text-[14px] font-semibold text-[var(--mob-ink-primary)]">{t('mobile.audioQuality')}</span>
						<span class="flex items-center gap-1.5 text-[13px] font-medium text-[var(--mob-ink-secondary)]">
							<span>{qualityLabel}</span>
							<PhosphorIcon name={qualityExpanded ? 'caret-down-bold' : 'caret-right-bold'} size={13} class="text-[var(--mob-ink-muted)]" />
						</span>
					</button>
					{#if qualityExpanded}
						<div transition:slide={{ duration: 180, easing: cubicOut }} class="grid grid-cols-3 gap-2 border-t border-[var(--mob-border-hairline)] px-3.5 py-2.5">
							{#each QUALITIES as q (q)}
								<button
									type="button"
									onclick={() => audio.setQuality(q)}
									aria-pressed={audio.quality === q}
									class={[
										'flex h-10 items-center justify-center rounded-full text-center text-[13px] font-semibold leading-none transition-colors active:scale-95',
										audio.quality === q
											? 'bg-[var(--mob-play-cta-bg)] text-[var(--mob-play-cta-ink)]'
											: 'bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)]'
									]}
								>
									{t(qualityKeys[q])}
								</button>
							{/each}
						</div>
					{/if}
				</div>

				<!-- Équilibrer le volume -->
				<div class="flex min-h-[50px] items-center justify-between gap-3 px-4 py-2.5">
					<span class="min-w-0 truncate text-[14px] font-semibold text-[var(--mob-ink-primary)]">
						{t('mobile.balanceVolume')}
					</span>
					<div class="flex shrink-0 items-center gap-2.5">
						<span class="text-[13px] font-medium text-[var(--mob-ink-secondary)]">
							{audio.normalize ? t('common.on') : t('common.off')}
						</span>
						<button
							type="button"
							role="switch"
							aria-checked={audio.normalize}
							aria-label={t('mobile.balanceVolume')}
							onclick={() => audio.setNormalize(!audio.normalize)}
							class="relative inline-flex h-10 w-12 shrink-0 items-center justify-center outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)] rounded-full"
						>
							<span
								class={[
									'inline-flex h-6 w-11 items-center rounded-full p-0.5 transition-colors',
									audio.normalize ? 'bg-[var(--mob-accent-crimson)]' : 'bg-[var(--mob-bg-surface-high)]'
								]}
							>
								<span class={['block size-5 rounded-full bg-white shadow-sm transition-transform', audio.normalize ? 'translate-x-5' : 'translate-x-0']}></span>
							</span>
						</button>
					</div>
				</div>

				<!-- Fondu enchaîné -->
				<div class="px-4 py-2.5 space-y-2.5">
					<div class="flex min-h-[40px] items-center justify-between gap-3">
						<span class="min-w-0 truncate text-[14px] font-semibold text-[var(--mob-ink-primary)]">
							{t('mobile.crossfadeShort')}
						</span>
						<div class="flex shrink-0 items-center gap-2.5">
							<span class="text-[13px] font-medium tabular-nums text-[var(--mob-ink-secondary)]">
								{audio.crossfade ? t('settings.seconds', { n: crossfadePreview ?? audio.crossfadeSeconds }) : t('mobile.crossfadeOff')}
							</span>
							<button
								type="button"
								role="switch"
								aria-checked={audio.crossfade}
								aria-label={t('mobile.crossfadeShort')}
								onclick={() => audio.setCrossfade(!audio.crossfade)}
								class="relative inline-flex h-10 w-12 shrink-0 items-center justify-center outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)] rounded-full"
							>
								<span
									class={[
										'inline-flex h-6 w-11 items-center rounded-full p-0.5 transition-colors',
										audio.crossfade ? 'bg-[var(--mob-accent-crimson)]' : 'bg-[var(--mob-bg-surface-high)]'
									]}
								>
									<span class={['block size-5 rounded-full bg-white shadow-sm transition-transform', audio.crossfade ? 'translate-x-5' : 'translate-x-0']}></span>
								</span>
							</button>
						</div>
					</div>
					{#if audio.crossfade}
						<MobileSlider
							label={t('settings.crossfadeSeconds')}
							value={audio.crossfadeSeconds}
							bind:preview={crossfadePreview}
							min={CROSSFADE_MIN}
							max={CROSSFADE_MAX}
							formatValue={(n) => t('settings.seconds', { n })}
							onchange={(v) => audio.setCrossfadeSeconds(v)}
						/>
					{/if}
				</div>
			</section>
		</div>
	</div>
{/if}
