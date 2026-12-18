<script lang="ts" generics="V extends string">
	// Seaow Design System segmented pill control.
	let {
		value,
		options,
		label,
		onchange
	}: { value: V; options: { id: V; label: string }[]; label: string; onchange: (v: V) => void } = $props();
	let group = $state<HTMLDivElement>();
	const activeIndex = $derived(Math.max(0, options.findIndex((option) => option.id === value)));

	function key(e: KeyboardEvent, index: number) {
		if (e.defaultPrevented || e.isComposing || e.altKey || e.ctrlKey || e.metaKey || options.length === 0) return;
		let next: number;
		if (e.key === 'ArrowRight' || e.key === 'ArrowDown') next = (index + 1) % options.length;
		else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') next = (index - 1 + options.length) % options.length;
		else if (e.key === 'Home') next = 0;
		else if (e.key === 'End') next = options.length - 1;
		else return;
		e.preventDefault();
		e.stopPropagation();
		group?.querySelectorAll<HTMLButtonElement>('[role="radio"]')[next]?.focus({ preventScroll: true });
		if (next !== index) onchange(options[next].id);
	}
</script>

<div
	bind:this={group}
	role="radiogroup"
	aria-label={label}
	class="inline-flex min-h-10 max-w-full flex-wrap items-center justify-center gap-0.5 rounded-full border border-on-surface/10 bg-surface-container-low/90 p-1 shadow-[inset_0_1px_2px_rgb(0_0_0/0.14)] dark:shadow-[inset_0_1px_2px_rgb(0_0_0/0.25)]"
>
	{#each options as o, index (o.id)}
		{@const on = o.id === value}
		<button
			type="button"
			role="radio"
			aria-checked={on}
			tabindex={index === activeIndex ? 0 : -1}
			onclick={() => onchange(o.id)}
			onkeydown={(e) => key(e, index)}
			class={[
				'seaow-touch-pill inline-flex min-w-0 max-w-full items-center justify-center rounded-full px-2.5 sm:px-3.5 py-1 text-center text-label-md sm:text-label-lg leading-tight transition-[background-color,color,box-shadow,transform] duration-250 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.02] active:scale-[0.95]',
				on
					? 'bg-primary text-on-primary font-semibold shadow-[0_2px_10px_-1px_color-mix(in_srgb,var(--accent)_45%,transparent),inset_0_1px_0_0_rgb(255_255_255/0.2)]'
					: 'text-on-surface-variant hover:text-on-surface'
			]}
		>
			<span class="truncate">{o.label}</span>
		</button>
	{/each}
</div>
