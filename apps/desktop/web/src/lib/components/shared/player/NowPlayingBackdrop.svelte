<!--
  Living, full-bleed multi-layer animated cover wallpaper backdrop for the expanded Now Playing
  surface across both Desktop and Mobile (Nocturne & Daylight).
  Extracts real cover RGB colors (`topRgb`, `bottomRgb`, `vibrantRgb`, `darkCanvasRgb`, `lightCanvasRgb`)
  via `coverPalette.ts` so the entire expanded player swims seamlessly in the cover's exact color world.
-->
<script lang="ts">
	import { hiResCover } from '#lib/shared/catalog.ts';
	import {
		extractCoverPalette,
		getCachedCoverPalette,
		rgbCss,
		type CoverPalette
	} from '#lib/shared/coverPalette.ts';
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
	const imm = $derived(immersiveColors(hue, mobileDark.dark));
	const hdCoverUrl = $derived(hiResCover(heroCoverUrl || cur.cover, 1200) || heroCoverUrl || '');

	let extractedPalette = $state<CoverPalette | null>(null);
	const palette = $derived(extractedPalette ?? getCachedCoverPalette(hdCoverUrl, hue));

	$effect(() => {
		const target = hdCoverUrl;
		const fallbackH = hue;
		extractedPalette = getCachedCoverPalette(target, fallbackH);
		if (!target) return;
		let cancelled = false;
		void extractCoverPalette(target, fallbackH).then((extracted) => {
			if (!cancelled) extractedPalette = extracted;
		});
		return () => {
			cancelled = true;
		};
	});

	const canvasBase = $derived(
		rgbCss(mobileDark.dark ? palette.darkCanvasRgb : palette.lightCanvasRgb, 1)
	);
	const orbAColor = $derived(rgbCss(palette.vibrantRgb, mobileDark.dark ? 0.52 : 0.34));
	const orbBColor = $derived(rgbCss(palette.bottomRgb, mobileDark.dark ? 0.58 : 0.38));
	const topColor = $derived(rgbCss(palette.topRgb, mobileDark.dark ? 0.44 : 0.28));

	const mobileScrim = $derived(
		!isMobileLandscape && mobileView === 'player' && !docked
			? `linear-gradient(180deg, ${rgbCss(mobileDark.dark ? palette.darkCanvasRgb : palette.lightCanvasRgb, 0.28)} 0%, transparent 48%, ${rgbCss(mobileDark.dark ? palette.darkCanvasRgb : palette.lightCanvasRgb, 0.86)} 74%, ${canvasBase} 100%)`
			: mobileView === 'lyrics'
				? imm.lyricsScrim
				: imm.queueScrim
	);
</script>

<div
	data-nowplaying-wallpaper
	data-playing={player.playing && !player.loading && !player.buffering ? 'true' : 'false'}
	class="np-wallpaper pointer-events-none absolute inset-0 overflow-hidden transition-[background-color] duration-700"
	style:background-color={canvasBase}
>
	<!-- Live cover-extracted atmospheric color field -->
	<div
		class="absolute inset-0 transition-[background] duration-700"
		style:background={`radial-gradient(125% 95% at 22% 18%, ${topColor}, transparent 72%), radial-gradient(110% 90% at 78% 36%, ${orbAColor}, transparent 74%), radial-gradient(120% 95% at 50% 88%, ${orbBColor}, transparent 78%)`}
	></div>

	<!-- Primary full-bleed HD cover wash (`blur(54px) saturate(1.58)`) -->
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
					isMobileDevice ? 'opacity-68' : 'opacity-46 dark:opacity-58'
				]}
			/>
		{/if}
	{/key}

	<!-- Counter-flowing ambient color orb A (`15s`) -->
	<div
		class={[
			'np-orb-a absolute -top-[18%] -left-[14%] h-[78%] w-[74%] rounded-full',
			isMobileDevice ? 'opacity-66' : 'opacity-48 dark:opacity-58'
		]}
		style:background={`radial-gradient(circle at 42% 42%, ${orbAColor}, transparent 74%)`}
	>
		{#if hdCoverUrl && !heroFailed}
			<img
				src={hdCoverUrl}
				alt=""
				decoding="async"
				draggable="false"
				class="np-orb-img size-full rounded-full object-cover opacity-72"
			/>
		{/if}
	</div>

	<!-- Counter-flowing ambient color orb B (`19s`) -->
	<div
		class={[
			'np-orb-b absolute -right-[14%] -bottom-[20%] h-[80%] w-[76%] rounded-full',
			isMobileDevice ? 'opacity-60' : 'opacity-42 dark:opacity-52'
		]}
		style:background={`radial-gradient(circle at 58% 58%, ${orbBColor}, transparent 75%)`}
	>
		{#if hdCoverUrl && !heroFailed}
			<img
				src={hdCoverUrl}
				alt=""
				decoding="async"
				draggable="false"
				class="np-orb-img size-full rounded-full object-cover opacity-68"
			/>
		{/if}
	</div>

	<!-- Seamless full-bleed atmospheric readability veil (zero hard seams in Nocturne or Daylight) -->
	{#if isMobileDevice}
		<div class="absolute inset-0 transition-[background] duration-500" style:background={mobileScrim}></div>
	{:else}
		<div
			class="absolute inset-0 transition-[background] duration-700"
			style:background={`linear-gradient(90deg, ${rgbCss(mobileDark.dark ? palette.darkCanvasRgb : palette.lightCanvasRgb, 0.22)} 0%, ${rgbCss(mobileDark.dark ? palette.darkCanvasRgb : palette.lightCanvasRgb, 0.68)} 56%, ${rgbCss(mobileDark.dark ? palette.darkCanvasRgb : palette.lightCanvasRgb, 0.82)} 100%)`}
		></div>
	{/if}
</div>

<style>
	.np-wash {
		filter: blur(54px) saturate(1.58);
		transform: translate3d(0, 0, 0) scale(1.08);
		will-change: transform;
	}

	.np-orb-img {
		filter: blur(62px) saturate(1.65);
	}

	.np-orb-a {
		filter: blur(40px);
		will-change: transform;
		animation: np-drift-a 15s ease-in-out infinite alternate;
	}

	.np-orb-b {
		filter: blur(44px);
		will-change: transform;
		animation: np-drift-b 19s ease-in-out infinite alternate;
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
