// Short confirmation messages ("Link copied"), shown by `Toasts.svelte`.

class Toasts {
	message = $state<string | null>(null);
	private timer: ReturnType<typeof setTimeout> | undefined;

	show(message: string, ms = Math.max(2600, Math.min(10000, message.length * 50))) {
		this.message = message;
		clearTimeout(this.timer);
		this.timer = setTimeout(() => (this.message = null), ms);
	}
}

export const toast = new Toasts();
