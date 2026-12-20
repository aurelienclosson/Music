<!--
  Shared Full-Bleed Animated Cover Wallpaper Stage (`ImmersiveCoverStage.svelte`).
  Eliminates boxed rounded-square cover cards across Expanded Player (Desktop & Mobile),
  Artist, Album, Playlist, and Home Spotlight Hero surfaces:
  - Extracts real cover zone RGBs, WCAG 2.1 zone luminances (`isLightTop`, `isLightRight`, `isLightBottom`),
    and a pre-blurred `64x64` aura data URL via `coverPalette.ts`.
  - Uses GPU-cheap CSS radial gradients + hardware bilinear upscaling of the `64x64` pre-blurred aura
    (zero CSS `filter: blur()` on `1200x1200` `<img>` layers, zero `mix-blend-mode`, zero outer container mask FBO).
  - Overscans Plane 1 (`-inset-8`), Plane 2 Ken-Burns (`scale >= 1.065`, `transform-origin: 50% 50%`),
    and `.ics-caustic-sheen` (`-inset-[12%]`), while feathering horizontal swipe edges on Mobile so
    pointer parallax and track swipes never expose motion seams ("cassure").
-->
<script lang="ts">
	import { fade } from 'svelte/transition';
	import { classifyArtworkRatio, type ArtworkShape } from '#lib/components/desktop/views/immersiveArtwork.ts';
	import { mosaicField } from '#lib/mobile/immersive.ts';
	import { hiResCover } from '#lib/shared/catalog.ts';
	import {
		extractCoverPalette,
		getCachedCoverPalette,
		rgbCss,
		type CoverPalette
	} from '#lib/shared/coverPalette.ts';

	export type ImmersiveStageVariant =
		| 'mobilePlayer'
		| 'mobileHeader'
		| 'desktopHeader'
		| 'desktopPlayer'
		| 'heroCard';

	let {
		src = undefined,
		hue = 235,
		mosaic = undefined,
		alt = '',
		variant = 'desktopHeader',
		dark = true,
		playing = true,
		parallaxX = 0,
		parallaxY = 0,
		dragX = 0,
		snapping = false,
		onpalette,
		class: klass = ''
	}: {
		src?: string | null;
		hue?: number;
		mosaic?: number[];
		alt?: string;
		variant?: ImmersiveStageVariant;
		/** Whether the surrounding surface uses dark Nocturne ink (`true`) or Daylight light canvas (`false`). */
		dark?: boolean;
		/** Controls active animation play-state (e.g. pauses motion gently when Now Playing is paused). */
		playing?: boolean;
		/** Normalized pointer parallax `[-1..1]` on Desktop surfaces. */
		parallaxX?: number;
		parallaxY?: number;
		/** Horizontal swipe offset in px on Mobile Now Playing. */
		dragX?: number;
		snapping?: boolean;
		onpalette?: (palette: CoverPalette) => void;
		class?: string;
	} = $props();

	const hdSrc = $derived(hiResCover(src, 1200) ?? src ?? '');
	let fallbackToRaw = $state(false);
	let imgFailed = $state(false);
	let shape = $state<ArtworkShape>('square');
	let naturalRatio = $state(1);

	const activeSrc = $derived(fallbackToRaw ? (src ?? '') : hdSrc);
	let extractedPalette = $state<CoverPalette | null>(null);
	const palette = $derived(extractedPalette ?? getCachedCoverPalette(activeSrc, hue));

	$effect(() => {
		const target = activeSrc;
		const fallbackH = hue;
		fallbackToRaw = false;
		imgFailed = false;
		shape = 'square';
		naturalRatio = 1;
		const initial = getCachedCoverPalette(target, fallbackH);
		extractedPalette = initial;
		onpalette?.(initial);
		if (!target) return;
		let cancelled = false;
		void extractCoverPalette(target, fallbackH).then((extracted) => {
			if (cancelled) return;
			extractedPalette = extracted;
			onpalette?.(extracted);
		});
		return () => {
			cancelled = true;
		};
	});

	function syncAspect(img: HTMLImageElement) {
		if (img.naturalWidth > 0 && img.naturalHeight > 0) {
			const classified = classifyArtworkRatio(img.naturalWidth, img.naturalHeight);
			shape = classified.shape;
			naturalRatio = classified.ratio;
		}
	}

	function observeImg(node: HTMLImageElement) {
		if (node.complete && node.naturalWidth > 0) syncAspect(node);
	}

	function handleImgError() {
		if (!fallbackToRaw && src && hdSrc && src !== hdSrc) {
			fallbackToRaw = true;
		} else {
			imgFailed = true;
		}
	}

	const brightOverallInDark = $derived(dark && palette.overallLuminance >= 0.28);
	const canvasAnchor = $derived(dark ? palette.darkCanvasRgb : palette.lightCanvasRgb);
	const topCss = $derived(rgbCss(palette.topRgb, dark ? (palette.isLightTop ? 0.42 : 0.62) : 0.34));
	const rightCss = $derived(rgbCss(palette.rightRgb, dark ? (palette.isLightRight ? 0.34 : 0.52) : 0.3));
	const bottomCss = $derived(rgbCss(palette.bottomRgb, dark ? (palette.isLightBottom ? 0.46 : 0.76) : 0.38));
	const vibrantCss = $derived(rgbCss(palette.vibrantRgb, dark ? (brightOverallInDark ? 0.36 : 0.48) : 0.28));
	const vibrantSheenCss = $derived(rgbCss(palette.vibrantRgb, dark ? 0.16 : 0.12));
	const anchorSolidCss = $derived(rgbCss(canvasAnchor, 1));
	const anchorMidCss = $derived(rgbCss(canvasAnchor, dark ? 0.8 : 0.84));
	const anchorSoftCss = $derived(rgbCss(canvasAnchor, dark ? 0.3 : 0.34));

	const pxShift = $derived((parallaxX * 9).toFixed(2));
	const pyShift = $derived((parallaxY * 7).toFixed(2));
	const bgPxShift = $derived((parallaxX * -14).toFixed(2));
	const bgPyShift = $derived((parallaxY * -10).toFixed(2));

	const showPreBlurredAura = $derived(
		Boolean(palette.auraDataUrl) &&
			!imgFailed &&
			(variant === 'desktopHeader' || variant === 'desktopPlayer' || variant === 'heroCard')
	);

	const swipingHorizontally = $derived(variant === 'mobilePlayer' && Math.abs(dragX) > 0.5);
	const desktopParallaxDown = $derived(
		(variant === 'desktopPlayer' || variant === 'desktopHeader') && parallaxY > 0.02
	);

	const mosaicHues = $derived.by(() => {
		if (!mosaic || mosaic.length === 0) return null;
		return mosaic.length >= 4
			? mosaic.slice(0, 4)
			: [
					mosaic[0],
					(mosaic[1] ?? mosaic[0] + 70) % 360,
					(mosaic[2] ?? mosaic[0] + 160) % 360,
					(mosaic[3] ?? mosaic[0] + 230) % 360
				];
	});

	const plane1Gradient = $derived.by(() => {
		if (variant === 'mobileHeader' || variant === 'mobilePlayer') {
			return 'radial-gradient(110% 68% at 50% 16%, var(--ics-top) 0%, transparent 66%), radial-gradient(92% 58% at 24% 44%, var(--ics-vibrant) 0%, transparent 64%), radial-gradient(96% 58% at 78% 46%, var(--ics-bottom) 0%, transparent 64%)';
		}
		if (variant === 'desktopPlayer') {
			return 'radial-gradient(115% 90% at 38% 16%, var(--ics-top) 0%, transparent 72%), radial-gradient(95% 85% at 22% 62%, var(--ics-vibrant) 0%, transparent 74%), radial-gradient(105% 88% at 78% 68%, var(--ics-right) 0%, transparent 76%)';
		}
		return 'radial-gradient(115% 90% at 50% 12%, var(--ics-top) 0%, transparent 68%), radial-gradient(95% 85% at 24% 68%, var(--ics-vibrant) 0%, transparent 72%), radial-gradient(110% 90% at 78% 78%, var(--ics-bottom) 0%, transparent 76%), var(--ics-anchor)';
	});

	const desktopPlayerVeil = $derived.by(() => {
		if (dark) {
			const topA = palette.isLightTop ? 0.62 : 0.3;
			const botMidA = palette.isLightBottom ? 0.78 : 0.58;
			const botEndA = palette.isLightBottom ? 0.92 : 0.82;
			const horiz = palette.isLightRight
				? 'linear-gradient(90deg, rgba(22, 18, 16, 0.08) 0%, rgba(22, 18, 16, 0.28) 32%, rgba(22, 18, 16, 0.82) 54%, rgba(22, 18, 16, 0.92) 100%)'
				: 'linear-gradient(90deg, transparent 0%, transparent 34%, rgba(22, 18, 16, 0.44) 56%, rgba(22, 18, 16, 0.72) 100%)';
			const vert = `linear-gradient(180deg, rgba(22, 18, 16, ${topA}) 0%, transparent 19%, transparent 48%, rgba(22, 18, 16, ${botMidA}) 78%, rgba(22, 18, 16, ${botEndA}) 100%)`;
			return `${horiz}, ${vert}`;
		}
		const needStrongLightVeil = !palette.isLightRight || palette.rightLuminance < 0.65;
		const topA = !palette.isLightTop ? 0.58 : 0.34;
		const botMidA = palette.bottomLuminance < 0.65 ? 0.84 : 0.64;
		const botEndA = palette.bottomLuminance < 0.65 ? 0.93 : 0.84;
		const horiz = needStrongLightVeil
			? 'linear-gradient(90deg, transparent 0%, rgba(255, 248, 244, 0.26) 32%, rgba(255, 248, 244, 0.85) 54%, rgba(255, 248, 244, 0.93) 100%)'
			: 'linear-gradient(90deg, transparent 0%, rgba(255, 248, 244, 0.16) 34%, rgba(255, 248, 244, 0.72) 56%, rgba(255, 248, 244, 0.85) 100%)';
		const vert = `linear-gradient(180deg, rgba(255, 248, 244, ${topA}) 0%, transparent 19%, transparent 48%, rgba(255, 248, 244, ${botMidA}) 78%, rgba(255, 248, 244, ${botEndA}) 100%)`;
		return `${horiz}, ${vert}`;
	});

	const desktopHeaderVeil = $derived.by(() => {
		if (dark) {
			const topA = palette.isLightTop ? 0.54 : 0.32;
			const midA = palette.isLightBottom ? 0.56 : 0.28;
			const lowA = palette.isLightBottom ? 0.88 : 0.82;
			return `linear-gradient(180deg, rgba(22, 18, 16, ${topA}) 0%, rgba(22, 18, 16, 0.08) 22%, rgba(22, 18, 16, ${midA}) 54%, rgba(22, 18, 16, ${lowA}) 80%, var(--seaow-color-background, #161210) 100%)`;
		}
		const topA = !palette.isLightTop ? 0.5 : 0.34;
		const midA = palette.bottomLuminance < 0.62 ? 0.58 : 0.36;
		const lowA = palette.bottomLuminance < 0.62 ? 0.9 : 0.86;
		return `linear-gradient(180deg, rgba(255, 248, 244, ${topA}) 0%, rgba(255, 248, 244, 0.1) 22%, rgba(255, 248, 244, ${midA}) 54%, rgba(255, 248, 244, ${lowA}) 80%, var(--seaow-color-background, #fff8f4) 100%)`;
	});

	const mobileTopVeil = $derived.by(() => {
		if (dark) {
			return palette.isLightTop
				? 'linear-gradient(180deg, rgba(22, 18, 16, 0.66) 0%, rgba(22, 18, 16, 0.34) 54%, transparent 100%)'
				: 'linear-gradient(180deg, rgba(22, 18, 16, 0.38) 0%, rgba(22, 18, 16, 0.14) 54%, transparent 100%)';
		}
		return !palette.isLightTop
			? 'linear-gradient(180deg, rgba(255, 248, 244, 0.56) 0%, rgba(255, 248, 244, 0.22) 54%, transparent 100%)'
			: 'linear-gradient(180deg, rgba(255, 248, 244, 0.4) 0%, transparent 100%)';
	});
</script>

<div
	data-immersive-cover-stage={variant}
	data-immersive-shape={shape}
	data-playing={playing ? 'true' : 'false'}
	data-light-top={palette.isLightTop ? 'true' : 'false'}
	data-light-right={palette.isLightRight ? 'true' : 'false'}
	data-light-bottom={palette.isLightBottom ? 'true' : 'false'}
	class={[
		'ics-root pointer-events-none relative overflow-hidden select-none',
		klass
	]}
	style:--ics-top={topCss}
	style:--ics-right={rightCss}
	style:--ics-bottom={bottomCss}
	style:--ics-vibrant={vibrantCss}
	style:--ics-vibrant-sheen={vibrantSheenCss}
	style:--ics-anchor={anchorSolidCss}
	style:--ics-anchor-mid={anchorMidCss}
	style:--ics-anchor-soft={anchorSoftCss}
	style:--ics-lum-top={palette.topLuminance.toFixed(3)}
	style:--ics-lum-right={palette.rightLuminance.toFixed(3)}
	style:--ics-lum-bottom={palette.bottomLuminance.toFixed(3)}
>
	<!-- Plane 1: Overscanned (-inset-8 = -32px) Live RGB Atmospheric Field + Zero-FBO Pre-Blurred 64x64 Aura -->
	<div
		class="ics-aura-field absolute -inset-8"
		style:transform={parallaxX !== 0 || parallaxY !== 0
			? `translate3d(${bgPxShift}px, ${bgPyShift}px, 0)`
			: undefined}
	>
		<div
			class="absolute inset-0 transition-[background] duration-700"
			style:background={plane1Gradient}
		></div>

		{#if showPreBlurredAura && palette.auraDataUrl}
			<img
				src={palette.auraDataUrl}
				alt=""
				decoding="async"
				draggable="false"
				data-immersive-preblurred-aura
				class={[
					'absolute -inset-[6%] h-[112%] w-[112%] max-w-none object-cover transition-opacity duration-700',
					dark
						? brightOverallInDark
							? 'opacity-36'
							: 'opacity-58'
						: 'opacity-38'
				]}
			/>
		{:else if mosaicHues}
			<div
				class="ics-liquid-a absolute -inset-[10%] opacity-72"
				style:background="radial-gradient(72% 72% at 24% 26%, hsl({mosaicHues[0]} 76% 52% / 0.55) 0%, transparent 70%), radial-gradient(72% 72% at 76% 28%, hsl({mosaicHues[1]} 74% 48% / 0.48) 0%, transparent 70%), radial-gradient(74% 74% at 26% 74%, hsl({mosaicHues[2]} 72% 46% / 0.46) 0%, transparent 72%), radial-gradient(74% 74% at 76% 76%, hsl({mosaicHues[3]} 74% 44% / 0.5) 0%, transparent 72%)"
			></div>
		{/if}

		<!-- GPU-cheap CSS radial gradient counter-flowing liquid waves (zero 1200x1200 blur FBOs, zero mix-blend-mode) -->
		<div
			aria-hidden="true"
			class={[
				'ics-liquid-a absolute -inset-[12%]',
				dark ? (brightOverallInDark ? 'opacity-42' : 'opacity-68') : 'opacity-48'
			]}
			style:background="radial-gradient(62% 58% at 32% 30%, var(--ics-vibrant) 0%, transparent 70%), radial-gradient(58% 54% at 72% 66%, var(--ics-top) 0%, transparent 72%)"
		></div>
		<div
			aria-hidden="true"
			class={[
				'ics-liquid-b absolute -inset-[14%]',
				dark ? (brightOverallInDark ? 'opacity-34' : 'opacity-54') : 'opacity-38'
			]}
			style:background="radial-gradient(60% 56% at 68% 28%, var(--ics-right) 0%, transparent 70%), radial-gradient(64% 58% at 34% 72%, var(--ics-bottom) 0%, transparent 72%)"
		></div>
	</div>

	<!-- Plane 2: Borderless Full-Bleed Sharp 1200x1200 HD Living Cover (Overscanned Top on Desktop, Flush Top:0 on Mobile) -->
	<div
		class={[
			'relative z-10 flex w-full',
			variant === 'desktopPlayer' || variant === 'desktopHeader'
				? '-top-3 h-[calc(100%+12px)]'
				: 'h-full',
			variant === 'heroCard'
				? 'items-stretch justify-end'
				: variant === 'desktopPlayer'
					? 'items-start justify-center md:justify-start md:pl-[3%]'
					: 'items-start justify-center'
		]}
		style:transform={dragX !== 0 || snapping
			? `translate3d(${dragX.toFixed(1)}px, 0, 0)`
			: parallaxX !== 0 || parallaxY !== 0
				? `translate3d(${pxShift}px, ${pyShift}px, 0)`
				: undefined}
		style:opacity={dragX !== 0 ? Math.max(0.48, 1 - Math.abs(dragX) / 230) : undefined}
		style:transition={snapping
			? 'transform 250ms cubic-bezier(0.22, 1, 0.36, 1), opacity 210ms ease'
			: 'transform 260ms cubic-bezier(0.22, 1, 0.36, 1)'}
	>
		{#key activeSrc}
			{#if activeSrc && !imgFailed}
				<div
					in:fade={{ duration: 420 }}
					class={[
						'ics-focal-wrap relative overflow-hidden',
						variant === 'mobilePlayer' &&
							(shape === 'wide'
								? 'flex h-full w-full items-center justify-center ics-mask-mobile-wide'
								: 'aspect-square max-h-[96%] w-full ics-mask-mobile-player'),
						swipingHorizontally && 'ics-mask-mobile-swipe',
						variant === 'mobileHeader' &&
							(shape === 'wide'
								? 'flex h-full w-full items-center justify-center ics-mask-mobile-wide'
								: 'h-full w-full ics-mask-mobile-bleed'),
						variant === 'desktopHeader' &&
							(shape === 'wide'
								? 'h-full w-full ics-mask-desktop-wide'
								: 'aspect-square h-full max-w-full ics-mask-desktop-radial'),
						variant === 'desktopPlayer' &&
							(shape === 'wide'
								? 'flex h-[76%] w-full items-center justify-center ics-mask-desktop-player-wide'
								: [
										'aspect-square h-[min(75dvh,648px)] max-h-[89%] max-w-full',
										desktopParallaxDown ? 'ics-mask-desktop-player-top-feather' : 'ics-mask-desktop-player'
									]),
						variant === 'heroCard' &&
							(shape === 'wide'
								? 'h-full w-[78%] ics-mask-hero'
								: 'aspect-square h-full max-w-[76%] ics-mask-hero')
					]}
				>
					<img
						src={activeSrc}
						{alt}
						loading="eager"
						fetchpriority="high"
						decoding="async"
						draggable="false"
						use:observeImg
						onload={(e) => syncAspect(e.currentTarget as HTMLImageElement)}
						onerror={handleImgError}
						data-immersive-sharp-cover
						class={[
							'ics-living-cover block size-full',
							shape === 'wide'
								? variant === 'desktopHeader' || variant === 'heroCard'
									? 'object-cover object-[center_24%]'
									: 'h-auto max-h-full w-full object-contain object-center'
								: shape === 'portrait'
									? 'object-contain object-top'
									: 'object-cover object-center'
						]}
						style:aspect-ratio={shape === 'wide' && (variant === 'mobilePlayer' || variant === 'mobileHeader')
							? `${Math.min(2.3, Math.max(1.25, naturalRatio))}`
							: undefined}
					/>

					<!-- Overscanned (-inset-[12%]) specular light veil without mix-blend-mode so motion never slips an edge -->
					<div aria-hidden="true" class="ics-caustic-sheen pointer-events-none absolute -inset-[12%]"></div>
				</div>
			{:else if mosaicHues}
				<div
					class={[
						'ics-focal-wrap relative overflow-hidden',
						variant === 'heroCard'
							? 'aspect-square h-full max-w-[72%] ics-mask-hero'
							: variant === 'desktopHeader'
								? 'aspect-square h-full max-w-full ics-mask-desktop-radial'
								: variant === 'desktopPlayer'
									? 'aspect-square h-[min(75dvh,648px)] max-h-[89%] max-w-full ics-mask-desktop-player'
									: 'size-full ics-mask-mobile-bleed',
						swipingHorizontally && 'ics-mask-mobile-swipe'
					]}
				>
					<div class="ics-living-cover grid size-full grid-cols-2 grid-rows-2">
						{#each mosaicHues as mh, idx (idx)}
							<div class="size-full" style:background={mosaicField(mh)}></div>
						{/each}
					</div>
					<div aria-hidden="true" class="ics-caustic-sheen pointer-events-none absolute -inset-[12%]"></div>
				</div>
			{:else}
				<!-- Procedural living harmonic artwork stage when a track has no external cover URL -->
				<div
					class={[
						'ics-focal-wrap relative overflow-hidden',
						variant === 'heroCard'
							? 'aspect-square h-full max-w-[72%] ics-mask-hero'
							: variant === 'desktopHeader'
								? 'aspect-square h-full max-w-full ics-mask-desktop-radial'
								: variant === 'desktopPlayer'
									? 'aspect-square h-[min(75dvh,648px)] max-h-[89%] max-w-full ics-mask-desktop-player'
									: 'size-full ics-mask-mobile-bleed',
						swipingHorizontally && 'ics-mask-mobile-swipe'
					]}
				>
					<div
						class="ics-living-cover size-full"
						style:background="radial-gradient(circle at 38% 34%, hsl({hue} 82% 58% / 0.85) 0%, hsl({(hue + 38) % 360} 72% 38% / 0.62) 44%, hsl({(hue + 82) % 360} 58% 18% / 0.88) 100%)"
					></div>
					<div aria-hidden="true" class="ics-caustic-sheen pointer-events-none absolute -inset-[12%]"></div>
				</div>
			{/if}
		{/key}
	</div>

	<!-- Plane 3: Adaptive Zone-Aware Chrome Veil & Seamless Anchor Dissolve (Zero Outer Container Mask FBO) -->
	{#if variant === 'mobilePlayer'}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-x-0 top-0 z-20 h-32 transition-[background] duration-500"
			style:background={mobileTopVeil}
		></div>
		<div
			aria-hidden="true"
			class={[
				'pointer-events-none absolute inset-x-0 bottom-0 z-20 transition-[background,height] duration-500',
				dark && palette.isLightBottom ? 'h-[54%]' : 'h-[42%]'
			]}
			style:background="linear-gradient(180deg, transparent 0%, var(--ics-anchor-soft) 44%, var(--ics-anchor-mid) 76%, var(--ics-anchor) 100%)"
		></div>
	{:else if variant === 'mobileHeader'}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-x-0 top-0 z-20 h-28 transition-[background] duration-500"
			style:background={mobileTopVeil}
		></div>
	{:else if variant === 'desktopHeader'}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0 z-20 transition-[background] duration-500"
			style:background={desktopHeaderVeil}
		></div>
	{:else if variant === 'desktopPlayer'}
		<div
			aria-hidden="true"
			data-desktop-player-readability-veil
			class="pointer-events-none absolute inset-0 z-20 transition-[background] duration-500"
			style:background={desktopPlayerVeil}
		></div>
	{:else if variant === 'heroCard'}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0 z-20"
			style:background="linear-gradient(96deg, var(--ics-anchor) 0%, var(--ics-anchor-mid) 38%, rgba(10, 10, 15, 0.18) 74%, rgba(10, 10, 15, 0.08) 100%), linear-gradient(180deg, rgba(10, 10, 15, 0.06) 0%, rgba(10, 10, 15, 0.26) 56%, var(--ics-anchor) 100%)"
		></div>
	{/if}
</div>

<style>
	/* Single-layer feathered masks strictly on `.ics-focal-wrap` (zero outer multi-layer `.ics-root` mask FBO!) */
	.ics-mask-mobile-player {
		-webkit-mask-image: linear-gradient(180deg, #000 0%, #000 66%, rgba(0, 0, 0, 0.54) 84%, transparent 100%);
		mask-image: linear-gradient(180deg, #000 0%, #000 66%, rgba(0, 0, 0, 0.54) 84%, transparent 100%);
	}

	/* Horizontal + vertical edge feathering during Mobile cover swipe so dragging never shows a hard vertical cut */
	.ics-mask-mobile-swipe {
		-webkit-mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.68) 7%, #000 16%, #000 84%, rgba(0, 0, 0, 0.68) 93%, transparent 100%),
			linear-gradient(180deg, #000 0%, #000 66%, rgba(0, 0, 0, 0.54) 84%, transparent 100%);
		-webkit-mask-composite: source-in;
		mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.68) 7%, #000 16%, #000 84%, rgba(0, 0, 0, 0.68) 93%, transparent 100%),
			linear-gradient(180deg, #000 0%, #000 66%, rgba(0, 0, 0, 0.54) 84%, transparent 100%);
		mask-composite: intersect;
	}

	.ics-mask-mobile-bleed {
		-webkit-mask-image: linear-gradient(180deg, #000 0%, #000 66%, rgba(0, 0, 0, 0.54) 84%, transparent 100%);
		mask-image: linear-gradient(180deg, #000 0%, #000 66%, rgba(0, 0, 0, 0.54) 84%, transparent 100%);
	}

	.ics-mask-mobile-wide {
		-webkit-mask-image: linear-gradient(180deg, transparent 0%, rgba(0, 0, 0, 0.72) 14%, #000 25%, #000 72%, rgba(0, 0, 0, 0.48) 88%, transparent 100%);
		mask-image: linear-gradient(180deg, transparent 0%, rgba(0, 0, 0, 0.72) 14%, #000 25%, #000 72%, rgba(0, 0, 0, 0.48) 88%, transparent 100%);
	}

	/* 2D Intersected Linear Feather Masks: reaches strict 0.000 alpha at x=0%, x=100%, and y=100% */
	.ics-mask-desktop-radial {
		-webkit-mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.45) 14%, #000 28%, #000 72%, rgba(0, 0, 0, 0.45) 86%, transparent 100%),
			linear-gradient(180deg, #000 0%, #000 58%, rgba(0, 0, 0, 0.46) 80%, transparent 100%);
		-webkit-mask-composite: source-in;
		mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.45) 14%, #000 28%, #000 72%, rgba(0, 0, 0, 0.45) 86%, transparent 100%),
			linear-gradient(180deg, #000 0%, #000 58%, rgba(0, 0, 0, 0.46) 80%, transparent 100%);
		mask-composite: intersect;
	}

	.ics-mask-desktop-wide {
		-webkit-mask-image: linear-gradient(180deg, #000 0%, #000 54%, rgba(0, 0, 0, 0.55) 78%, transparent 100%);
		mask-image: linear-gradient(180deg, #000 0%, #000 54%, rgba(0, 0, 0, 0.55) 78%, transparent 100%);
	}

	.ics-mask-desktop-player {
		-webkit-mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.72) 8%, #000 18%, #000 62%, rgba(0, 0, 0, 0.44) 82%, transparent 100%),
			linear-gradient(180deg, #000 0%, #000 56%, rgba(0, 0, 0, 0.45) 79%, transparent 100%);
		-webkit-mask-composite: source-in;
		mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.72) 8%, #000 18%, #000 62%, rgba(0, 0, 0, 0.44) 82%, transparent 100%),
			linear-gradient(180deg, #000 0%, #000 56%, rgba(0, 0, 0, 0.45) 79%, transparent 100%);
		mask-composite: intersect;
	}

	/* Top 0% -> 8% smooth feather when downward cursor parallax is active so top edge never drops below y=0 */
	.ics-mask-desktop-player-top-feather {
		-webkit-mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.72) 8%, #000 18%, #000 62%, rgba(0, 0, 0, 0.44) 82%, transparent 100%),
			linear-gradient(180deg, transparent 0%, #000 8%, #000 56%, rgba(0, 0, 0, 0.45) 79%, transparent 100%);
		-webkit-mask-composite: source-in;
		mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.72) 8%, #000 18%, #000 62%, rgba(0, 0, 0, 0.44) 82%, transparent 100%),
			linear-gradient(180deg, transparent 0%, #000 8%, #000 56%, rgba(0, 0, 0, 0.45) 79%, transparent 100%);
		mask-composite: intersect;
	}

	.ics-mask-desktop-player-wide {
		-webkit-mask-image:
			linear-gradient(90deg, transparent 0%, #000 12%, #000 66%, transparent 100%),
			linear-gradient(180deg, transparent 0%, #000 14%, #000 70%, transparent 100%);
		-webkit-mask-composite: source-in;
		mask-image:
			linear-gradient(90deg, transparent 0%, #000 12%, #000 66%, transparent 100%),
			linear-gradient(180deg, transparent 0%, #000 14%, #000 70%, transparent 100%);
		mask-composite: intersect;
	}

	.ics-mask-hero {
		-webkit-mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.48) 18%, #000 36%, #000 100%),
			linear-gradient(180deg, #000 0%, #000 68%, rgba(0, 0, 0, 0.48) 86%, transparent 100%);
		-webkit-mask-composite: source-in;
		mask-image:
			linear-gradient(90deg, transparent 0%, rgba(0, 0, 0, 0.48) 18%, #000 36%, #000 100%),
			linear-gradient(180deg, #000 0%, #000 68%, rgba(0, 0, 0, 0.48) 86%, transparent 100%);
		mask-composite: intersect;
	}

	/* Pure transform-only GPU animations (zero filter: blur(), zero mix-blend-mode) */
	.ics-liquid-a {
		will-change: transform;
		animation: icsLiquidWaveA 13s ease-in-out infinite alternate;
	}

	.ics-liquid-b {
		will-change: transform;
		animation: icsLiquidWaveB 17s ease-in-out infinite alternate;
	}

	.ics-living-cover {
		will-change: transform;
		transform-origin: 50% 50%;
		animation: icsCoverLife 11s cubic-bezier(0.42, 0, 0.58, 1) infinite alternate;
	}

	.ics-caustic-sheen {
		background:
			radial-gradient(56% 48% at 28% 26%, rgba(255, 255, 255, 0.12) 0%, transparent 64%),
			radial-gradient(52% 46% at 74% 68%, var(--ics-vibrant-sheen) 0%, transparent 68%);
		opacity: 0.85;
		will-change: transform, opacity;
		animation: icsCausticFlow 8.5s ease-in-out infinite alternate;
	}

	.ics-root[data-playing='false'] .ics-living-cover,
	.ics-root[data-playing='false'] .ics-liquid-a,
	.ics-root[data-playing='false'] .ics-liquid-b,
	.ics-root[data-playing='false'] .ics-caustic-sheen {
		animation-play-state: paused;
	}

	@keyframes icsCoverLife {
		0% {
			transform: scale3d(1.065, 1.065, 1) translate3d(-1%, -0.8%, 0);
		}
		50% {
			transform: scale3d(1.094, 1.094, 1) translate3d(0.9%, -1.1%, 0);
		}
		100% {
			transform: scale3d(1.074, 1.074, 1) translate3d(1.1%, 0.9%, 0);
		}
	}

	@keyframes icsLiquidWaveA {
		0% {
			transform: translate3d(-4%, -2.5%, 0) scale(1.05);
		}
		100% {
			transform: translate3d(4.5%, 3%, 0) scale(1.14);
		}
	}

	@keyframes icsLiquidWaveB {
		0% {
			transform: translate3d(4.5%, 2.5%, 0) scale(1.12);
		}
		100% {
			transform: translate3d(-4.5%, -3%, 0) scale(1.04);
		}
	}

	@keyframes icsCausticFlow {
		0% {
			transform: translate3d(-5%, -3.5%, 0) scale(1.03);
			opacity: 0.56;
		}
		100% {
			transform: translate3d(5.5%, 4%, 0) scale(1.1);
			opacity: 0.92;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.ics-living-cover,
		.ics-liquid-a,
		.ics-liquid-b,
		.ics-caustic-sheen {
			animation: none !important;
			transform: none !important;
		}
	}
</style>
