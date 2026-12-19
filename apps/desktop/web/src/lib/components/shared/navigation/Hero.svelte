<!--
  Desktop v3 immersive full-bleed animated Hero spotlight card.
  Renders `ImmersiveCoverStage` (`variant="heroCard"`) across the entire spotlight canvas so the
  sharp `1200x1200` HD cover becomes a living borderless wallpaper melting into its extracted RGB
  color field, with zero pasted square cover box, zero cropped faces, and descender-safe typography.
-->
<script lang="ts">
	import { Play, Shuffle } from '#lib/icons/index.ts';
	import ImmersiveCoverStage from '#lib/components/shared/ui/ImmersiveCoverStage.svelte';
	import { hiResCover } from '#lib/shared/catalog.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';

	let {
		title,
		subtitle = '',
		kicker,
		hue,
		mosaic,
		cover,
		href,
		slideCount = 1,
		activeSlide = 0,
		onplay,
		onshuffle,
		onslide
	}: {
		title: string;
		subtitle?: string;
		kicker?: string;
		hue: number;
		mosaic?: number[];
		cover?: string | null;
		href?: string | null;
		slideCount?: number;
		activeSlide?: number;
		onplay: () => void;
		onshuffle?: () => void;
		onslide?: (index: number) => void;
	} = $props();

	const cleanSubtitle = $derived(subtitle.replace(/\s*•\s*/g, '  ·  '));
	const hdCover = $derived(hiResCover(cover, 1200) ?? cover ?? undefined);

	let parallaxX = $state(0);
	let parallaxY = $state(0);

	function handlePointerMove(e: PointerEvent) {
		const el = e.currentTarget as HTMLElement;
		const rect = el.getBoundingClientRect();
		if (rect.width <= 0 || rect.height <= 0) return;
		parallaxX = Math.max(-1, Math.min(1, ((e.clientX - rect.left) / rect.width - 0.5) * 2));
		parallaxY = Math.max(-1, Math.min(1, ((e.clientY - rect.top) / rect.height - 0.5) * 2));
	}

	function handlePointerLeave() {
		parallaxX = 0;
		parallaxY = 0;
	}
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<section
	data-desktop-hero
	onpointermove={handlePointerMove}
	onpointerleave={handlePointerLeave}
	class="@container rise relative isolate flex min-h-[268px] lg:min-h-[312px] h-full overflow-hidden rounded-[22px] bg-[#0c0c12] text-white ring-1 ring-on-surface/[0.08] [box-shadow:var(--seaow-shadow-floating)]"
>
	<!-- Full-Bleed Borderless Living Animated Cover Wallpaper Stage across the spotlight card -->
	<div class="pointer-events-none absolute inset-0 -z-10 overflow-hidden" aria-hidden="true">
		<ImmersiveCoverStage
			variant="heroCard"
			src={hdCover}
			{hue}
			{mosaic}
			alt={title}
			dark={true}
			playing={true}
			{parallaxX}
			{parallaxY}
			class="size-full"
		/>
	</div>

	<div class="relative z-10 flex w-full items-end justify-between gap-5 p-6 md:p-7 lg:p-8">
		<div class="flex min-w-0 max-w-[68%] flex-1 flex-col justify-end">
			<p class="mb-2 text-[11px] leading-snug font-bold uppercase tracking-[0.14em] text-white/80">
				{kicker ?? t('mobile.home.forYouTonight')}
			</p>

			{#if href}
				<h2 title={title} class="line-clamp-2 pb-[0.05em] text-[28px] md:text-[34px] lg:text-[38px] leading-[1.2] font-extrabold tracking-[-0.03em] text-white drop-shadow-xs">
					<a {href} class="outline-none hover:underline focus-visible:underline decoration-white/60 underline-offset-4">
						{title}
					</a>
				</h2>
			{:else}
				<h2 title={title} class="line-clamp-2 pb-[0.05em] text-[28px] md:text-[34px] lg:text-[38px] leading-[1.2] font-extrabold tracking-[-0.03em] text-white drop-shadow-xs">
					{title}
				</h2>
			{/if}

			{#if cleanSubtitle}
				<p class="mt-1.5 truncate md:whitespace-normal md:line-clamp-1 text-[13.5px] leading-snug font-medium text-white/84">
					{cleanSubtitle}
				</p>
			{/if}

			<div class="mt-5 flex items-center gap-3">
				<button
					type="button"
					onclick={onplay}
					class="inline-flex h-[42px] items-center justify-center gap-2.5 rounded-full bg-white px-6 text-[14px] leading-none font-bold text-[#0A0A0E] shadow-md transition-transform duration-150 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.03] active:scale-[0.96] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-white/80 focus-visible:ring-offset-2 focus-visible:ring-offset-[#0A0A0E]"
				>
					<Play size={15} fill="currentColor" class="translate-x-[1px]" />
					<span>{t('mobile.listen')}</span>
				</button>

				{#if onshuffle}
					<button
						type="button"
						onclick={onshuffle}
						aria-label={t('collection.shuffle')}
						title={t('collection.shuffle')}
						class="grid size-[42px] shrink-0 place-items-center rounded-full border border-white/18 bg-white/14 text-white backdrop-blur-md transition-[background-color,transform] duration-150 hover:bg-white/24 active:scale-[0.95] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-white/80"
					>
						<Shuffle size={16} />
					</button>
				{:else if href}
					<a
						{href}
						class="inline-flex h-[42px] items-center justify-center rounded-full border border-white/18 bg-white/14 px-5 text-[13.5px] leading-none font-semibold text-white backdrop-blur-md transition-[background-color,transform] duration-150 hover:bg-white/24 active:scale-[0.96]"
					>
						{t('home.open')}
					</a>
				{/if}
			</div>
		</div>

		{#if slideCount > 1}
			<div class="mt-auto flex shrink-0 items-center gap-1.5 pt-3 pb-0.5">
				{#each Array.from({ length: slideCount }, (_, idx) => idx) as idx (idx)}
					{@const current = idx === activeSlide}
					<button
						type="button"
						aria-label="{idx + 1} / {slideCount}"
						aria-current={current ? 'true' : undefined}
						onclick={() => onslide?.(idx)}
						class={[
							'h-[5px] rounded-full transition-all duration-200 cursor-pointer outline-none focus-visible:ring-1 focus-visible:ring-white',
							current ? 'w-5 bg-white' : 'w-[5px] bg-white/38 hover:bg-white/70'
						]}
					></button>
				{/each}
			</div>
		{/if}
	</div>
</section>
