<script lang="ts">
	/**
	 * Shared precision range slider (`Slider.svelte`) with continuous sub-pixel pointer tracking,
	 * fractional scrubbing across playback durations, and keyboard navigation.
	 */
	let {
		value,
		min = 0,
		max,
		label,
		disabled = false,
		valuetext,
		step = 1,
		preview = $bindable<number | null>(null),
		dragging = $bindable(false),
		oninput,
		onchange,
		fill = 'bg-primary',
		class: cls = ''
	}: {
		value: number;
		min?: number;
		max: number;
		label: string;
		disabled?: boolean;
		valuetext?: string;
		step?: number;
		preview?: number | null;
		dragging?: boolean;
		oninput?: (v: number) => void;
		onchange: (v: number) => void;
		/** Background class of the filled part. */
		fill?: string;
		class?: string;
	} = $props();

	let track = $state<HTMLElement>();
	let dragRatio = $state<number | null>(null);

	const shown = $derived(Math.min(max, Math.max(min, Number.isFinite(preview ?? value) ? (preview ?? value) : min)));
	const span = $derived(Math.max(0, max - min));
	const unavailable = $derived(disabled || span <= 0);
	const pct = $derived(
		dragRatio !== null
			? dragRatio * 100
			: span > 0
				? Math.min(100, Math.max(0, ((shown - min) / span) * 100))
				: 0
	);

	function ratioAt(clientX: number): number {
		if (!track) return 0;
		const r = track.getBoundingClientRect();
		if (r.width <= 0) return 0;
		return Math.min(1, Math.max(0, (clientX - r.left) / r.width));
	}

	function valueAt(clientX: number) {
		if (!track) return min;
		const ratio = ratioAt(clientX);
		const raw =
			(step === 1 && span > 100) || (step < 1 && span > 24)
				? min + ratio * span
				: min + Math.round((ratio * span) / step) * step;
		return Math.min(max, Math.max(min, Number(raw.toFixed(3))));
	}

	function down(e: PointerEvent) {
		if (unavailable || e.button !== 0) return;
		e.preventDefault();
		(e.currentTarget as HTMLElement).focus({ preventScroll: true });
		dragging = true;
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
		dragRatio = ratioAt(e.clientX);
		const next = valueAt(e.clientX);
		preview = next;
		oninput?.(next);
	}

	function move(e: PointerEvent) {
		if (!dragging || unavailable) return;
		dragRatio = ratioAt(e.clientX);
		const next = valueAt(e.clientX);
		preview = next;
		oninput?.(next);
	}

	function up() {
		if (!dragging) return;
		dragging = false;
		dragRatio = null;
		const final = preview;
		preview = null;
		if (!unavailable && final !== null) onchange(final);
	}

	function cancel() {
		dragging = false;
		dragRatio = null;
		preview = null;
	}

	function key(e: KeyboardEvent) {
		if (unavailable) return;
		const big = Math.max(step, Math.round(span / (10 * step)) * step);
		const small = step * (e.shiftKey ? 5 : 1);
		const delta = { ArrowRight: small, ArrowUp: small, ArrowLeft: -small, ArrowDown: -small, PageUp: big, PageDown: -big }[e.key];
		if (e.key === 'Home') onchange(min);
		else if (e.key === 'End') onchange(max);
		else if (delta !== undefined) onchange(Math.min(max, Math.max(min, value + delta)));
		else return;
		e.preventDefault();
		e.stopPropagation();
	}
</script>

<div
	bind:this={track}
	role="slider"
	tabindex={unavailable ? -1 : 0}
	aria-label={label}
	aria-disabled={unavailable}
	aria-valuemin={min}
	aria-valuemax={max}
	aria-valuenow={shown}
	aria-valuetext={valuetext}
	onpointerdown={down}
	onpointermove={move}
	onpointerup={up}
	onpointercancel={cancel}
	onlostpointercapture={cancel}
	onkeydown={key}
	class={['group relative flex h-5 items-center rounded-full outline-none touch-none select-none', unavailable ? 'cursor-default opacity-40' : 'cursor-pointer focus-visible:ring-2 focus-visible:ring-primary/60 focus-visible:ring-offset-2 focus-visible:ring-offset-surface', cls]}
>
	<div class="relative h-1.5 w-full overflow-hidden rounded-full bg-on-surface/14 transition-[height] duration-150 group-hover:h-2">
		<div class={['absolute inset-y-0 left-0 rounded-full', fill]} style="width: {pct}%"></div>
	</div>
	<div
		class={[
			'pointer-events-none absolute top-1/2 -translate-x-1/2 -translate-y-1/2 size-[var(--slider-thumb-size,0.875rem)] scale-0 max-md:scale-95 rounded-full bg-surface dark:bg-white border border-primary/25 dark:border-transparent shadow-[0_1px_5px_rgb(0_0_0/0.3)] dark:shadow-[0_1px_5px_rgb(0_0_0/0.55)] ring-2 ring-primary transition-[transform,box-shadow] duration-150 ease-out will-change-transform',
			dragging ? 'scale-110 max-md:scale-110 ring-4 ring-primary/30' : 'group-hover:scale-100 group-focus-visible:scale-100 group-focus-visible:ring-4 group-focus-visible:ring-primary/30'
		]}
		style="left: {pct}%"
	></div>
</div>
