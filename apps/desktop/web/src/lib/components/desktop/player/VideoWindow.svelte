<!--
  Detached floating Desktop Video Clip window (`__SEAOW_VIDEO__`).
  Synchronizes playback, seek, volume, quality, and borderless fullscreen state with the main Desktop engine.
-->
<script lang="ts">
	import { onMount } from 'svelte';
	import { invoke } from '@tauri-apps/api/core';
	import { emit, listen } from '#lib/shared/events.ts';
	import { Copy, Minus, Square, X } from '#lib/icons/index.ts';
	import VideoPlayerOverlay, { type VideoQualityId } from '#lib/components/shared/player/VideoPlayerOverlay.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import type { EngineSnapshot } from '#lib/shared/player.svelte.ts';
	import { appWindow } from '#lib/desktop/window.ts';
	import { videoWindowShortcut } from '#lib/desktop/videoShortcuts.ts';

	let windowRoot = $state<HTMLDivElement>();
	let videoEl = $state<HTMLVideoElement>();
	let videoUrl = $state<string | null>(null);
	let loadedUrl: string | null = null;
	let lastSeekAt = 0;
	let clickTimer: ReturnType<typeof setTimeout> | undefined;
	let title = $state('');
	let playing = $state(false);
	let position = $state(0);
	let duration = $state(0);
	let volume = $state(70);
	let muted = $state(false);
	let quality = $state<VideoQualityId>('auto');
	let fullscreen = $state(false);
	let maximized = $state(false);
	let qualityOpen = $state(false);
	let disposed = false;
	let snapshotVersion = 0;
	let snapshotPending = $state(0);
	let controlsFocused = $state(false);
	let offMetadata = () => {};
	const mediaAvailable = $derived(Boolean(videoUrl));

	let hovered = $state(true);
	let hoverTimer: ReturnType<typeof setTimeout> | undefined;

	function resetHover() {
		hovered = true;
		clearTimeout(hoverTimer);
		hoverTimer = setTimeout(() => {
			if (playing && !qualityOpen && !controlsFocused) {
				hovered = false;
			}
		}, 2800);
	}

	async function invokeCmd(cmd: string, args: Record<string, unknown> = {}) {
		if (!appWindow.available) return;
		return invoke(cmd, args).catch(() => undefined);
	}

	async function emitAction(action: string, extra: Record<string, unknown> = {}) {
		if (!appWindow.available) return;
		if (!mediaAvailable && ['toggle_pause', 'prev', 'next', 'seek'].includes(action)) return;
		return emit('seaow://video-action', { action, ...extra }).catch(() => undefined);
	}

	function togglePlayback() {
		if (!mediaAvailable) return;
		playing = !playing;
		void emitAction('toggle_pause');
		resetHover();
	}

	function setFocusTarget(target: EventTarget | null) {
		const el = target as Element | null;
		controlsFocused = Boolean(el && windowRoot?.contains(el) && !el.closest('[data-video-surface]'));
		resetHover();
	}

	function handleSurfaceClick() {
		if (!mediaAvailable) return;
		clearTimeout(clickTimer);
		const clickedUrl = videoUrl;
		clickTimer = setTimeout(() => {
			if (!disposed && videoUrl === clickedUrl) togglePlayback();
		}, 200);
	}

	function handleSurfaceDblClick() {
		clearTimeout(clickTimer);
		if (!mediaAvailable) return;
		void invokeCmd('video_fullscreen', { on: !fullscreen });
		resetHover();
	}

	function syncVideo(url: string | null, isPlaying: boolean, pos: number) {
		if (!videoEl) return;
		if (!url) {
			offMetadata();
			if (loadedUrl !== null) {
				loadedUrl = null;
				videoEl.pause();
				videoEl.removeAttribute('src');
				videoEl.load();
			}
			return;
		}
		if (loadedUrl !== url) {
			offMetadata();
			loadedUrl = url;
			videoEl.src = url;
			videoEl.load();
			const el = videoEl;
			const onReady = () => {
				if (disposed || loadedUrl !== url) return;
				const targetPos = Number.isFinite(position) && position > 0.2 ? position : 0;
				if (targetPos > 0 && Math.abs(el.currentTime - targetPos) > 0.35) {
					try {
						lastSeekAt = performance.now();
						el.currentTime = targetPos;
					} catch {}
				}
				if (playing && el.paused) {
					void el.play().catch(() => {});
				}
			};
			if (el.readyState >= 1) {
				onReady();
			} else {
				el.addEventListener('loadedmetadata', onReady, { once: true });
				offMetadata = () => el.removeEventListener('loadedmetadata', onReady);
			}
			return;
		}

		if (
			!videoEl.seeking &&
			videoEl.readyState >= 2 &&
			Number.isFinite(pos) &&
			Number.isFinite(videoEl.currentTime)
		) {
			const drift = Math.abs(videoEl.currentTime - pos);
			const now = performance.now();
			if (drift > 2.5 || (drift > 0.9 && now - lastSeekAt > 1500)) {
				try {
					lastSeekAt = now;
					videoEl.currentTime = pos;
				} catch {}
			}
		}

		if (isPlaying) {
			if (videoEl.readyState >= 1 && !videoEl.seeking && videoEl.paused) {
				void videoEl.play().catch(() => {});
			}
		} else if (!videoEl.paused) {
			videoEl.pause();
		}
	}

	$effect(() => {
		syncVideo(videoUrl, playing, position);
	});

	async function refreshSnapshot() {
		const version = ++snapshotVersion;
		snapshotPending += 1;
		try {
			const snap = (await invokeCmd('player_snapshot')) as EngineSnapshot | undefined;
			if (!snap || disposed || version !== snapshotVersion) return;
			title = snap.title ?? '';
			playing = Boolean(snap.active && !snap.paused);
			position = snap.position || 0;
			duration = snap.duration || 0;
			if (typeof snap.volume === 'number') volume = snap.volume;
			if (typeof snap.muted === 'boolean') muted = snap.muted;
			if (snap.videoQuality) quality = snap.videoQuality;
			videoUrl = snap.videoUrl ?? null;
		} catch {}
		finally { if (!disposed) snapshotPending -= 1; }
	}

	onMount(() => {
		disposed = false;
		resetHover();

		let offResize = () => {};
		const syncMax = async () => {
			const value = await appWindow.isMaximized();
			if (!disposed) maximized = value;
		};
		void syncMax();
		void appWindow.onResized(syncMax).then((u) => {
			if (disposed) u();
			else offResize = u;
		});

		const unsubs: (() => void)[] = [];
		if (appWindow.available) {
			void Promise.allSettled([
				listen<{
					type: string;
					position?: number;
					duration?: number;
					paused?: boolean;
				}>('seaow://playback', ({ payload: e }) => {
					if (disposed) return;
					if (e.type === 'position') {
						if (typeof e.position === 'number') position = e.position;
						if (typeof e.duration === 'number' && e.duration > 0) duration = e.duration;
					} else if (e.type === 'paused' && typeof e.paused === 'boolean') {
						playing = !e.paused;
					} else if (e.type === 'loaded') {
						void refreshSnapshot();
					} else if (e.type === 'halted' || e.type === 'ended') {
						playing = false;
					}
				}),
				listen<{
					type: string;
					on: boolean;
					videoUrl?: string | null;
					title?: string | null;
				}>('seaow://video', ({ payload: e }) => {
					if (disposed) return;
					snapshotVersion += 1;
					if (e.type === 'showing') {
						if (typeof e.title === 'string' && e.title) {
							title = e.title;
						}
						if (e.on && e.videoUrl) {
							videoUrl = e.videoUrl;
							void refreshSnapshot();
						} else if (!e.on) {
							videoUrl = null;
						}
					} else if (e.type === 'floating') {
						if (e.on) {
							void refreshSnapshot();
						} else {
							videoUrl = null;
							playing = false;
						}
					} else if (e.type === 'fullscreen') {
						fullscreen = e.on;
						resetHover();
					}
				}),
				listen<{ quality: string }>('seaow://video-quality', ({ payload: e }) => {
					if (disposed) return;
					if (e.quality) quality = e.quality as VideoQualityId;
				}),
				listen<{ volume: number; muted: boolean }>('seaow://volume', ({ payload: e }) => {
					if (disposed) return;
					if (typeof e.volume === 'number') volume = e.volume;
					if (typeof e.muted === 'boolean') muted = e.muted;
				})
			]).then((registered) => {
				for (const result of registered) {
					if (result.status !== 'fulfilled') continue;
					if (disposed) result.value();
					else unsubs.push(result.value);
				}
				if (!disposed) void refreshSnapshot();
			});
		}
		void refreshSnapshot();

		return () => {
			disposed = true;
			clearTimeout(hoverTimer);
			clearTimeout(clickTimer);
			offMetadata();
			videoEl?.pause();
			offResize();
			unsubs.forEach((u) => u());
		};
	});

	function handleKeydown(e: KeyboardEvent) {
		if (e.key === 'Tab') resetHover();
		const action = videoWindowShortcut(e, { fullscreen, mediaAvailable, qualityOpen });
		if (!action) return;
		e.preventDefault();
		e.stopPropagation();
		if (action === 'toggle') togglePlayback();
		else if (action === 'close-quality') qualityOpen = false;
		else void invokeCmd('video_fullscreen', { on: action === 'fullscreen' ? !fullscreen : false });
		resetHover();
	}

	const winBtn =
		'state grid h-9 w-11 place-items-center text-white/85 hover:bg-white/12 hover:text-white transition-colors cursor-pointer';
</script>

<svelte:window onkeydown={handleKeydown} onmousemove={resetHover} onpointermove={resetHover} />

<!-- Floating Video Window with Windows Title Bar (- □ X) and Overlaid YouTube-Style Player -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	bind:this={windowRoot}
	class="relative flex h-screen w-screen flex-col overflow-hidden bg-black text-white select-none"
	onfocusin={(e) => setFocusTarget(e.target)}
	onfocusout={(e) => setFocusTarget(e.relatedTarget)}
	onmousemove={resetHover}
	onpointermove={resetHover}
	onmouseenter={resetHover}
	onmouseleave={() => {
		if (fullscreen) return;
		clearTimeout(hoverTimer);
		if (playing && !qualityOpen && !controlsFocused) hovered = false;
	}}
>
	{#if !maximized && !fullscreen && appWindow.available}
		<div class="fixed inset-x-2 top-0 z-[70] h-1 cursor-n-resize" onmousedown={() => appWindow.startResizeDragging('North')}></div>
		<div class="fixed inset-x-2 bottom-0 z-[70] h-1 cursor-s-resize" onmousedown={() => appWindow.startResizeDragging('South')}></div>
		<div class="fixed inset-y-2 left-0 z-[70] w-1 cursor-w-resize" onmousedown={() => appWindow.startResizeDragging('West')}></div>
		<div class="fixed top-9 bottom-2 right-0 z-[70] w-1 cursor-e-resize" onmousedown={() => appWindow.startResizeDragging('East')}></div>
		<div class="fixed top-0 left-0 z-[71] size-2 cursor-nw-resize" onmousedown={() => appWindow.startResizeDragging('NorthWest')}></div>
		<div class="fixed bottom-0 left-0 z-[71] size-2 cursor-sw-resize" onmousedown={() => appWindow.startResizeDragging('SouthWest')}></div>
		<div class="fixed bottom-0 right-0 z-[71] size-2 cursor-se-resize" onmousedown={() => appWindow.startResizeDragging('SouthEast')}></div>
	{/if}

	<!-- Top Bar: Windows Title Bar (- □ X) when floating, or Fullscreen Header when fullscreen -->
	{#if fullscreen}
		<div
			class={[
				'absolute inset-x-0 top-0 z-30 flex items-center justify-between bg-gradient-to-b from-black/90 via-black/50 to-transparent px-6 py-4 transition-opacity duration-250',
				hovered || !playing || controlsFocused ? 'opacity-100 pointer-events-auto' : 'opacity-0 pointer-events-none'
			]}
		>
			<span class="min-w-0 truncate pr-4 text-title-md font-medium text-white">{title}</span>
			<div class="hidden shrink-0 text-label-md text-white/60 sm:block">
				{t('video.escHint')}
			</div>
		</div>
	{:else}
		<div
			data-tauri-drag-region
			class={[
				'absolute inset-x-0 top-0 z-30 flex h-9 items-center justify-between bg-gradient-to-b from-black/90 via-black/55 to-transparent pl-3.5 transition-opacity duration-250',
				hovered || !playing || controlsFocused ? 'opacity-100 pointer-events-auto' : 'opacity-0 pointer-events-none'
			]}
		>
			<p data-tauri-drag-region class="min-w-0 flex-1 truncate pr-3 text-label-md font-medium text-white/90">
				{title || t('player.video')}
			</p>
			<div class="flex shrink-0 items-center">
				<button type="button" class={winBtn} aria-label={t('window.minimize')} onclick={() => void appWindow.minimize()}>
					<Minus size={18} />
				</button>
				<button
					type="button"
					class={winBtn}
					aria-label={maximized ? t('window.restore') : t('window.maximize')}
					onclick={() => void appWindow.toggleMaximize()}
				>
					{#if maximized}<Copy size={14} class="-scale-x-100" />{:else}<Square size={14} />{/if}
				</button>
				<button
					type="button"
					class="{winBtn} hover:bg-error! hover:text-on-error!"
					aria-label={t('common.close')}
					onclick={() => void invokeCmd('video_float', { on: false })}
				>
					<X size={18} />
				</button>
			</div>
		</div>
	{/if}

	<!-- Video Surface -->
	<div
		data-video-surface
		role="button"
		tabindex={mediaAvailable ? 0 : -1}
		aria-label={playing ? t('player.pause') : t('player.play')}
		aria-pressed={playing}
		aria-disabled={!mediaAvailable}
		class="relative z-0 flex size-full items-center justify-center overflow-hidden rounded-[2px] bg-black cursor-pointer focus-visible:outline-offset-[-4px]"
		onclick={handleSurfaceClick}
		ondblclick={handleSurfaceDblClick}
		onkeydown={handleKeydown}
	>
		{#if !mediaAvailable}
			<p role="status" class="pointer-events-none absolute inset-x-6 top-1/2 -translate-y-1/2 text-center text-body-md text-white/65">{snapshotPending > 0 ? t('player.loading') : t('video.none')}</p>
		{/if}
		<video
			bind:this={videoEl}
			muted
			playsinline
			preload="auto"
			crossorigin="anonymous"
			onseeked={() => {
				if (playing && videoEl && videoEl.paused) {
					void videoEl.play().catch(() => {});
				}
			}}
			class="size-full object-contain pointer-events-none select-none rounded-[2px] overflow-hidden"
		></video>
	</div>

	<!-- YouTube-Style Overlaid Bottom Controls -->
	<VideoPlayerOverlay
		visible={hovered || controlsFocused}
		disabled={!mediaAvailable}
		{playing}
		elapsed={position}
		length={duration}
		{volume}
		{muted}
		{quality}
		floating={true}
		{fullscreen}
		bind:qualityOpen
		ontoggle={togglePlayback}
		onprev={() => {
			void emitAction('prev');
			resetHover();
		}}
		onnext={() => {
			void emitAction('next');
			resetHover();
		}}
		onseek={(sec) => {
			if (!mediaAvailable || !Number.isFinite(sec) || duration <= 0) return;
			sec = Math.min(duration, Math.max(0, sec));
			position = sec;
			if (videoEl && videoEl.readyState >= 1) {
				try {
					videoEl.currentTime = sec;
				} catch {}
			}
			void emitAction('seek', { seconds: sec });
			resetHover();
		}}
		onvolume={(v) => {
			volume = v;
			muted = v === 0;
			void emitAction('volume', { volume: v });
			resetHover();
		}}
		ontogglemute={() => {
			if (muted && volume === 0) volume = 50;
			muted = !muted;
			void emitAction('mute');
			resetHover();
		}}
		onquality={(q) => {
			if (!mediaAvailable) return;
			quality = q;
			void invokeCmd('player_video_quality', { quality: q });
			resetHover();
		}}
		onfloat={() => {
			void emitAction('dock');
		}}
		onfullscreen={() => {
			void invokeCmd('video_fullscreen', { on: !fullscreen });
			resetHover();
		}}
	/>
</div>
