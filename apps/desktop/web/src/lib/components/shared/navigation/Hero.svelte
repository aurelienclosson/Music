<!--
  Desktop v3 immersive photographic Hero spotlight card (Penpot N01 v3 Nocturne & D01 v3 Daylight).
  Enforces 20px border-radius, smooth dark editorial bottom-left vignette readable in both themes,
  optically centered high-contrast white Play pill + circular glass Shuffle CTA, and slide indicators.
-->
<script lang="ts">
	import { Play, Shuffle } from '#lib/icons/index.ts';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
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
</script>

<section
	data-desktop-hero
	class="@container rise relative isolate flex min-h-[268px] lg:min-h-[304px] h-full overflow-hidden rounded-[20px] bg-[#121218] text-white ring-1 ring-on-surface/[0.08] [box-shadow:var(--seaow-shadow-floating)]"
	style="background-image: linear-gradient(132deg, hsl({hue} 64% 26%) 0%, hsl({(hue + 34) % 360} 54% 16%) 58%, #0c0c12 100%)"
>
	{#if cover || (mosaic && mosaic.length > 0)}
		<div class="pointer-events-none absolute inset-0 -z-20 overflow-hidden">
			<Cover
				{hue}
				{mosaic}
				src={cover}
				px={960}
				class="size-full !rounded-none object-cover scale-[1.03] transition-transform duration-700 ease-out"
			/>
		</div>
	{/if}

	<div
		aria-hidden="true"
		class="pointer-events-none absolute inset-0 -z-10"
		style="background: linear-gradient(180deg, rgba(10, 10, 14, 0.06) 0%, rgba(10, 10, 14, 0.28) 42%, rgba(10, 10, 14, 0.84) 100%), linear-gradient(96deg, rgba(10, 10, 14, 0.72) 0%, rgba(10, 10, 14, 0.34) 54%, rgba(10, 10, 14, 0.06) 100%)"
	></div>

	<div class="flex w-full items-end justify-between gap-6 p-6 md:p-7 lg:p-8">
		<div class="flex max-w-[88%] md:max-w-[74%] min-w-0 flex-col justify-end">
			<p class="mb-2 text-[11px] leading-none font-bold uppercase tracking-[0.14em] text-white/80">
				{kicker ?? t('mobile.home.forYouTonight')}
			</p>

			{#if href}
				<h2 title={title} class="line-clamp-2 text-[30px] md:text-[36px] lg:text-[40px] leading-[1.07] font-extrabold tracking-[-0.03em] text-white drop-shadow-xs">
					<a {href} class="outline-none hover:underline focus-visible:underline decoration-white/60 underline-offset-4">
						{title}
					</a>
				</h2>
			{:else}
				<h2 title={title} class="line-clamp-2 text-[30px] md:text-[36px] lg:text-[40px] leading-[1.07] font-extrabold tracking-[-0.03em] text-white drop-shadow-xs">
					{title}
				</h2>
			{/if}

			{#if cleanSubtitle}
				<p class="mt-2 truncate md:whitespace-normal md:line-clamp-1 text-[13.5px] font-medium text-white/82">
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
			<div class="flex shrink-0 items-center gap-1.5 self-end pb-1">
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
