<script lang="ts">
	import Slider from '#lib/components/shared/ui/Slider.svelte';
	import MobileSlider from '#lib/components/mobile/ui/MobileSlider.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { fmt } from '#lib/shared/mock.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	let preview = $state<number | null>(null);
	$effect(() => { if (isAndroid) { player.current?.id; preview = null; } });

	let {
		textClass = 'text-label-sm font-mono text-on-surface-variant tabular-nums shrink-0',
		sliderClass = 'flex-1 px-1',
		onseek
	}: {
		textClass?: string;
		sliderClass?: string;
		onseek?: () => void;
	} = $props();
</script>

<!-- Video Progress: Decoupled to isolate 250ms elapsed timer ticks from NowPlaying -->
<span class={textClass}>
	{fmt(isAndroid ? preview ?? player.elapsed : player.elapsed)} / {fmt(player.length)}
</span>

<div class={sliderClass}>
	{#if isAndroid}
		{#key player.current?.id}
			<MobileSlider label={t('player.position')} value={player.elapsed} max={player.length} step={0.5} keyboardStep={5} disabled={player.loading || !player.current} bind:preview formatValue={(value) => `${fmt(value)} / ${fmt(player.length)}`} onchange={(v) => { player.seek(v); onseek?.(); }} />
		{/key}
	{:else}
	<Slider
		label={t('player.position')}
		value={player.elapsed}
		max={player.length || 1}
		step={0.5}
		onchange={(v) => {
			player.seek(v);
			onseek?.();
		}}
	/>
	{/if}
</div>
