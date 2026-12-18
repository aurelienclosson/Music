<script lang="ts">
	import { onDestroy } from 'svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { LIBRARY_DEFAULT, LIBRARY_MAX, LIBRARY_MIN, ui } from '#lib/shared/ui.svelte.ts';
	import { createSidebarResize } from '#desktop/sidebarResize.ts';

	// Measure once on pointer-down: the handle keeps its initial grab offset, including when
	// the visible library is narrower than its saved preference in a small window.
	let dragging = $state(false);
	let pointer: number | null = null;
	let startX = 0;
	let startWidth = 0;
	const resize = createSidebarResize({
		preview: (width) => ui.setLibraryWidth(width, false),
		commit: () => ui.setLibraryWidth(ui.libraryWidth)
	});

	function move(e: PointerEvent) {
		if (e.pointerId !== pointer) return;
		resize.move(startWidth + e.clientX - startX);
	}

	function end(e: PointerEvent) {
		if (e.pointerId !== pointer) return;
		resize.finish(e.type === 'pointerup' ? startWidth + e.clientX - startX : undefined);
		pointer = null;
		dragging = false;
		ui.libraryDragging = false;
		const handle = e.currentTarget as HTMLElement;
		if (handle.hasPointerCapture(e.pointerId)) handle.releasePointerCapture(e.pointerId);
	}

	onDestroy(() => {
		resize.dispose();
		pointer = null;
		if (dragging) ui.libraryDragging = false;
	});

	function key(e: KeyboardEvent) {
		const step = e.shiftKey ? 48 : 16;
		if (e.key === 'ArrowRight') {
			ui.setLibraryWidth(ui.libraryWidth === LIBRARY_MIN ? 240 : ui.libraryWidth + step);
		} else if (e.key === 'ArrowLeft') {
			ui.setLibraryWidth(ui.libraryWidth - step < 240 ? LIBRARY_MIN : ui.libraryWidth - step);
		} else if (e.key === 'Home') ui.setLibraryWidth(LIBRARY_MIN);
		else if (e.key === 'End') ui.setLibraryWidth(LIBRARY_MAX);
		else return;
		e.preventDefault();
	}
</script>

<!-- A focusable separator is a splitter widget (ARIA): it takes the keyboard and the pointer. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
	role="separator"
	aria-orientation="vertical"
	aria-label={t('library.resize')}
	title={t('library.resize')}
	aria-valuemin={LIBRARY_MIN}
	aria-valuemax={LIBRARY_MAX}
	aria-valuenow={ui.libraryWidth}
	tabindex="0"
	onpointerdown={(e) => {
		if (e.button !== 0 || dragging) return;
		const handle = e.currentTarget as HTMLElement;
		startX = e.clientX;
		startWidth = handle.parentElement?.getBoundingClientRect().width ?? ui.libraryWidth;
		pointer = e.pointerId;
		resize.start();
		dragging = true;
		ui.libraryDragging = true;
		handle.setPointerCapture(e.pointerId);
		e.preventDefault();
	}}
	onpointermove={move}
	onpointerup={end}
	onpointercancel={end}
	onlostpointercapture={end}
	ondblclick={() => ui.setLibraryWidth(LIBRARY_DEFAULT)}
	onkeydown={key}
	class="group absolute inset-y-0 -right-3 z-20 w-3 cursor-col-resize touch-none outline-none"
>
	<span
		class={[
			'absolute inset-y-8 left-1/2 w-1 -translate-x-1/2 rounded-full transition-colors group-focus-visible:bg-primary group-hover:bg-outline',
			dragging && 'bg-primary'
		]}
	></span>
</div>
