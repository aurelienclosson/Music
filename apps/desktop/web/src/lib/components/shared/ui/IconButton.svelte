<script lang="ts">
	import type { Snippet } from 'svelte';

	// Shared icon target with separate visual selection and accessible toggle/disclosure states.
	let {
		label,
		href,
		active = false,
		variant = 'standard',
		disabled = false,
		haspopup,
		pressed,
		expanded,
		controls,
		onclick,
		class: cls = '',
		children
	}: {
		label: string;
		href?: string;
		active?: boolean;
		variant?: 'standard' | 'filled' | 'tonal' | 'outlined';
		disabled?: boolean;
		/** The button opens a menu. */
		haspopup?: boolean | 'menu' | 'dialog';
		/** Explicit aria-pressed for a toggle (so that alse is announced); by default it follows ctive, when true. */
		pressed?: boolean;
		expanded?: boolean;
		controls?: string;
		onclick?: (e: MouseEvent) => void;
		class?: string;
		children: Snippet;
	} = $props();

	const look = $derived(
		{
			standard: active ? 'bg-primary/15 text-primary' : 'text-on-surface-variant',
			filled: active ? 'bg-primary text-on-primary' : 'bg-surface-container-highest text-primary',
			tonal: active ? 'bg-secondary-container text-on-secondary-container' : 'bg-surface-container-highest text-on-surface-variant',
			outlined: active ? 'bg-inverse-surface text-inverse-on-surface' : 'border border-outline text-on-surface-variant'
		}[variant]
	);
	// A caller that gives its own `size-*` gets that size, not the 40 px.
	const base = $derived([
		'state inline-flex shrink-0 items-center justify-center rounded-full transition-[transform,background-color,border-color,color,box-shadow] duration-250 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.06] active:scale-[0.92] disabled:pointer-events-none disabled:opacity-38',
		/(^|\s)size-/.test(cls) ? '' : 'size-10',
		look
	]);
</script>

{#if href}
	<a {href} aria-label={label} title={label} class={[base, cls]}>
		{@render children()}
	</a>
{:else}
	<button type="button" aria-label={label} aria-pressed={pressed ?? (active || undefined)} aria-expanded={expanded} aria-controls={controls} aria-haspopup={haspopup === true ? 'menu' : haspopup || undefined} title={label} {disabled} {onclick} class={[base, cls]}>
		{@render children()}
	</button>
{/if}
