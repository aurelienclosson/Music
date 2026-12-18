<script lang="ts">
	import type { Snippet } from 'svelte';

	// Seaow Nocturne filter pill: rounded capsule with top specular edge and glowing active state.
	let {
		selected = false,
		label,
		role,
		onclick,
		class: cls = '',
		icon,
		children
	}: {
		selected?: boolean;
		/** Accessible name, when the visible text is not enough. */
		label?: string;
		role?: 'tab' | 'button';
		onclick?: (e: MouseEvent) => void;
		class?: string;
		icon?: Snippet;
		children: Snippet;
	} = $props();
</script>

<button
	type="button"
	role={role === 'tab' ? 'tab' : undefined}
	aria-selected={role === 'tab' ? selected : undefined}
	aria-pressed={role === 'tab' ? undefined : selected}
	aria-label={label}
	{onclick}
	class={[
		'inline-flex h-8.5 shrink-0 items-center gap-2 rounded-full px-4 text-label-lg whitespace-nowrap transition-[transform,background-color,border-color,color,box-shadow] duration-250 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:-translate-y-[1px] hover:scale-[1.03] active:translate-y-0 active:scale-[0.95]',
		selected
			? 'bg-primary text-on-primary font-semibold shadow-[0_4px_14px_-2px_color-mix(in_srgb,var(--accent)_45%,transparent),inset_0_1px_0_0_rgb(255_255_255/0.22)]'
			: 'border border-on-surface/10 bg-surface-container-high/65 text-on-surface-variant hover:border-on-surface/20 hover:bg-surface-container-highest/80 hover:text-on-surface',
		cls
	]}
>
	{#if icon}{@render icon()}{/if}
	{@render children()}
</button>
