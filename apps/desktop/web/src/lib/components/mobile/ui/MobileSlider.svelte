<script lang="ts">
	/**
	 * Touch-first range slider (`MobileSlider.svelte`) with active-finger pointer capture,
	 * continuous sub-pixel scrubbing across playback durations, and distinct `keyboardStep` arrow navigation.
	 */
	import { onDestroy } from 'svelte';
	let {
		value, min = 0, max, label, step = 1, keyboardStep, disabled = false,
		preview = $bindable<number | null>(null), dragging = $bindable(false),
		oninput, onchange, formatValue, fill = 'bg-primary', class: cls = ''
	}: {
		value: number; min?: number; max: number; label: string; step?: number; keyboardStep?: number; disabled?: boolean;
		preview?: number | null; dragging?: boolean; oninput?: (value: number) => void;
		onchange: (value: number) => void; formatValue?: (value: number) => string;
		fill?: string; class?: string;
	} = $props();

	let track = $state<HTMLDivElement>();
	let pointerId: number | null = null;
	const lower = $derived(Number.isFinite(min) ? min : 0);
	const upper = $derived(Number.isFinite(max) ? Math.max(lower, max) : lower);
	const increment = $derived(Number.isFinite(step) && step > 0 ? step : 1);
	const keyboardIncrement = $derived(keyboardStep !== undefined && Number.isFinite(keyboardStep) && keyboardStep > 0 ? keyboardStep : increment);
	const unavailable = $derived(disabled || upper <= lower);
	const shown = $derived(clamp(preview ?? value));
	const percent = $derived(upper > lower ? (shown - lower) / (upper - lower) * 100 : 0);

	function clamp(next: number) {
		return Math.min(upper, Math.max(lower, Number.isFinite(next) ? next : lower));
	}

	function valueAt(clientX: number) {
		if (!track) return clamp(value);
		const rect = track.getBoundingClientRect();
		if (rect.width <= 0) return clamp(value);
		const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
		const span = upper - lower;
		if ((increment === 1 && span > 20) || (increment < 1 && span > 24)) {
			return clamp(Number((lower + ratio * span).toFixed(3)));
		}
		return clamp(Number((lower + Math.round((ratio * span) / increment) * increment).toFixed(4)));
	}

	function cancel() {
		const captured = pointerId;
		pointerId = null;
		dragging = false;
		preview = null;
		if (captured !== null && track?.hasPointerCapture(captured)) track.releasePointerCapture(captured);
	}

	function down(event: PointerEvent) {
		if (!track || unavailable || event.button !== 0 || event.isPrimary === false || pointerId !== null) return;
		pointerId = event.pointerId;
		track.setPointerCapture(pointerId);
		dragging = true;
		preview = valueAt(event.clientX);
		oninput?.(preview);
	}

	function move(event: PointerEvent) {
		if (event.pointerId !== pointerId) return;
		preview = valueAt(event.clientX);
		oninput?.(preview);
	}

	function up(event: PointerEvent) {
		if (event.pointerId !== pointerId) return;
		const final = valueAt(event.clientX);
		cancel();
		if (!unavailable) onchange(final);
	}

	function interrupted(event: PointerEvent) {
		if (event.pointerId === pointerId) cancel();
	}

	function key(event: KeyboardEvent) {
		if (unavailable) return;
		const delta = { ArrowRight: keyboardIncrement, ArrowUp: keyboardIncrement, ArrowLeft: -keyboardIncrement, ArrowDown: -keyboardIncrement, PageUp: (upper - lower) / 10, PageDown: -(upper - lower) / 10 }[event.key];
		if (event.key === 'Home') onchange(lower);
		else if (event.key === 'End') onchange(upper);
		else if (delta !== undefined) onchange(clamp(value + delta));
		else return;
		event.preventDefault();
	}

	$effect(() => { if (unavailable) cancel(); });
	onDestroy(cancel);
</script>

<div
	bind:this={track}
	role="slider"
	tabindex={unavailable ? -1 : 0}
	aria-label={label}
	aria-disabled={unavailable}
	aria-valuemin={lower}
	aria-valuemax={upper}
	aria-valuenow={shown}
	aria-valuetext={formatValue?.(shown)}
	onpointerdown={down}
	onpointermove={move}
	onpointerup={up}
	onpointercancel={interrupted}
	onlostpointercapture={interrupted}
	onkeydown={key}
	class={['group relative flex h-11 min-w-0 items-center touch-none select-none outline-none', unavailable ? 'opacity-40' : 'cursor-pointer', cls]}
>
	<div class="relative h-1.5 w-full overflow-hidden rounded-full bg-on-surface/14 group-focus-visible:ring-2 group-focus-visible:ring-primary/60">
		<div class={['absolute inset-y-0 left-0 rounded-full', fill]} style:width="{percent}%"></div>
	</div>
	{#if !unavailable}
		<span class={['pointer-events-none absolute top-1/2 size-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-surface dark:bg-white border border-primary/25 dark:border-transparent shadow-md ring-2 ring-primary transition-transform motion-reduce:transition-none', dragging && 'scale-125 ring-4 ring-primary/30']} style:left="{percent}%"></span>
	{/if}
</div>
