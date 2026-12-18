<script lang="ts">
	import type { ClassValue } from 'svelte/elements';

	let {
		kind,
		size = 20,
		class: className = undefined
	}: {
		kind: 'download-done' | 'download-idle' | 'playlist-done' | 'list-plus';
		size?: number;
		class?: ClassValue;
	} = $props();
</script>

{#if kind === 'download-done'}
	<!-- Unified Seaow download-done icon: ↓✓ in green $accent-success with solid green circular badge + white checkmark -->
	<svg
		xmlns="http://www.w3.org/2000/svg"
		width={size}
		height={size}
		viewBox="0 0 24 24"
		fill="none"
		class={['inline-block flex-none', className]}
		aria-hidden="true"
	>
		<path
			d="M11 3.75v9.75m0 0-3.5-3.5m3.5 3.5 3.5-3.5M4.5 16.5v1.75A1.75 1.75 0 0 0 6.25 20h6.25"
			stroke="var(--mob-accent-success, var(--seaow-color-success, #22c55e))"
			stroke-width="2.1"
			stroke-linecap="round"
			stroke-linejoin="round"
		/>
		<circle cx="17.5" cy="17.5" r="5.5" fill="var(--mob-accent-success, var(--seaow-color-success, #22c55e))" />
		<path
			d="M15.1 17.55l1.65 1.65 3.25-3.4"
			stroke="#ffffff"
			stroke-width="2"
			stroke-linecap="round"
			stroke-linejoin="round"
		/>
	</svg>
{:else if kind === 'download-idle'}
	<svg
		xmlns="http://www.w3.org/2000/svg"
		width={size}
		height={size}
		viewBox="0 0 24 24"
		fill="none"
		class={['inline-block flex-none', className]}
		aria-hidden="true"
	>
		<path
			d="M12 4v10.5m0 0-3.75-3.75M12 14.5l3.75-3.75M5 17.5v1.25A1.75 1.75 0 0 0 6.75 20.5h10.5A1.75 1.75 0 0 0 19 18.75V17.5"
			stroke="currentColor"
			stroke-width="2.1"
			stroke-linecap="round"
			stroke-linejoin="round"
		/>
	</svg>
{:else if kind === 'playlist-done'}
	<!-- Unified Seaow playlist-done icon: ≣✓ in green $accent-success with solid green circular badge + white checkmark -->
	<svg
		xmlns="http://www.w3.org/2000/svg"
		width={size}
		height={size}
		viewBox="0 0 24 24"
		fill="none"
		class={['inline-block flex-none', className]}
		aria-hidden="true"
	>
		<path
			d="M3.75 6.5h14.5M3.75 11.5h11.5M3.75 16.5h7.5"
			stroke="var(--mob-accent-success, var(--seaow-color-success, #22c55e))"
			stroke-width="2.15"
			stroke-linecap="round"
		/>
		<circle cx="17.5" cy="17.25" r="5.5" fill="var(--mob-accent-success, var(--seaow-color-success, #22c55e))" />
		<path
			d="M15.1 17.3l1.65 1.65 3.25-3.4"
			stroke="#ffffff"
			stroke-width="2"
			stroke-linecap="round"
			stroke-linejoin="round"
		/>
	</svg>
{:else}
	<!-- Neutral list-plus (≣+) icon -->
	<svg
		xmlns="http://www.w3.org/2000/svg"
		width={size}
		height={size}
		viewBox="0 0 24 24"
		fill="none"
		class={['inline-block flex-none', className]}
		aria-hidden="true"
	>
		<path
			d="M3.75 6.5h15.5M3.75 11.5h15.5M3.75 16.5h8.75M17.5 13.75v6.5M14.25 17h6.5"
			stroke="currentColor"
			stroke-width="2.15"
			stroke-linecap="round"
		/>
	</svg>
{/if}
