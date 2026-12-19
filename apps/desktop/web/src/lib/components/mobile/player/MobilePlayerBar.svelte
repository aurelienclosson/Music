<script lang="ts">
	import { fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import PixelWaveProgress from '#lib/components/mobile/ui/PixelWaveProgress.svelte';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const cur = $derived(player.current);
	const curCover = $derived(cur ? (offline.getTrack(cur.id)?.cover ?? cur.cover) : undefined);
	const waiting = $derived(player.loading || player.buffering);
	const hasExternalAudio = $derived(connect.isRemoteMode || connect.bluetoothOutputs.some((d) => d.active));

	interface MiniTouchState {
		x: number;
		y: number;
		lastX: number;
		lastY: number;
		lastTime: number;
		velX: number;
		velY: number;
		axis: 'none' | 'x' | 'y';
		id: number;
		timer?: ReturnType<typeof setTimeout>;
	}

	let miniTouch: MiniTouchState | null = null;
	let suppressSwipeClick = false;
	let dragX = $state(0);
	let dragY = $state(0);
	let snapping = $state(false);
	let snapTimer: ReturnType<typeof setTimeout> | null = null;

	function resetMiniDrag(animate: boolean) {
		if (snapTimer !== null) {
			clearTimeout(snapTimer);
			snapTimer = null;
		}
		if (!animate || (dragX === 0 && dragY === 0)) {
			snapping = false;
			dragX = 0;
			dragY = 0;
			return;
		}
		snapping = true;
		dragX = 0;
		dragY = 0;
		snapTimer = setTimeout(() => {
			snapTimer = null;
			snapping = false;
		}, 240);
	}

	function onMiniTouchStart(e: TouchEvent) {
		if (miniTouch?.timer !== undefined && typeof clearTimeout === 'function') {
			clearTimeout(miniTouch.timer);
		}
		if (snapTimer !== null) {
			clearTimeout(snapTimer);
			snapTimer = null;
			snapping = false;
		}
		miniTouch = null;
		suppressSwipeClick = false;
		if (e.touches.length === 1) {
			const tx = e.touches[0].clientX;
			const ty = e.touches[0].clientY;
			const entry: MiniTouchState = {
				x: tx,
				y: ty,
				lastX: tx,
				lastY: ty,
				lastTime: Date.now(),
				velX: 0,
				velY: 0,
				axis: 'none',
				id: e.touches[0].identifier
			};
			if (typeof setTimeout === 'function' && player.current && typeof ui.openMobileTrackActions === 'function') {
				const targetTrack = player.current;
				entry.timer = setTimeout(() => {
					suppressSwipeClick = true;
					miniTouch = null;
					ui.openMobileTrackActions(targetTrack);
				}, 480);
			}
			miniTouch = entry;
		}
	}

	function onMiniTouchMove(e: TouchEvent) {
		if (!miniTouch || e.touches.length !== 1) return;
		const touch = e.touches[0];
		if (touch.identifier !== miniTouch.id) return;
		const now = Date.now();
		const dt = Math.max(1, now - miniTouch.lastTime);
		miniTouch.velX = (touch.clientX - miniTouch.lastX) / dt;
		miniTouch.velY = (touch.clientY - miniTouch.lastY) / dt;
		miniTouch.lastX = touch.clientX;
		miniTouch.lastY = touch.clientY;
		miniTouch.lastTime = now;

		const dx = touch.clientX - miniTouch.x;
		const dy = touch.clientY - miniTouch.y;
		if ((Math.abs(dx) > 10 || Math.abs(dy) > 10) && miniTouch.timer !== undefined) {
			clearTimeout(miniTouch.timer);
			miniTouch.timer = undefined;
		}
		if (miniTouch.axis === 'none') {
			if (Math.abs(dx) < 8 && Math.abs(dy) < 8) return;
			if (dy < -8 && Math.abs(dy) > Math.abs(dx) * 1.15) {
				miniTouch.axis = 'y';
			} else if (Math.abs(dx) > 10 && Math.abs(dx) > Math.abs(dy) * 1.2) {
				miniTouch.axis = 'x';
			}
		}
		if (miniTouch.axis === 'y') {
			if (e.cancelable) e.preventDefault();
			dragY = Math.max(-52, Math.min(10, dy * 0.55));
		} else if (miniTouch.axis === 'x') {
			if (e.cancelable) e.preventDefault();
			dragX = Math.max(-84, Math.min(84, dx * 0.58));
		}
	}

	function onMiniTouchEnd(e: TouchEvent) {
		if (miniTouch?.timer !== undefined && typeof clearTimeout === 'function') {
			clearTimeout(miniTouch.timer);
			miniTouch.timer = undefined;
		}
		if (!miniTouch || e.touches.length !== 0 || e.changedTouches.length !== 1 || e.changedTouches[0].identifier !== miniTouch.id) {
			miniTouch = null;
			resetMiniDrag(true);
			return;
		}
		const dx = e.changedTouches[0].clientX - miniTouch.x;
		const dy = e.changedTouches[0].clientY - miniTouch.y;
		const { velX, velY, axis } = miniTouch;
		miniTouch = null;

		if ((dy < -28 && Math.abs(dy) > Math.abs(dx) * 1.15) || (axis === 'y' && dy < -16 && velY <= -0.45)) {
			suppressSwipeClick = true;
			resetMiniDrag(false);
			ui.expanded = true;
		} else if ((dx < -44 && Math.abs(dx) > Math.abs(dy) * 1.2) || (axis === 'x' && dx < -22 && velX <= -0.45)) {
			suppressSwipeClick = true;
			resetMiniDrag(true);
			player.next();
		} else if ((dx > 44 && Math.abs(dx) > Math.abs(dy) * 1.2) || (axis === 'x' && dx > 22 && velX >= 0.45)) {
			suppressSwipeClick = true;
			resetMiniDrag(true);
			player.prev();
		} else {
			resetMiniDrag(true);
		}
		// A recognized swipe must not also activate the button beneath the finger.
		if (suppressSwipeClick && e.cancelable) e.preventDefault();
	}

	function onMiniClickCapture(e: MouseEvent) {
		if (!suppressSwipeClick || e.detail === 0) return;
		suppressSwipeClick = false;
		e.preventDefault();
		e.stopPropagation();
	}

	function onMiniContextMenu(e: MouseEvent) {
		if (!cur) return;
		e.preventDefault();
		ui.openMobileTrackActions(cur);
	}
</script>

<!-- Validated Penpot Screen 04: Floating Mini-Player [Cover] Title/Artist [🎧] [❚❚] [▶|] + PixelWave scrubber -->
{#if cur}
	<footer
		transition:fly={{ y: 24, duration: 240, easing: cubicOut }}
		inert={ui.expanded || undefined}
		ontouchstart={onMiniTouchStart}
		ontouchmove={onMiniTouchMove}
		ontouchend={onMiniTouchEnd}
		ontouchcancel={() => {
			if (miniTouch?.timer !== undefined) clearTimeout(miniTouch.timer);
			miniTouch = null;
			resetMiniDrag(true);
		}}
		oncontextmenu={onMiniContextMenu}
		onclickcapture={onMiniClickCapture}
		data-mobile-mini-player
		class="mini-player seaow-mobile-flex relative z-50 h-[74px] min-w-0 shrink-0 flex-col justify-between overflow-hidden rounded-[24px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-pill-glass)] px-2.5 pt-1.5 pb-2 backdrop-blur-md [box-shadow:0_10px_24px_-6px_var(--mob-shadow-soft)]"
		style="background-image: radial-gradient(220px 84px at 14% 46%, hsl({cur.hue} 70% 52% / 0.14), transparent 76%); {dragY !== 0 || snapping ? `transform: translate3d(0, ${dragY.toFixed(1)}px, 0) scale(${(1 + Math.min(0.025, Math.abs(dragY) / 1400)).toFixed(4)});` : ''} {snapping ? 'transition: transform 240ms cubic-bezier(0.22, 1, 0.36, 1);' : ''}"
		aria-label={t('player.label')}
	>
		<div class="flex min-w-0 items-center gap-2">
			<button
				type="button"
				onclick={() => (ui.expanded = !ui.expanded)}
				aria-label={t('player.showPlayer')}
				class="group flex min-w-0 flex-1 items-center gap-2.5 rounded-xl py-0.5 text-left outline-none focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
				style:transform={dragX !== 0 || snapping ? `translate3d(${dragX.toFixed(1)}px, 0, 0)` : undefined}
				style:opacity={dragX !== 0 ? Math.max(0.45, 1 - Math.abs(dragX) / 150) : undefined}
				style:transition={snapping ? 'transform 240ms cubic-bezier(0.22, 1, 0.36, 1), opacity 200ms ease' : undefined}
			>
				<Cover hue={cur.hue} src={curCover} px={96} class="size-11 rounded-[12px] shadow-sm transition-transform duration-150 group-active:scale-95" />
				<div class="min-w-0 flex-1">
					<p class="truncate text-[14px] font-semibold leading-snug text-[var(--mob-ink-primary)]">{cur.title}</p>
					{#if connect.isRemoteMode}
						<p class="flex items-center gap-1 truncate text-[11.5px] font-medium leading-snug text-[var(--mob-accent-crimson)]">
							<PhosphorIcon name={connect.activeOutputIcon} size={11} class="shrink-0" />
							<span class="truncate">{connect.activeOutputLabel}</span>
						</p>
					{:else}
						<p class="truncate text-[12px] font-normal leading-snug text-[var(--mob-ink-secondary)]">{cur.artist}</p>
					{/if}
				</div>
			</button>

			<div class="flex shrink-0 items-center">
				<button
					type="button"
					onclick={() => (ui.mobileDevicesOpen = true)}
					aria-label={t('mobile.devices.title')}
					data-mobile-mini-devices
					class={[
						'mini-devices grid size-11 shrink-0 place-items-center rounded-full outline-none transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
						hasExternalAudio ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-secondary)]'
					]}
				>
					<PhosphorIcon name={connect.activeOutputIcon} size={18} />
				</button>

				<button
					type="button"
					onclick={() => player.toggle()}
					aria-label={player.playing ? t('player.pause') : t('player.play')}
					aria-pressed={player.playing}
					aria-busy={waiting}
					class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] outline-none transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
				>
					<span class={['inline-flex items-center justify-center leading-none', waiting && 'animate-pulse motion-reduce:animate-none']}>
						{#key player.playing}
							<span class="mob-tap-pop inline-flex items-center justify-center leading-none">
								<PhosphorIcon name={player.playing ? 'pause-fill' : 'play-fill'} size={20} />
							</span>
						{/key}
					</span>
					{#if waiting}<span class="sr-only" role="status">{t('common.loading')}</span>{/if}
				</button>

				<button
					type="button"
					onclick={() => player.next()}
					aria-label={t('player.next')}
					class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] outline-none transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
				>
					<PhosphorIcon name="skip-forward-fill" size={18} />
				</button>
			</div>
		</div>

		<div class="px-2">
			<PixelWaveProgress
				variant="mini"
				value={player.elapsed}
				max={player.length}
				playing={player.playing && !waiting}
			/>
		</div>
	</footer>
{/if}

<style>
	.mini-player { container-type: inline-size; }
	@container (max-width: 315px) { .mini-devices { display: none; } }
</style>
