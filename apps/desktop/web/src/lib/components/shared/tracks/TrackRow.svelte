<script lang="ts">
	import { onDestroy } from 'svelte';
	import { ArrowDown, CircleCheck, Ellipsis, Heart, Pause, Play } from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import Equalizer from '#lib/components/shared/player/Equalizer.svelte';
	import ProgressRing from '#lib/components/shared/ui/ProgressRing.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { playlistMenu, trackMenu } from '#lib/shared/menus.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { isTrackInAnyPlaylist } from '#lib/shared/picker.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	// Seaow Desktop unified track row (Penpot N01/D01):
	// Clean surface, soft crimson active tint, green download-done, unified [ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ] actions.
	let { track, rank, onplay }: { track: Track; rank?: number; onplay: () => void } = $props();

	const current = $derived(player.current?.id === track.id);
	const liked = $derived(ui.isLiked(track.id));
	const inPlaylist = $derived(isTrackInAnyPlaylist(track.id));
	const download = $derived(offline.trackDownloadState(track.id));
	const downloaded = $derived(download.state === 'downloaded');
	const downloading = $derived(download.state === 'queued' || download.state === 'downloading');
	const downloadLabel = $derived(downloaded ? t('offline.downloaded') : download.state === 'queued' ? t('offline.queued') : downloading ? t('offline.trackProgress', { percent: Math.round(download.percent) }) : t('offline.download'));

	// Hovering a row for a moment looks its stream address up, so that playing it is almost instant.
	let hover: ReturnType<typeof setTimeout> | undefined;
	const warmUp = () => {
		clearTimeout(hover);
		hover = setTimeout(() => player.prefetch([track]), 150);
	};
	onDestroy(() => clearTimeout(hover));

	function handleRowClick(e: MouseEvent) {
		const target = e.target as HTMLElement | null;
		if (target?.closest('button, a, input, [role="button"]')) return;
		if (typeof window !== 'undefined' && window.matchMedia('(max-width: 767px)').matches) {
			if (current) player.toggle();
			else onplay();
		}
	}

	function handleRowDblClick(e: MouseEvent) {
		const target = e.target as HTMLElement | null;
		if (target?.closest('button, a, input, [role="button"]')) return;
		if (typeof window !== 'undefined' && window.matchMedia('(max-width: 767px)').matches) return;
		onplay();
	}
</script>

<div class="track-row-frame min-w-0">
<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
	class={[
		'track-row state group flex h-[62px] md:h-[64px] items-center gap-3 rounded-xl px-2.5 transition-[background-color,border-color] cursor-pointer md:cursor-default',
		current
			? 'bg-primary/12 border border-primary/25'
			: 'border border-transparent hover:bg-on-surface/[0.04]'
	]}
	role="row"
	tabindex="-1"
	onpointerenter={warmUp}
	onpointerleave={() => clearTimeout(hover)}
	onclick={handleRowClick}
	ondblclick={handleRowDblClick}
	oncontextmenu={(e) => menu.openAt(trackMenu(track), e)}
>
	{#if rank !== undefined}
		<span class={['w-5 shrink-0 text-center text-[12.5px] font-semibold tabular-nums', current ? 'text-primary' : 'text-on-surface-variant']}>{rank}</span>
	{/if}

	<button
		type="button"
		onclick={() => (current ? player.toggle() : onplay())}
		aria-label={current && player.playing ? t('common.pauseTitle', { title: track.title }) : t('common.playTitle', { title: track.title })}
		class="track-play relative size-11 shrink-0 overflow-hidden rounded-[9px] ring-1 ring-on-surface/10 cursor-pointer"
	>
		<Cover hue={track.hue} src={offline.getTrack(track.id)?.cover ?? track.cover} px={48} class="size-full" />
		<span
			class={[
				'track-play-overlay absolute inset-0 grid place-items-center bg-scrim/55 text-white transition-opacity',
				current ? 'opacity-100' : 'opacity-0 group-hover:opacity-100'
			]}
		>
			{#if current && player.playing}
				<span class="group-hover:hidden"><Equalizer /></span>
				<span class="hidden group-hover:block"><Pause size={20} fill="currentColor" /></span>
			{:else}
				<Play size={20} fill="currentColor" />
			{/if}
		</span>
	</button>

	<div class="min-w-0 flex-1">
		<p class={['flex items-center gap-1.5 truncate text-[13.5px] font-semibold leading-snug', current ? 'text-primary' : 'text-on-surface']}>
			<span class="truncate" title={track.title}>{track.title}</span>
			{#if track.explicit}
				<span class="grid size-4 shrink-0 place-items-center rounded-xs bg-on-surface-variant/20 text-[10px] font-bold text-on-surface-variant" title={t('common.explicit')}>E</span>
			{/if}
		</p>
		<div class="mt-0.5 flex items-center gap-1.5 min-w-0">
			{#if download.state !== 'none'}
				<span
					class={['inline-flex shrink-0 items-center', download.state === 'queued' ? 'text-on-surface-variant' : 'text-success']}
					role={download.state === 'downloading' ? 'progressbar' : 'img'}
					aria-label={downloadLabel}
					aria-valuemin={download.state === 'downloading' ? 0 : undefined}
					aria-valuemax={download.state === 'downloading' ? 100 : undefined}
					aria-valuenow={download.state === 'downloading' ? download.percent : undefined}
					title={downloadLabel}
				>
					{#if downloaded}<MobileStatusIcon kind="download-done" size={14} />{:else}<ProgressRing size={14} percent={download.percent} queued={download.state === 'queued'} />{/if}
				</span>
			{/if}
			<ArtistLinks {track} class="block truncate text-[12px] text-on-surface-variant" />
		</div>
	</div>

	<div class="flex shrink-0 items-center gap-0.5">
		{#if downloading || downloaded}
			<button
				type="button"
				onclick={() => void offline.toggleTrack(track)}
				aria-label={`${t('offline.remove')}, ${downloadLabel}`}
				title={downloadLabel}
				aria-pressed={true}
				class={[
					'track-secondary state grid size-8 shrink-0 place-items-center rounded-full transition-colors cursor-pointer',
					download.state === 'queued' ? 'text-on-surface-variant' : 'text-success'
				]}
			>
				{#if downloading}
					<ProgressRing size={18} percent={download.percent} queued={download.state === 'queued'} />
				{:else}
					<span class="sr-only"><CircleCheck size={1} /></span>
					<MobileStatusIcon kind="download-done" size={16} />
				{/if}
			</button>
		{:else}
			<button
				type="button"
				onclick={() => void offline.toggleTrack(track)}
				aria-label={t('offline.download')}
				title={downloadLabel}
				aria-pressed={false}
				class="track-secondary state hidden md:grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant opacity-0 transition-[color,opacity] duration-150 hover:text-on-surface group-hover:opacity-100 focus-visible:opacity-100 cursor-pointer"
			>
				<ArrowDown size={16} />
			</button>
		{/if}
		<button
			type="button"
			onclick={() => ui.toggleLike(track)}
			aria-label={liked ? t('common.unlike') : t('common.like')}
			aria-pressed={liked}
			class={[
				'state grid size-8 shrink-0 place-items-center rounded-full transition-colors duration-150 cursor-pointer',
				liked ? 'text-primary' : 'text-on-surface-variant/75 hover:text-on-surface'
			]}
		>
			<Heart size={16} fill={liked ? 'currentColor' : 'none'} />
		</button>
		<button
			type="button"
			aria-label={t('menu.addToPlaylist')}
			title={t('menu.addToPlaylist')}
			aria-haspopup="menu"
			onclick={(e) => menu.openFrom(playlistMenu(track), e.currentTarget)}
			class="state grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant/80 transition-colors duration-150 hover:text-on-surface cursor-pointer"
		>
			<MobileStatusIcon kind={inPlaylist ? 'playlist-done' : 'list-plus'} size={16} />
		</button>
		<button
			type="button"
			aria-label={t('common.moreOptions')}
			aria-haspopup="menu"
			onclick={(e) => menu.openFrom(trackMenu(track), e.currentTarget)}
			class="state grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant/80 transition-colors duration-150 hover:text-on-surface cursor-pointer"
		>
			<Ellipsis size={16} />
		</button>
	</div>
</div>
</div>

<style>
	.track-row-frame {
		container: track-row / inline-size;
	}

	.track-play:focus-visible .track-play-overlay {
		opacity: 1;
	}

	/* Shelf columns can stay narrow on a wide window. Adapt to the actual card width. */
	@media (min-width: 768px) {
		:global([data-density='compact']) .track-row {
			height: 56px;
		}

		:global([data-density='compact']) .track-play {
			width: 40px;
			height: 40px;
		}

		.track-row {
			gap: 10px;
		}

		.track-secondary {
			display: none;
		}

		@container track-row (min-width: 440px) {
			.track-row {
				gap: 12px;
				padding-inline: 14px;
			}

			.track-secondary {
				display: grid;
			}
		}
	}
</style>
