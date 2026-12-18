<script lang="ts">
	import { coverSrc, isImageLoaded, loadedCoverSrc, markImageLoaded } from '#lib/shared/catalog.ts';
	import { Music2 } from '#lib/icons/index.ts';

	// Artwork: the real picture when there is one (sized for how big it is shown), over a soft colour
	// field derived from a hue, which also stands in while the picture loads or if it fails. Playlists
	// built from several albums can show a 2×2 mosaic of such fields.
	let {
		hue,
		mosaic,
		src,
		px = 48,
		round = false,
		class: cls = ''
	}: { hue: number; mosaic?: number[]; src?: string | null; px?: number; round?: boolean; class?: string } = $props();

	let imgEl = $state<HTMLImageElement | null>(null);
	let broken = $state<string | null>(null);
	let fallbackAttempted = $state(false);
	let loadedUrl = $state<string | null>(null);

	const url = $derived(coverSrc(src, px));
	// Active URL being loaded: if transformed url failed and original src is available, try raw src as fallback
	const activeUrl = $derived(fallbackAttempted && src ? src : url);
	// A small sidebar thumbnail can paint immediately when the same cover opens as a card/hero.
	// Keep it underneath until the requested resolution is ready instead of flashing a placeholder.
	const cachedUrl = $derived(loadedCoverSrc(src, px));
	const hasError = $derived(Boolean(broken && broken === activeUrl));
	const loaded = $derived(Boolean(activeUrl && (loadedUrl === activeUrl || isImageLoaded(activeUrl)) && !hasError));

	// If the image was already cached/preloaded in memory, reveal it synchronously without opacity flash
	function checkComplete(node: HTMLImageElement) {
		imgEl = node;
		if (node.complete && node.naturalWidth > 0 && activeUrl && node.getAttribute('src') === activeUrl) {
			markImageLoaded(activeUrl);
			loadedUrl = activeUrl;
		}
	}

	$effect(() => {
		// When primary URL changes, reset error & fallback state
		void url;
		broken = null;
		fallbackAttempted = false;
	});

	$effect(() => {
		// Check synchronously on URL update if already cached in memory
		if (imgEl && activeUrl && imgEl.complete && imgEl.naturalWidth > 0 && imgEl.getAttribute('src') === activeUrl) {
			markImageLoaded(activeUrl);
			loadedUrl = activeUrl;
		}
	});

	function handleLoad() {
		if (activeUrl) {
			markImageLoaded(activeUrl);
			loadedUrl = activeUrl;
		}
	}

	function handleError() {
		if (!fallbackAttempted && src && url && src !== url) {
			// First failure on transformed size bucket: try falling back to original src
			fallbackAttempted = true;
			broken = null;
		} else {
			// Complete failure: mark as broken to remove img and show theme-matching placeholder
			broken = activeUrl ?? null;
			loadedUrl = null;
		}
	}

	function field(h: number) {
		const safeH = Number.isFinite(h) ? Math.round(h) : 220;
		return (
			`radial-gradient(circle at 28% 22%, hsl(${safeH} 52% 56% / .75), transparent 58%), ` +
			`radial-gradient(circle at 82% 88%, hsl(${(safeH + 38) % 360} 45% 42% / .6), transparent 62%), ` +
			`linear-gradient(160deg, var(--surface-2, var(--color-surface-container-high, #2b2930)), var(--surface-3, var(--color-surface-container-highest, #36343b)))`
		);
	}

	const iconSize = $derived(Math.min(Math.max(Math.round(px * 0.38), 16), 40));
</script>

<div
	class={[
		'relative shrink-0 overflow-hidden bg-surface-container-high',
		cls.includes('aspect-') ? '' : 'aspect-square',
		round ? 'rounded-full' : (cls.includes('rounded-') ? '' : 'rounded-md'),
		cls
	]}
	style={cls.includes('aspect-') ? undefined : 'aspect-ratio: 1 / 1;'}
	aria-hidden="true"
>
	{#if mosaic && mosaic.length > 0}
		{@const hues = mosaic.length >= 4 ? mosaic.slice(0, 4) : [mosaic[0], (mosaic[1] ?? mosaic[0] + 70) % 360, (mosaic[2] ?? mosaic[0] + 160) % 360, (mosaic[3] ?? mosaic[0] + 230) % 360]}
		<div class="grid size-full grid-cols-2 grid-rows-2">
			{#each hues as h, i (i)}
				<div class="size-full" style="background: {field(h)}"></div>
			{/each}
		</div>
	{:else}
		<div class="size-full" style="background: {field(hue)}"></div>
	{/if}

	{#if (!src || hasError) && (!mosaic || mosaic.length === 0)}
		<div class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-surface-variant/40">
			<Music2 size={iconSize} />
		</div>
	{/if}

	{#if activeUrl && !hasError}
		{#if !loaded && cachedUrl && cachedUrl !== activeUrl}
			<img
				src={cachedUrl}
				alt=""
				width={px}
				height={px}
				loading={px >= 320 ? 'eager' : 'lazy'}
				decoding="async"
				draggable="false"
				class="absolute inset-0 size-full object-cover"
			/>
		{/if}
		<img
			src={activeUrl}
			alt=""
			width={px}
			height={px}
			loading={px >= 320 ? 'eager' : 'lazy'}
			fetchpriority={px >= 320 ? 'high' : 'auto'}
			decoding="async"
			draggable="false"
			use:checkComplete
			onload={handleLoad}
			onerror={handleError}
			class={[
				'absolute inset-0 size-full object-cover',
				loaded ? 'opacity-100' : 'opacity-0'
			]}
		/>
	{/if}
	<div class="pointer-events-none absolute inset-0 rounded-[inherit] ring-1 ring-on-surface/10 ring-inset"></div>
</div>
