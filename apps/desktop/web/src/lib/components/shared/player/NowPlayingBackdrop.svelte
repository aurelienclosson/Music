<!--
  Atmospheric backdrop layer for the expanded Now Playing surface.
  Renders full-bleed artwork or blurred scrims on Mobile (Portrait/Landscape/Lyrics/Queue)
  and blurred artwork with dual hue radial washes on Desktop (Nocturne & Daylight).
-->
<script lang="ts">
	import type { Track } from '#lib/shared/mock.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { mobileDark } from '#lib/mobile/darkMode.svelte.ts';
	import { immersiveColors } from '#lib/mobile/immersive.ts';

	let {
		cur,
		heroCoverUrl,
		isMobileDevice,
		isMobileLandscape,
		mobileView,
		docked,
		heroFailed = $bindable(false)
	}: {
		cur: Track;
		heroCoverUrl: string;
		isMobileDevice: boolean;
		isMobileLandscape: boolean;
		mobileView: 'player' | 'next' | 'lyrics';
		docked: boolean;
		heroFailed: boolean;
	} = $props();

	const imm = $derived(immersiveColors(cur.hue ?? 240, mobileDark.dark));
</script>

{#if isMobileDevice}
	<div class="pointer-events-none absolute inset-0" style:background={imm.base}>
		{#if !isMobileLandscape && mobileView === 'player' && !docked}
			<div class="absolute inset-x-0 top-0 h-[72%] overflow-hidden" style:background={imm.fallbackArtBg}>
				{#key cur.id}
					{#if heroCoverUrl && !heroFailed}
						<img
							src={heroCoverUrl}
							alt=""
							draggable="false"
							onerror={() => (heroFailed = true)}
							class="mob-cover-in size-full object-cover object-center transition-transform duration-500 ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none {player.playing ? 'scale-100' : 'scale-[1.03]'}"
						/>
					{/if}
				{/key}
			</div>
			<div class="absolute inset-0" style:background={imm.playerScrim}></div>
		{:else}
			<div class="absolute inset-0 overflow-hidden" style:background={imm.fallbackArtBg}>
				{#if heroCoverUrl && !heroFailed}
					<img
						src={heroCoverUrl}
						alt=""
						draggable="false"
						onerror={() => (heroFailed = true)}
						class="size-full scale-115 object-cover blur-3xl opacity-60"
					/>
				{/if}
			</div>
			<div
				class="absolute inset-0"
				style:background={mobileView === 'lyrics' ? imm.lyricsScrim : imm.queueScrim}
			></div>
		{/if}
	</div>
{:else}
	<!-- Atmospheric blurred artwork & hue wash (Desktop Nocturne & Daylight) -->
	<div class="pointer-events-none absolute inset-0 overflow-hidden bg-surface">
		{#if heroCoverUrl && !heroFailed}
			<img
				src={heroCoverUrl}
				alt=""
				draggable="false"
				onerror={() => (heroFailed = true)}
				class="size-full scale-115 object-cover blur-3xl opacity-22 dark:opacity-38 transition-opacity duration-700"
			/>
		{/if}
		<div
			class="absolute inset-0 transition-[background] duration-700"
			style="background: radial-gradient(960px 640px at 26% 32%, hsl({cur.hue} 70% 44% / 0.24), transparent 72%), radial-gradient(760px 520px at 84% 78%, hsl({(cur.hue + 38) % 360} 62% 36% / 0.16), transparent 72%)"
		></div>
		<div class="absolute inset-0 bg-surface/82 dark:bg-[#0a0a0e]/76"></div>
	</div>
{/if}
