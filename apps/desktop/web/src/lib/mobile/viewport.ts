export interface ViewportBounds {
	left: number;
	top: number;
	width: number;
	height: number;
	right: number;
	bottom: number;
}

/** Keyboard and pinch zoom can shrink the visible area without resizing the layout viewport. */
export function visibleViewport(host: Pick<Window, 'innerWidth' | 'innerHeight' | 'visualViewport'> = window): ViewportBounds {
	const viewport = host.visualViewport;
	const left = viewport?.offsetLeft ?? 0;
	const top = viewport?.offsetTop ?? 0;
	const width = Math.max(1, viewport?.width ?? host.innerWidth);
	const height = Math.max(1, viewport?.height ?? host.innerHeight);
	return { left, top, width, height, right: left + width, bottom: top + height };
}

/** Place a mobile popup within the visible viewport, including very short landscape screens. */
export function fitMobileMenu(
	anchor: { left: number; right: number; top: number; bottom: number },
	requestedWidth: number,
	requestedHeight: number,
	bounds: ViewportBounds,
	margin = 12,
	gap = 6
) {
	const inset = Math.min(margin, bounds.width / 4, bounds.height / 4);
	const width = Math.max(0, Math.min(requestedWidth, bounds.width - inset * 2));
	const below = Math.max(0, bounds.bottom - inset - anchor.bottom - gap);
	const above = Math.max(0, anchor.top - gap - bounds.top - inset);
	const openUp = below < requestedHeight && above > below;
	const maxHeight = Math.max(0, Math.min(requestedHeight, bounds.height - inset * 2, openUp ? above : below));
	const left = Math.max(bounds.left + inset, Math.min(anchor.right - width, bounds.right - inset - width));
	const wantedTop = openUp ? anchor.top - gap - maxHeight : anchor.bottom + gap;
	const top = Math.max(bounds.top + inset, Math.min(wantedTop, bounds.bottom - inset - maxHeight));
	return { left, top, width, maxHeight, openUp };
}
