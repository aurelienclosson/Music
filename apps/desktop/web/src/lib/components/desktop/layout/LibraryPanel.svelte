<!--
  Desktop v3 Sanctuary Left Sidebar playlists & offline panel (Penpot N01 v3, D01 v3, N03 v3).
  Composes `SidebarNav` at the top and owns drag-to-reorderable user playlists with `36px` covers,
  `download-done` badges, live crimson equalizer bars, and inline offline collections/tracks fallback.
-->
<script lang="ts">
	import { page } from '$app/state';
	import { onDestroy } from 'svelte';
	import { flip } from 'svelte/animate';
	import { cubicOut } from 'svelte/easing';
	import { Ellipsis, Eye, EyeOff, Plus } from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import IconButton from '#lib/components/shared/ui/IconButton.svelte';
	import SidebarNav from './SidebarNav.svelte';
	import { api } from '#lib/shared/api.ts';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { playlistKey } from '#lib/shared/membership.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { collectionMenu } from '#lib/shared/menus.ts';
	import type { Collection } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let { drawer = false }: { drawer?: boolean } = $props();

	const path = $derived(page.url.pathname);
	const activePlaylistId = $derived(
		path.startsWith('/playlist/') ? playlistKey(decodeURIComponent(path.slice('/playlist/'.length))) : ''
	);
	const compact = $derived(ui.libraryCompact && !drawer);
	const fmtCount = (n: number) => (n === 0 ? t('library.empty') : tn('collection.tracks', n));

	let viewMode = $state<'playlists' | 'offline'>('playlists');
	const effectiveMode = $derived(compact ? 'playlists' : viewMode);

	// Geometric drag-to-reorder for playlists
	const DRAG_THRESHOLD = 5;
	let list = $state<HTMLElement>();
	let press: { id: string; x: number; y: number } | null = null;
	let dragId = $state<string | null>(null);
	let ghost = $state({ x: 0, y: 0 });
	let swallowClick = false;
	let scrollRaf = 0;
	let lastClientY = 0;
	const dragged = $derived(library.playlists.find((p) => p.id === dragId));

	function pressItem(e: PointerEvent, id: string) {
		if (e.button !== 0 || e.pointerType === 'touch') return;
		if ((e.target as HTMLElement | null)?.closest('button')) return;
		press = { id, x: e.clientX, y: e.clientY };
		lastClientY = e.clientY;
	}

	function reorderAtClientY(clientY: number) {
		if (!dragId || !list) return;
		const items = Array.from(list.querySelectorAll<HTMLElement>('[data-pl]'));
		if (items.length < 2) return;

		const listRect = list.getBoundingClientRect();
		const firstOffset = items[0]?.offsetTop ?? 0;
		const firstRectTop = items[0]?.getBoundingClientRect().top ?? listRect.top;
		const baseOffset = firstOffset - (firstRectTop - listRect.top + list.scrollTop);
		const pointerY = clientY - listRect.top + list.scrollTop + baseOffset;

		const curIdx = items.findIndex((el) => el.dataset.pl === dragId);
		if (curIdx < 0) return;

		let targetIdx = curIdx;
		for (let i = 0; i < items.length; i++) {
			if (i === curIdx) continue;
			const el = items[i];
			const mid = el.offsetTop + el.offsetHeight / 2;
			if (i < curIdx && pointerY < mid - 6) {
				targetIdx = i;
				break;
			} else if (i > curIdx && pointerY > mid + 6) {
				targetIdx = i;
			}
		}

		if (targetIdx !== curIdx) {
			const targetId = items[targetIdx]?.dataset.pl;
			if (targetId && targetId !== dragId) {
				const fullTo = library.playlists.findIndex((p) => p.id === targetId);
				if (fullTo >= 0) library.move(dragId, fullTo);
			}
		}
	}

	function stepAutoScroll() {
		scrollRaf = 0;
		if (!dragId || !list) return;
		const r = list.getBoundingClientRect();
		const zone = 48;
		let delta = 0;
		if (lastClientY < r.top + zone) {
			const intensity = Math.min(1, Math.max(0, (r.top + zone - lastClientY) / zone));
			delta = -Math.ceil(intensity * 13);
		} else if (lastClientY > r.bottom - zone) {
			const intensity = Math.min(1, Math.max(0, (lastClientY - (r.bottom - zone)) / zone));
			delta = Math.ceil(intensity * 13);
		}
		if (delta !== 0) {
			const prev = list.scrollTop;
			list.scrollTop += delta;
			if (list.scrollTop !== prev) reorderAtClientY(lastClientY);
			scrollRaf = requestAnimationFrame(stepAutoScroll);
		}
	}

	function dragMove(e: PointerEvent) {
		if (!press && !dragId) return;
		lastClientY = e.clientY;
		if (press && !dragId && Math.hypot(e.clientX - press.x, e.clientY - press.y) > DRAG_THRESHOLD) {
			dragId = press.id;
		}
		if (!dragId) return;
		e.preventDefault();
		ghost = { x: e.clientX, y: e.clientY };
		reorderAtClientY(e.clientY);
		if (!scrollRaf) scrollRaf = requestAnimationFrame(stepAutoScroll);
	}

	function dragEnd() {
		if (scrollRaf) {
			cancelAnimationFrame(scrollRaf);
			scrollRaf = 0;
		}
		const wasDragging = dragId !== null;
		press = null;
		dragId = null;
		if (wasDragging) {
			library.save();
			swallowClick = true;
			setTimeout(() => (swallowClick = false), 0);
		}
	}

	onDestroy(() => {
		if (scrollRaf) cancelAnimationFrame(scrollRaf);
	});

	function itemKey(e: KeyboardEvent, id: string) {
		if (!(e.altKey && e.shiftKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown'))) return;
		const shown = library.shown;
		const curShownIdx = shown.findIndex((p) => p.id === id);
		if (curShownIdx < 0) return;
		const nextShownIdx = curShownIdx + (e.key === 'ArrowUp' ? -1 : 1);
		if (nextShownIdx < 0 || nextShownIdx >= shown.length) return;
		const targetId = shown[nextShownIdx].id;
		const to = library.playlists.findIndex((p) => p.id === targetId);
		if (to >= 0) {
			library.move(id, to);
			library.save();
		}
		e.preventDefault();
	}

	function playlistMenu(e: MouseEvent, pl: Collection) {
		e.stopPropagation();
		menu.openAt(collectionMenu(pl), e);
	}

	function areaMenu(e: MouseEvent) {
		if (effectiveMode !== 'playlists') return;
		const count = library.hidden.size;
		menu.openAt(
			[
				library.showHidden
					? { label: t('library.hideHidden'), icon: EyeOff, onselect: () => (library.showHidden = false) }
					: {
							label: count ? `${t('library.showHidden')} (${count})` : t('library.showHidden'),
							icon: Eye,
							onselect: () =>
								count ? (library.showHidden = true) : toast.show(t('library.noneHidden'))
						}
			],
			e
		);
	}
</script>

<svelte:window onpointermove={dragMove} onpointerup={dragEnd} onpointercancel={dragEnd} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
	class={[
		'flex min-h-0 flex-1 flex-col select-none',
		compact && 'items-center',
		dragId && 'cursor-grabbing'
	]}
	aria-label={t('sidebar.label')}
	oncontextmenu={areaMenu}
>
	<SidebarNav {compact} {drawer} {activePlaylistId} bind:viewMode />

	{#if !compact}
		<div class="flex shrink-0 items-center justify-between gap-2 pl-5 pr-3.5 pt-3 pb-1.5">
			<button
				type="button"
				onclick={() => (viewMode = 'playlists')}
				class={[
					'truncate text-[12px] font-semibold tracking-[-0.005em] transition-colors cursor-pointer',
					effectiveMode === 'playlists' ? 'text-on-surface-variant' : 'text-on-surface-variant/65 hover:text-on-surface'
				]}
			>
				{effectiveMode === 'offline' ? t('desktop.sidebar.offline') : t('search.tab.playlists')}
			</button>
			<div class="flex shrink-0 items-center gap-0.5">
				{#if effectiveMode === 'playlists' && library.hidden.size > 0}
					<button
						type="button"
						aria-label={library.showHidden ? t('library.hideHidden') : t('library.showHidden')}
						title={library.showHidden ? t('library.hideHidden') : t('library.showHidden')}
						onclick={() => (library.showHidden = !library.showHidden)}
						class="state grid size-6.5 place-items-center rounded-md text-on-surface-variant hover:text-on-surface cursor-pointer"
					>
						{#if library.showHidden}<Eye size={14} />{:else}<EyeOff size={14} />{/if}
					</button>
				{/if}
				<button
					type="button"
					aria-label={t('menu.newPlaylist')}
					title={t('menu.newPlaylist')}
					onclick={() => (ui.newPlaylistOpen = true)}
					class="state grid size-6.5 place-items-center rounded-md text-on-surface-variant transition-colors hover:bg-on-surface/[0.07] hover:text-on-surface cursor-pointer"
				>
					<Plus size={15} />
				</button>
			</div>
		</div>
	{/if}

	{#if effectiveMode === 'playlists'}
		<ul
			bind:this={list}
			onclickcapture={(e) => {
				if (swallowClick) {
					e.preventDefault();
					e.stopPropagation();
				}
			}}
			class={[
				'relative min-h-0 w-full flex-1 overflow-y-auto',
				compact ? 'space-y-2.5 px-2 pt-1 pb-4' : 'space-y-0.5 px-2.5 pt-0.5 pb-4'
			]}
			aria-label={t('sidebar.playlists')}
		>
			{#if library.isLoading && library.shown.length === 0}
				{#if compact}
					<div class="space-y-2.5 py-1">
						{#each [1, 2, 3, 4] as _}
							<div class="mx-auto size-10 animate-pulse rounded-[10px] bg-surface-container-highest"></div>
						{/each}
					</div>
				{:else}
					<div class="space-y-2 px-1.5 py-1.5">
						{#each [1, 2, 3, 4] as _}
							<div class="flex animate-pulse items-center gap-2.5">
								<div class="size-9 shrink-0 rounded-[8px] bg-surface-container-highest"></div>
								<div class="min-w-0 flex-1 space-y-1.5">
									<div class="h-2.5 w-3/4 rounded bg-surface-container-highest"></div>
									<div class="h-2 w-1/2 rounded bg-surface-container-highest"></div>
								</div>
							</div>
						{/each}
					</div>
				{/if}
			{:else}
				{#each library.shown as pl (pl.id)}
					{@const active = activePlaylistId !== '' && activePlaylistId === playlistKey(pl.id)}
					{@const isHidden = library.isHidden(pl.id)}
					{@const isDownloaded = offline.collectionStatus(pl.id).state === 'downloaded'}
					{@const showEqualizer = active && Boolean(player.current)}
					<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
					<li
						class={[
							compact ? 'flex justify-center' : 'group relative flex min-w-0 items-center',
							'transition-opacity duration-150',
							dragId === pl.id ? 'opacity-25' : isHidden && 'opacity-45'
						]}
						oncontextmenu={(e) => playlistMenu(e, pl)}
						data-pl={pl.id}
						animate:flip={{ duration: 180, easing: cubicOut }}
						onpointerdown={(e) => pressItem(e, pl.id)}
						onkeydown={(e) => itemKey(e, pl.id)}
					>
						<a
							href="/playlist/{pl.id}"
							data-sveltekit-preload-data="hover"
							data-sveltekit-preload-code="viewport"
							onpointerenter={() => {
								if (!dragId) api.prefetchRoute(`/playlist/${pl.id}`);
							}}
							onclick={() => {
								ui.setExpanded(false);
								if (drawer) ui.libraryOpen = false;
							}}
							draggable="false"
							title={compact ? pl.title : undefined}
							aria-label={compact ? pl.title : undefined}
							aria-current={active ? 'page' : undefined}
							class={[
								'outline-none focus-visible:ring-2 focus-visible:ring-primary select-none',
								dragId && 'pointer-events-none',
								compact
									? [
											'relative block size-10 rounded-[10px] transition-transform duration-150 hover:scale-[1.05] active:scale-[0.95]',
											active && 'ring-2 ring-primary ring-offset-2 ring-offset-[var(--seaow-v3-sidebar-bg)]'
										]
									: [
											'flex min-w-0 flex-1 items-center gap-2.5 rounded-[10px] px-2 py-1.5 transition-colors duration-150',
											active ? 'bg-primary/[0.12]' : 'hover:bg-on-surface/[0.045]'
										]
							]}
						>
							<Cover
								hue={pl.hue}
								mosaic={pl.mosaic}
								src={library.getCover(pl.id) ?? pl.cover}
								px={48}
								class={compact
									? 'size-full rounded-[10px] pointer-events-none'
									: 'size-9 shrink-0 rounded-[7px] ring-1 ring-on-surface/10 pointer-events-none'}
							/>
							<span class={compact ? 'hidden' : 'min-w-0 flex-1'}>
								<span class={['block truncate text-[12.5px] leading-snug', active ? 'font-bold text-on-surface' : 'font-medium text-on-surface/92']}>
									{pl.title}
								</span>
								<span class="mt-0.5 flex items-center gap-1 truncate text-[11px] leading-tight text-on-surface-variant">
									{#if isDownloaded}
										<MobileStatusIcon kind="download-done" size={11} class="shrink-0" />
									{/if}
									<span class="truncate">{pl.subtitle ?? fmtCount(pl.count)}</span>
								</span>
							</span>
							{#if !compact && showEqualizer}
								<span aria-hidden="true" class="ml-1 flex h-3.5 shrink-0 items-end gap-[2px] pr-0.5">
									<span
										class={[
											'w-[2.5px] origin-bottom rounded-full bg-primary',
											player.playing ? 'h-3 animate-[eq_0.85s_ease-in-out_infinite]' : 'h-2'
										]}
									></span>
									<span
										class={[
											'w-[2.5px] origin-bottom rounded-full bg-primary',
											player.playing ? 'h-3.5 animate-[eq_0.65s_ease-in-out_0.18s_infinite]' : 'h-3'
										]}
									></span>
									<span
										class={[
											'w-[2.5px] origin-bottom rounded-full bg-primary',
											player.playing ? 'h-2.5 animate-[eq_0.95s_ease-in-out_0.34s_infinite]' : 'h-1.5'
										]}
									></span>
								</span>
							{/if}
						</a>

						{#if !compact && (isHidden || library.showHidden)}
							<IconButton
								label={isHidden ? t('library.unhide') : t('library.hide')}
								active={isHidden}
								class="size-6.5 shrink-0"
								onclick={(e) => {
									e.stopPropagation();
									library.setHidden(pl.id, !isHidden);
								}}
							>
								{#if isHidden}<EyeOff size={13} />{:else}<Eye size={13} />{/if}
							</IconButton>
						{/if}
						{#if !compact && drawer}
							<IconButton
								label={t('common.moreOptions')}
								class="md:hidden size-8 shrink-0"
								onclick={(e) => {
									e.stopPropagation();
									menu.openFrom(collectionMenu(pl), e.currentTarget as HTMLElement);
								}}
							>
								<Ellipsis size={15} />
							</IconButton>
						{/if}
					</li>
				{/each}
				{#if compact}
					<li class="flex justify-center pt-1">
						<IconButton
							variant="tonal"
							label={t('menu.newPlaylist')}
							class="size-9 shrink-0 rounded-[10px]"
							onclick={() => (ui.newPlaylistOpen = true)}
						>
							<Plus size={17} />
						</IconButton>
					</li>
				{/if}
			{/if}
		</ul>
	{:else}
		<ul class="min-h-0 w-full flex-1 space-y-0.5 overflow-y-auto px-2.5 pt-0.5 pb-4">
			{#each offline.collections as col (col.id)}
				{@const colHref = col.kind === 'album' ? `/album/${col.id}` : `/playlist/${col.id}`}
				<li>
					<a
						href={colHref}
						onclick={() => {
							ui.setExpanded(false);
							if (drawer) ui.libraryOpen = false;
						}}
						class="flex min-w-0 items-center gap-2.5 rounded-[10px] px-2 py-1.5 transition-colors hover:bg-on-surface/[0.045]"
					>
						<Cover hue={col.hue} src={col.cover ?? undefined} px={48} class="size-9 shrink-0 rounded-[7px] ring-1 ring-on-surface/10" />
						<span class="min-w-0 flex-1">
							<span class="block truncate text-[12.5px] font-semibold text-on-surface">{col.title}</span>
							<span class="mt-0.5 flex items-center gap-1 truncate text-[11px] text-on-surface-variant">
								<MobileStatusIcon kind="download-done" size={11} class="shrink-0" />
								<span class="truncate">{tn('collection.tracks', col.trackIds.length)}</span>
							</span>
						</span>
					</a>
				</li>
			{/each}
			{#each offline.tracks.slice(0, 40) as item, i (item.track.id)}
				{@const playing = player.current?.id === item.track.id}
				<li>
					<button
						type="button"
						onclick={() => player.play(offline.tracks.map((x) => x.track), i)}
						class={[
							'flex w-full min-w-0 items-center gap-2.5 rounded-[10px] px-2 py-1.5 text-left transition-colors cursor-pointer',
							playing ? 'bg-primary/[0.12]' : 'hover:bg-on-surface/[0.045]'
						]}
					>
						<Cover hue={item.track.hue} src={item.track.cover} px={44} class="size-9 shrink-0 rounded-[7px] ring-1 ring-on-surface/10" />
						<span class="min-w-0 flex-1">
							<span class={['block truncate text-[12.5px] font-semibold', playing ? 'text-primary' : 'text-on-surface']}>{item.track.title}</span>
							<span class="mt-0.5 flex items-center gap-1 truncate text-[11px] text-on-surface-variant">
								<MobileStatusIcon kind="download-done" size={11} class="shrink-0" />
								<span class="truncate">{item.track.artist}</span>
							</span>
						</span>
					</button>
				</li>
			{/each}
			{#if offline.collections.length === 0 && offline.tracks.length === 0}
				<li class="px-3 py-6 text-center text-[12.5px] text-on-surface-variant">{t('mobile.emptyDownloads')}</li>
			{/if}
		</ul>
	{/if}
</section>

{#if dragged}
	<div
		class="pointer-events-none fixed top-0 left-0 z-[90] size-12 rotate-3 rounded-[10px] ring-2 ring-primary/60 [box-shadow:var(--seaow-shadow-floating)] will-change-transform"
		style="transform: translate3d(calc({ghost.x}px - 50%), calc({ghost.y}px - 50%), 0)"
	>
		<Cover
			hue={dragged.hue}
			mosaic={dragged.mosaic}
			src={library.getCover(dragged.id) ?? dragged.cover}
			px={48}
			class="aspect-square size-full rounded-[10px]"
		/>
	</div>
{/if}
