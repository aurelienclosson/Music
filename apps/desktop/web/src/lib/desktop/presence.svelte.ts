// Discord rich presence, UI side: tells the Rust side what is playing (presence.rs) and keeps the
// card the user designed. Rust decides whether to show it (the setting, the card, pause) and deals
// with Discord not running, so this only reports.

import { untrack } from 'svelte';
import { coverSrc } from '#lib/shared/catalog.ts';
import { cardDefaults, readCard, type DiscordCard } from '#lib/desktop/discord.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import { player } from '#lib/shared/player.svelte.ts';
import { inTauri, isAndroid, settings, type Settings } from '#lib/shared/settings.ts';

class DiscordPresence {
	enabled = $state(false);
	card = $state<DiscordCard>({ ...cardDefaults });

	init(saved: Settings) {
		this.enabled = saved.discordPresence;
		this.card = readCard(saved.discordCard);
	}

	set(on: boolean) {
		this.enabled = on;
		void settings.save({ discordPresence: on });
	}

	/** Changes part of the card. It is applied at once; saving (and telling Discord) follows. */
	setCard(patch: Partial<DiscordCard>) {
		this.card = { ...this.card, ...patch };
		void settings.save({ discordCard: this.card });
	}

	resetCard() {
		this.card = { ...cardDefaults };
		void settings.save({ discordCard: this.card });
	}
}

export const discord = new DiscordPresence();

/** Reports the current track whenever it, play/pause or the position (seek) changes. Call once. */
export function startPresenceSync(): () => void {
	if (!inTauri || isAndroid) return () => {};
	// A queue restored at launch is paused but was never played: it must not post a card.
	let played = false;
	return $effect.root(() => {
		$effect(() => {
			const track = player.current;
			const playing = player.playing;
			void player.epoch;
			if (playing) played = true;
			// The clock ticking every second must not trigger an update, but duration changes from mpv should.
			const position = untrack(() => player.elapsed);
			const length = player.length || track?.duration || 0;
			const labels = untrack(() => ({ listen: t('discord.listen'), album: t('discord.album'), artist: t('discord.artist') }));
			const payload =
				track && (playing || played)
					? {
							id: track.id,
							title: track.title,
							artist: track.artist,
							album: track.album,
							artistId: track.artistId,
							albumId: track.albumId,
							cover: coverSrc(track.cover, 512) ?? null,
							duration: Math.round(length),
							position: Math.round(position),
							paused: !playing,
							labels
						}
					: null;
			void import('@tauri-apps/api/core').then(({ invoke }) => invoke('presence_update', { track: payload })).catch(() => undefined);
		});
	});
}