<!--
  Desktop v3 immersive photographic Hero spotlight card (Penpot N01 v3 Nocturne & D01 v3 Daylight).
  Blends a 100% uncropped 1:1 1200x1200 HD focal cover over a living 24s GPU-animated cover-aura
  backdrop so square album and playlist covers never slice faces inside wide spotlight cards.
-->
<script lang="ts">
	import { Play, Shuffle } from '#lib/icons/index.ts';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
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
</script>

<section
	data-desktop-hero
	class="@container rise relative isolate flex min-h-[268px] lg:min-h-[308px] h-full overflow-hidden rounded-[20px] bg-[#121218] text-white ring-1 ring-on-surface/[0.08] [box-shadow:var(--seaow-shadow-floating)]"
	style="background-image: linear-gradient(132deg, hsl({hue} 64% 26%) 0%, hsl({(hue + 34) % 360} 54% 16%) 58%, #0c0c12 100%)"
>
	{#if hdCover || (mosaic && mosaic.length > 0)}
		<div class="pointer-events-none absolute inset-0 -z-20 overflow-hidden" aria-hidden="true">
			<div class="hero-aura-drift size-full">
				<Cover
					{hue}
					{mosaic}
					src={hdCover}
					px={1024}
					class="size-full !rounded-none object-cover scale-[1.28] blur-[44px] saturate-[1.55] opacity-85"
				/>
			</div>
		</div>
	{/if}

	<div
		aria-hidden="true"
		class="pointer-events-none absolute inset-0 -z-10"
		style="background: linear-gradient(180deg, rgba(10, 10, 14, 0.14) 0%, rgba(10, 10, 14, 0.34) 46%, rgba(10, 10, 14, 0.82) 100%), linear-gradient(98deg, rgba(10, 10, 14, 0.72) 0%, rgba(10, 10, 14, 0.36) 58%, rgba(10, 10, 14, 0.16) 100%)"
	></div>

	<div class="flex w-full items-end justify-between gap-5 p-6 md:p-7 lg:p-8">
		<div class="flex min-w-0 flex-1 flex-col justify-end">
			<p class="mb-2 text-[11px] leading-none font-bold uppercase tracking-[0.14em] text-white/80">
				{kicker ?? t('mobile.home.forYouTonight')}
			</p>

			{#if href}
				<h2 title={title} class="line-clamp-2 text-[28px] md:text-[34px] lg:text-[38px] leading-[1.08] font-extrabold tracking-[-0.03em] text-white drop-shadow-xs">
					<a {href} class="outline-none hover:underline focus-visible:underline decoration-white/60 underline-offset-4">
						{title}
					</a>
				</h2>
			{:else}
				<h2 title={title} class="line-clamp-2 text-[28px] md:text-[34px] lg:text-[38px] leading-[1.08] font-extrabold tracking-[-0.03em] text-white drop-shadow-xs">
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

		<!-- Uncropped 1:1 High-Res Focal Artwork + Slide Indicators -->
		<div class="flex shrink-0 flex-col items-end justify-between self-stretch">
			{#if hdCover || (mosaic && mosaic.length > 0)}
				<div
					data-hero-uncropped-cover
					class="hidden @[440px]:block size-[124px] @[540px]:size-[148px] @[640px]:size-[164px] shrink-0 overflow-hidden rounded-[18px] shadow-[0_18px_40px_-10px_rgba(0,0,0,0.55)] ring-1 ring-white/14"
				>
					<Cover
						{hue}
						{mosaic}
						src={hdCover}
						px={1024}
						class="size-full !rounded-[18px] object-cover"
					/>
				</div>
			{:else}
				<span aria-hidden="true"></span>
			{/if}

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
	</div>
</section>

<style>
	@keyframes heroAuraDrift {
		0% {
			transform: translate3d(-2%, -1.5%, 0) scale(1);
		}
		100% {
			transform: translate3d(2%, 2%, 0) scale(1.06);
		}
	}
	.hero-aura-drift {
		animation: heroAuraDrift 24s ease-in-out infinite alternate;
		will-change: transform;
	}
	@media (prefers-reduced-motion: reduce) {
		.hero-aura-drift {
			animation: none;
		}
	}
</style>
