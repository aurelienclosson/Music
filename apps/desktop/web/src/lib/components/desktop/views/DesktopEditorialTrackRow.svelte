<!--
  Desktop v3 borderless editorial track row for Home ("En rotation") and Explore ("Tendances").
  Enforces Nocturne & Daylight crimson active tint, inline green download-done badge before artist,
  and the uniform [ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ] action cluster.
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import { Ellipsis, Heart, Pause, Play } from '#lib/icons/index.ts';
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

	let {
		track,
		rank = undefined,
		coverSize = 48,
		onplay
	}: {
		track: Track;
		rank?: number;
		coverSize?: 44 | 48;
		onplay: () => void;
	} = $props();

	const current = $derived(player.current?.id === track.id);
	const liked = $derived(ui.isLiked(track.id));
	const inPlaylist = $derived(isTrackInAnyPlaylist(track.id));
	const download = $derived(offline.trackDownloadState(track.id));
	const downloaded = $derived(download.state === 'downloaded');
	const downloading = $derived(download.state === 'queued' || download.state === 'downloading');
	const downloadLabel = $derived(
		downloaded
			? t('offline.downloaded')
			: download.state === 'queued'
				? t('offline.queued')
				: t('offline.trackProgress', { percent: Math.round(download.percent) })
	);

	let hoverTimer: ReturnType<typeof setTimeout> | undefined;
	function warmUp() {
		clearTimeout(hoverTimer);
		hoverTimer = setTimeout(() => player.prefetch([track]), 140);
	}
	onDestroy(() => clearTimeout(hoverTimer));

	function handleDblClick(e: MouseEvent) {
		const target = e.target as HTMLElement | null;
		if (target?.closest('button, a, input, [role="button"]')) return;
		onplay();
	}
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	role="row"
	tabindex="-1"
	onpointerenter={warmUp}
	onpointerleave={() => clearTimeout(hoverTimer)}
	ondblclick={handleDblClick}
	oncontextmenu={(e) => menu.openAt(trackMenu(track), e)}
	class={[
		'group flex items-center gap-3.5 rounded-[14px] px-3 transition-colors duration-150',
		coverSize === 44 ? 'h-[60px]' : 'h-[64px]',
		current
			? 'bg-[#784922]/[0.10] dark:bg-[#F2B880]/[0.14]'
			: 'hover:bg-on-surface/[0.04]'
	]}
>
	{#if rank !== undefined}
		<span
			class={[
				'w-5 shrink-0 text-center text-[13.5px] font-bold tabular-nums',
				current ? 'text-primary' : 'text-on-surface-variant'
			]}
		>
			{rank}
		</span>
	{/if}

	<button
		type="button"
		onclick={() => (current ? player.toggle() : onplay())}
		aria-label={current && player.playing
			? t('common.pauseTitle', { title: track.title })
			: t('common.playTitle', { title: track.title })}
		class={[
			'relative shrink-0 overflow-hidden rounded-[10px] ring-1 ring-on-surface/[0.08] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-primary',
			coverSize === 44 ? 'size-11' : 'size-12'
		]}
	>
		<Cover
			hue={track.hue}
			src={offline.getTrack(track.id)?.cover ?? track.cover}
			px={56}
			class="size-full rounded-[10px]"
		/>
		<span
			class={[
				'absolute inset-0 grid place-items-center bg-black/48 text-white transition-opacity duration-150',
				current ? 'opacity-100' : 'opacity-0 group-hover:opacity-100 group-focus-within:opacity-100'
			]}
		>
			{#if current && player.playing}
				<span class="group-hover:hidden"><Equalizer /></span>
				<span class="hidden group-hover:block"><Pause size={18} fill="currentColor" /></span>
			{:else}
				<Play size={18} fill="currentColor" class="translate-x-[1px]" />
			{/if}
		</span>
	</button>

	<div class="min-w-0 flex-1">
		<p
			class={[
				'flex items-center gap-1.5 truncate text-[14px] leading-snug font-bold tracking-[-0.01em]',
				current ? 'text-primary' : 'text-on-surface'
			]}
		>
			<span class="truncate" title={track.title}>{track.title}</span>
			{#if track.explicit}
				<span
					class="grid size-4 shrink-0 place-items-center rounded-xs bg-on-surface-variant/18 text-[9.5px] font-bold text-on-surface-variant"
					title={t('common.explicit')}
				>
					E
				</span>
			{/if}
		</p>
		<div class="mt-0.5 flex min-w-0 items-center gap-1.5">
			{#if downloaded || downloading}
				<span
					class={[
						'inline-flex shrink-0 items-center',
						download.state === 'queued' ? 'text-on-surface-variant' : 'text-success'
					]}
					role={download.state === 'downloading' ? 'progressbar' : 'img'}
					aria-label={downloadLabel}
					aria-valuemin={download.state === 'downloading' ? 0 : undefined}
					aria-valuemax={download.state === 'downloading' ? 100 : undefined}
					aria-valuenow={download.state === 'downloading' ? download.percent : undefined}
					title={downloadLabel}
				>
					{#if downloaded}
						<MobileStatusIcon kind="download-done" size={14} />
					{:else}
						<ProgressRing size={14} percent={download.percent} queued={download.state === 'queued'} />
					{/if}
				</span>
			{/if}
			<ArtistLinks {track} class="block truncate text-[12.5px] font-medium text-on-surface-variant" />
		</div>
	</div>

	<div class="flex shrink-0 items-center gap-0.5">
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
			<Ellipsis size={16} class="rotate-90" />
		</button>
	</div>
</div>
