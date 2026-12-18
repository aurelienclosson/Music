<script lang="ts">
	import {
		ChevronUp,
		FastForward,
		Heart,
		MicVocal,
		MonitorPlay,
		Pause,
		PictureInPicture2,
		Play,
		Repeat,
		Repeat1,
		Rewind,
		Shuffle,
		Volume1,
		Volume2,
		VolumeX
	} from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import IconButton from '#lib/components/shared/ui/IconButton.svelte';
	import PlayerProgress from '#lib/components/shared/player/PlayerProgress.svelte';
	import QueueDropdown from './QueueDropdown.svelte';
	import Slider from '#lib/components/shared/ui/Slider.svelte';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { playlistMenu, trackMenu } from '#lib/shared/menus.ts';
	import { toggleMini } from '#lib/desktop/mini.ts';
	import { isTrackInAnyPlaylist } from '#lib/shared/picker.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inMini, inTauri } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const cur = $derived(player.current);
	const liked = $derived(cur ? ui.isLiked(cur.id) : false);
	const inPlaylist = $derived(cur ? isTrackInAnyPlaylist(cur.id) : false);
	const waiting = $derived(player.loading || player.buffering);
	const vol = $derived(player.muted ? 0 : player.volume);
	const shuffleLabel = $derived(
		player.shuffleMode === 'smart' ? t('mobile.smartShuffle') : t('player.shuffle')
	);

	function toggleDevicesPopover() {
		ui.desktopTimerOpen = false;
		ui.desktopDevicesOpen = !ui.desktopDevicesOpen;
	}

	const side =
		'player-skip state grid size-9 shrink-0 place-items-center rounded-full text-on-surface transition-transform duration-150 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.06] active:scale-[0.92] disabled:pointer-events-none disabled:opacity-35 cursor-pointer';
</script>

<!-- Desktop Floating PixelWave Player Bar (validated Penpot N01/D01) -->
<footer
	data-desktop-playerbar
	class="@container/player seaow-desktop-flex relative z-50 min-w-0 shrink-0 flex-col gap-1.5 px-4 pt-2 pb-2.5"
	aria-label={t('player.label')}
>
	<div class="pointer-events-none absolute inset-0 -z-10 rounded-[20px] border border-outline-variant/75 bg-surface-container/94 backdrop-blur-2xl [box-shadow:var(--seaow-shadow-floating),var(--seaow-glass-inset)]"></div>

	<!-- Top full-width live PixelWave scrubber -->
	<PlayerProgress />

	<div class="player-layout grid min-w-0 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-3">
		<!-- Left: Artwork + Title/Artist + Heart + Playlist status -->
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			class="player-track flex min-w-0 items-center gap-3"
			oncontextmenu={(e) => {
				if (cur) menu.openAt(trackMenu(cur), e);
			}}
		>
			{#if cur}
				<button
					type="button"
					onclick={() => ui.setExpanded(!ui.expanded)}
					aria-label={ui.expanded ? t('player.hidePlayer') : t('player.showPlayer')}
					title={ui.expanded ? t('player.hidePlayer') : t('player.showPlayer')}
					aria-expanded={ui.expanded}
					aria-controls="expanded-player"
					class="group relative shrink-0 rounded-[10px] transition-transform duration-150 ease-out motion-reduce:transition-none hover:scale-[1.04] active:scale-[0.95] cursor-pointer"
				>
					<Cover hue={cur.hue} src={cur.cover} px={56} class="size-11 rounded-[10px] ring-1 ring-on-surface/10" />
					<span class={['absolute inset-0 grid place-items-center rounded-[10px] bg-scrim/55 text-white transition-opacity duration-150 motion-reduce:transition-none group-hover:opacity-100 group-focus-visible:opacity-100', ui.expanded ? 'opacity-100' : 'opacity-0']}>
						<ChevronUp size={18} class={['transition-transform duration-150 ease-out motion-reduce:transition-none', ui.expanded && 'rotate-180']} />
					</span>
				</button>
				<div class="min-w-0 max-w-[230px]">
					<p class="truncate text-[13.5px] font-semibold leading-snug text-on-surface" title={cur.title}>{cur.title}</p>
					{#if waiting}
						<p role="status" class="flex min-w-0 items-center gap-1.5 text-[12px] text-on-surface-variant">
							<span aria-hidden="true" class="size-2.5 shrink-0 animate-spin rounded-full border border-current border-r-transparent"></span>
							<span class="truncate">{player.loading ? t('player.loading') : t('player.buffering')}</span>
						</p>
					{:else}
						<ArtistLinks track={cur} class="block truncate text-[12px] text-on-surface-variant" />
					{/if}
				</div>
				<div class="flex shrink-0 items-center gap-0.5 pl-1">
					<button
						type="button"
						aria-label={liked ? t('common.unlike') : t('common.like')}
						title={liked ? t('common.unlike') : t('common.like')}
						aria-pressed={liked}
						onclick={() => ui.toggleLike(cur)}
						class={['state grid size-8 shrink-0 place-items-center rounded-full transition-colors cursor-pointer', liked ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface']}
					>
						<Heart size={17} fill={liked ? 'currentColor' : 'none'} />
					</button>
					<button
						type="button"
						aria-label={t('menu.addToPlaylist')}
						title={t('menu.addToPlaylist')}
						aria-haspopup="menu"
						onclick={(e) => menu.openFrom(playlistMenu(cur), e.currentTarget as HTMLElement)}
						class="state grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant transition-colors hover:text-on-surface cursor-pointer"
					>
						<MobileStatusIcon kind={inPlaylist ? 'playlist-done' : 'list-plus'} size={17} />
					</button>
				</div>
			{:else}
				<p class="truncate text-[13px] font-medium text-on-surface-variant select-none">{t('player.nothing')}</p>
			{/if}
		</div>

		<!-- Center: Transport Controls with 42px Solid High-Contrast Play/Pause CTA -->
		<div class="player-transport flex shrink-0 items-center justify-center gap-2">
			<button
				type="button"
				onclick={() => player.cycleShuffle()}
				aria-label={shuffleLabel}
				title={shuffleLabel}
				aria-pressed={player.shuffle}
				disabled={player.queue.length < 2}
				class={[
					'player-mode state relative grid size-8.5 shrink-0 place-items-center rounded-full transition-colors disabled:pointer-events-none disabled:opacity-35 cursor-pointer',
					player.shuffle ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
				]}
			>
				<Shuffle size={17} />
				{#if player.shuffle}
					<span aria-hidden="true" class="absolute bottom-0.5 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
				{/if}
			</button>

			<button type="button" onclick={() => player.prev()} aria-label={t('player.prev')} title={t('player.prev')} disabled={!cur} class={side}>
				<Rewind size={20} fill="currentColor" />
			</button>

			<button
				type="button"
				onclick={() => player.toggle()}
				aria-label={player.playing ? t('player.pause') : t('player.play')}
				title={player.playing ? t('player.pause') : t('player.play')}
				aria-pressed={player.playing}
				aria-busy={waiting}
				disabled={!cur}
				class="player-toggle grid size-[42px] shrink-0 place-items-center rounded-full bg-[var(--seaow-play-cta-bg)] text-[var(--seaow-play-cta-ink)] shadow-md transition-transform duration-150 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.06] active:scale-[0.93] disabled:pointer-events-none disabled:opacity-35 cursor-pointer"
			>
				{#if player.playing}
					<Pause size={20} fill="currentColor" />
				{:else}
					<Play size={20} fill="currentColor" class="translate-x-[1px]" />
				{/if}
			</button>

			<button type="button" onclick={() => player.next()} aria-label={t('player.next')} title={t('player.next')} disabled={!cur} class={side}>
				<FastForward size={20} fill="currentColor" />
			</button>

			<button
				type="button"
				onclick={() => player.cycleRepeat()}
				aria-label={player.repeat === 'one' ? t('player.repeatOne') : player.repeat === 'all' ? t('player.repeatAll') : t('player.repeatOff')}
				title={player.repeat === 'one' ? t('player.repeatOne') : player.repeat === 'all' ? t('player.repeatAll') : t('player.repeatOff')}
				aria-pressed={player.repeat !== 'off'}
				disabled={!cur}
				class={[
					'player-mode state relative grid size-8.5 shrink-0 place-items-center rounded-full transition-colors disabled:pointer-events-none disabled:opacity-35 cursor-pointer',
					player.repeat !== 'off' ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
				]}
			>
				{#if player.repeat === 'one'}<Repeat1 size={17} />{:else}<Repeat size={17} />{/if}
				{#if player.repeat !== 'off'}
					<span aria-hidden="true" class="absolute bottom-0.5 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
				{/if}
			</button>
		</div>

		<!-- Right: Audio Output Pill · Volume · Clip · Mini-player · Expand -->
		<div class="player-extras flex min-w-0 items-center justify-end gap-1.5">
			{#if player.hasClip}
				<button
					type="button"
					aria-label={t('player.video')}
					title={t('player.video')}
					aria-pressed={player.video}
					onclick={() => {
						if (player.video && ui.expanded) player.setVideo(false);
						else {
							player.setVideo(true);
							ui.setExpanded(true);
						}
					}}
					class={[
						'player-extra state hidden @[860px]/player:inline-flex h-7.5 shrink-0 items-center gap-1.5 rounded-full border px-2.5 text-[11.5px] font-semibold transition-colors cursor-pointer',
						player.video
							? 'border-primary/40 bg-primary/14 text-primary'
							: 'border-outline-variant/70 bg-surface-container-high/85 text-on-surface-variant hover:text-on-surface'
					]}
				>
					<MonitorPlay size={14} />
					<span>{t('video.clip')}</span>
				</button>
			{/if}

			<!-- Clickable Audio Output / Devices Pill (Penpot N01/D01) -->
			<button
				type="button"
				data-desktop-output-pill
				data-desktop-devices-trigger
				onclick={toggleDevicesPopover}
				aria-label={t('desktop.rail.devices')}
				title={t('desktop.rail.devices')}
				aria-expanded={ui.desktopDevicesOpen}
				class={[
					'state hidden @[760px]/player:inline-flex h-7.5 max-w-[168px] shrink-0 items-center gap-1.5 rounded-full border px-2.5 text-[11.5px] font-semibold transition-colors cursor-pointer',
					ui.desktopDevicesOpen || connect.isRemoteMode
						? 'border-primary/45 bg-primary/14 text-primary'
						: 'border-outline-variant/70 bg-surface-container-high/85 text-on-surface hover:border-on-surface/20'
				]}
			>
				<PhosphorIcon name={connect.activeOutputIcon} size={14} class="shrink-0 text-primary" />
				<span class="truncate">{connect.activeOutputLabel}</span>
			</button>

			<!-- Volume control -->
			<div class="player-volume group/volume relative flex items-center">
				<IconButton
					label={player.muted ? t('player.unmute') : t('player.mute')}
					pressed={player.muted}
					class="player-extra size-8"
					onclick={() => {
						if (player.muted && player.volume === 0) player.volume = 50;
						player.muted = !player.muted;
					}}
				>
					{#if vol === 0}<VolumeX size={17} />{:else if vol < 50}<Volume1 size={17} />{:else}<Volume2 size={17} />{/if}
				</IconButton>
				<div class="player-volume-panel invisible pointer-events-none absolute bottom-[calc(100%+12px)] left-1/2 z-50 w-40 rounded-2xl border border-outline-variant/75 bg-surface-container-high p-3 opacity-0 shadow-elevation-3 transition-opacity group-hover/volume:visible group-hover/volume:pointer-events-auto group-hover/volume:opacity-100 group-focus-within/volume:visible group-focus-within/volume:pointer-events-auto group-focus-within/volume:opacity-100 before:absolute before:inset-x-0 before:top-full before:h-4">
					<p class="player-volume-caption mb-2 flex justify-between text-label-md text-on-surface-variant"><span>{t('player.volume')}</span><span class="tabular-nums">{vol}%</span></p>
					<Slider
						class="w-full"
						label={t('player.volume')}
						value={vol}
						max={100}
						oninput={(v) => {
							player.volume = v;
							player.muted = v === 0;
						}}
						onchange={(v) => {
							player.volume = v;
							player.muted = v === 0;
						}}
					/>
				</div>
			</div>

			<!-- Compact-window fallback triggers when the 1024px+ right Action Rail is hidden -->
			<div class="flex items-center gap-0.5 min-[1024px]:hidden">
				<QueueDropdown />
				<IconButton
					label={t('player.lyrics')}
					active={ui.panel === 'lyrics'}
					pressed={ui.panel === 'lyrics'}
					expanded={ui.panel === 'lyrics'}
					disabled={!cur && ui.panel !== 'lyrics'}
					class="player-extra size-8"
					onclick={() => ui.togglePanel('lyrics')}
				>
					<MicVocal size={16} />
				</IconButton>
			</div>

			{#if inTauri && !inMini}
				<IconButton label={t('player.mini')} class="player-extra size-8" onclick={() => void toggleMini()}>
					<PictureInPicture2 size={16} />
				</IconButton>
			{/if}

			<IconButton
				label={ui.expanded ? t('player.hidePlayer') : t('player.showPlayer')}
				active={ui.expanded}
				pressed={ui.expanded}
				disabled={!cur}
				class="player-extra size-8"
				onclick={() => ui.setExpanded(!ui.expanded)}
			>
				<ChevronUp size={17} class={['transition-transform duration-150', ui.expanded && 'rotate-180']} />
			</IconButton>
		</div>
	</div>
</footer>

<style>
	.player-volume-panel { transform: translateX(-50%); }

	@container player (max-width: 720px) {
		.player-layout {
			grid-template-columns: minmax(0, 1fr) auto;
			column-gap: 8px;
			row-gap: 6px;
		}
		.player-track { grid-column: 1 / -1; grid-row: 1; }
		.player-transport { grid-column: 1; grid-row: 2; justify-content: flex-start; }
		.player-extras { grid-column: 2; grid-row: 2; }
	}

	@container player (min-width: 900px) {
		.player-volume-panel {
			position: static;
			visibility: visible;
			pointer-events: auto;
			width: 82px;
			margin-right: 4px;
			padding: 0;
			border: 0;
			border-radius: 0;
			background: transparent;
			box-shadow: none;
			opacity: 1;
			transform: none;
		}
		.player-volume-caption { display: none; }
	}
</style>
