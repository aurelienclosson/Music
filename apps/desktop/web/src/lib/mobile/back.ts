type MobileOverlay = { dismiss: () => void };

const overlays: MobileOverlay[] = [];

/** Register an open Android popup; call the returned cleanup on close or unmount. */
export function registerMobileOverlay(dismiss: () => void): () => void {
	const entry = { dismiss };
	overlays.push(entry);
	return () => {
		const index = overlays.indexOf(entry);
		if (index !== -1) overlays.splice(index, 1);
	};
}

/** Consume Back for the most recently opened popup before navigating the page. */
export function closeTopMobileOverlay(): boolean {
	const entry = overlays.pop();
	if (!entry) return false;
	// Remove before dismissing: another Back can arrive before Svelte runs cleanup.
	entry.dismiss();
	return true;
}
