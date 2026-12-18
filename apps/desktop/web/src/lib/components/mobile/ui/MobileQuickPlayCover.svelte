<script lang="ts">
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';

	let {
		hue,
		src = undefined,
		mosaic = undefined,
		px = 384,
		rounded = 'rounded-[16px]',
		downloaded = false,
		playLabel = '',
		onquickplay = undefined,
		class: klass = ''
	}: {
		hue: number;
		src?: string;
		mosaic?: number[];
		px?: number;
		rounded?: string;
		downloaded?: boolean;
		playLabel?: string;
		onquickplay?: (e: MouseEvent) => void;
		class?: string;
	} = $props();
</script>

<div class={['relative aspect-square w-full overflow-hidden', rounded, klass]}>
	<Cover {hue} {src} {mosaic} {px} class={`size-full ${rounded}`} />
	{#if downloaded}
		<span
			class="pointer-events-none absolute top-2 left-2 grid size-6 place-items-center rounded-full bg-[var(--mob-bg-canvas)]/92 shadow-sm"
			aria-label={t('offline.downloaded')}
		>
			<MobileStatusIcon kind="download-done" size={15} />
		</span>
	{/if}
	{#if onquickplay}
		<button
			type="button"
			onclick={(e) => {
				e.preventDefault();
				e.stopPropagation();
				onquickplay(e);
			}}
			aria-label={playLabel || t('common.play')}
			class="absolute right-2.5 bottom-2.5 z-10 grid size-[34px] place-items-center rounded-full border border-white/15 bg-[#121218]/78 text-white shadow-md transition-transform duration-150 ease-[cubic-bezier(0.22,1,0.36,1)] active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
		>
			<PhosphorIcon name="play-fill" size={14} class="translate-x-[1px]" />
		</button>
	{/if}
</div>
