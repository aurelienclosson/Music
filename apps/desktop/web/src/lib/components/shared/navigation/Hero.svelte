<script lang="ts">
	import { Play, Shuffle } from '#lib/icons/index.ts';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';

	// Seaow Desktop Editorial Hero Spotlight (validated Penpot N01/D01):
	// Full-bleed artwork with smooth left-to-right readability scrim, crisp kicker, display title, and high-contrast Play CTA.
	let {
		title,
		subtitle = '',
		kicker,
		hue,
		mosaic,
		cover,
		href,
		onplay,
		onshuffle
	}: {
		title: string;
		subtitle?: string;
		kicker?: string;
		hue: number;
		mosaic?: number[];
		cover?: string | null;
		href?: string | null;
		onplay: () => void;
		onshuffle?: () => void;
	} = $props();
</script>

<section
	data-desktop-hero
	class="@container rise relative isolate flex min-h-[212px] md:min-h-[234px] overflow-hidden rounded-[20px] border border-outline-variant/65 bg-[#12121a] text-white [box-shadow:var(--seaow-shadow-floating)]"
	style="background-image: linear-gradient(125deg, hsl({hue} 78% 28%) 0%, hsl({(hue + 32) % 360} 68% 18%) 55%, #0c0c12 100%)"
>
	{#if cover}
		<div class="pointer-events-none absolute inset-0 -z-20 overflow-hidden">
			<Cover {hue} {mosaic} src={cover} px={960} class="size-full !rounded-none object-cover scale-[1.03]" />
		</div>
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0 -z-10"
			style="background: linear-gradient(96deg, rgba(10, 10, 14, 0.92) 0%, rgba(10, 10, 14, 0.72) 44%, rgba(10, 10, 14, 0.24) 76%, rgba(10, 10, 14, 0.1) 100%)"
		></div>
	{:else}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0 -z-10"
			style="background: radial-gradient(560px 320px at 78% 46%, hsl({(hue + 24) % 360} 82% 50% / 0.34), transparent 72%)"
		></div>
	{/if}

	<div class="flex w-full items-end justify-between gap-6 p-6 md:px-8 md:py-7">
		<div class="flex max-w-[85%] md:max-w-[66%] min-w-0 flex-col justify-end">
			<p class="mb-2 text-[10.5px] font-bold uppercase tracking-[0.14em] text-white/75">
				{kicker ?? t('mobile.home.forYouTonight')}
			</p>
			<h2 title={title} class="line-clamp-2 text-[28px] md:text-[34px] leading-[1.1] font-extrabold tracking-[-0.03em] text-white drop-shadow-xs">
				{title}
			</h2>
			{#if subtitle}
				<p class="mt-2 truncate md:whitespace-normal md:line-clamp-2 text-[13.5px] font-medium text-white/80">
					{subtitle}
				</p>
			{/if}
			<div class="mt-5 flex flex-wrap items-center gap-2.5">
				<button
					type="button"
					onclick={onplay}
					class="inline-flex h-10 items-center justify-center gap-2 rounded-full bg-white px-5 text-[13.5px] font-bold text-[#0a0a0e] shadow-md transition-transform duration-150 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.03] active:scale-[0.96] cursor-pointer"
				>
					<Play size={16} fill="currentColor" class="translate-x-[1px]" />
					<span>{t('mobile.listen')}</span>
				</button>
				{#if onshuffle}
					<button
						type="button"
						onclick={onshuffle}
						class="inline-flex h-10 items-center justify-center gap-2 rounded-full border border-white/22 bg-white/14 px-4.5 text-[13px] font-semibold text-white backdrop-blur-md transition-[background-color,transform] duration-150 hover:bg-white/22 active:scale-[0.96] cursor-pointer"
					>
						<Shuffle size={15} />
						<span>{t('collection.shuffle')}</span>
					</button>
				{:else if href}
					<a
						{href}
						class="inline-flex h-10 items-center justify-center gap-2 rounded-full border border-white/22 bg-white/14 px-4.5 text-[13px] font-semibold text-white backdrop-blur-md transition-[background-color,transform] duration-150 hover:bg-white/22 active:scale-[0.96]"
					>
						{t('home.open')}
					</a>
				{/if}
			</div>
		</div>
	</div>
</section>
