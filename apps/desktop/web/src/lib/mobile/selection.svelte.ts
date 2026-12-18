import type { Track } from '#lib/shared/mock.ts';

export interface SelectionContext {
	playlistId?: string;
	playlistTitle?: string;
	removable?: boolean;
}

class MobileSelectionStore {
	active = $state(false);
	tracks = $state.raw<Track[]>([]);
	context = $state.raw<SelectionContext | null>(null);

	ids = $derived(new Set(this.tracks.map((tr) => tr.id)));
	count = $derived(this.tracks.length);

	enter(track: Track, context?: SelectionContext) {
		this.active = true;
		this.context = context ?? null;
		if (!this.tracks.some((tr) => tr.id === track.id)) {
			this.tracks = [...this.tracks, track];
		}
	}

	toggle(track: Track) {
		if (!this.active) {
			this.enter(track);
			return;
		}
		const exists = this.tracks.some((tr) => tr.id === track.id);
		if (exists) {
			const next = this.tracks.filter((tr) => tr.id !== track.id);
			this.tracks = next;
			if (next.length === 0) {
				this.exit();
			}
		} else {
			this.tracks = [...this.tracks, track];
		}
	}

	has(trackId: string): boolean {
		return this.ids.has(trackId);
	}

	exit() {
		this.active = false;
		this.tracks = [];
		this.context = null;
	}
}

export const mobileSelection = new MobileSelectionStore();
