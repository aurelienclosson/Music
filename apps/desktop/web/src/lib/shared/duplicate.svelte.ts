// "This song is already in that playlist: add it anyway?" The picker asks and waits for the answer;
// `DuplicateDialog.svelte` shows the question.

interface Pending {
	song: string;
	playlist: string;
	resolve: (add: boolean) => void;
}

class DuplicatePrompt {
	pending = $state<Pending | null>(null);

	ask(song: string, playlist: string): Promise<boolean> {
		this.pending?.resolve(false);
		return new Promise((resolve) => (this.pending = { song, playlist, resolve }));
	}

	answer(add: boolean) {
		this.pending?.resolve(add);
		this.pending = null;
	}
}

export const duplicatePrompt = new DuplicatePrompt();