<!--
  Fullscreen Video Overlay with YouTube-style auto-hiding controls.
  Portal-mounted above the main shell when `player.videoFullscreen && !player.videoFloating`.
-->
<script lang="ts">
	import { fade } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import VideoPlayerOverlay from './VideoPlayerOverlay.svelte';
	import { desktopFocus, portal } from './nowPlayingLayout.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';

	let {
		cur,
		isMobileDevice,
		idle,
		fullscreenStage = $bindable(),
		fullscreenQualityOpen = $bindable(false),
		onresetidle,
		onstagepointerdown,
		onstageclick,
		onstagedblclick,
		onexitautofullscreen
	}: {
		cur: Track;
		isMobileDevice: boolean;
		idle: boolean;
		fullscreenStage: HTMLElement | undefined;
		fullscreenQualityOpen: boolean;
		onresetidle: () => void;
		onstagepointerdown: (e: PointerEvent) => void;
		onstageclick: () => void;
		onstagedblclick: () => void;
		onexitautofullscreen: () => void;
	} = $props();
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	use:portal
	use:desktopFocus={{ mobile: isMobileDevice, closeFirst: false }}
	transition:fade={{ duration: 200, easing: cubicOut }}
	class="fixed inset-0 z-[200] flex flex-col bg-black text-white select-none overflow-hidden outline-none focus:outline-none focus-visible:outline-none"
	onmousemove={onresetidle}
	onpointermove={onresetidle}
	onpointerdown={onresetidle}
	role="dialog"
	tabindex="-1"
	aria-label={cur.title}
>
	<!-- Top Bar Overlaid on Video: Title, Artist, ESC hint -->
	<div
		class={[
			'absolute inset-x-0 top-0 z-30 transform-gpu flex items-center justify-between px-6 py-4 bg-gradient-to-b from-black/90 via-black/50 to-transparent transition-opacity duration-300',
			idle && player.playing ? 'opacity-0 pointer-events-none' : 'opacity-100 pointer-events-auto'
		]}
	>
		<div class="min-w-0 truncate pr-4">
			<span class="font-medium text-title-md text-white truncate">{cur.title}</span>
			<span class="text-body-md text-white/70"> · {cur.artist}</span>
		</div>
		<div class="text-label-md text-white/60 hidden sm:block shrink-0">
			{t('video.escHint')}
		</div>
	</div>

	<!-- Central Video Stage -->
	<div
		bind:this={fullscreenStage}
		onpointerdown={onstagepointerdown}
		onclick={onstageclick}
		ondblclick={onstagedblclick}
		class="size-full bg-black flex items-center justify-center relative z-0 overflow-hidden rounded-[2px] cursor-pointer"
	>
		{#if !inTauri}
			<div class="aspect-video max-h-full max-w-full bg-neutral-950 text-center grid place-items-center text-white">{t('player.video')}</div>
		{/if}
	</div>

	<!-- Overlaid YouTube-Style Bottom Player Controls -->
	<VideoPlayerOverlay
		visible={!idle}
		playing={player.playing}
		elapsed={player.elapsed}
		length={player.length}
		volume={player.volume}
		muted={player.muted}
		quality={player.videoQuality}
		floating={player.videoFloating}
		fullscreen={true}
		bind:qualityOpen={fullscreenQualityOpen}
		ontoggle={() => {
			player.toggle();
			onresetidle();
		}}
		onprev={() => {
			player.prev();
			onresetidle();
		}}
		onnext={() => {
			player.next();
			onresetidle();
		}}
		onseek={(v) => {
			player.seek(v);
			onresetidle();
		}}
		onvolume={(v) => {
			player.volume = v;
			player.muted = v === 0;
			onresetidle();
		}}
		ontogglemute={() => {
			if (player.muted && player.volume === 0) player.volume = 50;
			player.muted = !player.muted;
			onresetidle();
		}}
		onquality={(q) => {
			player.setVideoQuality(q);
			onresetidle();
		}}
		onfloat={() => {
			onexitautofullscreen();
			void player.fullscreenVideo(false);
			void player.floatVideo(true);
		}}
		onfullscreen={() => {
			onexitautofullscreen();
			void player.fullscreenVideo(false);
		}}
	/>
</div>
