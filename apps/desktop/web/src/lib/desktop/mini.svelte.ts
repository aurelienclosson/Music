import { coverSrc } from '#lib/shared/catalog.ts';
import { MINI_CLOSED, MINI_READY, MINI_STATE, nothingPlaying, type MiniState } from '#lib/desktop/mini.ts';
import { player } from '#lib/shared/player.svelte.ts';
import { hasTauri, inMini, inPreview } from '#lib/shared/settings.ts';

/**
 * Main window: while the mini player is open, tells it what plays (the track, the state and the position).
 * Nothing is sent when it is closed. Call once. Returns a function that stops everything.
 */
export function startMiniSync(): () => void {
	if (!hasTauri || inPreview || inMini) return () => {};
	let open = $state(false);
	let last: MiniState = nothingPlaying;
	let stopped = false;
	const offs: (() => void)[] = [];

	const send = () => {
		if (open) void import('#lib/shared/events.ts').then(({ emit }) => emit(MINI_STATE, last)).catch(() => undefined);
	};

	void import('#lib/shared/events.ts').then(async ({ listen }) => {
		const ready = await listen(MINI_READY, () => {
			open = true;
			send();
		});
		const closed = await listen(MINI_CLOSED, () => (open = false));
		if (stopped) {
			ready();
			closed();
		} else offs.push(ready, closed);
	});

	const stopEffect = $effect.root(() => {
		$effect(() => {
			if (!open) return;
			const track = player.current;
			last = track
				? {
						trackId: track.id,
						title: track.title,
						artist: track.artist,
						cover: coverSrc(track.cover, 256) ?? null,
						hue: track.hue,
						playing: player.playing,
						position: player.elapsed,
						length: player.length,
						busy: player.loading || player.buffering
					}
				: nothingPlaying;
			send();
		});
	});

	return () => {
		stopped = true;
		offs.forEach((off) => off());
		stopEffect();
	};
}
