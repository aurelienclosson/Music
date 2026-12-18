<script lang="ts">
	import { RotateCcw } from '#lib/icons/index.ts';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import SegmentedButton from '#lib/components/shared/ui/SegmentedButton.svelte';
	import Slider from '#lib/components/shared/ui/Slider.svelte';
	import Switch from '#lib/components/shared/ui/Switch.svelte';
	import { audio } from '#lib/shared/audio.svelte.ts';
	import { BANDS, CROSSFADE_MAX, CROSSFADE_MIN, db, hz, MAX_GAIN, PRESETS, QUALITIES, type Quality } from '#lib/shared/audio.ts';
	import { t, type Key } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';

	interface StudioPreset {
		id: string;
		labelKey: Key;
		bands: readonly number[];
	}

	const STUDIO_PRESETS: readonly StudioPreset[] = [
		...PRESETS.map((p) => ({ id: p.id, labelKey: `sound.preset.${p.id}` as Key, bands: p.bands })),
		{ id: 'acoustic', labelKey: 'desktop.eq.preset.acoustic', bands: [2, 2.5, 1.5, 0.5, 1, 1.5, 2.5, 3, 2, 1] },
		{ id: 'electronic', labelKey: 'desktop.eq.preset.electronic', bands: [5, 4, 2, 0, -1.5, 1, 2.5, 3.5, 4, 4.5] },
		{ id: 'night', labelKey: 'desktop.eq.preset.night', bands: [-2, -1, 0.5, 1.5, 2, 1.5, 0.5, -1, -2.5, -3] }
	];

	const qualityLabels: Record<Quality, Key> = { low: 'settings.qualityLow', normal: 'settings.qualityNormal', high: 'settings.qualityHigh' };
	const qualityOptions = $derived(QUALITIES.map((q) => ({ id: q, label: t(qualityLabels[q]) })));
	const activePreset = $derived(STUDIO_PRESETS.find((p) => p.bands.every((g, i) => g === (audio.bands[i] ?? 0)))?.id);

	// Live smooth Catmull-Rom cubic Bézier response curve (viewBox 1000 × 200)
	const curve = $derived.by(() => {
		const W = 1000;
		const H = 200;
		const padX = 50;
		const usableW = W - padX * 2;
		const pts = BANDS.map((_, i) => {
			const x = padX + (i / (BANDS.length - 1)) * usableW;
			const gain = Math.max(-MAX_GAIN, Math.min(MAX_GAIN, audio.bands[i] ?? 0));
			const y = H / 2 - (gain / MAX_GAIN) * 78;
			return { x, y };
		});
		let d = `M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
		for (let i = 0; i < pts.length - 1; i++) {
			const p0 = pts[Math.max(0, i - 1)];
			const p1 = pts[i];
			const p2 = pts[i + 1];
			const p3 = pts[Math.min(pts.length - 1, i + 2)];
			const cp1x = p1.x + (p2.x - p0.x) / 6;
			const cp1y = Math.max(10, Math.min(H - 10, p1.y + (p2.y - p0.y) / 6));
			const cp2x = p2.x - (p3.x - p1.x) / 6;
			const cp2y = Math.max(10, Math.min(H - 10, p2.y - (p3.y - p1.y) / 6));
			d += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
		}
		const area = `${d} L ${pts[pts.length - 1].x.toFixed(1)} ${H} L ${pts[0].x.toFixed(1)} ${H} Z`;
		return { pts, line: d, area };
	});
</script>

<Dialog open={ui.soundOpen} title={t('sound.title')} onclose={() => ui.closeSubDialog('sound')} wide>
	<div class="space-y-5 pt-3">
		{#if !isAndroid}
			<!-- Quick Audio Studio Controls Card -->
			<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/85 divide-y divide-outline-variant/45">
				<div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
					<div class="min-w-0">
						<p class="text-[13.5px] font-semibold text-on-surface">{t('settings.quality')}</p>
						<p class="text-[12px] text-on-surface-variant">{t('settings.qualityHint')}</p>
					</div>
					<SegmentedButton value={audio.quality} options={qualityOptions} label={t('settings.quality')} onchange={(q) => audio.setQuality(q)} />
				</div>
				<div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
					<div class="min-w-0 flex-1">
						<p class="text-[13.5px] font-semibold text-on-surface">{t('settings.normalize')}</p>
						<p class="text-[12px] text-on-surface-variant">{t('settings.normalizeHint')}</p>
					</div>
					<Switch checked={audio.normalize} label={t('settings.normalize')} onchange={(on) => audio.setNormalize(on)} />
				</div>
				<div class="space-y-2.5 px-4 py-3">
					<div class="flex items-center justify-between gap-3">
						<div class="min-w-0 flex-1">
							<p class="text-[13.5px] font-semibold text-on-surface">{t('settings.crossfade')}</p>
							<p class="text-[12px] text-on-surface-variant">{t('settings.crossfadeHint')}</p>
						</div>
						<div class="flex items-center gap-2.5">
							{#if audio.crossfade}
								<span class="rounded-full bg-primary/14 px-2.5 py-0.5 text-[11.5px] font-bold text-primary tabular-nums">
									{t('settings.seconds', { n: audio.crossfadeSeconds })}
								</span>
							{/if}
							<Switch checked={audio.crossfade} label={t('settings.crossfade')} onchange={(on) => audio.setCrossfade(on)} />
						</div>
					</div>
					{#if audio.crossfade}
						<div class="flex items-center gap-3 text-[11px] font-medium tabular-nums text-on-surface-variant">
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
					{/if}
				</div>
			</div>
		{/if}

		<!-- 10-Band Equalizer Studio -->
		<div class="space-y-3">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<div>
					<p class="text-[10.5px] font-bold tracking-[0.08em] uppercase text-on-surface-variant">
						{t('desktop.eq.subtitle')}
					</p>
					<p class="mt-0.5 text-[12.5px] text-on-surface-variant">{t('sound.hint')}</p>
				</div>
				<button
					type="button"
					disabled={audio.isFlat}
					onclick={() => audio.setBands(PRESETS[0].bands)}
					class="inline-flex h-8 items-center gap-1.5 rounded-full border border-outline-variant/65 bg-surface-container-low px-3 text-[12px] font-semibold text-on-surface transition-colors hover:bg-surface-container-high disabled:pointer-events-none disabled:opacity-40 cursor-pointer"
				>
					<RotateCcw size={13} />
					<span>{t('sound.reset')}</span>
				</button>
			</div>

			<!-- Preset Pills -->
			<div class="flex flex-wrap items-center gap-1.5" role="group" aria-label={t('sound.presets')}>
				{#each STUDIO_PRESETS as p (p.id)}
					{@const selected = activePreset === p.id}
					<button
						type="button"
						aria-pressed={selected}
						onclick={() => audio.setBands([...p.bands])}
						class={[
							'inline-flex h-8 items-center justify-center rounded-full px-3.5 text-[12px] transition-colors cursor-pointer',
							selected
								? 'bg-[var(--seaow-play-cta-bg)] font-bold text-[var(--seaow-play-cta-ink)] shadow-xs'
								: 'border border-outline-variant/60 bg-surface-container-low/90 font-medium text-on-surface-variant hover:border-outline-variant hover:text-on-surface'
						]}
					>
						{t(p.labelKey)}
					</button>
				{/each}
			</div>

			<!-- Live SVG Curve + 10 Vertical Sliders -->
			<div class="relative overflow-x-auto rounded-[20px] border border-outline-variant/65 bg-surface-container-low/95 p-4">
				<!-- SVG Frequency Response Curve Backdrop -->
				<div class="pointer-events-none relative mb-3 h-[112px] min-w-[460px] overflow-hidden rounded-[14px] border border-outline-variant/40 bg-surface-container-lowest/85">
					<svg viewBox="0 0 1000 200" preserveAspectRatio="none" class="size-full">
						<defs>
							<linearGradient id="seaowEqFill" x1="0" y1="0" x2="0" y2="1">
								<stop offset="0%" stop-color="var(--accent)" stop-opacity="0.30" />
								<stop offset="100%" stop-color="var(--accent)" stop-opacity="0.02" />
							</linearGradient>
						</defs>
						<!-- Reference gridlines (+12 / 0 / -12 dB) -->
						<line x1="0" y1="22" x2="1000" y2="22" stroke="currentColor" stroke-opacity="0.08" stroke-dasharray="4 6" />
						<line x1="0" y1="100" x2="1000" y2="100" stroke="currentColor" stroke-opacity="0.18" stroke-dasharray="4 4" />
						<line x1="0" y1="178" x2="1000" y2="178" stroke="currentColor" stroke-opacity="0.08" stroke-dasharray="4 6" />
						<path d={curve.area} fill="url(#seaowEqFill)" />
						<path d={curve.line} fill="none" stroke="var(--accent)" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" />
						{#each curve.pts as pt, i (i)}
							<circle cx={pt.x} cy={pt.y} r="5.5" fill="var(--accent)" />
							<circle cx={pt.x} cy={pt.y} r="2.2" fill="#ffffff" />
						{/each}
					</svg>
					<span class="absolute top-1.5 left-2.5 font-mono text-[10px] font-semibold text-on-surface-variant/70">+{MAX_GAIN} dB</span>
					<span class="absolute top-1/2 left-2.5 -translate-y-1/2 font-mono text-[10px] font-semibold text-on-surface-variant/70">0</span>
					<span class="absolute bottom-1.5 left-2.5 font-mono text-[10px] font-semibold text-on-surface-variant/70">&minus;{MAX_GAIN} dB</span>
				</div>

				<!-- 10 Band Vertical Sliders -->
				<div class="flex min-w-[460px] items-stretch justify-between gap-1">
					{#each BANDS as f, i (f)}
						{@const val = audio.bands[i] ?? 0}
						<div class="flex min-w-0 flex-1 flex-col items-center gap-2">
							<span class={['font-mono text-[11px] font-semibold tabular-nums', val !== 0 ? 'text-primary' : 'text-on-surface-variant']}>
								{db(val)}
							</span>
							<input
								type="range"
								min={-MAX_GAIN}
								max={MAX_GAIN}
								step="0.5"
								value={val}
								oninput={(e) => audio.setBand(i, Number(e.currentTarget.value))}
								ondblclick={() => audio.setBand(i, 0)}
								aria-label={t('sound.band', { hz: hz(f), db: db(val) })}
								aria-orientation="vertical"
								class="h-36 w-6 cursor-pointer accent-(--accent) [direction:rtl] [writing-mode:vertical-lr]"
							/>
							<span class="font-mono text-[11px] font-medium tabular-nums text-on-surface-variant">{hz(f)}</span>
						</div>
					{/each}
				</div>
			</div>

			<p class="text-[12px] text-on-surface-variant">{t(isAndroid ? 'sound.mobileTip' : 'sound.tip')}</p>
		</div>
	</div>
</Dialog>
