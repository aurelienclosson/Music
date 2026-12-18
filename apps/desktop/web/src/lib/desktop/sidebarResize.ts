/** Coalesce pointer updates without losing the final position or persisting every frame. */
export function createSidebarResize({
	preview,
	commit,
	requestFrame = (callback) => requestAnimationFrame(callback),
	cancelFrame = (id) => cancelAnimationFrame(id)
}: {
	preview: (width: number) => void;
	commit: () => void;
	requestFrame?: (callback: FrameRequestCallback) => number;
	cancelFrame?: (id: number) => void;
}) {
	let active = false;
	let frame: number | null = null;
	let pending: number | null = null;

	function discardFrame() {
		if (frame !== null) cancelFrame(frame);
		frame = null;
	}

	function flush() {
		if (pending === null) return;
		const width = pending;
		pending = null;
		preview(width);
	}

	return {
		start() {
			discardFrame();
			pending = null;
			active = true;
		},
		move(width: number) {
			if (!active || !Number.isFinite(width)) return;
			pending = width;
			if (frame !== null) return;
			frame = requestFrame(() => {
				frame = null;
				if (active) flush();
			});
		},
		finish(width?: number) {
			if (!active) return;
			if (width !== undefined && Number.isFinite(width)) pending = width;
			discardFrame();
			flush();
			active = false;
			commit();
		},
		dispose() {
			discardFrame();
			active = false;
			pending = null;
		}
	};
}
