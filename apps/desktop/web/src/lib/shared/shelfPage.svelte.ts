import type { ShelfView } from '#lib/shared/api.ts';

/** The shelf of a home (or artist) page that was opened on a page of its own; it survives a refresh of the window. */
const KEY = 'seaow:shelf';

class ShelfPage {
	shelf = $state.raw<ShelfView | null>(null);

	constructor() {
		if (typeof sessionStorage === 'undefined') return;
		try {
			const saved = JSON.parse(sessionStorage.getItem(KEY) ?? 'null');
			if (saved && typeof saved.title === 'string' && Array.isArray(saved.tiles)) this.shelf = saved;
		} catch {
			// unreadable: nothing is opened
		}
	}

	open(shelf: ShelfView) {
		this.shelf = shelf;
		try {
			sessionStorage.setItem(KEY, JSON.stringify(shelf));
		} catch {
			// storage full or unavailable: the page just goes back to the home page after a refresh
		}
	}
}

export const shelfPage = new ShelfPage();
