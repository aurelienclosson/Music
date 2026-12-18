<!--
  Desktop Mode Focus Cinéma overlay (Penpot 09_focus_cinema).
  Minimalist centered artwork, title, PixelWave scrubber, audio output selector, transport, and
  bottom 3-tab frosted pill (Paroles · Focus · File d'attente).
-->
<script lang="ts">
	import { ChevronDown, Heart, ListMusic, MicVocal, Pause, Play } from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import PixelWaveProgress from '#lib/components/mobile/ui/PixelWaveProgress.svelte';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { playlistMenu } from '#lib/shared/menus.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		cur,
		curCover,
		liked,
		curInPlaylist,
		waiting,
		playingOnParts,
		ontriggerlike,
		onselectdesktoptab
	}: {
		cur: Track;
		curCover: string | undefined;
		liked: boolean;
		curInPlaylist: boolean;
		waiting: boolean;
		playingOnParts: string[];
		ontriggerlike: () => void;
		onselectdesktoptab: (v: 'next' | 'lyrics') => void;
	} = $props();
</script>

<!-- Desktop Mode Focus Cinéma (Penpot 09_focus_cinema) -->
<div
	data-desktop-focus-cinema
	data-tauri-drag-region
	class="relative z-10 flex h-full w-full flex-col justify-between overflow-hidden px-8 pt-5 pb-7 select-none"
>
	<header data-tauri-drag-region class="grid grid-cols-[1fr_auto_1fr] items-center gap-4 pr-32">
		<div class="flex items-center">
			<button
				data-desktop-player-close
				type="button"
				aria-label={t('player.hidePlayer')}
				title={t('player.hidePlayer')}
				onclick={() => {
					ui.toggleFocusMode();
					ui.expanded = false;
				}}
				class="grid size-9 place-items-center rounded-full border border-outline-variant/55 bg-surface-container-low/75 text-on-surface-variant backdrop-blur-xl transition-colors hover:bg-surface-container-high hover:text-on-surface cursor-pointer"
			>
				<ChevronDown size={20} />
			</button>
		</div>

		<div class="inline-flex h-8 items-center gap-2 rounded-full border border-primary/30 bg-primary/14 px-3.5 text-[12px] font-semibold text-primary backdrop-blur-xl">
			<span class="size-1.5 rounded-full bg-primary animate-pulse"></span>
			<span>{t('desktop.focus.activeBadge')}</span>
		</div>

		<div class="flex items-center justify-end">
			<button
				type="button"
				onclick={() => ui.toggleFocusMode()}
				class="inline-flex h-8 items-center justify-center rounded-full border border-outline-variant/65 bg-surface-container-low/80 px-3.5 text-[12px] font-semibold text-on-surface backdrop-blur-xl transition-colors hover:bg-surface-container-high cursor-pointer"
			>
				{t('desktop.focus.exit')}
			</button>
		</div>
	</header>

	<div class="mx-auto flex w-full max-w-[540px] flex-col items-center justify-center gap-5 text-center">
		<Cover
			hue={cur.hue}
			src={curCover}
			px={640}
			class="aspect-square w-[min(320px,36vh)] rounded-[22px] shadow-2xl ring-1 ring-on-surface/12"
		/>

		<div class="w-full min-w-0">
			<h2 class="truncate text-[26px] leading-tight font-extrabold tracking-[-0.03em] text-on-surface">{cur.title}</h2>
			<p class="mt-1 truncate text-[15px] font-medium text-on-surface-variant">
				<ArtistLinks track={cur} onnavigate={() => { ui.toggleFocusMode(); ui.expanded = false; }} />
			</p>
		</div>

		<div class="w-full max-w-[500px]">
			<PixelWaveProgress
				variant="scrubber"
				showTimes
				label={t('player.position')}
				value={player.elapsed}
				max={player.length}
				playing={player.playing}
				onchange={(v) => player.seek(v)}
			/>
		</div>

		<button
			type="button"
			onclick={() => {
				ui.desktopTimerOpen = false;
				ui.desktopDevicesOpen = !ui.desktopDevicesOpen;
			}}
			class="inline-flex h-7 items-center justify-center gap-1.5 rounded-full px-3 text-[12px] text-on-surface-variant transition-colors hover:bg-on-surface/8 hover:text-on-surface cursor-pointer"
		>
			<PhosphorIcon name={connect.activeOutputIcon} size={14} class="shrink-0 text-primary" />
			<span class="truncate">
				<span>{playingOnParts[0]}</span><span class={['font-semibold', connect.isRemoteMode ? 'text-primary' : 'text-on-surface']}>{connect.activeOutputLabel}</span>{#if playingOnParts[1]}<span>{playingOnParts[1]}</span>{/if}
			</span>
		</button>

		<div class="flex items-center justify-center gap-5">
			<button
				type="button"
				onclick={ontriggerlike}
				aria-label={liked ? t('common.unlike') : t('common.like')}
				aria-pressed={liked}
				class={[
					'grid size-10 place-items-center rounded-full transition-colors cursor-pointer',
					liked ? 'text-primary hover:bg-primary/12' : 'text-on-surface-variant hover:bg-on-surface/8 hover:text-on-surface'
				]}
			>
				<Heart size={20} fill={liked ? 'currentColor' : 'none'} />
			</button>
			<button
				type="button"
				onclick={() => player.prev()}
				aria-label={t('player.prev')}
				class="grid size-11 place-items-center rounded-full text-on-surface transition-colors hover:bg-on-surface/8 active:scale-92 cursor-pointer"
			>
				<PhosphorIcon name="skip-back-fill" size={22} />
			</button>
			<button
				type="button"
				onclick={() => player.toggle()}
				aria-label={player.playing ? t('player.pause') : t('player.play')}
				aria-pressed={player.playing}
				aria-busy={waiting}
				class="grid size-14 place-items-center rounded-full bg-[var(--seaow-play-cta-bg)] text-[var(--seaow-play-cta-ink)] shadow-xl transition-transform duration-150 hover:scale-105 active:scale-95 cursor-pointer"
			>
				<span class={[waiting && 'animate-pulse']}>
					{#if player.playing}
						<Pause size={24} fill="currentColor" />
					{:else}
						<Play size={24} fill="currentColor" class="translate-x-[1px]" />
					{/if}
				</span>
			</button>
			<button
				type="button"
				onclick={() => player.next()}
				aria-label={t('player.next')}
				class="grid size-11 place-items-center rounded-full text-on-surface transition-colors hover:bg-on-surface/8 active:scale-92 cursor-pointer"
			>
				<PhosphorIcon name="skip-forward-fill" size={22} />
			</button>
			<button
				type="button"
				onclick={(e) => menu.openFrom(playlistMenu(cur), e.currentTarget)}
				aria-label={t('menu.addToPlaylist')}
				aria-pressed={curInPlaylist}
				class="grid size-10 place-items-center rounded-full text-on-surface-variant transition-colors hover:bg-on-surface/8 hover:text-on-surface cursor-pointer"
			>
				<MobileStatusIcon kind={curInPlaylist ? 'playlist-done' : 'list-plus'} size={20} />
			</button>
		</div>
	</div>

	<!-- Bottom 3-tab frosted pill (Paroles · Focus · File d'attente) -->
	<div class="flex justify-center">
		<div class="grid h-12 w-full max-w-[360px] grid-cols-3 items-center rounded-full border border-outline-variant/65 bg-surface-container-low/85 p-1 shadow-lg backdrop-blur-2xl">
			<button
				type="button"
				onclick={() => {
					ui.toggleFocusMode();
					onselectdesktoptab('lyrics');
				}}
				class="inline-flex h-full items-center justify-center gap-1.5 rounded-full px-3 text-[12.5px] font-medium text-on-surface-variant transition-colors hover:text-on-surface cursor-pointer"
			>
				<MicVocal size={15} />
				<span class="truncate">{t('player.lyrics')}</span>
			</button>
			<button
				type="button"
				onclick={() => ui.toggleFocusMode()}
				aria-pressed={true}
				class="inline-flex h-full items-center justify-center gap-1.5 rounded-full bg-surface-container-highest px-3 text-[12.5px] font-bold text-primary shadow-xs cursor-pointer"
			>
				<PhosphorIcon name="crosshair-fill" size={15} />
				<span class="truncate">{t('mobile.focus')}</span>
			</button>
			<button
				type="button"
				onclick={() => {
					ui.toggleFocusMode();
					onselectdesktoptab('next');
				}}
				class="inline-flex h-full items-center justify-center gap-1.5 rounded-full px-3 text-[12.5px] font-medium text-on-surface-variant transition-colors hover:text-on-surface cursor-pointer"
			>
				<ListMusic size={15} />
				<span class="truncate">{t('mobile.queueTab')}</span>
			</button>
		</div>
	</div>
</div>
