/**
 * Unified 60/120fps finger-tracking touch gesture engine for Seaow Music Mobile.
 *
 * Provides native-feeling spring physics:
 * - `swipeSheet`: drag-to-dismiss downward (and optional swipe-right back/collapse) on bottom sheets & Settings.
 * - `edgeBackSwipe`: horizontal left-edge swipe-right with live translation for secondary pages.
 *
 * Strictly mobile-friendly, respects `prefers-reduced-motion`, and never hijacks sliders, inputs,
 * or inner scrollable containers while scrolled past top.
 */

export interface SwipeSheetOptions {
	onClose: () => void;
	onSwipeRight?: () => boolean | void;
	/** Optional selector for the inner scrollable container (defaults to node itself or `.sheet-scroll`). */
	scrollSelector?: string;
	/** Distance threshold (px) to commit dismiss/back. Default: 96. */
	threshold?: number;
	/** Velocity threshold (px/ms) for quick flick commits. Default: 0.52. */
	velocityThreshold?: number;
	/** Set false to temporarily disable gestures. */
	enabled?: boolean;
}

export interface EdgeBackOptions {
	onBack: () => void;
	/** Edge activation zone width from left viewport edge (px). Default: 42. */
	edgeWidth?: number;
	/** Distance threshold (px) to commit navigation. Default: 84. */
	threshold?: number;
	enabled?: boolean;
}

const INTERACTIVE_BLOCK_SELECTOR =
	'input[type="range"], [role="slider"], [data-no-swipe], textarea, select';

const SPRING_EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';

function prefersReducedMotion(): boolean {
	return (
		typeof window !== 'undefined' &&
		typeof window.matchMedia === 'function' &&
		window.matchMedia('(prefers-reduced-motion: reduce)').matches
	);
}

function findScrollContainer(node: HTMLElement, selector?: string): HTMLElement {
	if (selector) {
		const found = node.querySelector<HTMLElement>(selector);
		if (found) return found;
	}
	if (node.classList.contains('sheet-scroll') || node.scrollHeight > node.clientHeight + 2) {
		return node;
	}
	return node.querySelector<HTMLElement>('.sheet-scroll, [data-sheet-scroll]') ?? node;
}

function getBackdropEl(node: HTMLElement): HTMLElement | null {
	const parent = node.parentElement;
	if (!parent) return null;
	if (parent.classList.contains('fixed') && parent.classList.contains('inset-0')) {
		return parent;
	}
	return null;
}

export function swipeSheet(node: HTMLElement, initialOptions: SwipeSheetOptions) {
	let opts = initialOptions;
	let touchId: number | null = null;
	let startX = 0;
	let startY = 0;
	let lastX = 0;
	let lastY = 0;
	let lastTime = 0;
	let velX = 0;
	let velY = 0;
	let axis: 'none' | 'down' | 'right' | 'ignored' = 'none';
	let startedInHandle = false;
	let scrollEl: HTMLElement | null = null;
	let closing = false;
	let resetTimer: ReturnType<typeof setTimeout> | null = null;

	function clearResetTimer() {
		if (resetTimer !== null) {
			clearTimeout(resetTimer);
			resetTimer = null;
		}
	}

	function clearInlineStyles() {
		node.style.transition = '';
		node.style.transform = '';
		node.style.willChange = '';
		const backdrop = getBackdropEl(node);
		if (backdrop) {
			backdrop.style.transition = '';
			backdrop.style.backgroundColor = '';
		}
	}

	function setBackdropProgress(progress: number) {
		const backdrop = getBackdropEl(node);
		if (!backdrop) return;
		const clamped = Math.max(0, Math.min(1, progress));
		const alphaScale = 1 - clamped * 0.72;
		backdrop.style.transition = 'none';
		backdrop.style.opacity = String(Math.max(0.18, alphaScale));
	}

	function restoreBackdrop(animate: boolean) {
		const backdrop = getBackdropEl(node);
		if (!backdrop) return;
		backdrop.style.transition = animate ? `opacity 240ms ${SPRING_EASE}` : '';
		backdrop.style.opacity = '';
	}

	function resetGesture(animate: boolean) {
		touchId = null;
		axis = 'none';
		scrollEl = null;
		if (!animate || prefersReducedMotion()) {
			clearInlineStyles();
			restoreBackdrop(false);
			return;
		}
		node.style.transition = `transform 260ms ${SPRING_EASE}`;
		node.style.transform = 'translate3d(0, 0, 0)';
		restoreBackdrop(true);
		clearResetTimer();
		resetTimer = setTimeout(() => {
			resetTimer = null;
			clearInlineStyles();
			restoreBackdrop(false);
		}, 270);
	}

	function commitClose(direction: 'down' | 'right') {
		if (closing) return;
		closing = true;
		touchId = null;
		axis = 'none';
		const reduced = prefersReducedMotion();
		if (reduced) {
			clearInlineStyles();
			restoreBackdrop(false);
			closing = false;
			if (direction === 'right' && opts.onSwipeRight) {
				opts.onSwipeRight();
			} else {
				opts.onClose();
			}
			return;
		}
		if (direction === 'right' && opts.onSwipeRight) {
			// Let caller decide whether swipe-right collapses a sub-section (returns true) or closes the whole sheet.
			const handledInternally = opts.onSwipeRight();
			if (handledInternally === true) {
				node.style.transition = `transform 240ms ${SPRING_EASE}`;
				node.style.transform = 'translate3d(0, 0, 0)';
				restoreBackdrop(true);
				clearResetTimer();
				resetTimer = setTimeout(() => {
					resetTimer = null;
					clearInlineStyles();
					restoreBackdrop(false);
					closing = false;
				}, 250);
				return;
			}
		}
		const targetTransform = direction === 'down' ? 'translate3d(0, 100%, 0)' : 'translate3d(100%, 0, 0)';
		node.style.transition = `transform 200ms ${SPRING_EASE}`;
		node.style.transform = targetTransform;
		const backdrop = getBackdropEl(node);
		if (backdrop) {
			backdrop.style.transition = `opacity 180ms ease-out`;
			backdrop.style.opacity = '0';
		}
		clearResetTimer();
		resetTimer = setTimeout(() => {
			resetTimer = null;
			closing = false;
			opts.onClose();
		}, 175);
	}

	function onTouchStart(e: TouchEvent) {
		if (opts.enabled === false || closing || e.touches.length !== 1) return;
		const target = e.target as HTMLElement | null;
		if (target?.closest(INTERACTIVE_BLOCK_SELECTOR)) return;
		// Allow editing inside text inputs unless user explicitly drags from the sheet header/handle.
		const inHandle = Boolean(target?.closest('[data-sheet-handle]'));
		if (!inHandle && target?.closest('input')) return;

		clearResetTimer();
		const touch = e.touches[0];
		const rect = node.getBoundingClientRect();
		touchId = touch.identifier;
		startX = touch.clientX;
		startY = touch.clientY;
		lastX = startX;
		lastY = startY;
		lastTime = performance.now();
		velX = 0;
		velY = 0;
		axis = 'none';
		startedInHandle = inHandle || touch.clientY - rect.top <= 72;
		scrollEl = findScrollContainer(node, opts.scrollSelector);
	}

	function onTouchMove(e: TouchEvent) {
		if (touchId === null || closing) return;
		const touch = Array.from(e.touches).find((t) => t.identifier === touchId);
		if (!touch) return;

		const now = performance.now();
		const dt = Math.max(1, now - lastTime);
		const dx = touch.clientX - startX;
		const dy = touch.clientY - startY;
		velX = (touch.clientX - lastX) / dt;
		velY = (touch.clientY - lastY) / dt;
		lastX = touch.clientX;
		lastY = touch.clientY;
		lastTime = now;

		if (axis === 'ignored') return;

		if (axis === 'none') {
			const absX = Math.abs(dx);
			const absY = Math.abs(dy);
			if (absX < 8 && absY < 8) return;

			if (opts.onSwipeRight && dx > 10 && absX > absY * 1.25) {
				// Do not hijack horizontal scrollers inside sheets (e.g. EQ preset pill strip)
				const target = e.target as HTMLElement | null;
				const hScroll = target?.closest<HTMLElement>('.overflow-x-auto');
				if (hScroll && hScroll.scrollLeft > 2) {
					axis = 'ignored';
					return;
				}
				axis = 'right';
				node.style.willChange = 'transform';
				node.style.transition = 'none';
			} else if (dy > 8 && absY > absX * 1.1) {
				const atTop = (scrollEl?.scrollTop ?? 0) <= 2;
				if (!startedInHandle && !atTop) {
					axis = 'ignored';
					return;
				}
				axis = 'down';
				node.style.willChange = 'transform';
				node.style.transition = 'none';
			} else {
				axis = 'ignored';
				return;
			}
		}

		if (axis === 'down') {
			if (e.cancelable) e.preventDefault();
			const offsetY = dy >= 0 ? dy : dy * 0.16;
			node.style.transform = `translate3d(0, ${offsetY.toFixed(1)}px, 0)`;
			setBackdropProgress(Math.max(0, dy) / Math.max(220, node.offsetHeight * 0.6));
		} else if (axis === 'right') {
			if (e.cancelable) e.preventDefault();
			const offsetX = dx >= 0 ? dx * 0.9 : dx * 0.14;
			node.style.transform = `translate3d(${offsetX.toFixed(1)}px, 0, 0)`;
			setBackdropProgress(Math.max(0, dx) / Math.max(240, node.offsetWidth * 0.72));
		}
	}

	function onTouchEnd(e: TouchEvent) {
		if (touchId === null || closing) return;
		const changed = Array.from(e.changedTouches).find((t) => t.identifier === touchId);
		if (!changed) return;

		const dx = changed.clientX - startX;
		const dy = changed.clientY - startY;
		const threshold = opts.threshold ?? 92;
		const velThreshold = opts.velocityThreshold ?? 0.52;

		if (axis === 'down') {
			if (dy >= threshold || (dy > 32 && velY >= velThreshold)) {
				commitClose('down');
			} else {
				resetGesture(true);
			}
		} else if (axis === 'right') {
			if (dx >= Math.min(threshold, 84) || (dx > 28 && velX >= velThreshold)) {
				commitClose('right');
			} else {
				resetGesture(true);
			}
		} else {
			touchId = null;
			axis = 'none';
		}
	}

	function onTouchCancel() {
		if (touchId !== null) resetGesture(true);
	}

	node.addEventListener('touchstart', onTouchStart, { passive: true });
	node.addEventListener('touchmove', onTouchMove, { passive: false });
	node.addEventListener('touchend', onTouchEnd, { passive: true });
	node.addEventListener('touchcancel', onTouchCancel, { passive: true });

	return {
		update(next: SwipeSheetOptions) {
			opts = next;
		},
		destroy() {
			clearResetTimer();
			node.removeEventListener('touchstart', onTouchStart);
			node.removeEventListener('touchmove', onTouchMove);
			node.removeEventListener('touchend', onTouchEnd);
			node.removeEventListener('touchcancel', onTouchCancel);
		}
	};
}

export function edgeBackSwipe(node: HTMLElement, initialOptions: EdgeBackOptions) {
	let opts = initialOptions;
	let touchId: number | null = null;
	let startX = 0;
	let startY = 0;
	let lastX = 0;
	let lastTime = 0;
	let velX = 0;
	let active = false;
	let ignored = false;
	let resetTimer: ReturnType<typeof setTimeout> | null = null;

	function clearTimer() {
		if (resetTimer !== null) {
			clearTimeout(resetTimer);
			resetTimer = null;
		}
	}

	function clearStyles() {
		node.style.transition = '';
		node.style.transform = '';
		node.style.opacity = '';
		node.style.willChange = '';
	}

	function snapBack() {
		touchId = null;
		active = false;
		if (prefersReducedMotion()) {
			clearStyles();
			return;
		}
		node.style.transition = `transform 240ms ${SPRING_EASE}, opacity 200ms ease`;
		node.style.transform = 'translate3d(0, 0, 0)';
		node.style.opacity = '1';
		clearTimer();
		resetTimer = setTimeout(() => {
			resetTimer = null;
			clearStyles();
		}, 250);
	}

	function onTouchStart(e: TouchEvent) {
		if (opts.enabled === false || e.touches.length !== 1) return;
		const touch = e.touches[0];
		const edge = opts.edgeWidth ?? 44;
		if (touch.clientX > edge) return;
		const target = e.target as HTMLElement | null;
		if (target?.closest(INTERACTIVE_BLOCK_SELECTOR)) return;

		clearTimer();
		touchId = touch.identifier;
		startX = touch.clientX;
		startY = touch.clientY;
		lastX = startX;
		lastTime = performance.now();
		velX = 0;
		active = false;
		ignored = false;
	}

	function onTouchMove(e: TouchEvent) {
		if (touchId === null || ignored) return;
		const touch = Array.from(e.touches).find((t) => t.identifier === touchId);
		if (!touch) return;

		const now = performance.now();
		const dt = Math.max(1, now - lastTime);
		const dx = touch.clientX - startX;
		const dy = touch.clientY - startY;
		velX = (touch.clientX - lastX) / dt;
		lastX = touch.clientX;
		lastTime = now;

		if (!active) {
			if (Math.abs(dx) < 10 && Math.abs(dy) < 10) return;
			if (dx <= 8 || Math.abs(dy) > dx * 0.85) {
				ignored = true;
				return;
			}
			active = true;
			node.style.willChange = 'transform';
			node.style.transition = 'none';
		}

		if (e.cancelable) e.preventDefault();
		const shift = Math.max(0, dx * 0.85);
		const progress = Math.min(1, shift / Math.max(240, window.innerWidth * 0.75));
		node.style.transform = `translate3d(${shift.toFixed(1)}px, 0, 0)`;
		node.style.opacity = String(Math.max(0.65, 1 - progress * 0.35));
	}

	function onTouchEnd(e: TouchEvent) {
		if (touchId === null) return;
		const changed = Array.from(e.changedTouches).find((t) => t.identifier === touchId);
		if (!changed) return;

		const dx = changed.clientX - startX;
		const threshold = opts.threshold ?? 84;
		if (active && (dx >= threshold || (dx > 28 && velX >= 0.48))) {
			touchId = null;
			active = false;
			if (prefersReducedMotion()) {
				clearStyles();
				opts.onBack();
				return;
			}
			node.style.transition = `transform 180ms ${SPRING_EASE}, opacity 160ms ease-out`;
			node.style.transform = 'translate3d(42%, 0, 0)';
			node.style.opacity = '0';
			clearTimer();
			resetTimer = setTimeout(() => {
				resetTimer = null;
				clearStyles();
				opts.onBack();
			}, 160);
		} else if (active) {
			snapBack();
		} else {
			touchId = null;
		}
	}

	function onTouchCancel() {
		if (active) snapBack();
		else touchId = null;
	}

	node.addEventListener('touchstart', onTouchStart, { passive: true });
	node.addEventListener('touchmove', onTouchMove, { passive: false });
	node.addEventListener('touchend', onTouchEnd, { passive: true });
	node.addEventListener('touchcancel', onTouchCancel, { passive: true });

	return {
		update(next: EdgeBackOptions) {
			opts = next;
		},
		destroy() {
			clearTimer();
			node.removeEventListener('touchstart', onTouchStart);
			node.removeEventListener('touchmove', onTouchMove);
			node.removeEventListener('touchend', onTouchEnd);
			node.removeEventListener('touchcancel', onTouchCancel);
		}
	};
}
