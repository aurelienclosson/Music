<script lang="ts" module>
	import type { Track } from '#lib/shared/mock.ts';

	// The liked songs are fetched once per session of the window, then kept.
	let likedCache = $state.raw<Track[] | null>(null);
</script>

<script lang="ts">
	import { page } from '$app/state';
	import { onDestroy, untrack } from 'svelte';
	import { flip } from 'svelte/animate';
	import { cubicOut } from 'svelte/easing';
	import { Ellipsis, Eye, EyeOff, Plus, X } from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import IconButton from '#lib/components/shared/ui/IconButton.svelte';
	import { api } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { collectionMenu, trackMenu } from '#lib/shared/menus.ts';
	import type { Collection } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	// "My library": the liked songs and the user's playlists. In a narrow window it is a drawer and
	// shows a close button.
	let { drawer = false }: { drawer?: boolean } = $props();

	const path = $derived(page.url.pathname);
	const activePlaylistId = $derived(
		path.startsWith('/playlist/') ? playlistKey(decodeURIComponent(path.slice('/playlist/'.length))) : ''
	);
	// Pulled in to its icons: only the covers show, and the queue is the player bar's dropdown.
	const compact = $derived(ui.libraryCompact && !drawer);
	const fmtCount = (n: number) => (n === 0 ? t('library.empty') : tn('collection.tracks', n));

	let tab = $state<'playlists' | 'liked' | 'offline'>('playlists');
	let loadingLiked = $state(false);
	let likedEpoch = -1;

	// If sidebar collapses to compact while on "liked" or "offline" tab, show playlists so the unified list stays mounted.
	const effectiveTab = $derived(compact ? 'playlists' : tab);

	let seenEdit = untrack(() => membership.last?.seq ?? 0);
	$effect(() => {
		const edit = membership.last;
		if (!edit || edit.seq <= seenEdit) return;
		seenEdit = edit.seq;
		if (playlistKey(edit.playlist) === 'LM' && likedCache) {
			if (edit.add) {
				if (!likedCache.some((x) => x.id === edit.track.id)) {
					likedCache = [edit.track, ...likedCache];
				}
			} else {
				likedCache = likedCache.filter((x) => x.id !== edit.track.id);
			}
		}
	});

	$effect(() => {
		const curEpoch = auth.epoch;
		const curTab = effectiveTab;
		return untrack(() => {
			if (curEpoch !== likedEpoch) {
				likedEpoch = curEpoch;
				likedCache = null;
			}
			if (curTab !== 'liked' || likedCache) return;
			const ctl = new AbortController();
			loadingLiked = true;
			api
				.page('playlist', 'LM', ctl.signal)
				.then((v) => {
					if (ctl.signal.aborted) return;
					const first = membership.reconcile('LM', v.tracks, 'newest-first');
					membership.seed('LM', first.map((t) => t.id));
					likedCache = first;
					if (v.continuation) {
						void api.playlistTracks('LM', ctl.signal).then((raw) => {
							if (ctl.signal.aborted) return;
							const all = membership.reconcile('LM', raw, 'newest-first');
							membership.seed('LM', all.map((t) => t.id));
							if (all.length > 0) likedCache = all;
						}).catch(() => {});
					}
				})
				.catch(() => {})
				.finally(() => {
					if (!ctl.signal.aborted) loadingLiked = false;
				});
			return () => {
				ctl.abort();
				loadingLiked = false;
			};
		});
	});

	const liked = $derived(likedCache ?? []);

	// Rearranging playlists: layout-based geometric slot calculation (offsetTop + offsetHeight / 2)
	// completely immune to animate:flip CSS transforms, gaps between circular covers, and horizontal pointer drift.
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
		// Convert viewport Y to scroll-content Y inside `list` (matches item.offsetTop)
		const firstOffset = items[0]?.offsetTop ?? 0;
		const firstRectTop = items[0]?.getBoundingClientRect().top ?? listRect.top;
		// Account for list.offsetParent offset if `list` itself is not positioned
		const baseOffset = firstOffset - (firstRectTop - listRect.top + list.scrollTop);
		const pointerY = clientY - listRect.top + list.scrollTop + baseOffset;

		const curIdx = items.findIndex((el) => el.dataset.pl === dragId);
		if (curIdx < 0) return;

		let targetIdx = curIdx;
		for (let i = 0; i < items.length; i++) {
			if (i === curIdx) continue;
			const el = items[i];
			const mid = el.offsetTop + el.offsetHeight / 2;
			// 6px hysteresis deadzone prevents any oscillation at the midpoint boundary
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
				if (fullTo >= 0) {
					library.move(dragId, fullTo);
				}
			}
		}
	}

	function stepAutoScroll() {
		scrollRaf = 0;
		if (!dragId || !list) return;
		const r = list.getBoundingClientRect();
		const zone = 52;
		let delta = 0;
		if (lastClientY < r.top + zone) {
			const intensity = Math.min(1, Math.max(0, (r.top + zone - lastClientY) / zone));
			delta = -Math.ceil(intensity * 14);
		} else if (lastClientY > r.bottom - zone) {
			const intensity = Math.min(1, Math.max(0, (lastClientY - (r.bottom - zone)) / zone));
			delta = Math.ceil(intensity * 14);
		}
		if (delta !== 0) {
			const prev = list.scrollTop;
			list.scrollTop += delta;
			if (list.scrollTop !== prev) {
				reorderAtClientY(lastClientY);
			}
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
		if (!scrollRaf) {
			scrollRaf = requestAnimationFrame(stepAutoScroll);
		}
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
			// The release would otherwise count as a click and open the playlist.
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

	// Right click: on a playlist, full collection menu (play next, add to queue, hide/unhide, change cover, delete)
	function playlistMenu(e: MouseEvent, pl: Collection) {
		e.stopPropagation();
		menu.openAt(collectionMenu(pl), e);
	}

	function areaMenuItems() {
		const count = library.hidden.size;
		return [
			library.showHidden
				? { label: t('library.hideHidden'), icon: EyeOff, onselect: () => (library.showHidden = false) }
				: { label: count ? `${t('library.showHidden')} (${count})` : t('library.showHidden'), icon: Eye, onselect: () => (count ? (library.showHidden = true) : toast.show(t('library.noneHidden'))) }
		];
	}

	function areaMenu(e: MouseEvent) {
		if (effectiveTab !== 'playlists') return;
		menu.openAt(areaMenuItems(), e);
	}

	let sectionEl = $state<HTMLElement>();
	let sectionHeight = $state(0);
	let listHeight = $state(0);

	$effect(() => {
		const el = sectionEl;
		if (!el) return;
		const update = () => {
			sectionHeight = el.clientHeight;
		};
		update();
		const ro = new ResizeObserver(update);
		ro.observe(el);
		return () => ro.disconnect();
	});

	$effect(() => {
		const el = list;
		if (!el) return;
		const update = () => {
			listHeight = el.clientHeight;
		};
		update();
		const ro = new ResizeObserver(update);
		ro.observe(el);
		return () => ro.disconnect();
	});

	// In compact mode, each circle is size-12 (48px) with 12px vertical gap (space-y-3) and 36px vertical padding.
	const compactFull = $derived.by(() => {
		if (sectionHeight <= 0) return false;
		const count = library.shown.length;
		const requiredHeight = (count + 1) * 48 + count * 12 + 36;
		return requiredHeight > sectionHeight;
	});

	// Always anchor the "+ Nouvelle playlist" button cleanly at the bottom of expanded Playlists tab (Penpot N01/D01).
	const expandedFull = $derived(false);
</script>

<svelte:window onpointermove={dragMove} onpointerup={dragEnd} onpointercancel={dragEnd} />

<!-- Unified section for both compact (88px) and expanded modes so playlist Cover DOM nodes are never destroyed/recreated on resize -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
	bind:this={sectionEl}
	class={[
		'flex min-h-0 flex-1 flex-col',
		compact && 'items-center',
		dragId && 'cursor-grabbing select-none'
	]}
	aria-label={t('library.mine')}
	oncontextmenu={areaMenu}
>
	{#if compact && compactFull}
		<IconButton variant="tonal" label={t('menu.newPlaylist')} class="mt-4 mb-2 size-12 shrink-0 rounded-full" onclick={() => (ui.newPlaylistOpen = true)}>
			<Plus size={20} />
		</IconButton>
	{/if}

	<header
		class={[
			'flex shrink-0 items-center gap-2 px-4 pt-4 pb-2 whitespace-nowrap',
			compact && 'hidden'
		]}
	>
		<div class="flex min-w-0 flex-1 items-center gap-2">
			<h2 class="min-w-0 truncate text-[15px] font-bold tracking-[-0.015em] text-on-surface">
				{t('library.mine')}
			</h2>
			<span class="rounded-full bg-surface-container-highest px-2 py-0.5 text-[11px] font-semibold tabular-nums text-on-surface-variant">
				{library.shown.length}
			</span>
		</div>
		<div class="flex shrink-0 items-center gap-1">
			{#if effectiveTab === 'playlists' && library.hidden.size > 0}
				<IconButton
					label={library.showHidden ? t('library.hideHidden') : t('library.showHidden')}
					active={library.showHidden}
					class="size-7.5"
					onclick={() => (library.showHidden = !library.showHidden)}
				>
					{#if library.showHidden}
						<Eye size={15} />
					{:else}
						<EyeOff size={15} />
					{/if}
				</IconButton>
			{/if}
			<IconButton
				label={t('menu.newPlaylist')}
				class="size-7.5 bg-surface-container-high border border-outline-variant/65 text-on-surface-variant hover:text-on-surface"
				onclick={() => (ui.newPlaylistOpen = true)}
			>
				<Plus size={15} />
			</IconButton>
			{#if drawer}
				<IconButton label={t('panel.close')} class="size-8" onclick={() => (ui.libraryOpen = false)}>
					<X size={16} />
				</IconButton>
			{/if}
		</div>
	</header>

	<!-- Sober text tabs with active 4px crimson dot (Penpot N01/D01) -->
	<div
		class={[
			'flex shrink-0 items-center gap-4 border-b border-outline-variant/55 px-4 pt-0.5 pb-2.5',
			compact && 'hidden'
		]}
		role="tablist"
	>
		{#each [['playlists', t('search.tab.playlists')], ['liked', t('desktop.sidebar.liked')], ['offline', t('desktop.sidebar.offline')]] as [id, label] (id)}
			{@const isActive = tab === id}
			<button
				type="button"
				role="tab"
				aria-selected={isActive}
				onclick={() => (tab = id as typeof tab)}
				class={[
					'relative pb-1 text-[12.5px] transition-colors cursor-pointer whitespace-nowrap',
					isActive ? 'font-bold text-on-surface' : 'font-medium text-on-surface-variant hover:text-on-surface'
				]}
			>
				{label}
				{#if isActive}
					<span aria-hidden="true" class="absolute -bottom-1 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
				{/if}
			</button>
		{/each}
	</div>

	{#if effectiveTab === 'playlists'}
		<!-- Playlists are dragged to reorder; the click that ends a drag is swallowed. -->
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
				compact
					? ['space-y-3 px-2 pb-4', compactFull ? 'pt-1.5' : 'pt-4']
					: 'space-y-0.5 px-2.5 pt-2 pb-2'
			]}
			aria-label={t('sidebar.playlists')}
		>
			{#if library.isLoading && library.shown.length === 0}
				{#if compact}
					<div class="space-y-3 py-1">
						{#each [1, 2, 3, 4] as _}
							<div class="size-12 rounded-full bg-surface-container-highest animate-pulse mx-auto"></div>
						{/each}
					</div>
				{:else}
					<div class="space-y-2 px-2 py-2">
						{#each [1, 2, 3, 4] as _}
							<div class="flex items-center gap-3 animate-pulse">
								<div class="size-10 shrink-0 rounded-lg bg-surface-container-highest"></div>
								<div class="flex-1 space-y-1.5 min-w-0">
									<div class="h-3 w-3/4 rounded bg-surface-container-highest"></div>
									<div class="h-2.5 w-1/2 rounded bg-surface-container-highest"></div>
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
					<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
					<li
						class={[
							compact ? 'flex justify-center' : 'group flex min-w-0 items-center gap-1',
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
								if (drawer) ui.libraryOpen = false;
							}}
							draggable="false"
							title={compact ? pl.title : undefined}
							aria-label={compact ? pl.title : undefined}
							aria-current={active ? 'page' : undefined}
							class={[
								'state outline-none focus-visible:outline-none select-none',
								dragId && 'pointer-events-none',
								compact
									? [
											'relative block size-12 rounded-full transition-[box-shadow,transform] duration-200 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.05] active:scale-[0.94]',
											active
												? 'ring-2 ring-primary ring-offset-2 ring-offset-surface-container-low'
												: 'hover:ring-2 hover:ring-on-surface/20 focus-visible:ring-2 focus-visible:ring-primary'
										]
									: [
											'flex min-w-0 flex-1 items-center gap-2.5 rounded-xl px-2 py-1.5 transition-[background-color,border-color]',
											active
												? 'bg-primary/12 border border-primary/25'
												: 'border border-transparent hover:bg-on-surface/[0.04]'
										]
							]}
						>
							<Cover
								hue={pl.hue}
								mosaic={pl.mosaic}
								src={library.getCover(pl.id) ?? pl.cover}
								px={56}
								round={compact}
								class={compact ? 'size-full rounded-full pointer-events-none' : 'size-10 shrink-0 rounded-[8px] ring-1 ring-on-surface/10 pointer-events-none'}
							/>
							<span class={compact ? 'hidden' : 'min-w-0 flex-1'}>
								<span class={['block truncate text-[13px] leading-snug', active ? 'text-primary font-semibold' : 'text-on-surface font-semibold']}>{pl.title}</span>
								<span class="mt-0.5 flex items-center gap-1 truncate text-[11.5px] leading-tight text-on-surface-variant">
									{#if isDownloaded}
										<MobileStatusIcon kind="download-done" size={12} class="shrink-0" />
									{/if}
									<span class="truncate">{pl.subtitle ?? fmtCount(pl.count)}</span>
								</span>
							</span>
						</a>
						{#if !compact}
							<IconButton
								label={isHidden ? t('library.unhide') : t('library.hide')}
								active={isHidden}
								class={`size-7 shrink-0 transition-opacity duration-150 ${!isHidden && !library.showHidden ? 'md:opacity-0 md:group-hover:opacity-100 md:group-focus-within:opacity-100 focus-visible:opacity-100' : ''}`}
								onclick={(e) => {
									e.stopPropagation();
									library.setHidden(pl.id, !isHidden);
								}}
							>
								{#if isHidden}
									<EyeOff size={14} />
								{:else}
									<Eye size={14} />
								{/if}
							</IconButton>
							<IconButton
								label={t('common.moreOptions')}
								class="md:hidden size-9 shrink-0"
								onclick={(e) => {
									e.stopPropagation();
									menu.openFrom(collectionMenu(pl), e.currentTarget as HTMLElement);
								}}
							>
								<Ellipsis size={16} />
							</IconButton>
						{/if}
					</li>
				{/each}
				{#if compact && !compactFull}
					<li class="flex justify-center pt-1">
						<IconButton variant="tonal" label={t('menu.newPlaylist')} class="size-11 shrink-0 rounded-full" onclick={() => (ui.newPlaylistOpen = true)}>
							<Plus size={19} />
						</IconButton>
					</li>
				{/if}
			{/if}
		</ul>

		{#if !compact && !expandedFull}
			<div class="shrink-0 border-t border-outline-variant/50 p-2.5">
				<button
					type="button"
					onclick={() => (ui.newPlaylistOpen = true)}
					class="state flex h-10 w-full items-center gap-2.5 rounded-xl border border-outline-variant/65 bg-surface-container-high/80 px-3 text-left text-[12.5px] font-semibold text-on-surface-variant transition-colors hover:bg-surface-container-highest hover:text-on-surface cursor-pointer"
				>
					<Plus size={15} class="shrink-0" />
					<span class="min-w-0 flex-1 truncate">{t('menu.newPlaylist')}</span>
				</button>
			</div>
		{/if}
	{:else if effectiveTab === 'liked'}
		<ul class="min-h-0 w-full flex-1 space-y-0.5 overflow-y-auto px-2.5 pt-2 pb-3">
			{#each liked as tr, i (`${i}:${tr.id}`)}
				{@const playing = player.current?.id === tr.id}
				<li class="flex min-w-0 items-center gap-1">
					<button
						type="button"
						onclick={() => player.play(liked, i)}
						onpointerenter={() => player.prefetch([tr])}
						class={[
							'state flex min-w-0 flex-1 items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-[background-color,border-color]',
							playing
								? 'bg-primary/12 border border-primary/25'
								: 'border border-transparent hover:bg-on-surface/[0.04]'
						]}
					>
						<Cover hue={tr.hue} src={tr.cover} px={44} class="size-10 shrink-0 rounded-[8px] ring-1 ring-on-surface/10" />
						<span class="min-w-0 flex-1">
							<span class={['block truncate text-[13px] font-semibold', playing ? 'text-primary' : 'text-on-surface']}>{tr.title}</span>
							<span class="block truncate text-[11.5px] text-on-surface-variant">{tr.artist}</span>
						</span>
					</button>
					<IconButton label={t('common.moreOptions')} class="size-7.5 shrink-0" onclick={(e) => menu.openFrom(trackMenu(tr), e.currentTarget as HTMLElement)}>
						<Ellipsis size={15} />
					</IconButton>
				</li>
			{/each}
			{#if loadingLiked}
				<li class="px-3 py-6 text-center text-[13px] text-on-surface-variant">{t('common.loading')}</li>
			{:else if liked.length === 0}
				<li class="px-3 py-6 text-center text-[13px] text-on-surface-variant">{t('library.likedEmpty')}</li>
			{/if}
		</ul>
	{:else}
		<ul class="min-h-0 w-full flex-1 space-y-0.5 overflow-y-auto px-2.5 pt-2 pb-3">
			{#each offline.collections as col (col.id)}
				{@const colHref = col.kind === 'album' ? `/album/${col.id}` : `/playlist/${col.id}`}
				<li>
					<a
						href={colHref}
						onclick={() => { if (drawer) ui.libraryOpen = false; }}
						class="state flex min-w-0 items-center gap-2.5 rounded-xl border border-transparent px-2 py-1.5 hover:bg-on-surface/[0.04]"
					>
						<Cover hue={col.hue} src={col.cover ?? undefined} px={48} class="size-10 shrink-0 rounded-[8px] ring-1 ring-on-surface/10" />
						<span class="min-w-0 flex-1">
							<span class="block truncate text-[13px] font-semibold text-on-surface">{col.title}</span>
							<span class="mt-0.5 flex items-center gap-1 truncate text-[11.5px] text-on-surface-variant">
								<MobileStatusIcon kind="download-done" size={12} class="shrink-0" />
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
							'state flex w-full min-w-0 items-center gap-2.5 rounded-xl px-2 py-1.5 text-left',
							playing ? 'bg-primary/12 border border-primary/25' : 'border border-transparent hover:bg-on-surface/[0.04]'
						]}
					>
						<Cover hue={item.track.hue} src={item.track.cover} px={44} class="size-10 shrink-0 rounded-[8px] ring-1 ring-on-surface/10" />
						<span class="min-w-0 flex-1">
							<span class={['block truncate text-[13px] font-semibold', playing ? 'text-primary' : 'text-on-surface']}>{item.track.title}</span>
							<span class="mt-0.5 flex items-center gap-1 truncate text-[11.5px] text-on-surface-variant">
								<MobileStatusIcon kind="download-done" size={12} class="shrink-0" />
								<span class="truncate">{item.track.artist}</span>
							</span>
						</span>
					</button>
				</li>
			{/each}
			{#if offline.collections.length === 0 && offline.tracks.length === 0}
				<li class="px-3 py-6 text-center text-[13px] text-on-surface-variant">{t('mobile.emptyDownloads')}</li>
			{/if}
		</ul>
	{/if}
</section>

<!-- Floating copy of the playlist being dragged. -->
{#if dragged}
	<div
		class={[
			'pointer-events-none fixed top-0 left-0 z-[90] size-14 [box-shadow:var(--seaow-shadow-floating,0_14px_34px_-6px_rgb(15_23_42/0.22))] ring-2 ring-primary/60 will-change-transform',
			compact ? 'rounded-full' : 'rounded-xl rotate-3'
		]}
		style="transform: translate3d(calc({ghost.x}px - 50%), calc({ghost.y}px - 50%), 0)"
	>
		<Cover
			hue={dragged.hue}
			mosaic={dragged.mosaic}
			src={library.getCover(dragged.id) ?? dragged.cover}
			px={56}
			round={compact}
			class="aspect-square size-full {compact ? 'rounded-full' : 'rounded-xl'}"
		/>
	</div>
{/if}
