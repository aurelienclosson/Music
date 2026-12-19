<!--
  Living, full-bleed multi-layer animated cover wallpaper for the expanded Now Playing surface
  across both Desktop and Mobile (Nocturne & Daylight).
  Upgrades artwork to `1200x1200` HD via `hiResCover` and composites a `blur(58px) saturate(1.5)`
  full-bleed wash with two organic counter-drifting GPU color orbs (`24s` & `31s` infinite alternate),
  automatically paused when `!player.playing` or `prefers-reduced-motion: reduce`.
-->
<script lang="ts">
	import { hiResCover } from '#lib/shared/catalog.ts';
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

	const hue = $derived(cur.hue ?? 240);
	const accentHue = $derived((hue + 42) % 360);
	const imm = $derived(immersiveColors(hue, mobileDark.dark));
	const hdCoverUrl = $derived(hiResCover(heroCoverUrl || cur.cover, 1200) || heroCoverUrl || '');
	const mobileScrim = $derived(
		!isMobileLandscape && mobileView === 'player' && !docked
			? imm.playerScrim
			: mobileView === 'lyrics'
				? imm.lyricsScrim
				: imm.queueScrim
	);
</script>

<div
	data-nowplaying-wallpaper
	data-playing={player.playing ? 'true' : 'false'}
	class={[
		'np-wallpaper pointer-events-none absolute inset-0 overflow-hidden',
		!isMobileDevice && 'bg-surface'
	]}
	style:background={isMobileDevice ? imm.base : undefined}
>
	<!-- Base hue atmosphere fallback & color anchor -->
	<div
		class="absolute inset-0 transition-[background] duration-700"
		style:background={isMobileDevice
			? imm.fallbackArtBg
			: `radial-gradient(120% 95% at 22% 24%, hsl(${hue} 74% 46% / 0.28), transparent 72%), radial-gradient(110% 90% at 84% 80%, hsl(${accentHue} 68% 38% / 0.22), transparent 74%)`}
	></div>

	<!-- Primary full-bleed HD cover wash (`blur(58px) saturate(1.5)`) -->
	{#key cur.id}
		{#if hdCoverUrl && !heroFailed}
			<img
				src={hdCoverUrl}
				alt=""
				decoding="async"
				draggable="false"
				onerror={() => (heroFailed = true)}
				class={[
					'np-wash absolute -inset-[12%] h-[124%] w-[124%] max-w-none object-cover transition-opacity duration-700',
					isMobileDevice ? 'opacity-72' : 'opacity-42 dark:opacity-56'
				]}
			/>
		{/if}
	{/key}

	<!-- Slow counter-drifting ambient color orb A (`24s`) -->
	<div
		class={[
			'np-orb-a absolute -top-[18%] -left-[14%] h-[78%] w-[74%] rounded-full',
			isMobileDevice ? 'opacity-65' : 'opacity-44 dark:opacity-54'
		]}
		style:background={`radial-gradient(circle at 42% 42%, hsl(${hue} 82% 52% / 0.52), hsl(${(hue + 18) % 360} 72% 42% / 0.22) 48%, transparent 74%)`}
	>
		{#if hdCoverUrl && !heroFailed}
			<img
				src={hdCoverUrl}
				alt=""
				decoding="async"
				draggable="false"
				class="np-orb-img size-full rounded-full object-cover opacity-70"
			/>
		{/if}
	</div>

	<!-- Slow counter-drifting ambient color orb B (`31s`) -->
	<div
		class={[
			'np-orb-b absolute -right-[14%] -bottom-[20%] h-[80%] w-[76%] rounded-full',
			isMobileDevice ? 'opacity-58' : 'opacity-38 dark:opacity-48'
		]}
		style:background={`radial-gradient(circle at 58% 58%, hsl(${accentHue} 76% 48% / 0.46), hsl(${(hue + 320) % 360} 68% 38% / 0.2) 50%, transparent 75%)`}
	>
		{#if hdCoverUrl && !heroFailed}
			<img
				src={hdCoverUrl}
				alt=""
				decoding="async"
				draggable="false"
				class="np-orb-img size-full rounded-full object-cover opacity-65"
			/>
		{/if}
	</div>

	<!-- Seamless full-bleed atmospheric readability veil (zero hard seams in Nocturne or Daylight) -->
	{#if isMobileDevice}
		<div class="absolute inset-0 transition-[background] duration-500" style:background={mobileScrim}></div>
	{:else}
		<div class="absolute inset-0 bg-surface/68 dark:bg-[#09090d]/62"></div>
	{/if}
</div>

<style>
	.np-wash {
		filter: blur(58px) saturate(1.5);
		transform: translate3d(0, 0, 0) scale(1.08);
		will-change: transform;
	}

	.np-orb-img {
		filter: blur(68px) saturate(1.6);
	}

	.np-orb-a {
		filter: blur(44px);
		will-change: transform;
		animation: np-drift-a 24s ease-in-out infinite alternate;
	}

	.np-orb-b {
		filter: blur(48px);
		will-change: transform;
		animation: np-drift-b 31s ease-in-out infinite alternate;
	}

	.np-wallpaper[data-playing='false'] .np-orb-a,
	.np-wallpaper[data-playing='false'] .np-orb-b {
		animation-play-state: paused;
	}

	@keyframes np-drift-a {
		0% {
			transform: translate3d(-4%, -3%, 0) scale(1.04) rotate(-4deg);
		}
		100% {
			transform: translate3d(8%, 7%, 0) scale(1.18) rotate(6deg);
		}
	}

	@keyframes np-drift-b {
		0% {
			transform: translate3d(5%, 4%, 0) scale(1.14) rotate(5deg);
		}
		100% {
			transform: translate3d(-8%, -7%, 0) scale(1.03) rotate(-6deg);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.np-orb-a,
		.np-orb-b {
			animation: none !important;
			transform: translate3d(0, 0, 0) scale(1.05);
		}
	}
</style>
