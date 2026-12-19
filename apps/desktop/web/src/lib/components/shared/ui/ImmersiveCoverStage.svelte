<!--
  Shared Full-Bleed Animated Cover Wallpaper Stage (`ImmersiveCoverStage.svelte`).
  Eliminates boxed rounded-square cover cards across Expanded Player (Desktop & Mobile),
  Artist, Album, Playlist, and Home Spotlight Hero surfaces:
  - Extracts the cover's real top, bottom, and vibrant RGB colors via `coverPalette.ts`.
  - Renders 100% uncropped `1200x1200` HD sharp artwork bleeding edge-to-edge (`border-radius: 0`),
    seamlessly extended into widescreen viewports via pixel-matched mirrored lateral/top atmospheric wings
    and feathered 2D dissolve masks so faces and subjects are never chopped.
  - Animates the visible sharp artwork itself with organic 60/120 Hz GPU Ken-Burns breathing,
    subtle desktop 3D pointer parallax, counter-flowing liquid aura waves, and a soft specular light veil.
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

	const canvasAnchor = $derived(dark ? palette.darkCanvasRgb : palette.lightCanvasRgb);
	const topCss = $derived(rgbCss(palette.topRgb, dark ? 0.62 : 0.34));
	const bottomCss = $derived(rgbCss(palette.bottomRgb, dark ? 0.78 : 0.38));
	const vibrantCss = $derived(rgbCss(palette.vibrantRgb, dark ? 0.46 : 0.28));
	const anchorSolidCss = $derived(rgbCss(canvasAnchor, 1));
	const anchorMidCss = $derived(rgbCss(canvasAnchor, dark ? 0.76 : 0.82));
	const anchorSoftCss = $derived(rgbCss(canvasAnchor, dark ? 0.24 : 0.3));

	const pxShift = $derived((parallaxX * 9).toFixed(2));
	const pyShift = $derived((parallaxY * 7).toFixed(2));
	const bgPxShift = $derived((parallaxX * -14).toFixed(2));
	const bgPyShift = $derived((parallaxY * -10).toFixed(2));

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
</script>

<div
	data-immersive-cover-stage={variant}
	data-immersive-shape={shape}
	data-playing={playing ? 'true' : 'false'}
	class={[
		'ics-root pointer-events-none relative overflow-hidden select-none',
		(variant === 'mobilePlayer' || variant === 'mobileHeader') && 'ics-outer-bottom-melt',
		klass
	]}
	style:--ics-top={topCss}
	style:--ics-bottom={bottomCss}
	style:--ics-vibrant={vibrantCss}
	style:--ics-anchor={anchorSolidCss}
	style:--ics-anchor-mid={anchorMidCss}
	style:--ics-anchor-soft={anchorSoftCss}
>
	<!-- Plane 1: Live Extracted RGB Atmospheric Field + Counter-Flowing Liquid Aura Waves -->
	<div
		class="ics-aura-field absolute inset-0"
		style:transform={parallaxX !== 0 || parallaxY !== 0
			? `translate3d(${bgPxShift}px, ${bgPyShift}px, 0)`
			: undefined}
	>
		<div
			class="absolute inset-0 transition-[background] duration-700"
			style:background={variant === 'desktopPlayer' || variant === 'mobilePlayer' || variant === 'mobileHeader'
				? 'radial-gradient(115% 90% at 50% 14%, var(--ics-top) 0%, transparent 72%), radial-gradient(95% 85% at 24% 62%, var(--ics-vibrant) 0%, transparent 74%), radial-gradient(110% 90% at 78% 72%, var(--ics-bottom) 0%, transparent 78%)'
				: 'radial-gradient(115% 90% at 50% 12%, var(--ics-top) 0%, transparent 68%), radial-gradient(95% 85% at 24% 68%, var(--ics-vibrant) 0%, transparent 72%), radial-gradient(110% 90% at 78% 78%, var(--ics-bottom) 0%, transparent 76%), var(--ics-anchor)'}
		></div>

		{#key activeSrc}
			{#if activeSrc && !imgFailed}
				<img
					in:fade={{ duration: 420 }}
					src={activeSrc}
					alt=""
					decoding="async"
					draggable="false"
					class={[
						'ics-liquid-a absolute -inset-[14%] h-[128%] w-[128%] max-w-none object-cover',
						dark ? 'opacity-68' : 'opacity-46'
					]}
				/>
				<img
					src={activeSrc}
					alt=""
					decoding="async"
					draggable="false"
					class={[
						'ics-liquid-b absolute -inset-[16%] h-[132%] w-[132%] max-w-none object-cover',
						dark ? 'opacity-46' : 'opacity-32'
					]}
				/>
			{:else if mosaicHues}
				<div class="ics-liquid-a grid size-full scale-125 grid-cols-2 grid-rows-2 blur-[48px] opacity-75">
					{#each mosaicHues as mh, idx (idx)}
						<div class="size-full" style:background={mosaicField(mh)}></div>
					{/each}
				</div>
			{/if}
		{/key}

		<!-- Pixel-matched mirrored top & lateral wings so 1:1 covers expand edge-to-edge with 0% cropping -->
		{#if variant === 'mobilePlayer' && activeSrc && !imgFailed}
			<div class="absolute inset-x-0 top-0 h-[18%] overflow-hidden opacity-75">
				<img
					src={activeSrc}
					alt=""
					decoding="async"
					draggable="false"
					class="size-full -scale-y-100 scale-x-110 object-cover object-top blur-[22px] saturate-[1.35]"
				/>
			</div>
		{/if}
		{#if (variant === 'desktopHeader' || variant === 'desktopPlayer' || variant === 'heroCard') && activeSrc && !imgFailed && shape !== 'wide'}
			<div class="ics-wing-left absolute inset-y-0 left-0 w-[52%] opacity-65">
				<img
					src={activeSrc}
					alt=""
					decoding="async"
					draggable="false"
					class="size-full -scale-x-100 scale-y-115 object-cover object-left blur-[36px] saturate-[1.35]"
				/>
			</div>
			<div class="ics-wing-right absolute inset-y-0 right-0 w-[52%] opacity-65">
				<img
					src={activeSrc}
					alt=""
					decoding="async"
					draggable="false"
					class="size-full -scale-x-100 scale-y-115 object-cover object-right blur-[36px] saturate-[1.35]"
				/>
			</div>
		{/if}
	</div>

	<!-- Plane 2: Borderless Full-Bleed Sharp 1200x1200 HD Living Cover (Zero Box, Zero Hard Corners, Zero Cropped Faces) -->
	<div
		class={[
			'relative z-10 flex size-full',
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
								: 'mt-[max(6px,env(safe-area-inset-top,0px))] aspect-square max-h-[94%] w-full ics-mask-mobile-player'),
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
								: 'aspect-square h-[min(74dvh,640px)] max-h-[88%] max-w-full ics-mask-desktop-player'),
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

					<!-- Living specular water/light caustic veil gliding gently over the sharp cover -->
					<div aria-hidden="true" class="ics-caustic-sheen pointer-events-none absolute inset-0"></div>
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
									? 'aspect-square h-[min(74dvh,640px)] max-h-[88%] max-w-full ics-mask-desktop-player'
									: 'size-full ics-mask-mobile-bleed'
					]}
				>
					<div class="ics-living-cover grid size-full grid-cols-2 grid-rows-2">
						{#each mosaicHues as mh, idx (idx)}
							<div class="size-full" style:background={mosaicField(mh)}></div>
						{/each}
					</div>
					<div aria-hidden="true" class="ics-caustic-sheen pointer-events-none absolute inset-0"></div>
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
									? 'aspect-square h-[min(74dvh,640px)] max-h-[88%] max-w-full ics-mask-desktop-player'
									: 'size-full ics-mask-mobile-bleed'
					]}
				>
					<div
						class="ics-living-cover size-full"
						style:background="radial-gradient(circle at 38% 34%, hsl({hue} 82% 58% / 0.85) 0%, hsl({(hue + 38) % 360} 72% 38% / 0.62) 44%, hsl({(hue + 82) % 360} 58% 18% / 0.88) 100%)"
					></div>
					<div aria-hidden="true" class="ics-caustic-sheen pointer-events-none absolute inset-0"></div>
				</div>
			{/if}
		{/key}
	</div>

	<!-- Plane 3: Top Chrome Contrast Veil & Seamless Atmospheric Readability Dissolve (Zero Opaque Seams) -->
	{#if variant === 'mobilePlayer' || variant === 'mobileHeader'}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-x-0 top-0 z-20 h-24"
			style:background={dark
				? 'linear-gradient(180deg, rgba(6, 7, 11, 0.36) 0%, transparent 100%)'
				: 'linear-gradient(180deg, rgba(252, 252, 254, 0.38) 0%, transparent 100%)'}
		></div>
	{:else if variant === 'desktopHeader'}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0 z-20"
			style:background={dark
				? 'linear-gradient(180deg, rgba(8, 8, 12, 0.32) 0%, rgba(8, 8, 12, 0.04) 22%, rgba(8, 8, 12, 0.28) 56%, rgba(9, 9, 13, 0.82) 82%, var(--seaow-color-background, #09090d) 100%)'
				: 'linear-gradient(180deg, rgba(248, 248, 251, 0.34) 0%, rgba(248, 248, 251, 0.06) 22%, rgba(248, 248, 251, 0.34) 56%, rgba(248, 248, 251, 0.86) 82%, var(--seaow-color-background, #f8f8fa) 100%)'}
		></div>
	{:else if variant === 'desktopPlayer'}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0 z-20"
			style:background={dark
				? 'linear-gradient(180deg, rgba(8, 8, 12, 0.28) 0%, transparent 18%, transparent 52%, rgba(8, 8, 12, 0.56) 82%, rgba(8, 8, 12, 0.78) 100%)'
				: 'linear-gradient(180deg, rgba(248, 248, 251, 0.32) 0%, transparent 18%, transparent 52%, rgba(248, 248, 251, 0.62) 82%, rgba(248, 248, 251, 0.82) 100%)'}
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
	/* Feathered lateral wings so side reflections fade smoothly to 0% alpha toward center with zero clip line */
	.ics-wing-left {
		-webkit-mask-image: linear-gradient(90deg, #000 0%, rgba(0, 0, 0, 0.72) 52%, transparent 96%);
		mask-image: linear-gradient(90deg, #000 0%, rgba(0, 0, 0, 0.72) 52%, transparent 96%);
	}

	.ics-wing-right {
		-webkit-mask-image: linear-gradient(270deg, #000 0%, rgba(0, 0, 0, 0.72) 52%, transparent 96%);
		mask-image: linear-gradient(270deg, #000 0%, rgba(0, 0, 0, 0.72) 52%, transparent 96%);
	}

	/* Outer alpha dissolve on mobile overlays so the bottom boundary reaches true 0.000 opacity with zero seam */
	.ics-outer-bottom-melt {
		-webkit-mask-image: linear-gradient(180deg, #000 0%, #000 66%, rgba(0, 0, 0, 0.52) 84%, rgba(0, 0, 0, 0.14) 94%, transparent 100%);
		mask-image: linear-gradient(180deg, #000 0%, #000 66%, rgba(0, 0, 0, 0.52) 84%, rgba(0, 0, 0, 0.14) 94%, transparent 100%);
	}

	/* Feathered 2D dissolve masks — guaranteed 0.000 alpha at all internal boundaries */
	.ics-mask-mobile-player {
		-webkit-mask-image: linear-gradient(180deg, rgba(0, 0, 0, 0.32) 0%, #000 11%, #000 68%, rgba(0, 0, 0, 0.56) 85%, transparent 100%);
		mask-image: linear-gradient(180deg, rgba(0, 0, 0, 0.32) 0%, #000 11%, #000 68%, rgba(0, 0, 0, 0.56) 85%, transparent 100%);
	}

	.ics-mask-mobile-bleed {
		-webkit-mask-image: linear-gradient(180deg, #000 0%, #000 68%, rgba(0, 0, 0, 0.58) 85%, transparent 100%);
		mask-image: linear-gradient(180deg, #000 0%, #000 68%, rgba(0, 0, 0, 0.58) 85%, transparent 100%);
	}

	.ics-mask-mobile-wide {
		-webkit-mask-image: linear-gradient(180deg, transparent 0%, rgba(0, 0, 0, 0.72) 14%, #000 25%, #000 72%, rgba(0, 0, 0, 0.48) 88%, transparent 100%);
		mask-image: linear-gradient(180deg, transparent 0%, rgba(0, 0, 0, 0.72) 14%, #000 25%, #000 72%, rgba(0, 0, 0, 0.48) 88%, transparent 100%);
	}

	/* 2D Intersected Linear Feather Masks: reaches strict 0.000 alpha at x=0%, x=100%, and y=100% (zero vertical edges) */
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

	/* Living GPU animations on both the sharp cover and surrounding liquid aura */
	.ics-liquid-a {
		filter: blur(42px) saturate(1.62);
		will-change: transform;
		animation: icsLiquidWaveA 12s ease-in-out infinite alternate;
	}

	.ics-liquid-b {
		filter: blur(54px) saturate(1.72);
		mix-blend-mode: screen;
		will-change: transform;
		animation: icsLiquidWaveB 16s ease-in-out infinite alternate;
	}

	.ics-living-cover {
		will-change: transform;
		transform-origin: 50% 38%;
		animation: icsCoverLife 11s cubic-bezier(0.42, 0, 0.58, 1) infinite alternate;
	}

	.ics-caustic-sheen {
		background:
			radial-gradient(65% 55% at 28% 26%, rgba(255, 255, 255, 0.22) 0%, transparent 66%),
			radial-gradient(58% 50% at 76% 68%, var(--ics-vibrant) 0%, transparent 70%);
		mix-blend-mode: soft-light;
		opacity: 0.72;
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
			transform: scale3d(1.02, 1.02, 1) translate3d(-0.9%, -0.6%, 0);
		}
		50% {
			transform: scale3d(1.068, 1.068, 1) translate3d(0.8%, -1.1%, 0);
		}
		100% {
			transform: scale3d(1.045, 1.045, 1) translate3d(1.1%, 0.8%, 0);
		}
	}

	@keyframes icsLiquidWaveA {
		0% {
			transform: translate3d(-4%, -2.5%, 0) scale(1.08) rotate(-2.5deg);
		}
		100% {
			transform: translate3d(5%, 3.5%, 0) scale(1.2) rotate(3deg);
		}
	}

	@keyframes icsLiquidWaveB {
		0% {
			transform: translate3d(5%, 3%, 0) scale(1.18) rotate(3deg);
		}
		100% {
			transform: translate3d(-5%, -3.5%, 0) scale(1.06) rotate(-3deg);
		}
	}

	@keyframes icsCausticFlow {
		0% {
			transform: translate3d(-6%, -4%, 0) scale(1.04);
			opacity: 0.48;
		}
		100% {
			transform: translate3d(7%, 5%, 0) scale(1.15);
			opacity: 0.86;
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
