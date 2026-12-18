<script lang="ts">
	import { ChevronLeft, ChevronRight } from '#lib/icons/index.ts';
	import { onDestroy, type Snippet } from 'svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';

	// A row that slides sideways: with the buttons at its edges, with the pointer (drag), or with a
	// touchpad / shift + wheel. The edge that has more behind it fades out; the other one does not.
	let { class: cls = '', style = '', children }: { class?: string; style?: string; children: Snippet } = $props();

	const THRESHOLD = 6;

	let scroller = $state<HTMLElement>();
	let atStart = $state(true);
	let atEnd = $state(true);
	let dragging = $state(false);
	let focusedArrow = $state<-1 | 1 | null>(null);
	let press: { x: number; left: number } | null = null;
	/** The click that ends a drag must not open what the pointer ended on. */
	let swallow = false;
	let releaseTimer: ReturnType<typeof setTimeout> | undefined;
	const hasOverflow = $derived(!atStart || !atEnd);

	function measure() {
		const el = scroller;
		if (!el) return;
		atStart = el.scrollLeft <= 2;
		atEnd = el.scrollLeft + el.clientWidth >= el.scrollWidth - 2;
	}

	$effect(() => {
		const el = scroller;
		if (!el) return;
		measure();
		const resize = new ResizeObserver(measure);
		resize.observe(el);
		const mutate = new MutationObserver(measure);
		mutate.observe(el, { childList: true, subtree: true });
		return () => {
			resize.disconnect();
			mutate.disconnect();
		};
	});

	function slide(direction: -1 | 1) {
		if (!scroller || (direction < 0 ? atStart : atEnd)) return;
		const delta = direction * scroller.clientWidth * 0.85;
		const target = scroller.scrollLeft + delta;
		scroller.scrollTo({
			left: direction < 0 && target <= 32 ? 0 : target,
			behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth'
		});
	}

	function down(e: PointerEvent) {
		if (e.pointerType !== 'mouse' || e.button !== 0 || !scroller) return;
		clearTimeout(releaseTimer);
		swallow = false;
		press = { x: e.clientX, left: scroller.scrollLeft };
	}

	function move(e: PointerEvent) {
		if (!press || !scroller) return;
		if (e.buttons === 0) {
			end();
			return;
		}
		const dx = e.clientX - press.x;
		if (!dragging && Math.abs(dx) > THRESHOLD) {
			dragging = true;
			swallow = true;
		}
		if (dragging) scroller.scrollLeft = press.left - dx;
	}

	function end() {
		press = null;
		if (!dragging) return;
		dragging = false;
		releaseTimer = setTimeout(() => (swallow = false), 0);
	}
	onDestroy(() => clearTimeout(releaseTimer));

	const fade = $derived(
		`-webkit-mask-image: linear-gradient(to right, ${atStart ? '#000 0' : 'transparent 0, #000 40px'}, ${atEnd ? '#000 100%' : '#000 calc(100% - 56px), transparent'}); mask-image: linear-gradient(to right, ${atStart ? '#000 0' : 'transparent 0, #000 40px'}, ${atEnd ? '#000 100%' : '#000 calc(100% - 56px), transparent'})`
	);

	// The edge buttons are tonal icon buttons that only show while the row is hovered or has focus.
	const arrow = 'absolute top-1/2 z-10 -translate-y-1/2 opacity-0 transition-opacity group-hover/car:opacity-100 group-focus-within/car:opacity-100 focus-within:opacity-100';
	const arrowButton = 'state grid size-10 place-items-center rounded-full border border-on-surface/10 bg-surface-container-high text-on-surface-variant shadow-elevation-2 backdrop-blur-xl transition-[background-color,opacity] hover:bg-surface-container-highest aria-disabled:opacity-35';
</script>

<svelte:window onpointermove={move} onpointerup={end} onpointercancel={end} />

<div class="group/car relative min-w-0">
	<div
		bind:this={scroller}
		onscroll={measure}
		onpointerdown={down}
		onclickcapture={(e) => {
			if (!swallow) return;
			e.preventDefault();
			e.stopPropagation();
		}}
		ondragstart={(e) => e.preventDefault()}
		role="presentation"
		class={[cls, 'scroll-px-2 no-scrollbar overscroll-x-contain will-change-[scroll-position]', dragging && 'cursor-grabbing select-none [scroll-snap-type:none]']}
		style="{fade}; {style}"
	>
		{@render children()}
	</div>
	{#if hasOverflow}
		<div class={[arrow, 'left-1']} style:visibility={atStart && focusedArrow !== -1 ? 'hidden' : undefined}>
			<button type="button" aria-label={t('common.scrollLeft')} title={t('common.scrollLeft')} aria-disabled={atStart} tabindex={atStart ? -1 : 0} onfocus={() => { focusedArrow = -1; }} onblur={() => { focusedArrow = null; }} onclick={() => slide(-1)} class={arrowButton}><ChevronLeft size={24} /></button>
		</div>
		<div class={[arrow, 'right-1']} style:visibility={atEnd && focusedArrow !== 1 ? 'hidden' : undefined}>
			<button type="button" aria-label={t('common.scrollRight')} title={t('common.scrollRight')} aria-disabled={atEnd} tabindex={atEnd ? -1 : 0} onfocus={() => { focusedArrow = 1; }} onblur={() => { focusedArrow = null; }} onclick={() => slide(1)} class={arrowButton}><ChevronRight size={24} /></button>
		</div>
	{/if}
</div>
