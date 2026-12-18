<script lang="ts">
	// Decorative only: the containing action or status supplies its accessible name and value.
	let {
		percent = 0,
		size = 18,
		indeterminate = false,
		queued = false,
		class: klass = ''
	}: {
		percent?: number;
		size?: number;
		indeterminate?: boolean;
		queued?: boolean;
		class?: string;
	} = $props();

	const value = $derived(Number.isFinite(percent) ? Math.max(0, Math.min(100, percent)) : 0);
</script>

<svg
	width={size}
	height={size}
	viewBox="0 0 24 24"
	fill="none"
	stroke="currentColor"
	stroke-width="2"
	class={['progress-ring shrink-0', klass]}
	aria-hidden="true"
	focusable="false"
>
	<circle cx="12" cy="12" r="9" opacity={queued ? 0.5 : 0.2} />
	{#if queued}
		<path d="M12 7v5l3 2" stroke-linecap="round" stroke-linejoin="round" opacity="0.7" />
	{:else}
		<g class:indeterminate>
			<circle
				class="progress-value"
				cx="12"
				cy="12"
				r="9"
				pathLength="100"
				stroke-dasharray="{indeterminate ? 24 : value} 100"
				stroke-linecap="round"
				transform="rotate(-90 12 12)"
			/>
		</g>
	{/if}
</svg>

<style>
	.progress-value {
		transition: stroke-dasharray 120ms linear;
	}

	.indeterminate {
		transform-origin: 12px 12px;
		animation: progress-turn 900ms linear infinite;
	}

	@keyframes progress-turn {
		to { transform: rotate(360deg); }
	}

	@media (prefers-reduced-motion: reduce) {
		.progress-value { transition: none; }
		.indeterminate { animation: none; }
	}
</style>
