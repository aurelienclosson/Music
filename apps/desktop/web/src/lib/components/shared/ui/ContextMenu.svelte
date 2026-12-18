<script lang="ts">
	import { Check, ChevronLeft, ChevronRight } from '#lib/icons/index.ts';
	import { tick } from 'svelte';
	import { scale } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { menu, type MenuItem } from '#lib/shared/menu.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { visibleViewport, type ViewportBounds } from '#lib/mobile/viewport.ts';

	// The app's single floating menu (see menu.svelte.ts). Arrow keys move between items, Escape or a
	// press outside closes it. An item with a submenu opens a second panel beside it, on hover, click
	// or the right arrow; items that ask to (keepOpen) can be ticked one after the other.
	let panel = $state<HTMLElement>();
	let side = $state<HTMLElement>();
	let pos = $state({ left: 0, top: 0 });
	let sidePos = $state({ left: 0, top: 0 });
	let positioned = $state(false);
	let sidePositioned = $state(false);
	let fly = $state.raw<{ item: MenuItem; rect: DOMRect; index: number } | null>(null);
	let closeTimer: ReturnType<typeof setTimeout> | undefined;
	let mobileBounds = $state<ViewportBounds | null>(null);
	let focusedVersion = -1;
	let focusLocation: { nested: boolean; key: string; index: number } | null = null;
	let flyFocusPending = $state(false);
	const desktop = () => !isAndroid && window.innerWidth >= 768;
	const itemKey = (item: MenuItem) => item.id ?? item.label;

	function visibleRows(container: HTMLElement | undefined) {
		return [...(container?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
	}

	function focusAfterPlacement(container: HTMLElement, nested: boolean, initial = false) {
		const rows = visibleRows(container);
		const active = document.activeElement;
		if (initial || (focusLocation?.nested === nested && (!active || active === document.body || !active.isConnected))) {
			const same = focusLocation?.nested === nested ? rows.find((row) => row.dataset.menuKey === focusLocation?.key) ?? rows[Math.min(focusLocation.index, rows.length - 1)] : null;
			(same ?? rows[0] ?? container).focus({ preventScroll: true });
		}
	}

	function focusSubmenuAfterPlacement(requested: boolean) {
		if (!side) return;
		if (requested) {
			focusAfterPlacement(side, true, true);
			if (visibleRows(side).length > 0) flyFocusPending = false;
		} else focusAfterPlacement(side, true);
	}

	function deactivatePanels() {
		if (panel) panel.inert = true;
		if (side) side.inert = true;
	}

	function dismissDesktop(restoreFocus = false) {
		deactivatePanels();
		menu.close({ restoreFocus });
	}

	function focusTrigger() {
		const trigger = menu.trigger;
		if (trigger?.isConnected && !trigger.closest('[inert]')) trigger.focus({ preventScroll: true });
	}

	$effect(() => {
		if (isAndroid) return;
		const handle = (event: KeyboardEvent) => { if (desktop()) onDesktopKey(event); };
		window.addEventListener('keydown', handle, true);
		return () => window.removeEventListener('keydown', handle, true);
	});

	$effect(() => {
		if (!menu.items) return;
		const resize = () => { mobileBounds = isAndroid || window.innerWidth < 768 ? visibleViewport() : null; };
		resize();
		window.visualViewport?.addEventListener('resize', resize);
		window.visualViewport?.addEventListener('scroll', resize);
		return () => {
			window.visualViewport?.removeEventListener('resize', resize);
			window.visualViewport?.removeEventListener('scroll', resize);
		};
	});

	const items = $derived.by(() => {
		const source = menu.items;
		return typeof source === 'function' ? source() : (source ?? []);
	});
	const flyItems = $derived.by(() => {
		const sub = fly?.item.submenu;
		return typeof sub === 'function' ? sub() : (sub ?? []);
	});
	const isChecked = (item: MenuItem) => (typeof item.checked === 'function' ? item.checked() : item.checked);

	// A new menu starts with no second panel.
	$effect(() => {
		void menu.items;
		void menu.openVersion;
		clearTimeout(closeTimer);
		fly = null;
		flyFocusPending = false;
		focusLocation = null;
		positioned = false;
	});

	// Place the menu next to its anchor and keep it inside the window.
	$effect(() => {
		void items;
		void mobileBounds;
		const version = menu.openVersion;
		if (!menu.items) {
			positioned = false;
			return;
		}
		let cancelled = false;
		tick().then(() => {
			if (cancelled || !panel || !menu.items || version !== menu.openVersion) return;
			const { x, y, flipY = y, align = 'start' } = menu.anchor;
			const w = panel.offsetWidth;
			const h = panel.offsetHeight;
			if (mobileBounds) {
				const wantedTop = y + h > mobileBounds.bottom - 8 ? flipY - h : y;
				pos = {
					left: Math.max(mobileBounds.left + 8, Math.min(mobileBounds.right - w - 8, align === 'end' ? x - w : x)),
					top: Math.max(mobileBounds.top + 8, Math.min(wantedTop, mobileBounds.bottom - h - 8))
				};
				positioned = true;
				panel.focus({ preventScroll: true });
				return;
			}
			const margin = 8;
			const left = Math.max(margin, Math.min(window.innerWidth - w - margin, align === 'end' ? x - w : x));
			const wantedTop = y + h > window.innerHeight - margin ? flipY - h : y;
			const top = Math.max(margin, Math.min(window.innerHeight - h - margin, wantedTop));
			pos = { left, top };
			positioned = true;
			panel.inert = false;
			focusAfterPlacement(panel, false, focusedVersion !== version);
			focusedVersion = version;
		});
		return () => { cancelled = true; };
	});

	// The second panel sits beside the item that opened it (on the left when there is no room on the
	// right), or swaps in-place on mobile (< 768px), and follows its content as it loads.
	$effect(() => {
		void flyItems;
		void mobileBounds;
		void pos;
		const focusRequested = flyFocusPending;
		const version = menu.openVersion;
		if (!fly) {
			sidePositioned = false;
			return;
		}
		let cancelled = false;
		tick().then(() => {
			if (cancelled || !side || !fly || !menu.items || version !== menu.openVersion) return;
			const anchor = visibleRows(panel).find((row) => row.dataset.menuKey === itemKey(fly!.item));
			const rect = !mobileBounds && anchor ? anchor.getBoundingClientRect() : fly.rect;
			const w = side.offsetWidth;
			const h = side.offsetHeight;
			const margin = 8;
			const isMobile = !!mobileBounds;
			if (mobileBounds) {
				sidePos = {
					left: Math.max(mobileBounds.left + margin, Math.min(pos.left, mobileBounds.right - w - margin)),
					top: Math.max(mobileBounds.top + margin, Math.min(pos.top, mobileBounds.bottom - h - margin))
				};
				sidePositioned = true;
				return;
			}
			const left = isMobile
				? Math.max(margin, Math.min(window.innerWidth - w - margin, pos.left))
				: rect.right + 2 + w > window.innerWidth - margin
					? Math.max(margin, rect.left - w - 2)
					: rect.right + 2;
			const top = Math.max(margin, Math.min(window.innerHeight - h - margin, isMobile ? pos.top : rect.top - 6));
			sidePos = { left, top };
			sidePositioned = true;
			side.inert = false;
			focusSubmenuAfterPlacement(focusRequested);
		});
		return () => { cancelled = true; };
	});

	function openFly(item: MenuItem, index: number, el: HTMLElement, focusFirst = false) {
		clearTimeout(closeTimer);
		if (fly?.item !== item) {
			flyFocusPending = false;
			fly = { item, rect: el.getBoundingClientRect(), index };
			item.onopen?.();
		}
		if (focusFirst) {
			if (desktop()) flyFocusPending = true;
			else tick().then(() => tick()).then(() => side?.querySelector<HTMLElement>('[role=menuitem]')?.focus({ preventScroll: true }));
		}
	}

	// Moving the pointer across other rows on the way to the second panel must not close it at once.
	function closeFlySoon() {
		clearTimeout(closeTimer);
		closeTimer = setTimeout(() => (fly = null), 220);
	}

	function choose(item: MenuItem, index: number, el: HTMLElement) {
		if (item.submenu) {
			openFly(item, index, el);
			return;
		}
		if (item.keepOpen) {
			item.onselect?.();
			return;
		}
		if (desktop()) {
			dismissDesktop();
			// An action may open a dialog, which must remember the original trigger rather than an outgoing row.
			focusTrigger();
		}
		else menu.close();
		item.onselect?.();
	}

	function closeFly() {
		if (!fly) return;
		if (side) side.inert = true;
		const key = itemKey(fly.item);
		const index = fly.index;
		fly = null;
		flyFocusPending = false;
		const rows = visibleRows(panel);
		(rows.find((row) => row.dataset.menuKey === key) ?? rows[index] ?? panel)?.focus({ preventScroll: true });
	}

	function onDesktopKey(e: KeyboardEvent) {
		if (!menu.items || e.defaultPrevented || e.isComposing || e.ctrlKey || e.metaKey || e.altKey) return;
		const active = document.activeElement as HTMLElement | null;
		const inSide = !!side && !!active && side.contains(active);
		if (e.key === 'Escape' || (e.key === 'ArrowLeft' && inSide)) {
			e.preventDefault();
			e.stopImmediatePropagation();
			if (fly) closeFly();
			else dismissDesktop(true);
		} else if (e.key === 'ArrowRight' && !inSide && active && panel?.contains(active)) {
			const index = Number(active.dataset.i);
			const item = items[index];
			if (item?.submenu) {
				e.preventDefault();
				e.stopPropagation();
				openFly(item, index, active, true);
			}
		} else if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) {
			e.preventDefault();
			e.stopPropagation();
			const rows = visibleRows(inSide ? side : panel);
			if (!rows.length) return;
			const at = rows.indexOf(active as HTMLElement);
			const next = e.key === 'Home' ? 0 : e.key === 'End' ? rows.length - 1 : e.key === 'ArrowDown' ? (at + 1) % rows.length : at < 0 ? rows.length - 1 : (at - 1 + rows.length) % rows.length;
			rows[next].focus({ preventScroll: true });
		} else if (e.key === 'Tab') {
			dismissDesktop();
			focusTrigger();
		}
	}

	function onKey(e: KeyboardEvent) {
		if (desktop()) return;
		if (!menu.items) return;
		const active = document.activeElement as HTMLElement | null;
		const inSide = !!side && !!active && side.contains(active);
		if (e.key === 'Escape' || (e.key === 'ArrowLeft' && inSide)) {
			e.preventDefault();
			if (fly) {
				const back = fly.index;
				fly = null;
				panel?.querySelector<HTMLElement>(`[data-i="${back}"]`)?.focus();
			} else {
				menu.close();
			}
		} else if (e.key === 'ArrowRight' && !inSide && active && panel?.contains(active)) {
			const index = Number(active.dataset.i);
			const item = items[index];
			if (item?.submenu) {
				e.preventDefault();
				openFly(item, index, active, true);
			}
		} else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			const els = [...((inSide ? side : panel)?.querySelectorAll<HTMLElement>('[role=menuitem]') ?? [])];
			if (!els.length) return;
			const at = els.indexOf(active as HTMLElement);
			const next = e.key === 'ArrowDown' ? (at + 1) % els.length : (at - 1 + els.length) % els.length;
			els[next].focus();
		} else if (e.key === 'Tab') {
			menu.close();
		}
	}

	const inside = (target: EventTarget | null) => target instanceof Node && !!((panel && panel.contains(target)) || (side && side.contains(target)));

	function onScroll(e: Event) {
		if (menu.items && !inside(e.target)) desktop() ? dismissDesktop() : menu.close();
	}

	function onPress(e: Event) {
		if (menu.items && !inside(e.target)) desktop() ? dismissDesktop() : menu.close();
	}

	const row =
		'state mx-1 my-0.5 flex min-h-12 w-[calc(100%-8px)] items-center gap-3.5 rounded-2xl px-4 py-2.5 text-left text-label-lg text-on-surface transition-[transform,background-color] duration-150 hover:bg-on-surface/10 focus-visible:outline-none focus-visible:bg-on-surface/12 active:scale-[0.99]';
</script>

<!-- Scrolling the page moves the anchor away, so the menu goes with it (scrolling the menu itself does not). -->
<svelte:window
	onkeydown={onKey}
	onpointerdown={onPress}
	onblur={() => menu.close()}
	onresize={() => menu.close()}
	onscrollcapture={onScroll}
/>

{#snippet rows(list: MenuItem[], nested: boolean)}
	{#each list as item, i (i + item.label)}
		{@const checked = isChecked(item)}
		<button
			type="button"
			role="menuitem"
			aria-haspopup={item.submenu ? 'menu' : undefined}
			aria-expanded={item.submenu ? fly?.item === item : undefined}
			data-i={nested && mobileBounds ? undefined : i}
			data-menu-key={itemKey(item)}
			onfocus={() => { if (desktop()) focusLocation = { nested, key: itemKey(item), index: i }; }}
			class={row}
			onclick={(e) => choose(item, i, e.currentTarget)}
			onpointerenter={nested
				? undefined
				: (e) => {
						if (e.pointerType !== 'mouse' || window.innerWidth < 768) return;
						if (item.submenu) openFly(item, i, e.currentTarget);
						else closeFlySoon();
					}}
		>
			{#if checked !== undefined}
				<span class={['grid size-5 shrink-0 place-items-center rounded-md border-2 transition-colors', checked ? 'border-primary bg-primary text-on-primary' : 'border-outline hover:border-on-surface']}>
					{#if checked}<Check size={16} />{/if}
				</span>
			{:else if item.icon}
				<item.icon size={22} class="shrink-0 text-on-surface-variant" />
			{/if}
			<span class="min-w-0 flex-1 truncate">{item.label}</span>
			{#if item.submenu}<ChevronRight size={22} class="shrink-0 text-on-surface-variant" />{/if}
		</button>
	{:else}
		<p class="px-4 py-3 text-label-lg text-on-surface-variant">{t('menu.empty')}</p>
	{/each}
{/snippet}

{#if menu.items}
	<div
		bind:this={panel}
		role="menu"
		data-dialog-owner={menu.ownerId ?? undefined}
		inert={!menu.items || (mobileBounds && fly) ? true : undefined}
		aria-hidden={!menu.items ? true : undefined}
		tabindex="-1"
		onoutrostart={() => { if (desktop() && panel) panel.inert = true; }}
		transition:scale={{ start: 0.96, duration: 130, easing: cubicOut }}
		style:z-index={mobileBounds ? undefined : menu.layer}
		style="left: {pos.left}px; top: {pos.top}px; visibility: {positioned ? 'visible' : 'hidden'};"
		style:max-height={mobileBounds ? `${Math.max(1, mobileBounds.height - 16)}px` : undefined}
		style:max-width={mobileBounds ? `${Math.max(1, mobileBounds.width - 16)}px` : 'calc(100vw - 1rem)'}
		class={[
			'fixed z-[100] max-h-[min(26rem,calc(100vh-1rem))] w-72 overflow-y-auto overscroll-contain rounded-2xl border border-on-surface/12 bg-surface-container-high/96 dark:bg-[#12121c]/96 p-1.5 text-on-surface shadow-[var(--seaow-shadow-dialog),var(--seaow-glass-inset)] backdrop-blur-2xl will-change-[transform,opacity]',
			fly && (mobileBounds ? 'opacity-0 pointer-events-none' : 'max-md:opacity-0 max-md:pointer-events-none')
		]}
	>
		{@render rows(items, false)}
	</div>
	{#if fly}
		<div
			bind:this={side}
			role="menu"
			data-dialog-owner={menu.ownerId ?? undefined}
			inert={!menu.items || !fly ? true : undefined}
			aria-hidden={!menu.items || !fly ? true : undefined}
			tabindex="-1"
			onoutrostart={() => { if (desktop() && side) side.inert = true; }}
			transition:scale={{ start: 0.96, duration: 130, easing: cubicOut }}
			style:z-index={mobileBounds ? undefined : menu.layer + 1}
			style="left: {sidePos.left}px; top: {sidePos.top}px; visibility: {sidePositioned ? 'visible' : 'hidden'};"
			style:max-height={mobileBounds ? `${Math.max(1, mobileBounds.height - 16)}px` : undefined}
			style:max-width={mobileBounds ? `${Math.max(1, mobileBounds.width - 16)}px` : 'calc(100vw - 1rem)'}
			onpointerenter={(e) => {
				if (e.pointerType === 'mouse' && window.innerWidth >= 768) clearTimeout(closeTimer);
			}}
			class="fixed z-[101] max-h-[min(26rem,calc(100vh-1rem))] w-72 overflow-y-auto overscroll-contain rounded-2xl border border-on-surface/12 bg-surface-container-high/96 dark:bg-[#12121c]/96 p-1.5 text-on-surface shadow-[var(--seaow-shadow-dialog),var(--seaow-glass-inset)] backdrop-blur-2xl will-change-[transform,opacity]"
		>
			<button
				type="button"
				onclick={() => (fly = null)}
				class={['state mx-1 mb-1 flex min-h-11 w-[calc(100%-8px)] items-center gap-2 rounded-xl border-b border-on-surface/10 px-3 py-2 text-left text-label-md font-semibold text-on-surface-variant', !mobileBounds && 'md:hidden']}
			>
				<ChevronLeft size={18} />
				<span class="truncate">{fly.item.label}</span>
			</button>
			{@render rows(flyItems, true)}
		</div>
	{/if}
{/if}
