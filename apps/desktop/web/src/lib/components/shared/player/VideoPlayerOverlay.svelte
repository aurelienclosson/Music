<script lang="ts">
	import {
		FastForward,
		Maximize,
		Minimize2,
		Pause,
		PictureInPicture2,
		Play,
		Rewind,
		Volume1,
		Volume2,
		VolumeX
	} from '#lib/icons/index.ts';
	import Slider from '#lib/components/shared/ui/Slider.svelte';
	import MobileSlider from '#lib/components/mobile/ui/MobileSlider.svelte';
	import Select from '#lib/components/shared/ui/Select.svelte';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { fmt } from '#lib/shared/mock.ts';

	export type VideoQualityId = 'auto' | '1080' | '720' | '480' | '360';

	let {
		visible = true,
		disabled = false,
		playing = false,
		elapsed = 0,
		length = 0,
		volume = 70,
		muted = false,
		quality = 'auto' as VideoQualityId,
		floating = false,
		fullscreen = false,
		qualityOpen = $bindable(false),
		ontoggle,
		onprev,
		onnext,
		onseek,
		onvolume,
		ontogglemute,
		onquality,
		onfloat,
		onfullscreen
	}: {
		visible?: boolean;
		disabled?: boolean;
		playing?: boolean;
		elapsed?: number;
		length?: number;
		volume?: number;
		muted?: boolean;
		quality?: VideoQualityId;
		floating?: boolean;
		fullscreen?: boolean;
		qualityOpen?: boolean;
		ontoggle?: () => void;
		onprev?: () => void;
		onnext?: () => void;
		onseek?: (seconds: number) => void;
		onvolume?: (volume: number) => void;
		ontogglemute?: () => void;
		onquality?: (quality: VideoQualityId) => void;
		onfloat?: () => void;
		onfullscreen?: () => void;
	} = $props();

	const qualities: { id: VideoQualityId; label: string }[] = $derived([
		{ id: 'auto', label: t('video.qualityAuto') },
		{ id: '1080', label: '1080p' },
		{ id: '720', label: '720p' },
		{ id: '480', label: '480p' },
		{ id: '360', label: '360p' }
	]);

	let seekPreview = $state<number | null>(null);
	let seekDragging = $state(false);
	let volDragging = $state(false);
	let overlayHovered = $state(false);
	let overlayFocused = $state(false);

	const displayElapsed = $derived(disabled ? 0 : (seekPreview ?? elapsed));
	const vol = $derived(muted ? 0 : volume);
	const shown = $derived(visible || qualityOpen || !playing || overlayHovered || (!isAndroid && overlayFocused) || seekDragging || volDragging);
	const btn = `${isAndroid ? 'size-11' : 'size-8.5'} grid shrink-0 place-items-center rounded-full text-white/95 transition-[transform,background-color,color] duration-200 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.08] hover:bg-white/15 hover:text-white active:scale-[0.92] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white disabled:opacity-40 disabled:cursor-default disabled:hover:scale-100 cursor-pointer`;
</script>

<!-- YouTube-style Overlaid Video Player Controls on Hover -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	inert={isAndroid && !shown}
	onclick={(e) => e.stopPropagation()}
	ondblclick={(e) => e.stopPropagation()}
	onpointerenter={() => (overlayHovered = true)}
	onpointerleave={() => (overlayHovered = false)}
	onfocusin={() => (overlayFocused = true)}
	onfocusout={(e) => { overlayFocused = e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget); }}
	class={[
		isAndroid ? 'mobile-video-controls' : 'desktop-video-controls',
		'absolute inset-x-0 bottom-0 z-30 transform-gpu flex flex-col gap-2 bg-gradient-to-t from-black/90 via-black/45 to-transparent px-4 pt-12 pb-3.5 text-white select-none transition-[opacity,transform] duration-250 ease-out',
		shown ? 'translate-y-0 opacity-100 pointer-events-auto' : 'translate-y-1.5 opacity-0 pointer-events-none'
	]}
>
	<!-- Full-width Seek Slider right above the floating control pills -->
	<div class="w-full px-1">
		{#if isAndroid}
			<div class="flex justify-between gap-2 text-label-sm font-mono tabular-nums text-white/90">
				<span>{fmt(displayElapsed)}</span>
				<span>{fmt(length)}</span>
			</div>
			{#key player.current?.id}
			<MobileSlider label={t('player.position')} value={elapsed} max={length} disabled={disabled || !onseek} step={0.25} keyboardStep={5} bind:preview={seekPreview} bind:dragging={seekDragging} formatValue={(value) => `${fmt(value)} / ${fmt(length)}`} onchange={(v) => onseek?.(v)} />
			{/key}
		{:else}
		<Slider
			label={t('player.position')}
			value={elapsed}
			max={length}
			disabled={disabled || length <= 0}
			valuetext={`${fmt(displayElapsed)} / ${fmt(length)}`}
			fill="bg-white"
			step={0.25}
			bind:preview={seekPreview}
			bind:dragging={seekDragging}
			onchange={(v) => onseek?.(v)}
		/>
		{/if}
	</div>

	<!-- Bottom Row: Left Pill (Play, Prev, Next, Volume, Time) & Right Pill (Quality, PiP, Fullscreen) -->
	<div class="video-control-row flex items-center justify-between gap-2">
		<!-- Left Dark Glass Pill (YouTube style) -->
		<div style:min-height={isAndroid ? '48px' : undefined} class="inline-flex h-10.5 min-w-0 items-center gap-0.5 rounded-full border border-white/12 bg-black/65 px-1.5 backdrop-blur-xl shadow-[0_8px_24px_rgb(0_0_0/0.5)]">
			<button
				type="button"
				class={btn}
				disabled={disabled || !ontoggle}
				onclick={() => ontoggle?.()}
				title={playing ? t('player.pause') : t('player.play')}
				aria-label={playing ? t('player.pause') : t('player.play')}
			>
				{#if playing}
					<Pause size={19} fill="currentColor" />
				{:else}
					<Play size={19} fill="currentColor" class="ml-0.5" />
				{/if}
			</button>

			{#if onprev}
				<button
					type="button"
					class="{btn} max-sm:hidden"
					disabled={disabled}
					onclick={() => onprev?.()}
					title={t('player.prev')}
					aria-label={t('player.prev')}
				>
					<Rewind size={17} fill="currentColor" />
				</button>
			{/if}

			{#if onnext}
				<button
					type="button"
					class={btn}
					disabled={disabled}
					onclick={() => onnext?.()}
					title={t('player.next')}
					aria-label={t('player.next')}
				>
					<FastForward size={17} fill="currentColor" />
				</button>
			{/if}

			<!-- Volume with expandable slider on hover (Desktop only) -->
			<div class="group/vol hidden md:flex items-center">
				<button
					type="button"
					class={btn}
					disabled={!ontogglemute}
					onclick={() => ontogglemute?.()}
					title={muted ? t('player.unmute') : t('player.mute')}
					aria-label={muted ? t('player.unmute') : t('player.mute')}
				>
					{#if vol === 0}
						<VolumeX size={18} />
					{:else if vol < 50}
						<Volume1 size={18} />
					{:else}
						<Volume2 size={18} />
					{/if}
				</button>
				<div
					class={[
						'overflow-hidden transition-[width,opacity,margin] duration-200 ease-out max-sm:hidden',
						volDragging
							? 'mx-1.5 w-20 opacity-100'
							: 'w-0 opacity-0 group-hover/vol:mx-1.5 group-hover/vol:w-20 group-hover/vol:opacity-100 group-focus-within/vol:mx-1.5 group-focus-within/vol:w-20 group-focus-within/vol:opacity-100'
					]}
				>
					<Slider
						class="w-20"
						label={t('player.volume')}
						value={vol}
						max={100}
						disabled={!onvolume}
						fill="bg-white"
						bind:dragging={volDragging}
						oninput={(v) => onvolume?.(v)}
						onchange={(v) => onvolume?.(v)}
					/>
				</div>
			</div>

			<!-- Timestamp -->
			{#if !isAndroid}
			<span class="px-2.5 text-label-md font-mono tabular-nums text-white/90 whitespace-nowrap">
				{fmt(displayElapsed)} / {fmt(length)}
			</span>
			{/if}
		</div>

		<!-- Right Dark Glass Pill (Quality, PiP / Floating Window, Fullscreen) -->
		<div style:min-height={isAndroid ? '48px' : undefined} class="inline-flex h-10.5 shrink-0 items-center gap-0.5 rounded-full border border-white/12 bg-black/65 px-1.5 backdrop-blur-xl shadow-[0_8px_24px_rgb(0_0_0/0.5)]">
			<!-- Quality Dropdown -->
			<div class={['relative', isAndroid ? 'mobile-video-quality' : 'desktop-video-quality']}>
				{#if isAndroid}
					<Select label={t('video.quality')} value={quality} options={qualities.map((option) => ({ ...option, label: option.id === 'auto' ? 'Auto' : option.label }))} bind:open={qualityOpen} disabled={disabled || !onquality} onchange={(next) => onquality?.(next)} />
				{:else}
					<Select label={t('video.quality')} value={quality} options={qualities} bind:open={qualityOpen} disabled={disabled || !onquality} onchange={(next) => onquality?.(next)} />
				{/if}
			</div>

			<!-- Picture in Picture (Floating window / Dock back — Desktop only) -->
			{#if onfloat}
				<button
					type="button"
					class="{btn} max-md:hidden"
					onclick={() => onfloat?.()}
					title={floating ? t('video.dock') : t('video.window')}
					aria-label={floating ? t('video.dock') : t('video.window')}
				>
					<PictureInPicture2 size={18} />
				</button>
			{/if}

			<!-- Fullscreen / Reduce -->
			{#if onfullscreen}
				<button
					type="button"
					class={btn}
					onclick={() => onfullscreen?.()}
					title={fullscreen ? t('video.reduce') : t('video.fullscreen')}
					aria-label={fullscreen ? t('video.reduce') : t('video.fullscreen')}
				>
					{#if fullscreen}
						<Minimize2 size={18} />
					{:else}
						<Maximize size={18} />
					{/if}
				</button>
			{/if}
		</div>
	</div>
</div>

<style>
	.desktop-video-controls {
		container-type: inline-size;
		--fg: #fff;
	}

	.desktop-video-quality :global(button[aria-haspopup='listbox']) {
		height: 34px;
		padding: 0 10px;
		gap: 4px;
		color: #fff;
		border-color: transparent;
		background: transparent;
		box-shadow: none;
	}

	.desktop-video-quality :global(button[aria-haspopup='listbox']:hover) {
		background: rgb(255 255 255 / 0.15);
	}

	.desktop-video-quality :global(button[aria-haspopup='listbox']:disabled) {
		opacity: 0.4;
		cursor: default;
	}

	.desktop-video-quality :global(button[aria-haspopup='listbox'] svg) {
		color: rgb(255 255 255 / 0.8);
	}

	@container (max-width: 590px) {
		.desktop-video-controls .video-control-row {
			flex-wrap: wrap;
			justify-content: center;
		}
	}
	/* Keep the portaled native-quality trigger compact even inside a narrow portrait clip. */
	.mobile-video-quality :global(button[aria-haspopup='listbox']) {
		padding-inline: 12px;
		gap: 4px;
	}

	/* Preserve 44px controls while leaving room for the widest quality label at 320px. */
	@media (max-width: 400px) {
		.mobile-video-controls {
			padding-inline: 12px;
		}
		.mobile-video-controls .video-control-row > div {
			padding-inline: 4px;
		}
		.mobile-video-quality :global(button[aria-haspopup='listbox']) {
			padding-inline: 8px;
		}
	}
</style>
