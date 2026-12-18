<script lang="ts">
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { mobileSelection } from '#lib/mobile/selection.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { fmt, type Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { isTrackInAnyPlaylist } from '#lib/shared/picker.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		track,
		index = undefined,
		numbered = false,
		showDuration = false,
		action = 'heart',
		manageRemove = false,
		playlistId = undefined,
		playlistTitle = undefined,
		removableFromPlaylist = false,
		selectable = true,
		onplay,
		onremove,
		class: klass = ''
	}: {
		track: Track;
		index?: number;
		numbered?: boolean;
		showDuration?: boolean;
		action?: 'heart' | 'download' | 'more' | 'none';
		manageRemove?: boolean;
		playlistId?: string;
		playlistTitle?: string;
		removableFromPlaylist?: boolean;
		selectable?: boolean;
		onplay: () => void;
		onremove?: () => void;
		class?: string;
	} = $props();

	const active = $derived(player.current?.id === track.id);
	const activePlaying = $derived(active && player.playing && !player.loading && !player.buffering);
	const activeWaiting = $derived(active && (player.loading || player.buffering));
	const liked = $derived(ui.isLiked(track.id));
	const inPlaylist = $derived(isTrackInAnyPlaylist(track.id));
	const cover = $derived(offline.getTrack(track.id)?.cover ?? track.cover);
	const dlState = $derived(offline.trackDownloadState(track.id));
	const durationText = $derived(track.duration > 0 ? fmt(track.duration) : '');
	const isSelecting = $derived(mobileSelection.active);
	const selected = $derived(isSelecting && mobileSelection.has(track.id));

	let pressTimer: ReturnType<typeof setTimeout> | null = null;
	let longPressAt = 0;
	let touchStart: { x: number; y: number } | null = null;
	let heartPop = $state(false);

	function cancelLongPress() {
		if (pressTimer !== null) {
			clearTimeout(pressTimer);
			pressTimer = null;
		}
		touchStart = null;
	}

	function onRowTouchStart(e: TouchEvent) {
		if (!selectable || manageRemove || mobileSelection.active || e.touches.length !== 1) return;
		cancelLongPress();
		touchStart = { x: e.touches[0].clientX, y: e.touches[0].clientY };
		pressTimer = setTimeout(() => {
			pressTimer = null;
			touchStart = null;
			longPressAt = Date.now();
			try {
				navigator.vibrate?.(12);
			} catch {
				// Ignore vibration errors on unsupported WebViews
			}
			mobileSelection.enter(
				track,
				playlistId
					? { playlistId, playlistTitle, removable: removableFromPlaylist }
					: undefined
			);
		}, 400);
	}

	function onRowTouchMove(e: TouchEvent) {
		if (!touchStart || e.touches.length !== 1) {
			cancelLongPress();
			return;
		}
		const dx = Math.abs(e.touches[0].clientX - touchStart.x);
		const dy = Math.abs(e.touches[0].clientY - touchStart.y);
		if (dx > 12 || dy > 12) cancelLongPress();
	}

	function handlePrimaryClick() {
		if (Date.now() - longPressAt < 480) {
			return;
		}
		if (isSelecting) {
			mobileSelection.toggle(track);
			return;
		}
		onplay();
	}

	function openActions(e?: MouseEvent) {
		e?.stopPropagation();
		if (isSelecting) {
			mobileSelection.toggle(track);
			return;
		}
		ui.openMobileTrackActions(
			track,
			removableFromPlaylist && playlistId ? { playlistId, playlistTitle } : undefined
		);
	}

	function openPlaylistSheet(e: MouseEvent) {
		e.stopPropagation();
		if (isSelecting) {
			mobileSelection.toggle(track);
			return;
		}
		ui.openMobileAddToPlaylist(track);
	}

	function toggleLikeRow(e: MouseEvent) {
		e.stopPropagation();
		if (isSelecting) {
			mobileSelection.toggle(track);
			return;
		}
		heartPop = false;
		requestAnimationFrame(() => {
			heartPop = true;
		});
		ui.toggleLike(track);
	}

	function openContext(e: MouseEvent) {
		e.preventDefault();
		// Never pop track actions over an active multi-selection or right after a touch long-press
		if (mobileSelection.active || Date.now() - longPressAt < 800) return;
		openActions();
	}
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	data-track-index={index}
	data-mobile-track-row
	data-selected={selected ? 'true' : undefined}
	oncontextmenu={openContext}
	ontouchstart={onRowTouchStart}
	ontouchmove={onRowTouchMove}
	ontouchend={cancelLongPress}
	ontouchcancel={cancelLongPress}
	class={[
		'flex w-full min-w-0 items-center gap-1 rounded-[14px] px-1 transition-[opacity,background-color] duration-200',
		numbered ? 'min-h-[54px] border-b border-[var(--mob-border-hairline)] py-1.5' : 'h-[64px]',
		isSelecting && !selected && 'opacity-50',
		selected && 'bg-[var(--mob-bg-surface)]/75',
		klass
	]}
>
	<button
		type="button"
		onclick={handlePrimaryClick}
		aria-label={isSelecting
			? track.title
			: active && player.playing
				? t('common.pauseTitle', { title: track.title })
				: t('common.playTitle', { title: track.title })}
		class="flex min-h-11 min-w-0 flex-1 items-center gap-2.5 rounded-xl text-left outline-none active:opacity-75 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
	>
		{#if numbered}
			<span class="grid w-7 shrink-0 place-items-center">
				{#if selected}
					<span
						aria-hidden="true"
						class="mob-check-pop grid size-6 place-items-center rounded-full bg-[var(--mob-play-cta-bg)] text-[var(--mob-play-cta-ink)] shadow-sm"
					>
						<PhosphorIcon name="check-bold" size={12} />
					</span>
				{:else if activeWaiting}
					<span
						aria-hidden="true"
						class="size-3.5 animate-spin rounded-full border-2 border-[var(--mob-accent-crimson)]/30 border-t-[var(--mob-accent-crimson)]"
					></span>
				{:else if activePlaying}
					<span aria-hidden="true" class="flex h-3.5 items-end gap-[2px]">
						<span class="mob-eq-bar h-full w-[2.5px] rounded-full bg-[var(--mob-accent-crimson)]"></span>
						<span class="mob-eq-bar mob-eq-bar-mid h-full w-[2.5px] rounded-full bg-[var(--mob-accent-crimson)]"></span>
						<span class="mob-eq-bar mob-eq-bar-late h-full w-[2.5px] rounded-full bg-[var(--mob-accent-crimson)]"></span>
					</span>
				{:else}
					<span
						class={[
							'text-center text-[13px] font-semibold tabular-nums',
							active ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-muted)]'
						]}
					>
						{(index ?? 0) + 1}
					</span>
				{/if}
			</span>
		{:else}
			<!-- Penpot N18/D18: White circular checkmark overlaid directly on cover when selected (zero horizontal layout shift) -->
			<div class="relative grid size-11 shrink-0 place-items-center">
				<Cover hue={track.hue} src={cover} px={96} class="size-10 rounded-[10px]" />
				{#if selected}
					<span
						aria-hidden="true"
						class="absolute inset-0.5 grid place-items-center rounded-[10px] bg-black/48"
					>
						<span class="mob-check-pop grid size-6 place-items-center rounded-full bg-white text-[#111116] shadow-md">
							<PhosphorIcon name="check-bold" size={13} />
						</span>
					</span>
				{:else if activeWaiting}
					<span
						aria-hidden="true"
						class="absolute inset-0.5 grid place-items-center rounded-[10px] bg-black/45"
					>
						<span class="size-4 animate-spin rounded-full border-2 border-white/35 border-t-white"></span>
					</span>
				{:else if activePlaying}
					<span
						aria-hidden="true"
						class="absolute inset-0.5 grid place-items-center rounded-[10px] bg-black/42"
					>
						<span class="flex h-3.5 items-end gap-[2.5px]">
							<span class="mob-eq-bar h-full w-[2.5px] rounded-full bg-white"></span>
							<span class="mob-eq-bar mob-eq-bar-mid h-full w-[2.5px] rounded-full bg-white"></span>
							<span class="mob-eq-bar mob-eq-bar-late h-full w-[2.5px] rounded-full bg-white"></span>
						</span>
					</span>
				{/if}
			</div>
		{/if}

		<div class="min-w-0 flex-1">
			<div class="flex min-w-0 items-center gap-1.5">
				<span
					class={[
						'truncate text-[14px] font-semibold leading-snug',
						active ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-primary)]'
					]}
				>
					{track.title}
				</span>
				{#if track.explicit}
					<span
						aria-label={t('common.explicit')}
						class="inline-grid size-4 shrink-0 place-items-center rounded-[4px] bg-[var(--mob-bg-surface-high)] text-[9px] font-bold text-[var(--mob-ink-secondary)]"
					>
						E
					</span>
				{/if}
			</div>
			{#if !numbered && (track.artist || dlState.state !== 'none')}
				<div class="flex min-w-0 items-center gap-1.5">
					{#if dlState.state === 'downloaded'}
						<MobileStatusIcon kind="download-done" size={14} class="shrink-0" />
					{:else if dlState.state === 'downloading' || dlState.state === 'queued'}
						<span class="shrink-0 text-[10px] font-semibold tabular-nums text-[var(--mob-accent-success)]">
							{dlState.state === 'downloading' ? `${Math.round(dlState.percent)}%` : '…'}
						</span>
					{/if}
					{#if track.artist}
						<p class="truncate text-[12px] font-normal leading-tight text-[var(--mob-ink-secondary)]">
							{track.artist}
						</p>
					{/if}
				</div>
			{:else if numbered && dlState.state === 'downloaded'}
				<div class="flex items-center gap-1">
					<MobileStatusIcon kind="download-done" size={13} class="shrink-0" />
					{#if showDuration && durationText}
						<span class="text-[11px] font-medium tabular-nums text-[var(--mob-ink-muted)]">{durationText}</span>
					{/if}
				</div>
			{/if}
		</div>

		{#if showDuration && durationText && !(numbered && dlState.state === 'downloaded')}
			<span class="shrink-0 text-[12px] font-medium tabular-nums text-[var(--mob-ink-muted)]">
				{durationText}
			</span>
		{/if}
	</button>

	{#if manageRemove && onremove}
		<button
			type="button"
			onclick={(e) => {
				e.stopPropagation();
				onremove?.();
			}}
			aria-label={t('offline.remove')}
			class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-accent-crimson)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
		>
			<PhosphorIcon name="trash-fill" size={18} />
		</button>
	{:else if action !== 'none'}
		<!-- Uniform Penpot track-row actions: [ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ] -->
		<div
			class={['flex shrink-0 items-center transition-opacity duration-200', isSelecting && 'pointer-events-none opacity-45']}
			data-mobile-track-actions
		>
			<button
				type="button"
				onclick={toggleLikeRow}
				tabindex={isSelecting ? -1 : 0}
				aria-label={liked ? t('common.unlike') : t('common.like')}
				aria-pressed={liked}
				class={[
					'grid size-10 shrink-0 place-items-center rounded-full transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
					liked ? 'text-[var(--mob-accent-heart)]' : 'text-[var(--mob-ink-muted)]',
					heartPop && 'mob-heart-pop'
				]}
			>
				<PhosphorIcon name={liked ? 'heart-fill' : 'heart-bold'} size={18} />
			</button>

			<button
				type="button"
				onclick={openPlaylistSheet}
				tabindex={isSelecting ? -1 : 0}
				aria-label={t('menu.addToPlaylist')}
				aria-pressed={inPlaylist}
				data-playlist-status={inPlaylist ? 'done' : 'idle'}
				class="grid size-10 shrink-0 place-items-center rounded-full text-[var(--mob-ink-muted)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<MobileStatusIcon kind={inPlaylist ? 'playlist-done' : 'list-plus'} size={18} />
			</button>

			<button
				type="button"
				onclick={openActions}
				tabindex={isSelecting ? -1 : 0}
				aria-label={t('common.moreOptions')}
				class="grid size-10 shrink-0 place-items-center rounded-full text-[var(--mob-ink-muted)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="dots-three-vertical-bold" size={18} />
			</button>
		</div>
	{/if}
</div>
