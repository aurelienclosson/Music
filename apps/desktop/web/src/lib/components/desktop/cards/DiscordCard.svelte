<script lang="ts">
	import { asset } from '$app/paths';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import type { CardTrack, CardView, DiscordCard } from '#lib/desktop/discord.ts';
	import { t, type Key } from '#lib/shared/i18n.svelte.ts';

	// A mock of the card as Discord draws it, so the options (which are abstract: "line 2 shows the
	// artist and album") can be judged on what other people will see. Always dark, like Discord.
	let { view, track, card, hue, position, duration }: { view: CardView; track: CardTrack; card: DiscordCard; hue: number; position: number; duration: number } = $props();

	const fmt = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
	// The top of the card always names the app, whatever the status says; the status is what the member list shows under the name.
	const seen = $derived(view.status === 'line1' && view.details ? view.details : view.status === 'line2' && view.state ? view.state : t('discord.statusApp'));
	const labels: Record<string, Key> = { listen: 'discord.listen', album: 'discord.album', artist: 'discord.artist' };
</script>

<div class="rounded-lg bg-[#2b2d31] p-4 text-white shadow-elevation-1" aria-label={t('discord.preview')}>
	<p class="mb-3 text-label-md text-white/65">{t('discord.listening', { name: 'Seaow Music' })}</p>
	<div class="flex gap-3">
		{#if card.hideDetails}
			<!-- Nothing about the track is sent: Discord then shows the application's own icon. -->
			<span class="grid size-20 shrink-0 place-items-center rounded-md bg-white">
				<img src={asset('logo.png')} alt="" draggable="false" class="size-12" />
			</span>
		{:else if card.cover}
			<span title={view.largeText ?? undefined} class="shrink-0">
				<Cover {hue} src={track.cover} px={160} class="size-20 {view.linkCover ? 'ring-1 ring-white/40' : ''}" />
			</span>
		{/if}
		<div class="min-w-0 flex-1 text-body-md">
			{#if view.details}
				<p class="truncate text-title-sm">{view.details}</p>
			{/if}
			{#if view.state}
				<p class="truncate text-white/80">{view.state}</p>
			{/if}
			{#if view.largeText}
				<p class="truncate text-white/80">{view.largeText}</p>
			{/if}
			{#if view.timer}
				<div class="mt-2 flex items-center gap-2 text-label-sm text-white/65 tabular-nums">
					<span>{fmt(position)}</span>
					<span class="h-1 flex-1 rounded-full bg-white/20">
						<span class="block h-full rounded-full bg-white/80" style="width: {duration > 0 ? Math.min(100, (position / duration) * 100) : 0}%"></span>
					</span>
					<span>{fmt(duration)}</span>
				</div>
			{/if}
		</div>
	</div>
	{#if view.buttons.length}
		<div class="mt-3 grid gap-2">
			{#each view.buttons as b (b.kind)}
				<span class="rounded-sm bg-white/10 px-3 py-2 text-center text-label-lg">{t(labels[b.kind])}</span>
			{/each}
		</div>
	{/if}
</div>
<p class="mt-2 truncate text-label-md text-on-surface-variant">{t('discord.statusSeen', { text: seen })}</p>
