<script lang="ts">
	import { ArrowDown, ArrowUp, CircleCheck, Ellipsis, Heart, Pause, Play } from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import Equalizer from '#lib/components/shared/player/Equalizer.svelte';
	import Select from '#lib/components/shared/ui/Select.svelte';
	import ProgressRing from '#lib/components/shared/ui/ProgressRing.svelte';
	import { i18n, t } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { playlistMenu, trackMenu } from '#lib/shared/menus.ts';
	import { fmt, type Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { isTrackInAnyPlaylist } from '#lib/shared/picker.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { pageSearch } from '#lib/shared/search.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import { onMount, tick, untrack } from 'svelte';

	type SortId = 'default' | 'title-asc' | 'title-desc' | 'album-asc' | 'album-desc' | 'duration-asc' | 'duration-desc' | 'added-old';

	let {
		tracks,
		showAlbum = false,
		showArt = true,
		added,
		toolbar = false,
		warm = 0,
		sorting = $bindable(false),
		ordered = $bindable<Track[]>([])
	}: {
		tracks: Track[];
		showAlbum?: boolean;
		showArt?: boolean;
		/** Which end of the list holds the most recently added tracks (YouTube Music gives no dates). When set, the default order is "recently added" and "added long ago" becomes available. */
		added?: 'newest-first' | 'oldest-first';
		/** Shows the "Sort by" menu above the table (the column headers always sort). */
		toolbar?: boolean;
		/** How many of the first tracks get their stream address looked up as soon as the list shows. */
		warm?: number;
		/** True while the list is not in the order the service gave it. */
		sorting?: boolean;
		/** The tracks in their currently displayed/sorted order. */
		ordered?: Track[];
	} = $props();

	let sortId = $state<SortId>('default');
	const effectiveSortId = $derived<SortId>(!added && sortId === 'added-old' ? 'default' : sortId);

	$effect(() => {
		const nextSorting = effectiveSortId !== 'default' || added === 'oldest-first';
		untrack(() => {
			sorting = nextSorting;
		});
	});

	function updateSort(next: SortId) {
		sortId = next;
		sorting = next !== 'default' || added === 'oldest-first';
		focusedIndex = 0;
		const container = scrollContainer ?? findScrollContainer(tableEl);
		if (container instanceof HTMLElement && tableEl) {
			const containerRect = container.getBoundingClientRect();
			const tableRect = tableEl.getBoundingClientRect();
			// Only scroll up if this table's top was scrolled past the container top
			if (tableRect.top < containerRect.top) {
				container.scrollTop = Math.max(0, container.scrollTop - (containerRect.top - tableRect.top));
			}
		} else if (tableEl) {
			const tableRect = tableEl.getBoundingClientRect();
			if (tableRect.top < 0) {
				window.scrollBy({ top: tableRect.top });
			}
		}
		updateVirtualWindow();
	}

	const collator = $derived(new Intl.Collator(i18n.locale, { numeric: true, sensitivity: 'base' }));
	// With an "added" order, the default is the most recent first, so the original order needs no entry of its own.
	const recentFirst = $derived(added === 'oldest-first' ? [...tracks].reverse() : tracks);
	const view = $derived.by(() => {
		if (effectiveSortId === 'default') return added ? recentFirst : tracks;
		if (effectiveSortId === 'added-old') return [...recentFirst].reverse();
		const dir = effectiveSortId.endsWith('desc') ? -1 : 1;
		// Missing values (no album, unknown length) always go last, whichever the direction.
		const by = (a: Track, b: Track) => {
			if (effectiveSortId.startsWith('title')) return dir * collator.compare(a.title, b.title);
			if (effectiveSortId.startsWith('album')) {
				if (!a.album || !b.album) return (a.album ? 0 : 1) - (b.album ? 0 : 1);
				return dir * collator.compare(a.album, b.album);
			}
			if (!a.duration || !b.duration) return (a.duration ? 0 : 1) - (b.duration ? 0 : 1);
			return dir * (a.duration - b.duration);
		};
		return [...tracks].sort(by);
	});

	$effect(() => {
		const currentView = view;
		untrack(() => {
			ordered = currentView;
		});
		return () => {
			untrack(() => {
				ordered = [];
			});
		};
	});

	const options = $derived<{ id: SortId; label: string }[]>([
		{ id: 'default', label: added ? t('list.sort.addedNew') : t('list.sort.default') },
		...(added ? [{ id: 'added-old' as const, label: t('list.sort.addedOld') }] : []),
		{ id: 'title-asc', label: t('list.sort.titleAsc') },
		{ id: 'title-desc', label: t('list.sort.titleDesc') },
		...(showAlbum
			? [
					{ id: 'album-asc' as const, label: t('list.sort.albumAsc') },
					{ id: 'album-desc' as const, label: t('list.sort.albumDesc') }
				]
			: []),
		{ id: 'duration-asc', label: t('list.sort.durationAsc') },
		{ id: 'duration-desc', label: t('list.sort.durationDesc') }
	]);

	/** A header click goes ascending, then descending, then back to the original order. */
	function cycle(key: 'title' | 'album' | 'duration') {
		const next = (effectiveSortId === `${key}-asc` ? `${key}-desc` : effectiveSortId === `${key}-desc` ? 'default' : `${key}-asc`) as SortId;
		updateSort(next);
	}
	const dirOf = (key: string) => (effectiveSortId === `${key}-asc` ? 'ascending' : effectiveSortId === `${key}-desc` ? 'descending' : 'none');

	// The first visible tracks are looked up in the background; hovering a row warms that one too.
	$effect(() => {
		if (warm > 0) player.prefetch(view.slice(0, warm));
	});
	let hover: ReturnType<typeof setTimeout> | undefined;
	const warmUp = (tr: Track) => {
		clearTimeout(hover);
		hover = setTimeout(() => player.prefetch([tr]), 150);
	};
	const cool = () => clearTimeout(hover);
	const cols = $derived(
		showAlbum
			? 'grid-cols-[minmax(0,1fr)_auto] md:grid-cols-[2.5rem_minmax(0,1.4fr)_minmax(0,1fr)_10.5rem]'
			: 'grid-cols-[minmax(0,1fr)_auto] md:grid-cols-[2.5rem_minmax(0,1fr)_10.5rem]'
	);

	// --- Virtual Scrolling (Windowing) for Large Playlists ---
	let desktopViewport = $state(typeof window !== 'undefined' && window.matchMedia('(min-width: 768px)').matches);
	const rowHeight = $derived(!isAndroid && desktopViewport && ui.displayDensity === 'compact' ? 56 : 72);
	let previousRowHeight = untrack(() => rowHeight);
	const BUFFER = 8; // 8 rows buffer above and below

	let tableEl = $state<HTMLElement>();
	let bodyEl = $state<HTMLElement>();
	let scrollContainer = $state<HTMLElement | Window | null>(null);

	let startIndex = $state(0);
	let endIndex = $state(30);
	let focusedIndex = $state<number | null>(null);
	let isNearViewport = $state(true);

	const rovingIndex = $derived.by(() => {
		if (view.length === 0) return -1;
		if (focusedIndex !== null && focusedIndex >= startIndex && focusedIndex < endIndex) {
			return focusedIndex;
		}
		return startIndex < endIndex ? startIndex : 0;
	});

	function findScrollContainer(node?: HTMLElement | null): HTMLElement | Window {
		let curr = node?.parentElement ?? null;
		while (curr) {
			if (curr.classList.contains('overflow-y-auto') || curr.classList.contains('overflow-y-scroll')) {
				return curr;
			}
			const style = window.getComputedStyle(curr);
			if (style.overflowY === 'auto' || style.overflowY === 'scroll') {
				return curr;
			}
			curr = curr.parentElement;
		}
		return window;
	}

	function updateVirtualWindow() {
		const total = view.length;
		if (total === 0) {
			startIndex = 0;
			endIndex = 0;
			return;
		}

		if (total <= 30) {
			startIndex = 0;
			endIndex = total;
			return;
		}

		if (!tableEl) return;
		const container = scrollContainer ?? findScrollContainer(tableEl);

		let viewportHeight = 800;
		let offsetFromContainerTop = 0;

		const anchor = bodyEl ?? tableEl;
		const anchorRect = anchor.getBoundingClientRect();

		if (container instanceof HTMLElement) {
			const containerRect = container.getBoundingClientRect();
			offsetFromContainerTop = anchorRect.top - containerRect.top;
			viewportHeight = container.clientHeight || containerRect.height || 800;
		} else {
			offsetFromContainerTop = anchorRect.top;
			viewportHeight = window.innerHeight;
		}

		// In table body coordinates (0 is top of first row):
		// The visible container viewport starts at -offsetFromContainerTop
		// and ends at -offsetFromContainerTop + viewportHeight.
		const viewportTop = -offsetFromContainerTop;
		const viewportBottom = viewportTop + viewportHeight;

		const bufferPx = BUFFER * rowHeight;
		const rangeTop = viewportTop - bufferPx;
		const rangeBottom = viewportBottom + bufferPx;
		const tableHeight = total * rowHeight;

		let start: number;
		let end: number;

		if (rangeBottom <= 0) {
			// Entire table (with buffer) is below the visible viewport
			start = 0;
			end = 0;
		} else if (rangeTop >= tableHeight) {
			// Entire table (with buffer) is above the visible viewport
			start = total;
			end = total;
		} else {
			start = Math.max(0, Math.min(Math.floor(rangeTop / rowHeight), total - 1));
			end = Math.min(total, Math.max(start + 1, Math.ceil(rangeBottom / rowHeight)));
		}

		if (startIndex !== start || endIndex !== end) {
			startIndex = start;
			endIndex = end;
		}
	}

	// Preserve the visible musical position when rows change size, before the DOM adopts it.
	$effect.pre(() => {
		const nextHeight = rowHeight;
		let cancelled = false;
		untrack(() => {
			const oldHeight = previousRowHeight;
			previousRowHeight = nextHeight;
			const anchor = bodyEl;
			if (oldHeight === nextHeight || !anchor || !tableEl) return;
			const container = scrollContainer ?? findScrollContainer(tableEl);
			const viewportTop = container instanceof HTMLElement ? container.getBoundingClientRect().top : 0;
			const offset = viewportTop - anchor.getBoundingClientRect().top;
			const focusedRow = focusedIndex === null ? null : anchor.querySelector<HTMLElement>(`[data-track-index="${focusedIndex}"]`);
			const keepFocusVisible = Boolean(focusedRow?.contains(document.activeElement));
			if ((offset <= 0 && !keepFocusVisible) || offset >= view.length * oldHeight) return;
			const oldScrollTop = container instanceof HTMLElement ? container.scrollTop : window.scrollY;
			const nextScrollTop = Math.max(0, oldScrollTop + Math.max(0, offset) / oldHeight * (nextHeight - oldHeight));
			void tick().then(() => {
				if (cancelled || bodyEl !== anchor) return;
				if (container instanceof HTMLElement) container.scrollTop = nextScrollTop;
				else window.scrollTo({ top: nextScrollTop });
				updateVirtualWindow();
				if (keepFocusVisible && focusedIndex !== null) void scrollRowIntoView(focusedIndex);
			});
		});
		return () => { cancelled = true; };
	});

	$effect(() => {
		void view;
		void sortId;
		void rowHeight;
		void tableEl;
		void bodyEl;
		untrack(() => {
			// Keep focusedIndex clamped if view length changes
			if (focusedIndex !== null && focusedIndex >= view.length) {
				focusedIndex = view.length > 0 ? 0 : null;
			}
			updateVirtualWindow();
		});
	});

	onMount(() => {
		const container = findScrollContainer(tableEl);
		scrollContainer = container;
		const viewportQuery = window.matchMedia('(min-width: 768px)');
		const updateViewport = () => { desktopViewport = viewportQuery.matches; };
		viewportQuery.addEventListener('change', updateViewport);
		updateViewport();

		let rafId: number | null = null;
		const scheduleUpdate = () => {
			if (!isNearViewport && view.length > 30) return;
			if (rafId === null) {
				rafId = requestAnimationFrame(() => {
					updateVirtualWindow();
					rafId = null;
				});
			}
		};

		container.addEventListener('scroll', scheduleUpdate, { passive: true });
		window.addEventListener('resize', scheduleUpdate, { passive: true });

		let ro: ResizeObserver | undefined;
		if (typeof ResizeObserver !== 'undefined' && container instanceof HTMLElement) {
			ro = new ResizeObserver(() => {
				scheduleUpdate();
			});
			ro.observe(container);
		}

		let io: IntersectionObserver | undefined;
		if (typeof IntersectionObserver !== 'undefined' && tableEl) {
			io = new IntersectionObserver(
				(entries) => {
					for (const entry of entries) {
						const wasNear = isNearViewport;
						isNearViewport = entry.isIntersecting;
						if (entry.isIntersecting || wasNear) {
							scheduleUpdate();
						}
					}
				},
				{
					root: container instanceof HTMLElement ? container : null,
					rootMargin: '600px 0px 600px 0px'
				}
			);
			io.observe(tableEl);
		}

		updateVirtualWindow();

		return () => {
			if (rafId !== null) cancelAnimationFrame(rafId);
			viewportQuery.removeEventListener('change', updateViewport);
			container.removeEventListener('scroll', scheduleUpdate);
			window.removeEventListener('resize', scheduleUpdate);
			ro?.disconnect();
			io?.disconnect();
		};
	});

	const topSpacerHeight = $derived(
		view.length <= 30 ? 0 : Math.max(0, Math.min(startIndex, view.length)) * rowHeight
	);
	const bottomSpacerHeight = $derived(
		view.length <= 30 ? 0 : Math.max(0, view.length - Math.min(endIndex, view.length)) * rowHeight
	);

	const visibleTracks = $derived.by(() => {
		if (view.length <= 30) {
			return view.map((tr, index) => ({ track: tr, index }));
		}
		const start = Math.max(0, Math.min(startIndex, view.length));
		const end = Math.max(start, Math.min(endIndex, view.length));
		const list: { track: Track; index: number }[] = [];
		for (let i = start; i < end; i++) {
			list.push({ track: view[i], index: i });
		}
		return list;
	});

	async function scrollRowIntoView(targetIndex: number) {
		if (view.length === 0) return;
		const target = Math.max(0, Math.min(view.length - 1, targetIndex));
		const container = scrollContainer ?? findScrollContainer(tableEl);

		if (container instanceof HTMLElement && bodyEl) {
			const containerRect = container.getBoundingClientRect();
			const bodyRect = bodyEl.getBoundingClientRect();
			const viewportHeight = container.clientHeight || containerRect.height;

			// Row's position relative to the container's visible top edge
			const rowTopInContainer = bodyRect.top - containerRect.top + target * rowHeight;
			const rowBottomInContainer = rowTopInContainer + rowHeight;

			if (rowTopInContainer < 0) {
				container.scrollTop = Math.max(0, container.scrollTop + rowTopInContainer - 8);
			} else if (rowBottomInContainer > viewportHeight) {
				container.scrollTop = container.scrollTop + (rowBottomInContainer - viewportHeight) + 8;
			}
		} else if (bodyEl) {
			const bodyRect = bodyEl.getBoundingClientRect();
			const viewportHeight = window.innerHeight;

			const rowTopInWindow = bodyRect.top + target * rowHeight;
			const rowBottomInWindow = rowTopInWindow + rowHeight;

			if (rowTopInWindow < 0) {
				window.scrollBy({ top: rowTopInWindow - 8 });
			} else if (rowBottomInWindow > viewportHeight) {
				window.scrollBy({ top: rowBottomInWindow - viewportHeight + 8 });
			}
		}

		updateVirtualWindow();
		let rowEl = bodyEl?.querySelector<HTMLElement>(`[data-track-index="${target}"]`);
		if (!rowEl) {
			await tick();
			rowEl = bodyEl?.querySelector<HTMLElement>(`[data-track-index="${target}"]`);
		}
		rowEl?.focus();
	}

	function handleRowKeydown(e: KeyboardEvent, i: number, tr: Track) {
		const target = e.target as HTMLElement | null;
		if (target?.matches('input, textarea, [contenteditable="true"]')) return;

		if (e.key === 'ArrowDown') {
			e.preventDefault();
			const next = Math.min(view.length - 1, i + 1);
			focusedIndex = next;
			if (view[next]) warmUp(view[next]);
			void scrollRowIntoView(next);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			const prev = Math.max(0, i - 1);
			focusedIndex = prev;
			if (view[prev]) warmUp(view[prev]);
			void scrollRowIntoView(prev);
		} else if (e.key === 'PageDown') {
			e.preventDefault();
			const next = Math.min(view.length - 1, i + 10);
			focusedIndex = next;
			if (view[next]) warmUp(view[next]);
			void scrollRowIntoView(next);
		} else if (e.key === 'PageUp') {
			e.preventDefault();
			const prev = Math.max(0, i - 10);
			focusedIndex = prev;
			if (view[prev]) warmUp(view[prev]);
			void scrollRowIntoView(prev);
		} else if (e.key === 'Home') {
			e.preventDefault();
			focusedIndex = 0;
			if (view[0]) warmUp(view[0]);
			void scrollRowIntoView(0);
		} else if (e.key === 'End') {
			e.preventDefault();
			const last = view.length - 1;
			focusedIndex = last;
			if (view[last]) warmUp(view[last]);
			void scrollRowIntoView(last);
		} else if (e.key === 'Enter') {
			e.preventDefault();
			player.play(view, i);
		} else if (e.key === ' ' && target === e.currentTarget) {
			e.preventDefault();
			if (player.current?.id === tr.id) {
				player.toggle();
			} else {
				player.play(view, i);
			}
		} else if (e.key === 'l' || e.key === 'L') {
			e.preventDefault();
			ui.toggleLike(tr.id);
		} else if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
			e.preventDefault();
			menu.openFrom(trackMenu(tr), e.currentTarget as Element);
		}
	}

	function handleRowClick(e: MouseEvent, i: number) {
		focusedIndex = i;
		const target = e.target as HTMLElement | null;
		if (target?.closest('button, a, input, [role="button"]')) return;
		if (typeof window !== 'undefined' && window.matchMedia('(max-width: 767px)').matches) {
			const tr = view[i];
			if (tr && player.current?.id === tr.id) {
				player.toggle();
			} else {
				player.play(view, i);
			}
		}
	}

	function handleRowDblClick(e: MouseEvent, i: number) {
		const target = e.target as HTMLElement | null;
		if (target?.closest('button, a, input, [role="button"]')) return;
		if (typeof window !== 'undefined' && window.matchMedia('(max-width: 767px)').matches) return;
		player.play(view, i);
	}

	let anchorEl = $state<HTMLElement>();
	let suggestionOffset = $state(0);

	$effect(() => {
		const bottom = pageSearch.suggestionsBottom;
		const query = pageSearch.query;
		const anchor = anchorEl;
		untrack(() => {
			if (bottom <= 0 || !anchor) {
				suggestionOffset = 0;
				return;
			}
			const firstAnchor = document.querySelector('main [data-tracklist-anchor]');
			if (firstAnchor && firstAnchor !== anchor) {
				suggestionOffset = 0;
				return;
			}
			const container = scrollContainer ?? findScrollContainer(anchor);
			const minTop = container instanceof HTMLElement ? container.getBoundingClientRect().top : 0;
			let anchorTop = anchor.getBoundingClientRect().top;

			if (anchorTop < minTop - 40 && query.trim().length > 0 && container instanceof HTMLElement) {
				container.scrollTo({ top: 0 });
				anchorTop = anchor.getBoundingClientRect().top;
			}

			if (anchorTop < bottom + 12 && anchorTop >= minTop - 40) {
				suggestionOffset = Math.max(0, Math.round(bottom - anchorTop + 14));
			} else {
				suggestionOffset = 0;
			}
			requestAnimationFrame(() => updateVirtualWindow());
		});
	});
</script>

{#if toolbar}
	<div class="mb-3 flex justify-end">
		<Select value={effectiveSortId} {options} label={t('list.sort')} onchange={updateSort} />
	</div>
{/if}
<div bind:this={anchorEl} data-tracklist-anchor class="pointer-events-none h-0 w-full" aria-hidden="true"></div>
<div
	style:margin-top="{suggestionOffset}px"
	ontransitionend={() => updateVirtualWindow()}
	class={suggestionOffset > 0
		? 'transition-[margin-top] duration-[460ms] ease-[cubic-bezier(0.34,1.56,0.64,1)]'
		: 'transition-[margin-top] duration-300 ease-[cubic-bezier(0.22,1,0.36,1)]'}
>
	<div
		role="table"
		aria-label={t('list.tracks')}
		aria-rowcount={view.length + 1}
		class="outline-hidden"
		bind:this={tableEl}
	>
		<div role="row" aria-rowindex="1" class={['hidden md:grid items-center gap-4 border-b border-outline-variant/65 px-3 pb-2.5 text-[11px] font-semibold tracking-[0.07em] uppercase text-on-surface-variant', cols]}>
			<span role="columnheader" class="text-center">#</span>
			{@render head('title', t('list.title'), '')}
			{#if showAlbum}{@render head('album', t('list.album'), '')}{/if}
			{@render head('duration', t('list.duration'), 'text-right pr-[104px]')}
		</div>

		<div role="rowgroup" bind:this={bodyEl} class="relative pt-1">
			{#if topSpacerHeight > 0}
				<div style="height: {topSpacerHeight}px;" aria-hidden="true"></div>
			{/if}

			{#each visibleTracks as { track: tr, index: i } (`${i}:${tr.id}`)}
				{@const current = player.current?.id === tr.id}
				{@const liked = ui.isLiked(tr.id)}
				{@const inPlaylist = isTrackInAnyPlaylist(tr.id)}
				{@const download = offline.trackDownloadState(tr.id)}
				{@const downloadLabel = download.state === 'downloaded' ? t('offline.downloaded') : download.state === 'queued' ? t('offline.queued') : t('offline.trackProgress', { percent: Math.round(download.percent) })}
				{@const isRovingRow = i === rovingIndex}
				<div
					role="row"
					aria-rowindex={i + 2}
					data-track-index={i}
					tabindex={isRovingRow ? 0 : -1}
					onfocus={() => (focusedIndex = i)}
					onclick={(e) => handleRowClick(e, i)}
					onkeydown={(e) => handleRowKeydown(e, i, tr)}
					onpointerenter={() => warmUp(tr)}
					onpointerleave={cool}
					ondblclick={(e) => handleRowDblClick(e, i)}
					oncontextmenu={(e) => menu.openAt(trackMenu(tr), e)}
					style="contain: layout style; height: {rowHeight}px;"
					class={[
						'state group grid items-center gap-2.5 md:gap-4 rounded-xl px-2.5 md:px-3 transition-[background-color,border-color] outline-hidden focus-visible:ring-2 focus-visible:ring-primary cursor-pointer md:cursor-default',
						cols,
						current
							? 'bg-primary/12 border border-primary/25'
							: 'border border-transparent border-b-outline-variant/30 hover:bg-on-surface/[0.04]'
					]}
				>
					<button
						type="button"
						tabindex="-1"
						aria-label={current && player.playing ? t('player.pause') : t('common.playTitle', { title: tr.title })}
						onclick={() => (current ? player.toggle() : player.play(view, i))}
						class={['hidden md:grid h-8 place-items-center text-[13px] font-medium tabular-nums cursor-pointer', current ? 'text-primary' : 'text-on-surface-variant']}
					>
						{#if current && player.playing}
							<span class="group-hover:hidden"><Equalizer /></span>
							<span class="hidden text-on-surface group-hover:block"><Pause size={18} fill="currentColor" /></span>
						{:else}
							<span class="group-hover:hidden">{i + 1}</span>
							<span class="hidden text-on-surface group-hover:block"><Play size={18} fill="currentColor" /></span>
						{/if}
					</button>
					<div class="flex min-w-0 items-center gap-3">
						{#if showArt}
							<div class={['relative shrink-0 overflow-hidden rounded-[9px] ring-1 ring-on-surface/10', rowHeight === 56 ? 'size-10' : 'size-11']}>
								<Cover hue={tr.hue} src={tr.cover} px={48} class="size-full" />
								{#if current && player.playing}
									<span class="md:hidden absolute inset-0 grid place-items-center bg-scrim/50 text-white">
										<Equalizer />
									</span>
								{/if}
							</div>
						{:else}
							<span class={['md:hidden w-6 shrink-0 text-center text-label-md tabular-nums', current ? 'text-primary' : 'text-on-surface-variant']}>
								{#if current && player.playing}<Equalizer />{:else}{i + 1}{/if}
							</span>
						{/if}
						<div class="min-w-0 flex-1">
							<p class={['truncate text-[14px] font-semibold leading-snug', current ? 'text-primary' : 'text-on-surface']}>{tr.title}</p>
							<div class="mt-0.5 flex min-w-0 items-center gap-1.5 text-[12.5px] text-on-surface-variant">
								{#if download.state !== 'none'}
									<span
										class={['inline-flex size-[16px] shrink-0 items-center justify-center', download.state === 'queued' ? 'text-on-surface-variant' : 'text-success']}
										role={download.state === 'downloading' ? 'progressbar' : 'img'}
										aria-label={downloadLabel}
										aria-valuemin={download.state === 'downloading' ? 0 : undefined}
										aria-valuemax={download.state === 'downloading' ? 100 : undefined}
										aria-valuenow={download.state === 'downloading' ? download.percent : undefined}
										title={downloadLabel}
									>
										{#if download.state === 'downloaded'}
											<span class="sr-only"><CircleCheck size={1} /></span>
											<MobileStatusIcon kind="download-done" size={14} />
										{:else}
											<ProgressRing size={15} percent={download.percent} queued={download.state === 'queued'} />
										{/if}
									</span>
								{/if}
								<p class="min-w-0 truncate">
									<ArtistLinks track={tr} tabindex={isRovingRow ? 0 : -1} class="inline" />{#if tr.duration}<span class="md:hidden">{' · '}{fmt(tr.duration)}</span>{/if}
								</p>
							</div>
						</div>
					</div>
					{#if showAlbum}<p class="hidden md:block min-w-0 truncate text-[13px] text-on-surface-variant">{tr.album}</p>{/if}
					<div class="flex shrink-0 items-center justify-end gap-0.5">
						<span class="hidden md:inline-block w-11 pr-2 text-right text-[12.5px] text-on-surface-variant tabular-nums">{tr.duration ? fmt(tr.duration) : ''}</span>
						<button
							type="button"
							tabindex={isRovingRow ? 0 : -1}
							onclick={() => ui.toggleLike(tr)}
							aria-label={liked ? t('common.unlike') : t('common.like')}
							aria-pressed={liked}
							class={['state grid size-8 shrink-0 place-items-center rounded-full transition-colors cursor-pointer', liked ? 'text-primary' : 'text-on-surface-variant/75 hover:text-on-surface']}
						>
							<Heart size={16} fill={liked ? 'currentColor' : 'none'} />
						</button>
						<button
							type="button"
							tabindex={isRovingRow ? 0 : -1}
							aria-label={t('menu.addToPlaylist')}
							title={t('menu.addToPlaylist')}
							aria-haspopup="menu"
							onclick={(e) => menu.openFrom(playlistMenu(tr), e.currentTarget)}
							class="state grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant/80 transition-colors hover:text-on-surface cursor-pointer"
						>
							<MobileStatusIcon kind={inPlaylist ? 'playlist-done' : 'list-plus'} size={16} />
						</button>
						<button
							type="button"
							tabindex={isRovingRow ? 0 : -1}
							aria-label={t('common.moreOptions')}
							aria-haspopup="menu"
							onclick={(e) => menu.openFrom(trackMenu(tr), e.currentTarget)}
							class="state grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant/80 transition-colors hover:text-on-surface cursor-pointer"
						>
							<Ellipsis size={16} />
						</button>
					</div>
				</div>
			{/each}

			{#if bottomSpacerHeight > 0}
				<div style="height: {bottomSpacerHeight}px;" aria-hidden="true"></div>
			{/if}
		</div>
	</div>
</div>

{#snippet head(key: 'title' | 'album' | 'duration', label: string, extra: string)}
	<span role="columnheader" aria-sort={dirOf(key)} class={['min-w-0', extra]}>
		<button type="button" onclick={() => cycle(key)} class={['inline-flex max-w-full items-center gap-1 rounded-xs transition-colors hover:text-on-surface focus-visible:text-on-surface', dirOf(key) !== 'none' && 'text-on-surface']}>
			<span class="truncate">{label}</span>
			{#if dirOf(key) === 'ascending'}<ArrowUp size={16} />{:else if dirOf(key) === 'descending'}<ArrowDown size={16} />{/if}
		</button>
	</span>
{/snippet}
