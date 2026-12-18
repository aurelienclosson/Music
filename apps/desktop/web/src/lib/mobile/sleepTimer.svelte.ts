import { t } from '#lib/shared/i18n.svelte.ts';
import { player } from '#lib/shared/player.svelte.ts';
import { toast } from '#lib/shared/toast.svelte.ts';

class SleepTimerStore {
	active = $state(false);
	endAt = $state(0);
	remainingSeconds = $state(0);

	private intervalId: ReturnType<typeof setInterval> | null = null;

	formattedRemaining = $derived.by(() => {
		const s = Math.max(0, Math.ceil(this.remainingSeconds));
		const h = Math.floor(s / 3600);
		const m = Math.floor((s % 3600) / 60);
		const sec = s % 60;
		if (h > 0) {
			return `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`;
		}
		return `${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`;
	});

	start(hours: number, minutes: number, seconds: number) {
		const total = Math.max(0, Math.floor(hours) * 3600 + Math.floor(minutes) * 60 + Math.floor(seconds));
		if (total <= 0) {
			this.cancel();
			return;
		}
		this.stopTick();
		this.endAt = Date.now() + total * 1000;
		this.remainingSeconds = total;
		this.active = true;
		this.intervalId = setInterval(() => this.tick(), 500);
	}

	cancel() {
		this.stopTick();
		this.active = false;
		this.endAt = 0;
		this.remainingSeconds = 0;
	}

	private stopTick() {
		if (this.intervalId !== null) {
			clearInterval(this.intervalId);
			this.intervalId = null;
		}
	}

	private tick() {
		const rem = Math.max(0, (this.endAt - Date.now()) / 1000);
		this.remainingSeconds = rem;
		if (rem <= 0) {
			this.cancel();
			if (player.playing) {
				player.toggle();
			}
			toast.show(t('sleepTimer.finished'));
		}
	}
}

export const sleepTimer = new SleepTimerStore();
