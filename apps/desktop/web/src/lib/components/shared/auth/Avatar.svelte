<script lang="ts">
	// Sleek circular avatar with subtle top specular border.
	let {
		letter,
		src = null,
		class: klass = 'size-9 text-sm'
	}: { letter: string; src?: string | null; ring?: boolean; gap?: string; class?: string } = $props();
</script>

<span class={['relative grid shrink-0 place-items-center overflow-hidden rounded-full ring-1 ring-on-surface/15 shadow-sm', klass]}>
	{#if src}
		<img {src} alt="" referrerpolicy="no-referrer" class="size-full rounded-full object-cover" />
	{:else}
		<span class="grid size-full place-items-center rounded-full bg-gradient-to-br from-primary/30 via-primary/18 to-secondary/30 font-semibold text-on-surface">
			{letter}
		</span>
	{/if}
</span>
