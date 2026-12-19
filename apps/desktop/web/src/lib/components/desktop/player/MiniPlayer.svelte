<!--
  Always-on-top compact Desktop Mini-Player window (`372×128`, `__SEAOW_MINI__`).
  Mirrors active playback state from the main Desktop window and renders transport + PixelWave scrubber.
-->
<script lang="ts">
	import { onMount } from 'svelte';
	import { Pause, Play, X } from '#lib/icons/index.ts';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import PixelWaveProgress from '#lib/components/mobile/ui/PixelWaveProgress.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { command, followMain, nothingPlaying, type MiniState } from '#lib/desktop/mini.ts';
	import { fmt } from '#lib/shared/mock.ts';
	import { appWindow } from '#lib/desktop/window.ts';

	// The small always-on-top player follows the main window.
	let cur = $state<MiniState>(nothingPlaying);
	let preview = $state<number | null>(null);
	const hasTrack = $derived(Boolean(cur.title || cur.artist || cur.cover || cur.length > 0));
	const shownPosition = $derived(preview ?? cur.position);

	onMount(() => {
		let stop = () => {};
		let disposed = false;
		void followMain((s) => {
			if (disposed) return;
			if ((s.trackId ?? s.title) !== (cur.trackId ?? cur.title)) preview = null;
			cur = s;
		}).then((off) => {
			if (disposed) off();
			else stop = off;
		}).catch(() => undefined);
		return () => {
			disposed = true;
			stop();
		};
	});

	function seek(seconds: number) {
		if (!hasTrack || cur.length <= 0 || !Number.isFinite(seconds)) return;
		const position = Math.min(cur.length, Math.max(0, seconds));
		cur = { ...cur, position };
		void command(`seek:${position}`).catch(() => undefined);
	}

	const ctrl = 'grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant hover:text-on-surface hover:bg-on-surface/8 transition-colors cursor-pointer disabled:pointer-events-none disabled:opacity-38';
</script>

<div
	data-tauri-drag-region
	class="relative flex h-screen w-screen select-none items-center gap-3 overflow-hidden rounded-[20px] border border-outline-variant/65 bg-surface-container-low/96 p-3 text-on-surface shadow-2xl"
	style="background-image: radial-gradient(125% 155% at 0% 0%, hsl({cur.hue} 68% 45% / 0.24), transparent 70%)"
>
	<div class="relative shrink-0">
		<Cover hue={cur.hue} src={cur.cover} px={256} class="pointer-events-none size-[100px] rounded-[14px] shadow-md ring-1 ring-on-surface/10" />
	</div>

	<div data-tauri-drag-region class="flex h-full min-w-0 flex-1 flex-col justify-between py-0.5">
		<!-- Header: Title, Artist and Close -->
		<div data-tauri-drag-region class="flex items-start gap-1">
			<div data-tauri-drag-region class="min-w-0 flex-1 pr-1">
				<p data-tauri-drag-region class="truncate text-[14px] font-bold leading-snug text-on-surface" title={cur.title || undefined}>
					{cur.title || t('player.nothing')}
				</p>
				<p data-tauri-drag-region role={cur.busy ? 'status' : undefined} class="mt-0.5 truncate text-[12px] text-on-surface-variant" title={cur.artist || undefined}>
					{cur.busy ? t('player.loading') : cur.artist}
				</p>
			</div>
			<button
				type="button"
				aria-label={t('mini.close')}
				title={t('mini.close')}
				onclick={() => void appWindow.close()}
				class="-mt-1 -mr-1 grid size-7 shrink-0 place-items-center rounded-full text-on-surface-variant transition-colors hover:bg-on-surface/10 hover:text-on-surface cursor-pointer"
			>
				<X size={15} />
			</button>
		</div>

		<!-- Compact transport keeps a visible keyboard focus within the native 372 × 128 window. -->
		<div class="flex items-center justify-center gap-2.5">
			<button type="button" class={ctrl} disabled={!hasTrack} aria-label={t('player.prev')} title={t('player.prev')} onclick={() => void command('previous')}>
				<PhosphorIcon name="skip-back-fill" size={17} />
			</button>
			<button
				type="button"
				class="grid size-9 place-items-center rounded-full bg-[var(--seaow-play-cta-bg)] text-[var(--seaow-play-cta-ink)] shadow-md transition-transform duration-150 hover:scale-105 active:scale-94 cursor-pointer disabled:pointer-events-none disabled:opacity-38"
				aria-label={cur.playing ? t('player.pause') : t('player.play')}
				title={cur.playing ? t('player.pause') : t('player.play')}
				aria-pressed={cur.playing}
				aria-busy={cur.busy}
				disabled={!hasTrack}
				onclick={() => void command('toggle')}
			>
				<span class={[cur.busy && 'animate-pulse']}>
					{#if cur.playing}
						<Pause size={16} fill="currentColor" />
					{:else}
						<Play size={16} fill="currentColor" class="translate-x-[1px]" />
					{/if}
				</span>
			</button>
			<button type="button" class={ctrl} disabled={!hasTrack} aria-label={t('player.next')} title={t('player.next')} onclick={() => void command('next')}>
				<PhosphorIcon name="skip-forward-fill" size={17} />
			</button>
		</div>

		<!-- PixelWave scrubber with live preview & elapsed/duration timestamps -->
		<div class="flex items-center gap-2">
			<span class="shrink-0 text-right text-[10.5px] font-medium tabular-nums text-on-surface-variant">
				{fmt(shownPosition)}
			</span>
			{#key cur.trackId ?? cur.title}
				<div class="min-w-0 flex-1">
					<PixelWaveProgress
						variant="scrubber"
						slim
						label={t('player.position')}
						value={cur.position}
						max={cur.length}
						playing={cur.playing && !cur.busy && hasTrack}
						onpreview={(v) => (preview = v)}
						onchange={seek}
					/>
				</div>
			{/key}
			<span class="shrink-0 text-[10.5px] font-medium tabular-nums text-on-surface-variant">
				{cur.length ? fmt(cur.length) : ''}
			</span>
		</div>
	</div>
</div>
