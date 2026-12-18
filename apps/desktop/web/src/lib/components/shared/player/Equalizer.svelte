<script lang="ts">
	// Three bouncing bars shown on the track that is currently playing.
	let { class: cls = '' }: { class?: string } = $props();
</script>

<span class={['flex h-3.5 items-end gap-[2px]', cls]} aria-hidden="true">
	{#each [0, 0.25, 0.5] as delay (delay)}
		<span
			class="w-[3px] origin-bottom rounded-full bg-current will-change-transform"
			style="height: 100%; animation: eq 0.9s ease-in-out {delay}s infinite"
		></span>
	{/each}
</span>
