<!--
  Zero-FBO living atmospheric cover backdrop for the expanded Now Playing surface (`NowPlayingBackdrop.svelte`).
  Renders GPU-cheap CSS radial color gradients (`topColor`, `orbAColor`, `orbBColor`) extracted via
  `coverPalette.ts` plus at most ONE pre-blurred `64x64` `palette.auraDataUrl` texture upscaled via
  hardware bilinear filtering (zero CSS `filter: blur()`, zero nested offscreen Skia blur FBOs).
  Suppresses redundant image layers whenever `ImmersiveCoverStage` already owns the `player` stage.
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

	/** Suppresses redundant image layer when ImmersiveCoverStage is active on the main player view. */
	const stageOwnsArtwork = $derived(
		!docked && (!isMobileDevice || (!isMobileLandscape && mobileView === 'player'))
	);

	const dark = $derived(mobileDark.dark);
	const brightCoverInDark = $derived(dark && (palette.isLightRight || palette.overallLuminance >= 0.28));

	const canvasBase = $derived(rgbCss(dark ? palette.darkCanvasRgb : palette.lightCanvasRgb, 1));
	const orbAColor = $derived(
		rgbCss(palette.vibrantRgb, dark ? (brightCoverInDark ? 0.36 : 0.5) : 0.32)
	);
	const orbBColor = $derived(
		rgbCss(palette.bottomRgb, dark ? (brightCoverInDark ? 0.42 : 0.56) : 0.36)
	);
	const topColor = $derived(
		rgbCss(palette.topRgb, dark ? (palette.isLightTop ? 0.32 : 0.44) : 0.26)
	);

	const mobileScrim = $derived(
		!isMobileLandscape && mobileView === 'player' && !docked
			? `linear-gradient(180deg, ${rgbCss(dark ? palette.darkCanvasRgb : palette.lightCanvasRgb, palette.isLightTop && dark ? 0.48 : 0.28)} 0%, transparent 44%, ${rgbCss(dark ? palette.darkCanvasRgb : palette.lightCanvasRgb, palette.isLightBottom && dark ? 0.92 : 0.86)} 70%, ${canvasBase} 100%)`
			: mobileView === 'lyrics'
				? imm.lyricsScrim
				: imm.queueScrim
	);

	const desktopScrim = $derived(
		dark
			? `linear-gradient(90deg, ${rgbCss(palette.darkCanvasRgb, palette.isLightBottom ? 0.42 : 0.24)} 0%, ${rgbCss(palette.darkCanvasRgb, palette.isLightRight ? 0.84 : 0.7)} 54%, ${rgbCss(palette.darkCanvasRgb, palette.isLightRight ? 0.93 : 0.84)} 100%)`
			: `linear-gradient(90deg, ${rgbCss(palette.lightCanvasRgb, 0.28)} 0%, ${rgbCss(palette.lightCanvasRgb, palette.rightLuminance < 0.65 ? 0.86 : 0.74)} 54%, ${rgbCss(palette.lightCanvasRgb, palette.rightLuminance < 0.65 ? 0.94 : 0.86)} 100%)`
	);
</script>

<div
	data-nowplaying-wallpaper
	data-playing={player.playing && !player.loading && !player.buffering ? 'true' : 'false'}
	data-light-top={palette.isLightTop ? 'true' : 'false'}
	data-light-right={palette.isLightRight ? 'true' : 'false'}
	data-light-bottom={palette.isLightBottom ? 'true' : 'false'}
	class="np-wallpaper pointer-events-none absolute inset-0 overflow-hidden transition-[background-color] duration-700"
	style:background-color={canvasBase}
>
	<!-- Live cover-extracted atmospheric radial color field (zero offscreen blur FBOs) -->
	<div
		class="absolute inset-0 transition-[background] duration-700"
		style:background={`radial-gradient(125% 95% at 22% 18%, ${topColor}, transparent 72%), radial-gradient(110% 90% at 78% 36%, ${orbAColor}, transparent 74%), radial-gradient(120% 95% at 50% 88%, ${orbBColor}, transparent 78%)`}
	></div>

	<!-- At most ONE lightweight pre-blurred 64x64 aura texture (zero CSS filter: blur) when ImmersiveCoverStage is not active -->
	{#key cur.id}
		{#if !stageOwnsArtwork && palette.auraDataUrl && !heroFailed}
			<img
				src={palette.auraDataUrl}
				alt=""
				decoding="async"
				draggable="false"
				data-nowplaying-preblurred-aura
				onerror={() => (heroFailed = true)}
				class={[
					'np-aura-tex absolute -inset-6 h-[calc(100%+48px)] w-[calc(100%+48px)] max-w-none object-cover transition-opacity duration-700',
					dark ? (brightCoverInDark ? 'opacity-34' : 'opacity-52') : 'opacity-36'
				]}
			/>
		{/if}
	{/key}

	<!-- Counter-flowing ambient radial gradient orb A (pure GPU transform, zero filter: blur) -->
	<div
		class={[
			'np-orb-a absolute -top-[18%] -left-[14%] h-[82%] w-[78%] rounded-full',
			isMobileDevice ? 'opacity-64' : 'opacity-48 dark:opacity-56'
		]}
		style:background={`radial-gradient(circle at 44% 44%, ${orbAColor} 0%, transparent 70%)`}
	></div>

	<!-- Counter-flowing ambient radial gradient orb B (pure GPU transform, zero filter: blur) -->
	<div
		class={[
			'np-orb-b absolute -right-[14%] -bottom-[20%] h-[84%] w-[80%] rounded-full',
			isMobileDevice ? 'opacity-58' : 'opacity-42 dark:opacity-50'
		]}
		style:background={`radial-gradient(circle at 56% 56%, ${orbBColor} 0%, transparent 72%)`}
	></div>

	<!-- Seamless full-bleed atmospheric readability veil -->
	{#if isMobileDevice}
		<div class="absolute inset-0 transition-[background] duration-500" style:background={mobileScrim}></div>
	{:else}
		<div class="absolute inset-0 transition-[background] duration-700" style:background={desktopScrim}></div>
	{/if}
</div>

<style>
	.np-orb-a {
		will-change: transform;
		animation: np-drift-a 15s ease-in-out infinite alternate;
	}

	.np-orb-b {
		will-change: transform;
		animation: np-drift-b 19s ease-in-out infinite alternate;
	}

	.np-wallpaper[data-playing='false'] .np-orb-a,
	.np-wallpaper[data-playing='false'] .np-orb-b {
		animation-play-state: paused;
	}

	@keyframes np-drift-a {
		0% {
			transform: translate3d(-4%, -3%, 0) scale(1.04);
		}
		100% {
			transform: translate3d(7%, 6%, 0) scale(1.16);
		}
	}

	@keyframes np-drift-b {
		0% {
			transform: translate3d(5%, 4%, 0) scale(1.12);
		}
		100% {
			transform: translate3d(-7%, -6%, 0) scale(1.03);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.np-orb-a,
		.np-orb-b {
			animation: none !important;
			transform: translate3d(0, 0, 0) scale(1.04);
		}
	}
</style>
