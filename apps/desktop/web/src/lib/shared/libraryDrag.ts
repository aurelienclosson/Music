/**
 * Pure layout measurement, auto-scroll velocity, and zero-reflow 2D axis-resolved hysteresis
 * hit-testing helpers for playlist grid drag-and-drop in the Library route.
 * Operates strictly on `offsetLeft`/`offsetTop` layout slots so `animate:flip` CSS transforms
 * never cause boundary oscillation.
 */

import type { Collection } from '#lib/shared/mock.ts';

export interface GridSlot {
	left: number;
	top: number;
	width: number;
	height: number;
}

export interface GridAxis {
	pos: number;
	size: number;
}

export interface PlaylistGridLayout {
	gridLeft: number;
	gridTop: number;
	startScrollTop: number;
	scrollRect: DOMRect | null;
	slots: GridSlot[];
	cols: GridAxis[];
	rows: GridAxis[];
}

export interface PlaylistDragState {
	id: string;
	pl: Collection;
	width: number;
	initialX: number;
	initialY: number;
}

export function measurePlaylistGridLayout(
	playlistGridEl: HTMLElement,
	scrollParent: HTMLElement | null
): PlaylistGridLayout {
	const gridRect = playlistGridEl.getBoundingClientRect();
	const startScrollTop = scrollParent?.scrollTop ?? 0;
	const scrollRect = scrollParent?.getBoundingClientRect() ?? null;
	const cards = playlistGridEl.querySelectorAll<HTMLElement>('[data-playlist-id]');
	const slots: GridSlot[] = Array.from(cards, (c) => ({
		left: c.offsetLeft,
		top: c.offsetTop,
		width: c.offsetWidth,
		height: c.offsetHeight
	}));
	const cols: GridAxis[] = [];
	const rows: GridAxis[] = [];
	for (const s of slots) {
		if (!cols.some((c) => Math.abs(c.pos - s.left) < 4)) cols.push({ pos: s.left, size: s.width });
		if (!rows.some((r) => Math.abs(r.pos - s.top) < 4)) rows.push({ pos: s.top, size: s.height });
	}
	cols.sort((a, b) => a.pos - b.pos);
	rows.sort((a, b) => a.pos - b.pos);
	return { gridLeft: gridRect.left, gridTop: gridRect.top, startScrollTop, scrollRect, slots, cols, rows };
}

export function computeAutoScrollVelocity(
	clientY: number,
	scrollRect: DOMRect | null,
	scrollParent: HTMLElement | null
): number {
	if (!scrollParent || !scrollRect) return 0;
	const edge = 76;
	if (clientY < scrollRect.top + edge && scrollParent.scrollTop > 0) {
		const ratio = Math.min(1, Math.max(0, (scrollRect.top + edge - clientY) / edge));
		return -Math.round(3 + ratio * 12);
	}
	if (
		clientY > scrollRect.bottom - edge &&
		scrollParent.scrollTop + scrollParent.clientHeight < scrollParent.scrollHeight - 1
	) {
		const ratio = Math.min(1, Math.max(0, (clientY - (scrollRect.bottom - edge)) / edge));
		return Math.round(3 + ratio * 12);
	}
	return 0;
}

export function resolvePlaylistHoverTargetIndex(opts: {
	dragId: string;
	shown: readonly Collection[];
	layout: PlaylistGridLayout;
	currentScrollTop: number;
	clientX: number;
	clientY: number;
	offsetX: number;
	offsetY: number;
	cardWidth: number;
	cardHeight: number;
}): number {
	const { dragId, shown, layout, currentScrollTop, clientX, clientY, offsetX, offsetY, cardWidth, cardHeight } = opts;
	const { slots, cols, rows, gridLeft, gridTop, startScrollTop } = layout;
	if (slots.length < 2 || cols.length === 0 || rows.length === 0) return -1;

	const curGridTop = gridTop - (currentScrollTop - startScrollTop);
	const probeX = clientX - offsetX - gridLeft + cardWidth * 0.5;
	const probeY = clientY - offsetY - curGridTop + cardHeight * 0.5;

	const count = Math.min(slots.length, shown.length);
	const curIdx = shown.findIndex((p) => p.id === dragId);
	if (curIdx < 0 || curIdx >= count) return -1;

	const curSlot = slots[curIdx];
	const curColIdx = cols.findIndex((c) => Math.abs(c.pos - curSlot.left) < 4);
	const curRowIdx = rows.findIndex((r) => Math.abs(r.pos - curSlot.top) < 4);
	if (curColIdx < 0 || curRowIdx < 0) return -1;

	const HYST = 0.15;
	let targetColIdx = curColIdx;
	const curCenterX = curSlot.left + curSlot.width * 0.5;
	if (probeX > curCenterX) {
		for (let c = cols.length - 1; c > curColIdx; c--) {
			if (probeX >= cols[c].pos + cols[c].size * HYST) { targetColIdx = c; break; }
		}
	} else if (probeX < curCenterX) {
		for (let c = 0; c < curColIdx; c++) {
			if (probeX <= cols[c].pos + cols[c].size * (1 - HYST)) { targetColIdx = c; break; }
		}
	}

	let targetRowIdx = curRowIdx;
	const curCenterY = curSlot.top + curSlot.height * 0.5;
	if (probeY > curCenterY) {
		for (let r = rows.length - 1; r > curRowIdx; r--) {
			if (probeY >= rows[r].pos + rows[r].size * HYST) { targetRowIdx = r; break; }
		}
	} else if (probeY < curCenterY) {
		for (let r = 0; r < curRowIdx; r++) {
			if (probeY <= rows[r].pos + rows[r].size * (1 - HYST)) { targetRowIdx = r; break; }
		}
	}

	if (targetColIdx === curColIdx && targetRowIdx === curRowIdx) return -1;

	const targetColPos = cols[targetColIdx].pos;
	const targetRowPos = rows[targetRowIdx].pos;
	let targetIdx = -1;
	for (let i = 0; i < count; i++) {
		if (Math.abs(slots[i].top - targetRowPos) < 4 && Math.abs(slots[i].left - targetColPos) < 4) {
			targetIdx = i;
			break;
		}
	}
	// If dragged into a trailing cell on the final row (e.g. over the "+ New playlist" card), target the last playlist slot.
	if (targetIdx < 0 && targetRowIdx === rows.length - 1) {
		targetIdx = count - 1;
	}
	return targetIdx >= 0 && targetIdx !== curIdx ? targetIdx : -1;
}
