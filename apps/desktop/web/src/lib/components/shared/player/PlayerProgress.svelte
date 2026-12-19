<!--
  Playback progress scrubber shared between Desktop Dock Player and Android player chrome.
  Decouples 250ms elapsed ticks from parent transport bars and renders the living sinusoidal
  PixelWave waveform (`1:42 ~~~|─── 3:54`) on Desktop (Penpot N01 v3 / D01 v3).
-->
<script lang="ts">
	import PixelWaveProgress from '#lib/components/mobile/ui/PixelWaveProgress.svelte';
	import MobileSlider from '#lib/components/mobile/ui/MobileSlider.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { fmt } from '#lib/shared/mock.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';

	let preview = $state<number | null>(null);
	const currentPos = $derived(preview ?? player.elapsed);
	$effect(() => {
		player.current?.id;
		preview = null;
	});
</script>

<div class="flex w-full items-center gap-2 text-[10.5px] font-medium text-on-surface-variant tabular-nums">
	<span class="w-8 shrink-0 text-right">{fmt(currentPos)}</span>
	{#if isAndroid}
		{#key player.current?.id}
			<MobileSlider
				class="flex-1"
				label={t('player.position')}
				value={player.elapsed}
				max={player.length}
				keyboardStep={5}
				disabled={player.loading || !player.current}
				bind:preview
				formatValue={(value) => `${fmt(value)} / ${fmt(player.length)}`}
				onchange={(v) => player.seek(v)}
			/>
		{/key}
	{:else}
		<PixelWaveProgress
			variant="scrubber"
			slim
			class="min-w-0 flex-1"
			label={t('player.position')}
			value={player.elapsed}
			max={player.length}
			playing={player.playing && !player.loading && !player.buffering}
			disabled={!player.current || player.length <= 0}
			onpreview={(v) => (preview = v)}
			onchange={(v) => player.seek(v)}
		/>
	{/if}
	<span class="w-8 shrink-0">{player.length ? fmt(player.length) : '0:00'}</span>
</div>
