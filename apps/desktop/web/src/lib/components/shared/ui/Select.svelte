<script lang="ts" generics="V extends string">
	import { Check, ChevronDown } from '#lib/icons/index.ts';
	import { scale } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import { tick } from 'svelte';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { fitMobileMenu, visibleViewport } from '#lib/mobile/viewport.ts';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';

	// A rounded listbox, portaled above dialogs and positioned against its trigger.
	let {
		value,
		options,
		label,
		disabled = false,
		open = $bindable(false),
		onchange
	}: {
		value: V;
		options: { id: V; label: string }[];
		label: string;
		disabled?: boolean;
		open?: boolean;
		onchange: (v: V) => void;
	} = $props();

	let alignRight = $state(true);
	let openUp = $state(false);
	let topPx = $state<number | null>(null);
	let bottomPx = $state<number | null>(null);
	let leftPx = $state<number | null>(null);
	let rightPx = $state<number | null>(null);
	let maxHeightPx = $state(320);
	let root = $state<HTMLDivElement>();
	let menuEl = $state<HTMLDivElement>();
	let mobileWidth = $state<number | null>(null);
	let dialogOwner = $state<string | undefined>();
	let openingFocus: 'selected' | 'first' | 'last' | null = null;
	const menuId = $props.id();
	const mobile = () => isAndroid || window.innerWidth < 768;

	const current = $derived(options.find((o) => o.id === value));

	$effect(() => {
		if (isAndroid && open) return registerMobileOverlay(() => closeMenu(true));
	});

	$effect(() => {
		if (disabled && open) closeMenu();
	});

	function portal(node: HTMLElement) {
		document.body.appendChild(node);
		return {
			destroy() {
				node.remove();
			}
		};
	}

	function updatePosition() {
		if (!root) return;
		const rect = root.getBoundingClientRect();
		dialogOwner = root.closest('[data-dialog-id]')?.getAttribute('data-dialog-id') ?? undefined;
		if (mobile()) {
			const fit = fitMobileMenu(rect, Math.max(200, rect.width, menuEl?.offsetWidth ?? 0), Math.min(options.length * 48 + 12, 320), visibleViewport());
			leftPx = fit.left;
			topPx = fit.top;
			rightPx = null;
			bottomPx = null;
			mobileWidth = fit.width;
			maxHeightPx = fit.maxHeight;
			openUp = fit.openUp;
			return;
		}
		mobileWidth = null;
		const vw = window.innerWidth;
		const vh = window.innerHeight;
		const margin = 12;
		const gap = 6;

		const spaceRightFromLeft = vw - rect.left - margin;
		const spaceLeftFromRight = rect.right - margin;
		alignRight = spaceRightFromLeft < 240 || spaceLeftFromRight >= spaceRightFromLeft;

		if (alignRight) {
			rightPx = Math.max(margin, vw - rect.right);
			leftPx = null;
		} else {
			leftPx = Math.max(margin, rect.left);
			rightPx = null;
		}

		const estHeight = Math.min(options.length * 44 + 16, 320);
		const spaceBelow = vh - rect.bottom - margin;
		const spaceAbove = rect.top - margin;
		openUp = spaceBelow < estHeight && spaceAbove > spaceBelow;

		if (openUp) {
			bottomPx = Math.max(margin, vh - rect.top + gap);
			topPx = null;
			maxHeightPx = Math.max(120, Math.min(320, spaceAbove - gap));
		} else {
			topPx = Math.max(margin, rect.bottom + gap);
			bottomPx = null;
			maxHeightPx = Math.max(120, Math.min(320, spaceBelow - gap));
		}
	}

	function showMenu(focus: typeof openingFocus = null) {
		if (disabled) return;
		openingFocus = focus;
		menuEl?.removeAttribute('inert');
		updatePosition();
		open = true;
	}

	function closeMenu(restoreFocus = false) {
		open = false;
		// The scale outro keeps the listbox mounted briefly. Its options must stop taking focus now.
		menuEl?.setAttribute('inert', '');
		if (restoreFocus) root?.querySelector('button')?.focus({ preventScroll: true });
	}

	function toggle(e: MouseEvent) {
		if (open) closeMenu();
		else showMenu(!mobile() && e.detail === 0 ? 'selected' : null);
	}

	function choose(val: V) {
		onchange(val);
		closeMenu(true);
	}

	function handleWindowClick(e: MouseEvent) {
		const target = e.target;
		if (open && target instanceof Node && !root?.contains(target) && !menuEl?.contains(target)) {
			closeMenu();
		}
	}

	function handleKeydown(e: KeyboardEvent) {
		if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey) return;
		const target = e.target;
		if (!(target instanceof Node) || (!root?.contains(target) && !menuEl?.contains(target))) return;
		if (!open) {
			if (mobile()) return;
			if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) return;
			e.preventDefault();
			e.stopPropagation();
			showMenu(e.key === 'Home' ? 'first' : e.key === 'End' ? 'last' : 'selected');
			return;
		}
		if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			closeMenu(true);
			return;
		}
		if (e.key === 'Tab' && !mobile()) {
			// Let the browser move from the trigger to the next/previous control in the form.
			closeMenu(true);
			return;
		}
		const buttons = [...(menuEl?.querySelectorAll<HTMLButtonElement>('button') ?? [])];
		if (!buttons.length) return;
		const currentIndex = buttons.indexOf(document.activeElement as HTMLButtonElement);
		let index: number;
		if (e.key === 'ArrowDown') index = (currentIndex + 1) % buttons.length;
		else if (e.key === 'ArrowUp') index = currentIndex <= 0 ? buttons.length - 1 : currentIndex - 1;
		else if (e.key === 'Home') index = 0;
		else if (e.key === 'End') index = buttons.length - 1;
		else return;
		e.preventDefault();
		e.stopPropagation();
		buttons[index].focus({ preventScroll: true });
		buttons[index].scrollIntoView({ block: 'nearest' });
	}

	$effect(() => {
		if (!open) return;
		let disposed = false;
		const focus = openingFocus;
		void tick().then(() => {
			if (disposed || !open) return;
			updatePosition();
			const options = [...(menuEl?.querySelectorAll<HTMLButtonElement>('[role="option"]') ?? [])];
			const selected = options.find((option) => option.getAttribute('aria-selected') === 'true') ?? options[0];
			const target = focus === 'first' ? options[0] : focus === 'last' ? options.at(-1) : selected;
			target?.scrollIntoView({ block: 'nearest' });
			if (focus) target?.focus({ preventScroll: true });
		});
		return () => { disposed = true; };
	});

	$effect(() => {
		if (!open) return;
		const onScroll = (e: Event) => {
			if (menuEl && e.target instanceof Node && menuEl.contains(e.target)) return;
			updatePosition();
		};
		const onResize = () => updatePosition();
		window.addEventListener('scroll', onScroll, true);
		window.addEventListener('resize', onResize, { passive: true });
		window.visualViewport?.addEventListener('resize', onResize);
		window.visualViewport?.addEventListener('scroll', onResize);
		return () => {
			window.removeEventListener('scroll', onScroll, true);
			window.removeEventListener('resize', onResize);
			window.visualViewport?.removeEventListener('resize', onResize);
			window.visualViewport?.removeEventListener('scroll', onResize);
		};
	});
</script>

<svelte:window onclick={handleWindowClick} onkeydowncapture={handleKeydown} />

<div bind:this={root} class="relative inline-block shrink-0">
	<button
		type="button"
		{disabled}
		onclick={toggle}
		aria-label={label}
		aria-expanded={open}
		aria-haspopup="listbox"
		aria-controls={open ? menuId : undefined}
		style:min-height={isAndroid ? '44px' : undefined}
		class="state flex h-9.5 items-center justify-between gap-2.5 rounded-full border border-on-surface/10 bg-surface-container-low/80 px-4 py-1.5 text-label-md font-medium text-on-surface [box-shadow:var(--seaow-glass-inset)] backdrop-blur-xl transition-[background-color,border-color,box-shadow] duration-200 hover:border-on-surface/18 hover:bg-surface-container/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary cursor-pointer"
	>
		<span class="truncate">{current?.label ?? label}</span>
		<ChevronDown class="size-4 shrink-0 text-on-surface-variant transition-transform duration-200 {open ? 'rotate-180' : ''}" />
	</button>

	{#if open}
		<div
			bind:this={menuEl}
			id={menuId}
			role="listbox"
			aria-label={label}
			data-dialog-owner={dialogOwner}
			inert={!open}
			use:portal
			transition:scale={{ start: 0.95, duration: 150, easing: cubicOut }}
			style:top={topPx !== null ? `${topPx}px` : undefined}
			style:bottom={bottomPx !== null ? `${bottomPx}px` : undefined}
			style:left={leftPx !== null ? `${leftPx}px` : undefined}
			style:right={rightPx !== null ? `${rightPx}px` : undefined}
			style:max-height="{maxHeightPx}px"
			style:width={mobileWidth !== null ? `${mobileWidth}px` : undefined}
			style:min-width={mobileWidth !== null ? '0' : undefined}
			class={[
				'fixed z-[120] min-w-[200px] w-max max-w-[calc(100vw-24px)] overflow-y-auto overflow-x-hidden overscroll-contain rounded-2xl border border-on-surface/12 bg-surface-container-high/96 dark:bg-[#12121c]/96 p-1.5 [box-shadow:var(--seaow-shadow-dialog),var(--seaow-glass-inset)] backdrop-blur-2xl will-change-[transform,opacity]',
				alignRight
					? openUp
						? 'origin-bottom-right'
						: 'origin-top-right'
					: openUp
						? 'origin-bottom-left'
						: 'origin-top-left'
			]}
		>
			{#each options as o (o.id)}
				<button
					type="button"
					role="option"
					aria-selected={o.id === value}
					tabindex={mobileWidth !== null ? undefined : o.id === value ? 0 : -1}
					style:min-height={mobileWidth !== null ? '44px' : undefined}
					onclick={() => choose(o.id)}
					class={[
						'flex w-full items-center justify-between gap-3 rounded-2xl px-3.5 py-2.5 text-left text-label-lg transition-colors cursor-pointer',
						o.id === value
							? 'bg-primary-container text-on-primary-container font-semibold'
							: 'text-on-surface hover:bg-surface-container-high'
					]}
				>
					<span>{o.label}</span>
					{#if o.id === value}
						<Check class="size-4 shrink-0 text-on-primary-container" />
					{/if}
				</button>
			{/each}
		</div>
	{/if}
</div>
