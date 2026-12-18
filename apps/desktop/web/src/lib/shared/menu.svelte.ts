import type { Component } from 'svelte';

// One floating menu for the whole app, rendered by `ContextMenu.svelte` at the root of the layout so
// that no page animation or overflow can clip it. Anything can open it with a list of items.

export interface MenuItem {
	/** Stable identity for a row whose label or position may change while the menu is open. */
	id?: string;
	label: string;
	icon?: Component<{ size?: number; class?: string }>;
	/** Runs when picked; the menu closes afterwards (unless keepOpen). */
	onselect?: () => void;
	/** Stays open after a pick, so several items can be ticked in a row. */
	keepOpen?: boolean;
	/** Opens a second level beside this one, on hover, click or the right arrow. A function is read again whenever the level is drawn, so it can follow state that changes (a list that loads). */
	submenu?: MenuItem[] | (() => MenuItem[]);
	/** Runs each time the second level opens (to start loading what it shows). */
	onopen?: () => void;
	/** Shows a check mark (current choice); a function is read again whenever the menu is drawn. */
	checked?: boolean | (() => boolean);
}

/** The items of a menu; a function is read again whenever the menu is drawn (a list that loads). */
export type MenuSource = MenuItem[] | (() => MenuItem[]);

export interface MenuAnchor {
	x: number;
	y: number;
	/** Where to put the menu when there is no room below `y` (above the trigger). */
	flipY?: number;
	/** `end`: the menu's right edge sits at `x` (a button on the right of a row). */
	align?: 'start' | 'end';
}

export interface MenuOpenOptions {
	/** Restores keyboard focus here when the user dismisses the menu. Captured automatically by openFrom/openAt. */
	trigger?: Element | null;
	/** Dialog that owns the portal. Inferred from the trigger when omitted. */
	ownerId?: string | null;
}

class MenuState {
	items = $state.raw<MenuSource | null>(null);
	anchor = $state.raw<MenuAnchor>({ x: 0, y: 0 });
	ownerId = $state<string | null>(null);
	layer = $state(100);
	openVersion = $state(0);
	trigger: HTMLElement | null = null;

	open(items: MenuSource, anchor: MenuAnchor, options: MenuOpenOptions = {}) {
		const active = typeof document !== 'undefined' ? document.activeElement : null;
		const source = options.trigger === undefined ? active : options.trigger;
		const focusable = source?.closest<HTMLElement>('button, a[href], input, select, textarea, [tabindex]:not([tabindex="-1"])');
		const previousTrigger = this.trigger;
		this.trigger = focusable ?? (typeof HTMLElement !== 'undefined' && active instanceof HTMLElement ? active : null);
		if (this.trigger?.closest('[role="menu"]')) this.trigger = previousTrigger;
		const owner = source?.closest('[data-dialog-id]');
		this.ownerId = options.ownerId !== undefined ? options.ownerId : owner?.getAttribute('data-dialog-id') ?? source?.closest('[data-dialog-owner]')?.getAttribute('data-dialog-owner') ?? null;
		const dialog = owner ?? (typeof document !== 'undefined' ? [...document.querySelectorAll<HTMLElement>('[data-dialog-id]')].find((node) => node.getAttribute('data-dialog-id') === this.ownerId) : null);
		const scrim = dialog?.closest('.dialog-scrim');
		const ownerLayer = scrim && typeof getComputedStyle !== 'undefined' ? Number.parseInt(getComputedStyle(scrim).zIndex, 10) : 0;
		this.layer = Math.max(100, Number.isFinite(ownerLayer) ? ownerLayer + 10 : 100);
		this.anchor = anchor;
		this.openVersion += 1;
		this.items = items;
	}

	/** Opens the menu under a button, right-aligned with it. */
	openFrom(items: MenuSource, button: Element, options: MenuOpenOptions = {}) {
		const r = button.getBoundingClientRect();
		this.open(items, { x: r.right, y: r.bottom + 4, flipY: r.top - 4, align: 'end' }, { trigger: button, ...options });
	}

	/** Opens the menu where the pointer is (right click). */
	openAt(items: MenuSource, e: MouseEvent, options: MenuOpenOptions = {}) {
		e.preventDefault();
		this.open(items, { x: e.clientX, y: e.clientY, flipY: e.clientY }, { trigger: e.target instanceof Element ? e.target : null, ...options });
	}

	close({ restoreFocus = false }: { restoreFocus?: boolean } = {}) {
		const trigger = this.trigger;
		const active = typeof document !== 'undefined' ? document.activeElement : null;
		const version = this.openVersion;
		this.items = null;
		if (restoreFocus && trigger) requestAnimationFrame(() => {
			if (this.items || version !== this.openVersion || !trigger.isConnected || trigger.closest('[inert]')) return;
			if (document.activeElement === active || document.activeElement === document.body || !(document.activeElement as HTMLElement | null)?.isConnected) trigger.focus({ preventScroll: true });
		});
	}
}

export const menu = new MenuState();
