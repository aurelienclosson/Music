import { ui } from '#lib/shared/ui.svelte.ts';

/**
 * Mobile tactile press feedback manager.
 *
 * Android Chromium WebView delays or suppresses CSS `:active` states on quick taps inside
 * scrollable containers (`.gpu-scroll`). Delegating pointer press events onto interactive
 * targets and holding `data-mob-pressed="true"` for at least 100ms ensures every tap produces
 * crisp, immediate Apple-grade spring feedback across buttons, track rows, tabs, and cards.
 *
 * Scoped strictly to mobile (`ui.mobile`) and automatically respects `prefers-reduced-motion`.
 */

const PRESS_SELECTOR =
	'button:not(:disabled), a[href], [role="tab"], [role="button"]:not([aria-disabled="true"]), [data-mob-press]';

const MIN_HOLD_MS = 100;
const MOVE_CANCEL_PX = 10;

function resolveVisualTarget(raw: Element): HTMLElement | null {
	const interactive = raw.closest<HTMLElement>(PRESS_SELECTOR);
	if (!interactive || interactive.hasAttribute('data-no-mob-press')) return null;
	if (interactive instanceof HTMLButtonElement && interactive.disabled) return null;

	// Track row primary area -> animate the whole track row; inner icon buttons animate themselves.
	const trackRow = interactive.closest<HTMLElement>('[data-mobile-track-row]');
	if (trackRow && !interactive.closest('[data-mobile-track-actions]')) {
		return trackRow;
	}

	// Stretched card link (`after:inset-0`) inside a card -> animate the whole card; quick-play animates itself.
	const card = interactive.closest<HTMLElement>('[data-mob-card]');
	if (card && interactive.tagName === 'A') {
		return card;
	}

	return interactive;
}

export function initMobileTactileFeedback(): () => void {
	if (typeof window === 'undefined' || typeof document === 'undefined') {
		return () => {};
	}

	let activeEl: HTMLElement | null = null;
	let activePointerId: number | null = null;
	let pressedAt = 0;
	let startX = 0;
	let startY = 0;
	let releaseTimer: ReturnType<typeof setTimeout> | null = null;

	function clearReleaseTimer() {
		if (releaseTimer !== null) {
			clearTimeout(releaseTimer);
			releaseTimer = null;
		}
	}

	function clearNow(el: HTMLElement | null) {
		if (el) {
			el.removeAttribute('data-mob-pressed');
		}
		if (el === activeEl) {
			activeEl = null;
			activePointerId = null;
		}
	}

	function release(immediate = false) {
		clearReleaseTimer();
		const target = activeEl;
		if (!target) return;
		activePointerId = null;
		if (immediate) {
			clearNow(target);
			return;
		}
		const remaining = MIN_HOLD_MS - (performance.now() - pressedAt);
		if (remaining <= 0) {
			clearNow(target);
		} else {
			releaseTimer = setTimeout(() => {
				releaseTimer = null;
				clearNow(target);
			}, remaining);
		}
	}

	function onPointerDown(e: PointerEvent) {
		if (!ui.mobile) return;
		if (!e.isPrimary) return;
		if (e.pointerType === 'mouse' && e.button !== 0) return;
		const raw = e.target;
		if (!(raw instanceof Element)) return;
		const target = resolveVisualTarget(raw);
		if (!target) return;

		clearReleaseTimer();
		if (activeEl && activeEl !== target) {
			activeEl.removeAttribute('data-mob-pressed');
		}
		activeEl = target;
		activePointerId = e.pointerId;
		pressedAt = performance.now();
		startX = e.clientX;
		startY = e.clientY;
		target.setAttribute('data-mob-pressed', 'true');
	}

	function onPointerMove(e: PointerEvent) {
		if (!activeEl || activePointerId !== e.pointerId) return;
		if (Math.abs(e.clientX - startX) > MOVE_CANCEL_PX || Math.abs(e.clientY - startY) > MOVE_CANCEL_PX) {
			release(true);
		}
	}

	function onPointerUp(e: PointerEvent) {
		if (!activeEl || activePointerId !== e.pointerId) return;
		release(false);
	}

	function onPointerCancel(e: PointerEvent) {
		if (!activeEl || activePointerId !== e.pointerId) return;
		release(true);
	}

	function onScroll() {
		if (activeEl) release(true);
	}

	window.addEventListener('pointerdown', onPointerDown, { capture: true, passive: true });
	window.addEventListener('pointermove', onPointerMove, { capture: true, passive: true });
	window.addEventListener('pointerup', onPointerUp, { capture: true, passive: true });
	window.addEventListener('pointercancel', onPointerCancel, { capture: true, passive: true });
	window.addEventListener('scroll', onScroll, { capture: true, passive: true });

	return () => {
		clearReleaseTimer();
		clearNow(activeEl);
		window.removeEventListener('pointerdown', onPointerDown, { capture: true });
		window.removeEventListener('pointermove', onPointerMove, { capture: true });
		window.removeEventListener('pointerup', onPointerUp, { capture: true });
		window.removeEventListener('pointercancel', onPointerCancel, { capture: true });
		window.removeEventListener('scroll', onScroll, { capture: true });
	};
}
