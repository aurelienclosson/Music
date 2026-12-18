<script lang="ts">
	import { RotateCcw } from '#lib/icons/index.ts';
	import type { Snippet } from 'svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import DiscordCard from '#lib/components/desktop/cards/DiscordCard.svelte';
	import Select from '#lib/components/shared/ui/Select.svelte';
	import Switch from '#lib/components/shared/ui/Switch.svelte';
	import {
		buttonOptions,
		cardDefaults,
		cardTrack,
		cardView,
		type ButtonKind,
		type CardTrack,
		type DiscordCard as Card
	} from '#lib/desktop/discord.ts';
	import { t, type Key } from '#lib/shared/i18n.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { discord } from '#lib/desktop/presence.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	// The card editor: the preview uses the track being played (or a sample). The lines are fixed (status and
	// first line: the title, second: the artist, third: the album); the artwork, its link and the buttons are the choices.
	const SAMPLE: CardTrack = { id: 'sample', title: 'Higher Ground', artist: 'Nova Sky', album: 'Night Signals', artistId: 'UCsample', albumId: 'MPREsample' };

	const card = $derived(discord.card);
	const live = $derived(player.current);
	const track = $derived<CardTrack>(live ? cardTrack(live) : SAMPLE);
	// The preview shows the card while playing; what pause does is told by its own option.
	const paused = false;
	const position = $derived(live ? player.elapsed : 66);
	const duration = $derived(live ? player.length : 204);
	const view = $derived(cardView(track, card, paused));
	const isDefault = $derived(JSON.stringify(card) === JSON.stringify(cardDefaults));

	const buttons = $derived(buttonOptions.map((id) => ({ id, label: t(`discord.b.${id}` as Key) })));
</script>

{#snippet row(title: string, hint: string | null, control: Snippet)}
	<div class="flex min-h-14 items-center justify-between gap-4 px-4 py-3">
		<div class="min-w-0">
			<p class="text-[13.5px] font-semibold text-on-surface">{title}</p>
			{#if hint}<p class="mt-0.5 text-[12px] text-on-surface-variant">{hint}</p>{/if}
		</div>
		{@render control()}
	</div>
{/snippet}

{#snippet heading(label: string)}
	<h3 class="mt-5 mb-2 px-1 text-[10.5px] font-bold tracking-[0.08em] uppercase text-on-surface-variant">{label}</h3>
{/snippet}

{#snippet sw(on: boolean, label: string, key: keyof Card)}
	<Switch checked={on} {label} onchange={(v) => discord.setCard({ [key]: v })} />
{/snippet}

<Dialog open={ui.discordOpen} title={t('discord.title')} onclose={() => ui.closeSubDialog('discord')} wide>
	<div class="sticky top-0 z-10 -mx-6 mb-3 border-b border-outline-variant/45 bg-surface-container/96 px-6 pt-3 pb-4 backdrop-blur-xl">
		<div class="mb-2.5 flex items-center gap-2">
			<h3 class="text-[11px] font-bold tracking-[0.08em] uppercase text-on-surface-variant">{t('discord.preview')}</h3>
			<span class="inline-flex h-5 items-center gap-1.5 rounded-full bg-primary/14 px-2.5 text-[10.5px] font-semibold text-primary">
				<span class="size-1.5 rounded-full bg-primary"></span>
				{live ? t('discord.previewLive') : t('discord.previewSample')}
			</span>
			<span class="ml-auto">
				<Button variant="text" disabled={isDefault} onclick={() => discord.resetCard()}>
					{#snippet icon()}<RotateCcw size={15} />{/snippet}
					{t('discord.reset')}
				</Button>
			</span>
		</div>
		{#if !discord.enabled}
			<p class="rounded-[14px] border border-outline-variant/55 bg-surface-container-low px-4 py-3 text-[13px] text-on-surface-variant">{t('discord.previewDisabled')}</p>
		{:else if view}
			<DiscordCard {view} {track} {card} hue={live?.hue ?? 250} {position} {duration} />
		{:else}
			<p class="rounded-[14px] border border-outline-variant/55 bg-surface-container-low px-4 py-3 text-[13px] text-on-surface-variant">{t('discord.previewOff')}</p>
		{/if}
	</div>

	<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/85">
		{@render row(t('discord.hideDetails'), t('discord.hideDetailsHint'), hideSwitch)}
	</div>

	{#if !card.hideDetails}
		{@render heading(t('discord.sectionCard'))}
		<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/85 divide-y divide-outline-variant/45">
			{@render row(t('discord.cover'), t('discord.coverHint'), coverSwitch)}
			{#if card.cover}
				{@render row(t('discord.linkCover'), t('discord.linksHint'), linkCoverSwitch)}
			{/if}
			{@render row(t('discord.button1'), t('discord.buttonsHint'), button1Picker)}
			{@render row(t('discord.button2'), null, button2Picker)}
		</div>

		{@render heading(t('discord.sectionBehavior'))}
		<div class="overflow-hidden rounded-[18px] border border-outline-variant/60 bg-surface-container-low/85 divide-y divide-outline-variant/45">
			{@render row(t('discord.timer'), t('discord.timerHint'), timerSwitch)}
			{@render row(t('discord.showPaused'), t('discord.showPausedHint'), pausedSwitch)}
		</div>
	{/if}
</Dialog>

{#snippet hideSwitch()}{@render sw(card.hideDetails, t('discord.hideDetails'), 'hideDetails')}{/snippet}
{#snippet coverSwitch()}{@render sw(card.cover, t('discord.cover'), 'cover')}{/snippet}
{#snippet linkCoverSwitch()}{@render sw(card.linkCover, t('discord.linkCover'), 'linkCover')}{/snippet}
{#snippet timerSwitch()}{@render sw(card.timestamps, t('discord.timer'), 'timestamps')}{/snippet}
{#snippet pausedSwitch()}{@render sw(card.showPaused, t('discord.showPaused'), 'showPaused')}{/snippet}

{#snippet button1Picker()}
	<Select value={card.button1} options={buttons as { id: ButtonKind; label: string }[]} label={t('discord.button1')} onchange={(v) => discord.setCard({ button1: v })} />
{/snippet}
{#snippet button2Picker()}
	<Select value={card.button2} options={buttons as { id: ButtonKind; label: string }[]} label={t('discord.button2')} onchange={(v) => discord.setCard({ button2: v })} />
{/snippet}
