<script module lang="ts">
	const desktopDialogs: { element: HTMLElement; layer: number }[] = [];
</script>

<script lang="ts">
	import type { Snippet } from 'svelte';
	import { fade, scale } from 'svelte/transition';
	import { backOut, cubicOut } from 'svelte/easing';
	import { X } from '#lib/icons/index.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import IconButton from './IconButton.svelte';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { visibleViewport, type ViewportBounds } from '#lib/mobile/viewport.ts';

	// Glass dialog with a fixed heading, scrollable content and an optional action row.
	let {
		open,
		title,
		onclose,
		wide = false,
		extraWide = false,
		flush = false,
		busy = false,
		actions,
		children
	}: {
		open: boolean;
		title: string;
		onclose: () => void;
		wide?: boolean;
		extraWide?: boolean;
		flush?: boolean;
		busy?: boolean;
		actions?: Snippet;
		children: Snippet;
	} = $props();

	let dialogEl = $state<HTMLElement | null>(null);
	let contentEl = $state<HTMLElement | null>(null);
	let footerEl = $state<HTMLElement | null>(null);
	let triggerElement: HTMLElement | null = null;
	let mobileBounds = $state<ViewportBounds | null>(null);
	let desktopLayer = $state(90);

	const titleId = $props.id();
	const onDesktop = () => !isAndroid && window.innerWidth >= 768;
	const isTopDialog = () => !onDesktop() || !desktopDialogs.length || desktopDialogs.at(-1)?.element === dialogEl;

	$effect(() => {
		if (!open || !dialogEl || mobileBounds || !onDesktop()) return;
		if (!triggerElement) triggerElement = document.activeElement as HTMLElement | null;
		const entry = { element: dialogEl, layer: Math.max(90, ...desktopDialogs.map((dialog) => dialog.layer + 10)) };
		desktopLayer = entry.layer;
		for (const dialog of desktopDialogs) dialog.element.setAttribute('inert', '');
		desktopDialogs.push(entry);
		return () => {
			const index = desktopDialogs.indexOf(entry);
			if (index >= 0) desktopDialogs.splice(index, 1);
			desktopDialogs.at(-1)?.element.removeAttribute('inert');
		};
	});

	const FOCUSABLE_SELECTOR = [
		'a[href]:not([tabindex="-1"])',
		'button:not([disabled]):not([tabindex="-1"])',
		'input:not([disabled]):not([type="hidden"]):not([tabindex="-1"])',
		'select:not([disabled]):not([tabindex="-1"])',
		'textarea:not([disabled]):not([tabindex="-1"])',
		'[tabindex]:not([tabindex="-1"]):not([disabled])'
	].join(', ');

	function isFocusable(el: HTMLElement): boolean {
		if (el.matches(':disabled') || el.getAttribute('aria-hidden') === 'true') return false;
		if (el.closest('[inert], [aria-hidden="true"]')) return false;
		if (el.getAttribute('tabindex') === '-1' || el.tabIndex === -1) return false;
		return !!(el.offsetWidth || el.offsetHeight || el.getClientRects().length);
	}

	function getFocusableElements(container: HTMLElement): HTMLElement[] {
		const elements = Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
		if (container === dialogEl) {
			for (const portal of document.querySelectorAll<HTMLElement>(`[data-dialog-owner="${titleId}"]`)) {
				if (dialogEl?.contains(portal)) continue;
				elements.push(...portal.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
			}
		}
		return elements.filter(isFocusable);
	}

	function focusFirstInteractive() {
		if (!dialogEl) return;
		// 1. Explicit autofocus attribute
		const autofocusEl = dialogEl.querySelector<HTMLElement>('[autofocus]');
		if (autofocusEl && isFocusable(autofocusEl)) {
			autofocusEl.focus({ preventScroll: true });
			return;
		}
		// Opening settings must not summon the Android keyboard merely because its first row is a name field.
		if (isAndroid || window.innerWidth < 768) {
			dialogEl.focus({ preventScroll: true });
			return;
		}
		// 2. First interactive element inside content
		if (contentEl) {
			const contentFocusable = getFocusableElements(contentEl);
			if (contentFocusable.length > 0) {
				contentFocusable[0].focus({ preventScroll: true });
				return;
			}
		}
		// 3. First interactive element inside actions footer
		if (footerEl) {
			const footerFocusable = getFocusableElements(footerEl);
			if (footerFocusable.length > 0) {
				footerFocusable[0].focus({ preventScroll: true });
				return;
			}
		}
		// 4. Fallback to any focusable element in dialog (e.g. close button in header)
		const allFocusable = getFocusableElements(dialogEl);
		if (allFocusable.length > 0) {
			allFocusable[0].focus({ preventScroll: true });
		} else {
			dialogEl.focus({ preventScroll: true });
		}
	}

	function restoreFocus() {
		if (triggerElement) {
			const el = triggerElement;
			const closingDialog = dialogEl;
			const activeAtClose = document.activeElement;
			const ownsFocus = activeAtClose instanceof Element && (closingDialog?.contains(activeAtClose) || activeAtClose.closest('[data-dialog-owner]')?.getAttribute('data-dialog-owner') === titleId);
			triggerElement = null;
			requestAnimationFrame(() => {
				if (onDesktop()) {
					if (open || !ownsFocus) return;
					const active = document.activeElement;
					if (active !== document.body && active !== activeAtClose && !(active instanceof Node && closingDialog?.contains(active))) return;
					const top = desktopDialogs.at(-1)?.element;
					if (top && !top.contains(el)) return;
				}
				if (el && typeof el.focus === 'function' && document.body.contains(el)) {
					el.focus({ preventScroll: true });
				}
			});
		}
	}

	$effect(() => {
		if (!open) return;
		let frame = 0;
		const resize = () => {
			mobileBounds = isAndroid || window.innerWidth < 768 ? visibleViewport() : null;
			cancelAnimationFrame(frame);
			frame = requestAnimationFrame(() => {
				const active = document.activeElement;
				if (mobileBounds && active instanceof HTMLElement && contentEl?.contains(active) && active.matches('input, textarea')) {
					active.scrollIntoView({ block: 'nearest', inline: 'nearest' });
				}
			});
		};
		resize();
		window.addEventListener('resize', resize);
		window.visualViewport?.addEventListener('resize', resize);
		window.visualViewport?.addEventListener('scroll', resize);
		return () => {
			cancelAnimationFrame(frame);
			window.removeEventListener('resize', resize);
			window.visualViewport?.removeEventListener('resize', resize);
			window.visualViewport?.removeEventListener('scroll', resize);
		};
	});

	$effect(() => {
		if (open) {
			if (!triggerElement) {
				triggerElement = (document.activeElement as HTMLElement) ?? null;
			}
			const frame = requestAnimationFrame(() => {
				if (open && dialogEl && isTopDialog()) {
					dialogEl.removeAttribute('inert');
					focusFirstInteractive();
				}
			});
			return () => {
				cancelAnimationFrame(frame);
				restoreFocus();
				if (onDesktop()) dialogEl?.setAttribute('inert', '');
			};
		} else {
			restoreFocus();
		}
	});

	function handleWindowKeydown(e: KeyboardEvent) {
		if (!open || e.defaultPrevented || !isTopDialog()) return;

		if (e.key === 'Escape') {
			if (!busy) {
				e.preventDefault();
				e.stopPropagation();
				onclose();
			}
			return;
		}

		if (e.key === 'Tab') {
			if (!dialogEl) return;
			const focusable = getFocusableElements(dialogEl);
			if (focusable.length === 0) {
				e.preventDefault();
				dialogEl.focus({ preventScroll: true });
				return;
			}

			const first = focusable[0];
			const last = focusable[focusable.length - 1];
			const active = document.activeElement;

			if (e.shiftKey) {
				if (active === first || (!dialogEl.contains(active) && !focusable.includes(active as HTMLElement))) {
					e.preventDefault();
					last.focus();
				}
			} else {
				if (active === last || (!dialogEl.contains(active) && !focusable.includes(active as HTMLElement))) {
					e.preventDefault();
					first.focus();
				}
			}
		}
	}
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#if open}
	<div
		class="dialog-scrim fixed inset-0 z-[90] grid place-items-center bg-scrim/60 p-2.5 sm:p-6 will-change-[opacity] [transform:translateZ(0)]"
		transition:fade={{ duration: 180, easing: cubicOut }}
		role="presentation"
		style={mobileBounds ? `inset: auto; left: ${mobileBounds.left}px; top: ${mobileBounds.top}px; width: ${mobileBounds.width}px; height: ${mobileBounds.height}px; padding: max(0.625rem, env(safe-area-inset-top, 0px)) max(0.625rem, env(safe-area-inset-right, 0px)) max(0.625rem, env(safe-area-inset-bottom, 0px)) max(0.625rem, env(safe-area-inset-left, 0px));` : undefined}
		style:z-index={!mobileBounds ? desktopLayer : undefined}
		onmousedown={(e) => !busy && isTopDialog() && e.target === e.currentTarget && onclose()}
	>
		<div
			bind:this={dialogEl}
			role="dialog"
			aria-modal="true"
			aria-labelledby={titleId}
			data-dialog-id={titleId}
			aria-busy={busy || undefined}
			tabindex="-1"
			style:max-height={mobileBounds ? '100%' : undefined}
			transition:scale={{ start: 0.94, duration: 240, easing: backOut }}
			class={[
				'dialog relative flex max-h-[90dvh] w-full flex-col overflow-hidden rounded-3xl border border-on-surface/10 bg-surface-container/92 text-on-surface shadow-[var(--seaow-shadow-dialog),var(--seaow-glass-inset)] backdrop-blur-2xl outline-none will-change-[transform,opacity] [transform:translateZ(0)]',
				extraWide ? 'max-w-4xl h-[86dvh] md:h-[640px]' : wide ? 'max-w-2xl' : 'max-w-lg'
			]}
		>
			<header class="flex shrink-0 items-center justify-between gap-2 border-b border-on-surface/8 py-3.5 pr-3 pl-5 sm:pl-6">
				<h2 id={titleId} class="min-w-0 break-words text-headline-sm font-semibold tracking-tight">{title}</h2>
				<IconButton label={t('common.close')} disabled={busy} onclick={onclose} class={mobileBounds ? 'size-11' : ''}><X size={22} /></IconButton>
			</header>
			<div bind:this={contentEl} class={['min-h-0 flex-1 text-body-md overscroll-contain overscroll-y-contain', flush ? 'flex flex-col md:flex-row overflow-hidden' : 'overflow-y-auto overflow-x-hidden px-4 sm:px-6 pb-5 sm:pb-6']}>
				{@render children()}
			</div>
			{#if actions}
				<footer bind:this={footerEl} class="flex shrink-0 flex-wrap justify-end gap-2.5 border-t border-on-surface/8 px-4 pt-3.5 pb-4 sm:px-6 sm:pb-5">
					{@render actions()}
				</footer>
			{/if}
		</div>
	</div>
{/if}
