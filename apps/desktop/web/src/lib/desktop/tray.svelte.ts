// Notification-area icon, UI side. The icon and its menu live in Rust (tray.rs); the UI gives it the
// texts in the current language, the play state and the current track, and carries out the
// previous / play-pause / next entries because the UI owns the player.

import { untrack } from 'svelte';
import { t } from '#lib/shared/i18n.svelte.ts';
import { channel } from '#lib/desktop/channel.svelte.ts';
import { player } from '#lib/shared/player.svelte.ts';
import { inTauri, isAndroid } from '#lib/shared/settings.ts';

/** Call once. Returns a function that stops everything. */
export function startTraySync(): () => void {
	if (!inTauri || isAndroid) return () => {};
	let stopListening = () => {};
	let stopped = false;

	void import('#lib/shared/events.ts').then(async ({ listen }) => {
		const off = await listen<string>('seaow://player', (e) => {
			// The same events come from the menu, the Windows media panel (media.rs) and the mini player (mini.ts).
			if (e.payload === 'toggle') player.toggle();
			else if (e.payload === 'play' && !player.playing) player.toggle();
			else if (e.payload === 'pause' && player.playing) player.toggle();
			else if (e.payload.startsWith('seek:') && Number.isFinite(Number(e.payload.slice(5)))) player.seek(Number(e.payload.slice(5)));
			else if (e.payload === 'next') player.next();
			else if (e.payload === 'previous') player.prev();
		});
		if (stopped) off();
		else stopListening = off;
	});

	const stopEffect = $effect.root(() => {
		$effect(() => {
			const labels = {
				show: t('tray.show'),
				play: t('tray.play'),
				pause: t('tray.pause'),
				previous: t('tray.previous'),
				next: t('tray.next'),
				quit: t('tray.quit')
			};
			const playing = player.playing;
			const current = player.current;
			const tooltip = current ? `${current.title} \u2013 ${current.artist}` : channel.name;
			untrack(() => {
				void import('@tauri-apps/api/core').then(({ invoke }) => invoke('tray_update', { state: { labels, playing, tooltip } })).catch(() => undefined);
			});
		});
	});

	return () => {
		stopped = true;
		stopListening();
		stopEffect();
	};
}