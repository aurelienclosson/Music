<script lang="ts">
	/**
	 * Sinusoidal Pixel-style wave progress bar & interactive scrubber (`PixelWaveProgress.svelte`).
	 * Interpolates the playhead continuously at 60/120/144 Hz via `requestAnimationFrame` while playing
	 * so the wave clip, remaining track, and vertical pill thumb glide seamlessly without 250ms/1s steps,
	 * and provides continuous sub-pixel scrubbing (`0.001s` resolution) during drag.
	 */
	import { onDestroy, untrack } from 'svelte';
	import { fmt } from '#lib/shared/mock.ts';

	let {
		variant = 'scrubber',
		compact = false,
		slim = false,
		value = 0,
		max = 0,
		playing = false,
		disabled = false,
		label = '',
		showTimes = false,
		onchange,
		onpreview,
		class: klass = ''
	}: {
		variant?: 'mini' | 'scrubber';
		compact?: boolean;
		slim?: boolean;
		value: number;
		max: number;
		playing?: boolean;
		disabled?: boolean;
		label?: string;
		showTimes?: boolean;
		onchange?: (value: number) => void;
		onpreview?: (value: number | null) => void;
		class?: string;
	} = $props();

	const nowPerf = () =>
		typeof performance !== 'undefined' && typeof performance.now === 'function' ? performance.now() : Date.now();

	let trackEl = $state<HTMLDivElement>();
	let trackWidth = $state(400);
	let pointerId: number | null = null;
	let preview = $state<number | null>(null);
	let dragging = $state(false);
	let smoothValue = $state(0);

	let anchorValue = 0;
	let anchorPerf = 0;
	let lastAnchoredProp = -1;
	let lastAnchoredMax = -1;
	let wasPlaying = false;
	let rafId: number | null = null;

	const safeMax = $derived(Number.isFinite(max) && max > 0 ? max : 0);
	const safePropValue = $derived(Number.isFinite(value) && value > 0 ? value : 0);

	function stopRaf() {
		if (rafId !== null && typeof cancelAnimationFrame === 'function') {
			cancelAnimationFrame(rafId);
		}
		rafId = null;
	}

	// Re-anchor interpolation ONLY when upstream playhead/duration/playing props change.
	// Never track `smoothValue` reactively here, otherwise every rAF frame re-triggers this effect!
	$effect(() => {
		const incoming = safeMax > 0 ? Math.min(safeMax, safePropValue) : 0;
		const isPlaying = playing;
		const isDragging = dragging;
		const curSmooth = untrack(() => smoothValue);

		const propChanged =
			Math.abs(incoming - lastAnchoredProp) > 1e-4 || Math.abs(safeMax - lastAnchoredMax) > 1e-4;
		const playToggled = isPlaying !== wasPlaying;
		lastAnchoredProp = incoming;
		lastAnchoredMax = safeMax;
		wasPlaying = isPlaying;

		if (!propChanged && !playToggled && !isDragging) return;

		anchorValue = incoming;
		anchorPerf = nowPerf();

		if (!isPlaying || isDragging || incoming <= 0.1 || !Number.isFinite(curSmooth)) {
			smoothValue = incoming;
		} else {
			const drift = incoming - curSmooth;
			// Snap immediately on real seeks/track resets; otherwise let the 120 Hz PLL converge seamlessly.
			if (Math.abs(drift) > 0.85 || drift < -0.45) {
				smoothValue = incoming;
			}
		}
	});

	// Drive continuous 60/120/144 Hz display-rate playhead glide via a 1st-order phase-locked loop.
	$effect(() => {
		const shouldAnimate =
			playing && !dragging && preview === null && safeMax > 0 && typeof requestAnimationFrame === 'function';
		if (!shouldAnimate) {
			stopRaf();
			return;
		}
		let lastFramePerf = nowPerf();
		const tickFrame = () => {
			if (!playing || dragging || preview !== null || safeMax <= 0) {
				rafId = null;
				return;
			}
			const now = nowPerf();
			const dtFrame = Math.min(0.1, Math.max(0, (now - lastFramePerf) / 1000));
			lastFramePerf = now;

			const elapsedSinceAnchor = Math.min(2.6, Math.max(0, (now - anchorPerf) / 1000));
			const target = Math.min(safeMax, anchorValue + elapsedSinceAnchor);
			const curSmooth = untrack(() => smoothValue);
			const err = target - curSmooth;

			if (Math.abs(err) > 0.9) {
				smoothValue = target;
			} else if (dtFrame > 0) {
				const rate = Math.max(0.84, Math.min(1.18, 1 + err * 2.4));
				smoothValue = Math.min(safeMax, Math.max(curSmooth, curSmooth + dtFrame * rate));
			}
			rafId = requestAnimationFrame(tickFrame);
		};
		rafId = requestAnimationFrame(tickFrame);
		return () => stopRaf();
	});

	const current = $derived(preview ?? (playing && !dragging ? smoothValue : safePropValue));
	const clamped = $derived(safeMax > 0 ? Math.max(0, Math.min(safeMax, Number.isFinite(current) ? current : 0)) : 0);
	const pct = $derived(safeMax > 0 ? (clamped / safeMax) * 100 : 0);
	const unavailable = $derived(disabled || safeMax <= 0);

	// Sinusoidal Pixel wave path sized to the live container pixel width (1 SVG unit = 1 CSS px)
	// with a fixed 24px wavelength, clipped to the played percentage so the wave never stretches on wide Desktop bars.
	const WAVE_PERIOD = 24;
	const waveWidth = $derived(Math.max(120, Math.round(trackWidth || 400)));

	function buildWavePath(width: number, amp: number, centerY: number): string {
		const half = WAVE_PERIOD / 2;
		let d = `M 0 ${centerY}`;
		const totalCycles = Math.ceil((width + WAVE_PERIOD) / WAVE_PERIOD) + 1;
		for (let i = 0; i < totalCycles; i++) {
			const x0 = i * WAVE_PERIOD;
			const xMid = x0 + half;
			const x1 = x0 + WAVE_PERIOD;
			d += ` C ${x0 + half * 0.42} ${centerY - amp}, ${x0 + half * 0.58} ${centerY - amp}, ${xMid} ${centerY}`;
			d += ` C ${xMid + half * 0.42} ${centerY + amp}, ${xMid + half * 0.58} ${centerY + amp}, ${x1} ${centerY}`;
		}
		return d;
	}

	const waveHeight = $derived(variant === 'mini' ? 10 : slim ? 14 : compact ? 16 : 26);
	const centerY = $derived(waveHeight / 2);
	const amplitude = $derived(playing ? (variant === 'mini' ? 2.5 : slim ? 2.8 : compact ? 3.5 : 4.8) : 0);
	const strokeWidth = $derived(variant === 'mini' ? 2.1 : slim ? 2.2 : compact ? 2.6 : 3);
	const wavePath = $derived(buildWavePath(waveWidth, amplitude, centerY));
	const clipId = $props.id();

	function valueAt(clientX: number): number {
		if (!trackEl || safeMax <= 0) return clamped;
		const rect = trackEl.getBoundingClientRect();
		if (rect.width <= 0) return clamped;
		const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
		return Number((ratio * safeMax).toFixed(3));
	}

	function cancel() {
		if (pointerId !== null && trackEl?.hasPointerCapture?.(pointerId)) {
			try {
				trackEl.releasePointerCapture(pointerId);
			} catch {
				// ignore
			}
		}
		pointerId = null;
		dragging = false;
		preview = null;
		onpreview?.(null);
	}

	function onPointerDown(e: PointerEvent) {
		if (variant !== 'scrubber' || unavailable || e.button !== 0 || !e.isPrimary) return;
		e.stopPropagation();
		pointerId = e.pointerId;
		dragging = true;
		try {
			trackEl?.setPointerCapture(e.pointerId);
		} catch {
			// ignore
		}
		preview = valueAt(e.clientX);
		onpreview?.(preview);
	}

	function onPointerMove(e: PointerEvent) {
		if (!dragging || e.pointerId !== pointerId) return;
		e.stopPropagation();
		preview = valueAt(e.clientX);
		onpreview?.(preview);
	}

	function onPointerUp(e: PointerEvent) {
		if (!dragging || e.pointerId !== pointerId) return;
		e.stopPropagation();
		const finalVal = valueAt(e.clientX);
		lastAnchoredProp = finalVal;
		anchorValue = finalVal;
		anchorPerf = nowPerf();
		smoothValue = finalVal;
		cancel();
		onchange?.(finalVal);
	}

	function onKeyDown(e: KeyboardEvent) {
		if (variant !== 'scrubber' || unavailable) return;
		let next: number | null = null;
		const step = 5;
		if (e.key === 'ArrowRight' || e.key === 'ArrowUp') next = Math.min(safeMax, clamped + step);
		else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') next = Math.max(0, clamped - step);
		else if (e.key === 'Home') next = 0;
		else if (e.key === 'End') next = safeMax;
		if (next !== null) {
			e.preventDefault();
			lastAnchoredProp = next;
			anchorValue = next;
			anchorPerf = nowPerf();
			smoothValue = next;
			onchange?.(next);
		}
	}

	onDestroy(() => {
		stopRaf();
		cancel();
	});
</script>

{#if variant === 'mini'}
	<div
		bind:clientWidth={trackWidth}
		class={['pointer-events-none relative flex h-[10px] w-full items-center', klass]}
		aria-hidden="true"
	>
		<div
			class="absolute inset-x-0 top-1/2 h-[2.2px] origin-right -translate-y-1/2 rounded-full bg-[var(--mob-wave-track,color-mix(in_srgb,var(--fg,#f5f5f7)_18%,transparent))] will-change-transform"
			style:transform="translateY(-50%) scaleX({Math.max(0, 1 - (pct + 0.5) / 100).toFixed(5)})"
		></div>
		<svg
			class="block h-[10px] w-full overflow-visible text-[var(--mob-ink-primary,var(--fg,#f5f5f7))]"
			viewBox="0 0 {waveWidth} 10"
			preserveAspectRatio="none"
		>
			<defs>
				<clipPath id={clipId}>
					<rect x="0" y="0" width={(pct / 100) * waveWidth} height="10" />
				</clipPath>
			</defs>
			<g clip-path="url(#{clipId})">
				<path
					d={wavePath}
					fill="none"
					stroke="currentColor"
					stroke-width={strokeWidth}
					stroke-linecap="round"
					vector-effect="non-scaling-stroke"
					class={playing ? 'pixel-wave-flow' : ''}
				/>
			</g>
		</svg>
	</div>
{:else}
	<div class={['flex w-full flex-col', showTimes ? 'gap-1.5' : '', klass]}>
		<div
			bind:this={trackEl}
			bind:clientWidth={trackWidth}
			role="slider"
			tabindex={unavailable ? -1 : 0}
			aria-label={label}
			aria-valuemin={0}
			aria-valuemax={Math.round(safeMax)}
			aria-valuenow={Math.round(clamped)}
			aria-valuetext="{fmt(clamped)} / {fmt(safeMax)}"
			aria-disabled={unavailable || undefined}
			onpointerdown={onPointerDown}
			onpointermove={onPointerMove}
			onpointerup={onPointerUp}
			onpointercancel={cancel}
			onlostpointercapture={cancel}
			onkeydown={onKeyDown}
			class={[
				'relative flex w-full touch-none select-none items-center rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson,var(--accent,#f2b880))]',
				slim ? 'h-5' : 'h-11',
				unavailable ? 'opacity-45' : 'cursor-pointer'
			]}
		>
			<!-- Remaining straight track (GPU sub-pixel scaleX, zero layout thrash) -->
			<div
				class="pointer-events-none absolute inset-x-0 top-1/2 origin-right rounded-full bg-[var(--mob-wave-track,color-mix(in_srgb,var(--fg,#f5f5f7)_18%,transparent))] will-change-transform"
				style:height="{slim ? 2.2 : compact ? 2.6 : 3.2}px"
				style:transform="translateY(-50%) scaleX({Math.max(0, 1 - pct / 100 - 5 / waveWidth).toFixed(5)})"
			></div>

			<!-- Played Pixel wave -->
			<svg
				class="pointer-events-none block w-full overflow-visible text-[var(--mob-ink-primary,var(--fg,#f5f5f7))]"
				style:height="{waveHeight}px"
				viewBox="0 0 {waveWidth} {waveHeight}"
				preserveAspectRatio="none"
			>
				<defs>
					<clipPath id={clipId}>
						<rect x="0" y="0" width={Math.max(0, (pct / 100) * waveWidth - 4)} height={waveHeight} />
					</clipPath>
				</defs>
				<g clip-path="url(#{clipId})">
					<path
						d={wavePath}
						fill="none"
						stroke="currentColor"
						stroke-width={strokeWidth}
						stroke-linecap="round"
						vector-effect="non-scaling-stroke"
						class={playing && !dragging ? 'pixel-wave-flow' : ''}
					/>
				</g>
			</svg>

			<!-- Vertical Pixel pill thumb (outer wrapper translates at 120 Hz on GPU with zero CSS transition lag) -->
			<div
				class="pointer-events-none absolute inset-x-0 top-1/2 h-0 will-change-transform"
				style:transform="translate3d({pct.toFixed(4)}%, 0, 0)"
			>
				<span
					class={[
						'block -translate-x-1/2 -translate-y-1/2 rounded-full bg-[var(--mob-ink-primary,var(--fg,#f5f5f7))] transition-transform duration-150',
						slim ? 'h-[11px] w-[3px]' : compact ? 'h-[12px] w-[3px]' : 'h-[16px] w-[4px]',
						dragging && 'scale-y-125'
					]}
				></span>
			</div>
		</div>

		{#if showTimes}
			<div class="flex w-full items-center justify-between text-[12px] font-medium tabular-nums text-[var(--mob-ink-secondary,var(--muted,#a1a1ae))]">
				<span>{fmt(clamped)}</span>
				<span>{safeMax > 0 ? fmt(safeMax) : '0:00'}</span>
			</div>
		{/if}
	</div>
{/if}

<style>
	@keyframes pixel-wave-shift {
		from {
			transform: translateX(0);
		}
		to {
			transform: translateX(-24px);
		}
	}

	.pixel-wave-flow {
		animation: pixel-wave-shift 1.6s linear infinite;
		will-change: transform;
	}

	@media (prefers-reduced-motion: reduce) {
		.pixel-wave-flow {
			animation: none;
		}
	}
</style>
