<script lang="ts">
	import { GripVertical, Trash2 } from '#lib/icons/index.ts';
	import { onDestroy, tick } from 'svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import Equalizer from '#lib/components/shared/player/Equalizer.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { queueTrackMenu } from '#lib/shared/menus.ts';
	import { fmt, type Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	// The queue as a high-performance virtualized list, shared by the player bar's dropdown,
	// the library panel drawer and the expanded player.
	// Only visible items are rendered to handle 1,000+ tracks at 60/120 fps without scroll or reorder lag.
	// A row can be dragged (with smooth rAF autoscroll), reordered with Alt+arrows, removed, or jumped to instantly.
	let { variant, all = false, hideCurrent = false }: { variant: 'dropdown' | 'panel' | 'large'; all?: boolean; hideCurrent?: boolean } = $props();

	const mobileLook = $derived(ui.mobile && variant === 'large');
	const looks = {
		dropdown: { row: 'rounded-[12px] px-2 py-2', rowHeight: 56, headerHeight: 34, cover: 'size-10 rounded-[9px]', px: 80, eq: 'rounded-[9px]', next: 'px-3 pt-3 pb-1' },
		panel: { row: 'rounded-[12px] px-2 py-2.5', rowHeight: 64, headerHeight: 34, cover: 'size-10 rounded-[9px]', px: 96, eq: 'rounded-[9px]', next: 'px-3 pt-3 pb-1' },
		large: { row: 'rounded-[12px] px-2.5 py-2', rowHeight: 58, headerHeight: 32, cover: 'size-10 rounded-[9px]', px: 80, eq: 'rounded-[9px]', next: 'px-3 pt-2.5 pb-1' }
	} as const;
	const look = $derived(
		mobileLook
			? { row: 'rounded-[14px] px-1 py-1', rowHeight: 60, headerHeight: 0, cover: 'size-[42px] rounded-[10px]', px: 96, eq: 'rounded-[10px]', next: '' }
			: looks[variant]
	);

	const THRESHOLD = 6;
	const OVERSCAN = 6;

	let list = $state<HTMLElement>();
	let sc = $state<HTMLElement | null>(null);
	let scrollTop = $state(0);
	let viewportHeight = $state(600);

	let press: { i: number; x: number; y: number; pointerId: number } | null = null;
	/** Where the dragged track is now (it follows live moves); null when nothing is dragged. */
	let dragFrom = $state<number | null>(null);
	let pointer = $state({ x: 0, y: 0 });
	/** The click that ends a drag must not start the track. */
	let swallow = false;
	const dragged = $derived(dragFrom === null ? undefined : player.queue[dragFrom]);

	// Stable identity for tracks so DOM elements are reused during reordering without thrashing
	let nextUid = 1;
	const trackUids = new WeakMap<object, number>();
	function getTrackUid(track: Track): number {
		let uid = trackUids.get(track);
		if (!uid) {
			uid = nextUid++;
			trackUids.set(track, uid);
		}
		return uid;
	}

	function portal(node: HTMLElement) {
		document.body.appendChild(node);
		return { destroy: () => node.remove() };
	}

	function scrollParent(el: HTMLElement | null): HTMLElement | null {
		while (el) {
			const o = getComputedStyle(el).overflowY;
			if (o === 'auto' || o === 'scroll') return el;
			el = el.parentElement;
		}
		return null;
	}

	// Smooth autoscroll using requestAnimationFrame
	let autoScrollSpeed = 0;
	let autoScrollRaf: number | null = null;

	function startAutoScroll(container: HTMLElement, speed: number) {
		autoScrollSpeed = speed;
		if (autoScrollRaf !== null) return;
		const step = () => {
			if (autoScrollSpeed !== 0 && dragFrom !== null) {
				const prevScrollTop = container.scrollTop;
				container.scrollTop += autoScrollSpeed;
				scrollTop = container.scrollTop;

				// Boundary check: stop scrolling if we cannot scroll any further
				if (
					container.scrollTop === prevScrollTop &&
					((autoScrollSpeed < 0 && container.scrollTop <= 0) ||
						(autoScrollSpeed > 0 && container.scrollTop + container.clientHeight >= container.scrollHeight - 1))
				) {
					stopAutoScroll();
					return;
				}

				// Continuously update the drop target under the stationary cursor as content scrolls
				updateDragTarget(pointer.x, pointer.y);
				autoScrollRaf = requestAnimationFrame(step);
			} else {
				autoScrollRaf = null;
			}
		};
		autoScrollRaf = requestAnimationFrame(step);
	}

	function stopAutoScroll() {
		autoScrollSpeed = 0;
		if (autoScrollRaf !== null) {
			cancelAnimationFrame(autoScrollRaf);
			autoScrollRaf = null;
		}
	}

	$effect(() => {
		if (!list) return;
		const container = scrollParent(list);
		if (!container) return;
		sc = container;
		viewportHeight = container.clientHeight || 600;
		scrollTop = container.scrollTop;

		const onScroll = () => {
			scrollTop = container.scrollTop;
		};
		const onResize = () => {
			viewportHeight = container.clientHeight || 600;
		};
		container.addEventListener('scroll', onScroll, { passive: true });
		const ro = new ResizeObserver(onResize);
		ro.observe(container);

		return () => {
			container.removeEventListener('scroll', onScroll);
			ro.disconnect();
			stopAutoScroll();
		};
	});

	onDestroy(() => {
		stopAutoScroll();
	});

	type QueueRowItem =
		| { kind: 'header'; key: string; label: string; height: number; top: number }
		| { kind: 'track'; key: string; track: Track; queueIndex: number; current: boolean; movable: boolean; height: number; top: number };

	// Compute virtual window offsets, visible items, and stable spacers
	const virtualLayout = $derived.by(() => {
		const q = player.queue;
		const len = q.length;
		const rowH = look.rowHeight;
		const headerH = look.headerHeight;

		if (len === 0) {
			return { totalHeight: 0, items: [], topSpacer: 0, bottomSpacer: 0 };
		}

		// Ensure unique keys per queue item even if the same track appears multiple times
		const seenKeys = new Map<number, number>();
		function makeTrackKey(tr: Track): string {
			const uid = getTrackUid(tr);
			const count = seenKeys.get(uid) ?? 0;
			seenKeys.set(uid, count + 1);
			return `${uid}_${count}`;
		}

		const listOffset = list?.offsetTop ?? 0;
		const effScroll = Math.max(0, scrollTop - listOffset);
		const scrollBottom = effScroll + viewportHeight;

		if (all) {
			const totalHeight = len * rowH;
			const start = Math.max(0, Math.floor(effScroll / rowH) - OVERSCAN);
			const end = Math.min(len, Math.ceil(scrollBottom / rowH) + OVERSCAN);
			const items: QueueRowItem[] = [];
			for (let i = start; i < end; i++) {
				const tr = q[i];
				items.push({
					kind: 'track',
					key: makeTrackKey(tr),
					track: tr,
					queueIndex: i,
					current: i === player.index,
					movable: i > player.index,
					height: rowH,
					top: i * rowH
				});
			}
			const topSpacer = items[0]?.top ?? 0;
			const renderedHeight = items.length * rowH;
			const bottomSpacer = Math.max(0, totalHeight - topSpacer - renderedHeight);
			return { totalHeight, items, topSpacer, bottomSpacer };
		}

		// When all is false: current track + priority queue (if any) + remaining upcoming tracks
		const hasCurrent = !hideCurrent && player.current !== undefined && player.index < len;
		const upcomingCount = Math.max(0, len - (player.index + 1));
		const priorityUpcoming = Math.min(player.priorityCount, upcomingCount);
		const contextUpcoming = Math.max(0, upcomingCount - priorityUpcoming);
		const sectionH = headerH || 34;
		const hasPrioritySection = priorityUpcoming > 0;
		const showFirstHeader = hasPrioritySection || Boolean(look.next && upcomingCount > 0);
		const firstHeaderH = showFirstHeader ? (hasPrioritySection ? sectionH : headerH) : 0;
		const showSecondHeader = hasPrioritySection && contextUpcoming > 0;
		const secondHeaderH = showSecondHeader ? sectionH : 0;

		let totalHeight = 0;
		if (hasCurrent) totalHeight += rowH;
		totalHeight += firstHeaderH;
		totalHeight += priorityUpcoming * rowH;
		totalHeight += secondHeaderH;
		totalHeight += contextUpcoming * rowH;

		let curTop = 0;
		const items: QueueRowItem[] = [];

		if (hasCurrent && player.current) {
			const isVis = curTop + rowH >= effScroll - OVERSCAN * rowH && curTop <= scrollBottom + OVERSCAN * rowH;
			if (isVis) {
				items.push({
					kind: 'track',
					key: `current_${getTrackUid(player.current)}`,
					track: player.current,
					queueIndex: player.index,
					current: true,
					movable: false,
					height: rowH,
					top: curTop
				});
			}
			curTop += rowH;
		}

		if (showFirstHeader) {
			const isVis = curTop + firstHeaderH >= effScroll - OVERSCAN * rowH && curTop <= scrollBottom + OVERSCAN * rowH;
			if (isVis) {
				items.push({
					kind: 'header',
					key: hasPrioritySection ? '__header_priority__' : '__header_next__',
					label: hasPrioritySection ? (mobileLook ? t('mobile.priorityQueue') : t('desktop.queue.priorityTitle')) : (mobileLook ? t('queue.next') : t('desktop.queue.upNextTitle')),
					height: firstHeaderH,
					top: curTop
				});
			}
			curTop += firstHeaderH;
		}

		const priorityStartTop = curTop;
		if (hasPrioritySection) {
			const startP = Math.max(0, Math.floor((effScroll - priorityStartTop) / rowH) - OVERSCAN);
			const endP = Math.min(priorityUpcoming, Math.ceil((scrollBottom - priorityStartTop) / rowH) + OVERSCAN);
			for (let u = startP; u < endP; u++) {
				const qIdx = player.index + 1 + u;
				const tr = q[qIdx];
				if (tr) {
					items.push({
						kind: 'track',
						key: makeTrackKey(tr),
						track: tr,
						queueIndex: qIdx,
						current: false,
						movable: true,
						height: rowH,
						top: priorityStartTop + u * rowH
					});
				}
			}
			curTop += priorityUpcoming * rowH;
		}

		if (showSecondHeader) {
			const isVis = curTop + secondHeaderH >= effScroll - OVERSCAN * rowH && curTop <= scrollBottom + OVERSCAN * rowH;
			if (isVis) {
				items.push({
					kind: 'header',
					key: '__header_next__',
					label: mobileLook ? t('queue.next') : t('desktop.queue.upNextTitle'),
					height: secondHeaderH,
					top: curTop
				});
			}
			curTop += secondHeaderH;
		}

		const contextStartTop = curTop;
		const startC = Math.max(0, Math.floor((effScroll - contextStartTop) / rowH) - OVERSCAN);
		const endC = Math.min(contextUpcoming, Math.ceil((scrollBottom - contextStartTop) / rowH) + OVERSCAN);
		for (let c = startC; c < endC; c++) {
			const qIdx = player.index + 1 + priorityUpcoming + c;
			const tr = q[qIdx];
			if (tr) {
				items.push({
					kind: 'track',
					key: makeTrackKey(tr),
					track: tr,
					queueIndex: qIdx,
					current: false,
					movable: true,
					height: rowH,
					top: contextStartTop + c * rowH
				});
			}
		}

		const topSpacer = items[0]?.top ?? 0;
		const renderedHeight = items.reduce((sum, item) => sum + item.height, 0);
		const bottomSpacer = Math.max(0, totalHeight - topSpacer - renderedHeight);

		return { totalHeight, items, topSpacer, bottomSpacer };
	});

	function updateDragTarget(clientX: number, clientY: number) {
		if (dragFrom === null || !list) return;
		const container = sc ?? scrollParent(list);
		if (!container) return;

		const r = container.getBoundingClientRect();
		// If pointer is too far horizontally outside the queue column, pause reorder hit tests
		if (clientX < r.left - 50 || clientX > r.right + 50) return;

		// 1. Fast hit test on the rendered DOM rows
		const row = document.elementFromPoint(clientX, clientY)?.closest<HTMLElement>('[data-queue-row]');
		let to: number | null = null;
		if (row && list.contains(row)) {
			to = Number(row.dataset.queueRow);
		} else {
			// 2. Exact mathematical calculation relative to the list element itself
			const listRect = list.getBoundingClientRect();
			const yInList = clientY - listRect.top;
			const rowH = look.rowHeight;
			if (all) {
				to = Math.floor(yInList / rowH);
			} else {
				const upcomingCount = Math.max(0, player.queue.length - (player.index + 1));
				const priorityUpcoming = Math.min(player.priorityCount, upcomingCount);
				const contextUpcoming = Math.max(0, upcomingCount - priorityUpcoming);
				const sectionH = look.headerHeight || 34;
				const hasPrioritySection = priorityUpcoming > 0;
				const firstHeaderH = hasPrioritySection ? sectionH : (look.next && upcomingCount > 0 ? look.headerHeight : 0);
				const secondHeaderH = hasPrioritySection && contextUpcoming > 0 ? sectionH : 0;
				const y1 = (!hideCurrent && player.current ? rowH : 0) + firstHeaderH;
				const y2 = y1 + priorityUpcoming * rowH;
				if (yInList < y1) {
					to = player.index + 1;
				} else if (yInList < y2) {
					to = player.index + 1 + Math.floor((yInList - y1) / rowH);
				} else if (secondHeaderH > 0 && yInList < y2 + secondHeaderH) {
					to = player.index + 1 + priorityUpcoming;
				} else {
					to = player.index + 1 + priorityUpcoming + Math.floor((yInList - (y2 + secondHeaderH)) / rowH);
				}
			}
		}

		if (to !== null && Number.isFinite(to)) {
			// Cannot move on or above the currently playing track
			to = Math.max(player.index + 1, Math.min(player.queue.length - 1, to));
			if (to !== dragFrom) {
				player.move(dragFrom, to, false);
				dragFrom = to;
			}
		}
	}

	function down(e: PointerEvent, i: number, fromHandle = false) {
		if (e.button !== 0 || i <= player.index) return;
		if (isAndroid && (e.isPrimary === false || press !== null)) return;
		if (e.pointerType === 'touch' && !fromHandle) return;
		press = { i, x: e.clientX, y: e.clientY, pointerId: e.pointerId };
	}

	function move(e: PointerEvent) {
		if (isAndroid && e.pointerId !== press?.pointerId) return;
		if (press && dragFrom === null && Math.hypot(e.clientX - press.x, e.clientY - press.y) > THRESHOLD) {
			dragFrom = press.i;
			swallow = true;
		}
		if (dragFrom === null) return;
		pointer = { x: e.clientX, y: e.clientY };

		const container = sc ?? scrollParent(list ?? null);
		if (container) {
			const r = container.getBoundingClientRect();
			const inBoundsX = e.clientX >= r.left - 50 && e.clientX <= r.right + 50;

			if (inBoundsX) {
				const SCROLL_ZONE = 54;
				const topZone = r.top + SCROLL_ZONE;
				const bottomZone = r.bottom - SCROLL_ZONE;

				if (e.clientY < topZone && container.scrollTop > 0) {
					const intensity = Math.min(1, Math.max(0, (topZone - e.clientY) / SCROLL_ZONE));
					// Dynamic non-linear acceleration for effortless navigation across 1,000+ tracks
					const speed = -Math.round(4 + Math.pow(intensity, 1.5) * 20);
					startAutoScroll(container, speed);
				} else if (e.clientY > bottomZone && container.scrollTop + container.clientHeight < container.scrollHeight - 1) {
					const intensity = Math.min(1, Math.max(0, (e.clientY - bottomZone) / SCROLL_ZONE));
					const speed = Math.round(4 + Math.pow(intensity, 1.5) * 20);
					startAutoScroll(container, speed);
				} else {
					stopAutoScroll();
				}
			} else {
				stopAutoScroll();
			}
		}

		updateDragTarget(e.clientX, e.clientY);
	}

	function end(e: PointerEvent) {
		if (isAndroid && e.pointerId !== press?.pointerId) return;
		stopAutoScroll();
		press = null;
		if (dragFrom === null) return;
		dragFrom = null;
		player.announceQueue();
		player.flushSave();
		setTimeout(() => (swallow = false), 60);
	}

	function click(i: number) {
		if (swallow) return;
		player.jump(i);
	}

	async function key(e: KeyboardEvent, i: number) {
		if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') || i <= player.index) return;
		e.preventDefault();
		const to = i + (e.key === 'ArrowUp' ? -1 : 1);
		if (to <= player.index || to >= player.queue.length) return;
		player.move(i, to);

		// Keep the moved track in view inside the virtualized scroll container
		const container = sc ?? scrollParent(list ?? null);
		if (container) {
			const rowH = look.rowHeight;
			let targetTop: number;
			if (all) {
				targetTop = to * rowH;
			} else {
				const upcomingCount = Math.max(0, player.queue.length - (player.index + 1));
				const priorityUpcoming = Math.min(player.priorityCount, upcomingCount);
				const contextUpcoming = Math.max(0, upcomingCount - priorityUpcoming);
				const sectionH = look.headerHeight || 34;
				const hasPrioritySection = priorityUpcoming > 0;
				const firstHeaderH = hasPrioritySection ? sectionH : (look.next && upcomingCount > 0 ? look.headerHeight : 0);
				const secondHeaderH = hasPrioritySection && contextUpcoming > 0 ? sectionH : 0;
				const u = to - (player.index + 1);
				targetTop =
					(!hideCurrent && player.current ? rowH : 0) +
					firstHeaderH +
					u * rowH +
					(hasPrioritySection && u >= priorityUpcoming ? secondHeaderH : 0);
			}
			if (targetTop < container.scrollTop) {
				container.scrollTop = targetTop;
			} else if (targetTop + rowH > container.scrollTop + container.clientHeight) {
				container.scrollTop = targetTop + rowH - container.clientHeight;
			}
		}

		await tick();
		list?.querySelector<HTMLElement>(`[data-queue-row="${to}"] button`)?.focus();
	}

	async function removeItem(e: MouseEvent, index: number) {
		e.stopPropagation();
		const owner = list;
		const source = e.currentTarget as HTMLElement | null;
		const restoreFocus = !isAndroid && owner?.contains(source) && document.activeElement === source;
		// Commit while the rendered index still belongs to this event; no stale work may remove a later queue.
		player.remove(index);
		toast.show(t('toast.removedFromQueue'));
		if (!restoreFocus || !owner) return;
		const queue = player.queue;
		const version = player.queueVersion;
		const currentIndex = player.index;
		await tick();
		// A later queue, navigation or deliberate focus change owns its own focus.
		if (list !== owner || !owner.isConnected || player.queue !== queue || player.queueVersion !== version || player.index !== currentIndex || document.activeElement !== document.body) return;
		const next = owner.querySelector<HTMLElement>(`[data-queue-row="${index}"] button`);
		const previous = owner.querySelector<HTMLElement>(`[data-queue-row="${index - 1}"] button`);
		const current = owner.querySelector<HTMLElement>(`[data-queue-row="${currentIndex}"] button`);
		(next ?? previous ?? current ?? owner).focus({ preventScroll: true });
	}
</script>

<svelte:window onpointermove={move} onpointerup={end} onpointercancel={end} />

<ol
	bind:this={list}
	tabindex="-1"
	aria-label={t('player.queue')}
	ondragstart={(e) => e.preventDefault()}
	class={['relative w-full list-none rounded-xl p-0 m-0 box-border focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/60', dragFrom !== null && 'cursor-grabbing select-none']}
	style="min-height: {isAndroid ? virtualLayout.totalHeight : Math.max(44, virtualLayout.totalHeight)}px;"
>
	{#if virtualLayout.topSpacer > 0}
		<li style="height: {virtualLayout.topSpacer}px; list-style: none;" aria-hidden="true" role="presentation"></li>
	{/if}
	{#each virtualLayout.items as item (item.key)}
		{#if item.kind === 'header'}
			<li
				class={[
					mobileLook
						? 'flex items-center px-2 pt-2 pb-1 text-[11px] font-bold uppercase tracking-[0.06em] text-[var(--mob-ink-muted)]'
						: [
							'flex items-center text-[10.5px] font-bold uppercase tracking-[0.08em]',
							item.key === '__header_priority__'
								? 'text-[#784922] dark:text-[#f2b880]'
								: 'text-on-surface/80 dark:text-on-surface/82',
							look.next || 'px-3 pt-2 pb-1'
						]
				]}
				style="height: {item.height}px;"
			>
				{item.label}
			</li>
		{:else}
			{@const tr = item.track}
			{@const i = item.queueIndex}
			{@const current = item.current}
			{@const movable = item.movable}
			<li
				role={isAndroid || mobileLook ? 'listitem' : 'row'}
				data-queue-row={i}
				data-queue-current={current ? 'true' : undefined}
				class={[
					'state group flex w-full items-center text-left transition-[colors,transform,opacity] duration-150',
					mobileLook ? 'gap-2' : 'gap-3',
					look.row,
					current &&
						(mobileLook
							? 'bg-primary/14 border border-primary/30'
							: 'bg-white/88 border border-primary/32 shadow-2xs backdrop-blur-md dark:bg-[#1d1815]/84 dark:border-primary/42'),
					movable && 'cursor-grab',
					dragFrom === i && 'opacity-30'
				]}
				style="height: {item.height}px;"
				oncontextmenu={(e) => { e.preventDefault(); menu.openAt(queueTrackMenu(tr, i), e); }}
			>
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				{#if !mobileLook}
					<span
						data-drag-handle
						onpointerdown={(e) => down(e, i, true)}
						class={[
							'shrink-0 touch-none transition-opacity',
							isAndroid
								? 'grid size-11 -mx-1.5 place-items-center text-on-surface-variant'
								: '-mr-1 py-2 text-on-surface/70',
							movable
								? 'max-md:opacity-55 md:opacity-0 md:group-hover:opacity-100 md:group-focus-visible:opacity-100'
								: 'invisible pointer-events-none'
						]}
					>
						<GripVertical size={20} />
					</span>
				{/if}
				<button
					type="button"
					onpointerdown={(e) => down(e, i, false)}
					onclick={() => click(i)}
					onkeydown={(e) => void key(e, i)}
					draggable="false"
					title={movable ? t('queue.reorder') : undefined}
					aria-current={isAndroid && current ? 'true' : undefined}
					class={['flex min-w-0 flex-1 items-center gap-3 rounded-lg text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary', mobileLook && 'min-h-11']}
				>
					<span class="relative shrink-0">
						<Cover hue={tr.hue} src={offline.getTrack(tr.id)?.cover ?? tr.cover} px={look.px} class={look.cover} />
						{#if current && player.playing}
							<span class={['absolute inset-0 grid place-items-center bg-scrim/50 text-white', look.eq]}><Equalizer /></span>
						{/if}
					</span>
					<span class="min-w-0 flex-1">
						<span
							class={[
								'block truncate',
								mobileLook
									? ['text-[14px] font-semibold', current ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-primary)]']
									: ['text-body-lg', current ? 'font-semibold text-[#784922] dark:text-[#f2b880]' : 'text-on-surface']
							]}
						>{tr.title}</span>
						<span
							class={[
								'block truncate',
								mobileLook
									? 'text-[12px] text-[var(--mob-ink-secondary)]'
									: current
										? 'text-body-md text-on-surface/82 dark:text-on-surface/85'
										: 'text-body-md text-on-surface/72 dark:text-on-surface/76'
							]}
						>{tr.artist}</span>
					</span>
				</button>
				<div class="flex items-center gap-0.5 shrink-0 pr-0.5">
					<span class={['text-label-md text-on-surface/72 dark:text-on-surface/76 tabular-nums md:group-hover:hidden md:group-focus-within:hidden', (isAndroid || mobileLook) && 'hidden']}>{tr.duration ? fmt(tr.duration) : ''}</span>
					{#if movable}
						<button
							type="button"
							aria-label={t('queue.remove')}
							title={t('queue.remove')}
							onclick={(e) => void removeItem(e, i)}
							class={[
								'state grid place-items-center rounded-full hover:text-error active:scale-90 transition-all',
								mobileLook
									? 'size-10 text-[var(--mob-ink-muted)]/75'
									: isAndroid
										? 'size-11 text-on-surface-variant'
										: 'md:hidden size-8 text-on-surface-variant md:group-hover:grid md:group-focus-within:grid'
							]}
						>
							{#if mobileLook}
								<PhosphorIcon name="x-bold" size={15} />
							{:else}
								<Trash2 size={16} />
							{/if}
						</button>
					{/if}
					{#if mobileLook}
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<span
							data-drag-handle
							onpointerdown={(e) => down(e, i, true)}
							class={[
								'grid size-10 shrink-0 touch-none place-items-center text-[var(--mob-ink-muted)] transition-opacity',
								movable ? 'opacity-75' : 'invisible pointer-events-none'
							]}
						>
							<PhosphorIcon name="dots-six-vertical-bold" size={16} />
						</span>
					{/if}
				</div>
			</li>
		{/if}
	{/each}
	{#if virtualLayout.bottomSpacer > 0}
		<li style="height: {virtualLayout.bottomSpacer}px; list-style: none;" aria-hidden="true" role="presentation"></li>
	{/if}
</ol>

{#if (isAndroid || mobileLook) && !all && player.upNext.length === 0}
	<div class="px-4 py-8 text-center">
		<p class={['text-body-lg font-semibold', mobileLook ? 'text-[var(--mob-ink-primary)]' : 'text-on-surface']}>{t('queue.empty')}</p>
		<p class={['mt-2 text-body-md', mobileLook ? 'text-[var(--mob-ink-secondary)]' : 'text-on-surface-variant']}>{t('queue.emptyHint')}</p>
	</div>
{/if}

<!-- Floating copy of the track being dragged. -->
{#if dragged}
	<div
		use:portal
		class="pointer-events-none fixed z-[95] flex w-72 max-w-[calc(100vw-2rem)] -translate-y-1/2 items-center gap-3 rounded-xl border border-on-surface/12 bg-surface-container-highest p-2 text-on-surface shadow-[var(--seaow-shadow-floating),var(--seaow-glass-inset)]"
		style="left: {pointer.x + 14}px; top: {pointer.y}px"
	>
		<Cover hue={dragged.hue} src={offline.getTrack(dragged.id)?.cover ?? dragged.cover} px={80} class="size-10 rounded-[9px]" />
		<span class="min-w-0 flex-1">
			<span class="block truncate text-body-lg">{dragged.title}</span>
			<span class="block truncate text-body-md text-on-surface-variant">{dragged.artist}</span>
		</span>
	</div>
{/if}
