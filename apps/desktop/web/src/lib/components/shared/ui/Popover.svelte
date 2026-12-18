<script lang="ts">
	import { onDestroy, tick, type Snippet } from 'svelte';
	import { scale } from 'svelte/transition';
	import { backOut } from 'svelte/easing';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { fitMobileMenu, visibleViewport } from '#lib/mobile/viewport.ts';
	import { isAndroid } from '#lib/shared/settings.ts';

	// A menu button and its floating menu, kept above transformed headers and within the viewport.
	let {
		open = $bindable(false),
		align = 'right',
		side = 'down',
		label,
		trigger,
		children
	}: {
		open?: boolean;
		align?: 'left' | 'right';
		side?: 'down' | 'up';
		label?: string;
		trigger: Snippet<[{ toggle: (event?: MouseEvent) => void; open: boolean; controls: string }]>;
		children: Snippet<[{ close: () => void }]>;
	} = $props();

	let root = $state<HTMLElement>();
	let panel = $state<HTMLElement>();
	let panelStyle = $state<string | undefined>();
	let dialogOwner = $state<string | undefined>();
	let openingFocus: 'first' | 'last' = 'first';
	const menuId = $props.id();

	function triggerButton() {
		return root?.querySelector<HTMLElement>('button, [aria-haspopup="menu"]');
	}

	function close(restoreFocus = true) {
		open = false;
		panel?.setAttribute('inert', '');
		if (restoreFocus) triggerButton()?.focus({ preventScroll: true });
	}

	function toggle() {
		if (open) close();
		else {
			openingFocus = 'first';
			panel?.removeAttribute('inert');
			open = true;
		}
	}

	function portal(node: HTMLElement) {
		document.body.appendChild(node);
		return { destroy: () => node.remove() };
	}

	function menuItems() {
		return [...(panel?.querySelectorAll<HTMLElement>('[role="menuitem"], [role="menuitemcheckbox"], [role="menuitemradio"]') ?? [])]
			.filter((item) => !item.hasAttribute('disabled') && item.getAttribute('aria-disabled') !== 'true' && item.getClientRects().length > 0);
	}

	$effect(() => {
		if (open && isAndroid) return registerMobileOverlay(() => close());
	});

	$effect(() => {
		if (!open || !root || !panel) {
			panelStyle = undefined;
			return;
		}
		const anchor = root;
		const menu = panel;
		const place = () => {
			const rect = anchor.getBoundingClientRect();
			dialogOwner = anchor.closest('[data-dialog-id]')?.getAttribute('data-dialog-id') ?? undefined;
			if (isAndroid || window.innerWidth < 768) {
				const aligned = { left: rect.left, right: align === 'left' ? rect.left + 288 : rect.right, top: rect.top, bottom: rect.bottom };
				const position = fitMobileMenu(aligned, 288, menu.scrollHeight, visibleViewport());
				panelStyle = `position: fixed; left: ${position.left}px; right: auto; top: ${position.top}px; bottom: auto; width: ${position.width}px; min-width: 0; max-height: ${position.maxHeight}px; margin: 0; overflow-y: auto;`;
				return;
			}
			const margin = 12;
			const gap = 8;
			const width = Math.min(288, window.innerWidth - margin * 2);
			const below = Math.max(0, window.innerHeight - rect.bottom - margin - gap);
			const above = Math.max(0, rect.top - margin - gap);
			const wantedHeight = menu.scrollHeight;
			const up = side === 'up' ? above >= wantedHeight || above > below : below < wantedHeight && above > below;
			const height = Math.min(wantedHeight, up ? above : below);
			const left = Math.max(margin, Math.min(align === 'right' ? rect.right - width : rect.left, window.innerWidth - margin - width));
			const top = Math.max(margin, Math.min(up ? rect.top - gap - height : rect.bottom + gap, window.innerHeight - margin - height));
			panelStyle = `position: fixed; left: ${left}px; right: auto; top: ${top}px; bottom: auto; width: ${width}px; min-width: 0; max-height: ${height}px; margin: 0; overflow-y: auto;`;
		};
		place();
		const content = new MutationObserver(place);
		content.observe(menu, { childList: true, subtree: true, characterData: true });
		const onScroll = (event: Event) => {
			if (!(event.target instanceof Node) || !menu.contains(event.target)) place();
		};
		window.addEventListener('scroll', onScroll, true);
		window.addEventListener('resize', place);
		window.visualViewport?.addEventListener('resize', place);
		window.visualViewport?.addEventListener('scroll', place);
		return () => {
			content.disconnect();
			window.removeEventListener('scroll', onScroll, true);
			window.removeEventListener('resize', place);
			window.visualViewport?.removeEventListener('resize', place);
			window.visualViewport?.removeEventListener('scroll', place);
		};
	});

	$effect(() => {
		if (!open) return;
		let disposed = false;
		void tick().then(() => {
			if (disposed || !open || isAndroid) return;
			const items = menuItems();
			const item = openingFocus === 'last' ? items.at(-1) : items[0];
			item?.focus({ preventScroll: true });
		});
		return () => { disposed = true; };
	});
	onDestroy(() => {
		if (panel?.contains(document.activeElement)) triggerButton()?.focus({ preventScroll: true });
	});

	function onPress(e: Event) {
		const target = e.target;
		if (open && target instanceof Node && !root?.contains(target) && !panel?.contains(target)) close(false);
	}

	function onKey(e: KeyboardEvent) {
		if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.isComposing) return;
		const target = e.target;
		if (!(target instanceof Node) || (!root?.contains(target) && !panel?.contains(target))) return;
		if (!open) {
			if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
			e.preventDefault();
			e.stopImmediatePropagation();
			openingFocus = e.key === 'ArrowUp' ? 'last' : 'first';
			panel?.removeAttribute('inert');
			open = true;
			return;
		}
		if (e.key === 'Escape') {
			e.preventDefault();
			e.stopImmediatePropagation();
			close();
			return;
		}
		if (e.key === 'Tab') {
			close();
			return;
		}
		const items = menuItems();
		if (!items.length) return;
		const current = items.indexOf(document.activeElement as HTMLElement);
		let index: number;
		if (e.key === 'ArrowDown') index = (current + 1) % items.length;
		else if (e.key === 'ArrowUp') index = current <= 0 ? items.length - 1 : current - 1;
		else if (e.key === 'Home') index = 0;
		else if (e.key === 'End') index = items.length - 1;
		else return;
		e.preventDefault();
		e.stopImmediatePropagation();
		items[index].focus({ preventScroll: true });
		items[index].scrollIntoView({ block: 'nearest' });
	}
</script>

<svelte:window onpointerdown={onPress} onfocusin={onPress} onkeydowncapture={onKey} />

<div bind:this={root} class="relative">
	{@render trigger({ toggle, open, controls: menuId })}
	{#if open}
		<div
			bind:this={panel}
			id={menuId}
			role="menu"
			aria-label={label}
			aria-orientation="vertical"
			data-ui-overlay="popover"
			data-dialog-owner={dialogOwner}
			inert={!open}
			use:portal
			style={panelStyle}
			transition:scale={{ start: 0.94, duration: 200, easing: backOut }}
			class={[
				'absolute z-[120] min-w-64 overflow-hidden overscroll-contain rounded-2xl border border-on-surface/12 bg-surface-container-high/96 dark:bg-[#12121c]/96 p-2 text-on-surface [box-shadow:var(--seaow-shadow-dialog),var(--seaow-glass-inset)] backdrop-blur-2xl will-change-[transform,opacity]',
				side === 'up' ? 'bottom-full mb-2 origin-bottom' : 'top-full mt-2 origin-top',
				align === 'right' ? 'right-0' : 'left-0'
			]}
		>
			{@render children({ close })}
		</div>
	{/if}
</div>
