<!--
  Desktop v3 pure typographic tab bar with centered crimson active dot indicator.
  Enforces Penpot N01/D01/N02 editorial navigation without boxed SaaS pill chrome.
-->
<script lang="ts">
	export interface DesktopTabItem<T extends string = string> {
		id: T;
		label: string;
	}

	let {
		tabs,
		active,
		ariaLabel,
		onselect
	}: {
		tabs: DesktopTabItem[];
		active: string;
		ariaLabel: string;
		onselect: (id: string) => void;
	} = $props();
</script>

<div
	role="tablist"
	aria-label={ariaLabel}
	class="flex items-center gap-6 overflow-x-auto pb-1 no-scrollbar"
>
	{#each tabs as tab (tab.id)}
		{@const selected = active === tab.id}
		<button
			type="button"
			role="tab"
			aria-selected={selected}
			onclick={() => onselect(tab.id)}
			class={[
				'relative shrink-0 pb-2.5 text-[14px] leading-none tracking-[-0.01em] transition-colors duration-150 cursor-pointer outline-none focus-visible:text-on-surface',
				selected
					? 'font-bold text-on-surface'
					: 'font-medium text-on-surface-variant hover:text-on-surface'
			]}
		>
			<span>{tab.label}</span>
			{#if selected}
				<span
					aria-hidden="true"
					class="pointer-events-none absolute bottom-0 left-1/2 size-[5px] -translate-x-1/2 rounded-full bg-primary"
				></span>
			{/if}
		</button>
	{/each}
</div>
