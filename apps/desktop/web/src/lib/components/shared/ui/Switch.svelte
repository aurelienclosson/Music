<script lang="ts">
	import { isAndroid } from '#lib/shared/settings.ts';
	// Seaow Design System capsule switch.
	let { checked, label, onchange }: { checked: boolean; label: string; onchange: (on: boolean) => void } = $props();
</script>

{#if isAndroid}
	<button
		type="button"
		role="switch"
		aria-checked={checked}
		aria-label={label}
		onclick={() => onchange(!checked)}
		class="group inline-flex h-11 w-13 shrink-0 cursor-pointer items-center justify-center rounded-full focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
	>
		<span class={[
			'pointer-events-none inline-flex h-7 w-12 items-center rounded-full border p-0.5 transition-[background-color,border-color] duration-200',
			checked ? 'border-primary/40 bg-primary' : 'border-on-surface/15 bg-surface-container-highest/90'
		]}>
			<span class={['block size-5.5 rounded-full bg-white shadow-[0_1px_3px_rgb(0_0_0/0.35)] transition-transform duration-200', checked ? 'translate-x-5' : 'translate-x-0']}></span>
		</span>
	</button>
{:else}
<button
	type="button"
	role="switch"
	aria-checked={checked}
	aria-label={label}
	onclick={() => onchange(!checked)}
	class={[
		'group relative inline-flex h-7 w-12 shrink-0 cursor-pointer items-center rounded-full border p-0.5 transition-[background-color,border-color,box-shadow,transform] duration-250 ease-[cubic-bezier(0.34,1.45,0.64,1)] active:scale-95 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary',
		checked
			? 'border-primary/40 bg-primary shadow-[0_0_14px_-2px_color-mix(in_srgb,var(--accent)_50%,transparent)]'
			: 'border-on-surface/15 bg-surface-container-highest/90 hover:border-on-surface/25'
	]}
>
	<span
		class={[
			'pointer-events-none block size-5.5 rounded-full bg-white shadow-[0_1px_3px_rgb(0_0_0/0.35)] transition-transform duration-300 ease-[cubic-bezier(0.34,1.45,0.64,1)] group-active:scale-90',
			checked ? 'translate-x-5' : 'translate-x-0'
		]}
	></span>
</button>
{/if}
