import { cubicOut } from 'svelte/easing';
import { fly, type TransitionConfig } from 'svelte/transition';

type PlayerRevealOptions = { mobile: boolean; surface: 'expanded' | 'lyrics' };

/** Keep the dock as the visual anchor, without animating layout or delaying controls. */
export function playerReveal(node: HTMLElement, { mobile, surface }: PlayerRevealOptions): TransitionConfig {
	if (typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches) {
		return { duration: 0 };
	}
	// The shared player also owns Android/car mode; retain its current sheet motion.
	if (mobile) {
		return surface === 'expanded'
			? fly(node, { y: 40, duration: 350, easing: cubicOut, opacity: 0 })
			: { duration: 0 };
	}
	return fly(node, {
		y: surface === 'expanded' ? 12 : 6,
		duration: surface === 'expanded' ? 180 : 140,
		easing: cubicOut,
		opacity: 0
	});
}
