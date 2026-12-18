<script lang="ts">
	import type { Snippet } from 'svelte';

	// Native Seaow Design System button.
	let {
		variant = 'filled',
		href,
		disabled = false,
		type = 'button',
		title,
		onclick,
		class: cls = '',
		icon,
		children
	}: {
		variant?: 'filled' | 'tonal' | 'outlined' | 'text' | 'elevated';
		href?: string;
		disabled?: boolean;
		type?: 'button' | 'submit';
		title?: string;
		onclick?: (e: MouseEvent) => void;
		class?: string;
		/** Leading icon. */
		icon?: Snippet;
		children: Snippet;
	} = $props();

	const variantClass = $derived(
		{
			filled:
				'bg-primary text-on-primary font-semibold shadow-[0_6px_18px_-3px_color-mix(in_srgb,var(--accent)_45%,transparent),inset_0_1px_0_0_rgb(255_255_255/0.22)] hover:brightness-110',
			tonal:
				'bg-surface-container-highest/85 text-on-surface font-medium border border-on-surface/10 shadow-[inset_0_1px_0_0_rgb(255_255_255/0.07)] hover:bg-surface-container-highest',
			outlined:
				'border border-on-surface/15 bg-on-surface/[0.03] text-on-surface font-medium hover:bg-on-surface/[0.08] hover:border-on-surface/25',
			text: 'text-on-surface-variant font-medium hover:text-on-surface hover:bg-on-surface/[0.07]',
			elevated:
				'bg-surface-container-high/90 text-on-surface font-medium border border-on-surface/12 shadow-elevation-2 backdrop-blur-md hover:bg-surface-container-highest'
		}[variant]
	);

	const baseClass = $derived([
		'inline-flex h-10 shrink-0 items-center justify-center gap-2 rounded-full text-label-lg whitespace-nowrap transition-[transform,filter,background-color,border-color,color,box-shadow] duration-250 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:-translate-y-[1px] hover:scale-[1.02] active:translate-y-0 active:scale-[0.96] disabled:pointer-events-none disabled:opacity-40 select-none',
		icon ? 'pl-4 pr-5' : 'px-5',
		variantClass,
		cls
	]);
</script>

{#if href}
	<a {href} {title} {onclick} aria-disabled={disabled || undefined} class={baseClass}>
		{#if icon}<span class="inline-flex shrink-0 items-center">{@render icon()}</span>{/if}
		{@render children()}
	</a>
{:else}
	<button {type} {title} {disabled} {onclick} class={baseClass}>
		{#if icon}<span class="inline-flex shrink-0 items-center">{@render icon()}</span>{/if}
		{@render children()}
	</button>
{/if}
