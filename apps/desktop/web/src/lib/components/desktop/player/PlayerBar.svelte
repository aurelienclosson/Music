<!--
  Desktop Floating Levitating Dock Player.
  Centered capsule dock (`max-width: 1320px`, `border-radius: 22px`):
  - Left: 46px rounded cover, bold track title, inline green `download-done` badge + artist, `[ ♥ ] [ ≣✓ / ≣+ ]`
  - Center: mathematically centered transport row (`🔀 ⏮ ▶/⏸ ⏭ 🔁`) stacked above the 120 Hz PixelWave scrubber
  - Right: collision-proof cluster (`Paroles`, `File d'attente`, `• <Hostname>`, separated speaker + inline `84px` volume slider, `⤢`)
-->
<script lang="ts">
	import {
		Heart,
		ListMusic,
		MicVocal,
		Pause,
		Play,
		Repeat,
		Repeat1,
		Shuffle,
		Volume1,
		Volume2,
		VolumeX
	} from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import PlayerProgress from '#lib/components/shared/player/PlayerProgress.svelte';
	import Slider from '#lib/components/shared/ui/Slider.svelte';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { playlistMenu, trackMenu } from '#lib/shared/menus.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { isTrackInAnyPlaylist } from '#lib/shared/picker.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const cur = $derived(player.current);
	const curCover = $derived(cur ? (offline.getTrack(cur.id)?.cover ?? cur.cover) : undefined);
	const curDownloaded = $derived(cur ? offline.isTrackDownloaded(cur.id) : false);
	const liked = $derived(cur ? ui.isLiked(cur.id) : false);
	const inPlaylist = $derived(cur ? isTrackInAnyPlaylist(cur.id) : false);
	const waiting = $derived(player.loading || player.buffering);
	const vol = $derived(player.muted ? 0 : player.volume);
	const shuffleLabel = $derived(
		player.shuffleMode === 'smart' ? t('mobile.smartShuffle') : t('player.shuffle')
	);

	function toggleDevicesPopover() {
		ui.desktopDevicesOpen = !ui.desktopDevicesOpen;
	}

	const skipBtn =
		'state grid size-8 shrink-0 place-items-center rounded-full text-on-surface transition-transform duration-150 hover:scale-[1.08] active:scale-[0.92] disabled:pointer-events-none disabled:opacity-35 cursor-pointer';
	const utilBtn =
		'state relative grid size-8 shrink-0 place-items-center rounded-full transition-colors duration-150 disabled:pointer-events-none disabled:opacity-35 cursor-pointer';
</script>

<footer
	data-desktop-playerbar
	class="@container/player seaow-desktop-flex relative z-30 mx-auto w-full max-w-[1320px] min-w-0 shrink-0 items-center rounded-[22px] border border-[var(--seaow-v3-dock-border)] bg-[var(--seaow-v3-dock-bg)] px-5 py-2.5 backdrop-blur-2xl [box-shadow:var(--seaow-v3-dock-shadow),var(--seaow-glass-inset)]"
	aria-label={t('player.label')}
>
	<div class="dock-grid grid w-full min-w-0 grid-cols-[minmax(0,1fr)_minmax(240px,400px)_minmax(auto,1fr)] items-center gap-5">
		<!-- Left: 46px Cover + Track Title + inline ↓✓ Artist + [ ♥ ] [ ≣✓ / ≣+ ] -->
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			class="dock-track flex min-w-0 items-center gap-3"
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
					class="group relative shrink-0 rounded-[11px] transition-transform duration-150 ease-out hover:scale-[1.03] active:scale-[0.96] cursor-pointer"
				>
					<Cover
						hue={cur.hue}
						src={curCover}
						px={56}
						class="size-[46px] rounded-[11px] ring-1 ring-on-surface/10"
					/>
				</button>

				<div class="min-w-0 max-w-[216px] @[980px]/player:max-w-[256px]">
					<p class="truncate text-[13.5px] font-bold leading-snug tracking-[-0.01em] text-on-surface" title={cur.title}>
						{cur.title}
					</p>
					{#if waiting}
						<p role="status" class="mt-0.5 flex min-w-0 items-center gap-1.5 text-[11.5px] text-on-surface-variant">
							<span aria-hidden="true" class="size-2.5 shrink-0 animate-spin rounded-full border border-current border-r-transparent"></span>
							<span class="truncate">{player.loading ? t('player.loading') : t('player.buffering')}</span>
						</p>
					{:else}
						<div class="mt-0.5 flex min-w-0 items-center gap-1 text-[11.5px] text-on-surface-variant">
							{#if curDownloaded}
								<MobileStatusIcon kind="download-done" size={12} class="shrink-0" />
							{/if}
							<ArtistLinks track={cur} class="block min-w-0 truncate" />
						</div>
					{/if}
				</div>

				<div class="flex shrink-0 items-center gap-0.5 pl-0.5">
					<button
						type="button"
						aria-label={liked ? t('common.unlike') : t('common.like')}
						title={liked ? t('common.unlike') : t('common.like')}
						aria-pressed={liked}
						onclick={() => ui.toggleLike(cur)}
						class={[
							'state grid size-8 shrink-0 place-items-center rounded-full transition-colors cursor-pointer',
							liked ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
						]}
					>
						<Heart size={16} fill={liked ? 'currentColor' : 'none'} />
					</button>
					<button
						type="button"
						aria-label={t('menu.addToPlaylist')}
						title={t('menu.addToPlaylist')}
						aria-haspopup="menu"
						onclick={(e) => menu.openFrom(playlistMenu(cur), e.currentTarget as HTMLElement)}
						class="state grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant transition-colors hover:text-on-surface cursor-pointer"
					>
						<MobileStatusIcon kind={inPlaylist ? 'playlist-done' : 'list-plus'} size={16} />
					</button>
				</div>
			{:else}
				<div class="flex items-center gap-2.5 pl-1">
					<div class="size-[46px] shrink-0 rounded-[11px] border border-on-surface/[0.06] bg-surface-container-high/70"></div>
					<p class="truncate text-[12.5px] font-medium text-on-surface-variant select-none">
						{t('player.nothing')}
					</p>
				</div>
			{/if}
		</div>

		<!-- Center: Stacked Transport Row + Living PixelWave Scrubber -->
		<div class="dock-center flex min-w-0 flex-col items-center justify-center gap-0.5">
			<div class="flex items-center justify-center gap-3">
				<button
					type="button"
					onclick={() => player.cycleShuffle()}
					aria-label={shuffleLabel}
					title={shuffleLabel}
					aria-pressed={player.shuffle}
					disabled={player.queue.length < 2}
					class={[
						utilBtn,
						player.shuffle ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
					]}
				>
					<Shuffle size={15} />
					{#if player.shuffle}
						<span aria-hidden="true" class="absolute -bottom-0.5 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
					{/if}
				</button>

				<button
					type="button"
					onclick={() => player.prev()}
					aria-label={t('player.prev')}
					title={t('player.prev')}
					disabled={!cur}
					class={skipBtn}
				>
					<PhosphorIcon name="skip-back-fill" size={15} />
				</button>

				<button
					type="button"
					onclick={() => player.toggle()}
					aria-label={player.playing ? t('player.pause') : t('player.play')}
					title={player.playing ? t('player.pause') : t('player.play')}
					aria-pressed={player.playing}
					aria-busy={waiting}
					disabled={!cur}
					class="grid size-[36px] shrink-0 place-items-center rounded-full bg-[var(--seaow-play-cta-bg)] text-[var(--seaow-play-cta-ink)] shadow-sm transition-transform duration-150 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.06] active:scale-[0.93] disabled:pointer-events-none disabled:opacity-35 cursor-pointer"
				>
					{#if player.playing}
						<Pause size={16} fill="currentColor" />
					{:else}
						<Play size={16} fill="currentColor" class="translate-x-[1px]" />
					{/if}
				</button>

				<button
					type="button"
					onclick={() => player.next()}
					aria-label={t('player.next')}
					title={t('player.next')}
					disabled={!cur}
					class={skipBtn}
				>
					<PhosphorIcon name="skip-forward-fill" size={15} />
				</button>

				<button
					type="button"
					onclick={() => player.cycleRepeat()}
					aria-label={player.repeat === 'one' ? t('player.repeatOne') : player.repeat === 'all' ? t('player.repeatAll') : t('player.repeatOff')}
					title={player.repeat === 'one' ? t('player.repeatOne') : player.repeat === 'all' ? t('player.repeatAll') : t('player.repeatOff')}
					aria-pressed={player.repeat !== 'off'}
					disabled={!cur}
					class={[
						utilBtn,
						player.repeat !== 'off' ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
					]}
				>
					{#if player.repeat === 'one'}<Repeat1 size={15} />{:else}<Repeat size={15} />{/if}
					{#if player.repeat !== 'off'}
						<span aria-hidden="true" class="absolute -bottom-0.5 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
					{/if}
				</button>
			</div>

			<div class="w-full">
				<PlayerProgress />
			</div>
		</div>

		<!-- Right: Paroles · File d'attente · • <Hostname> · Speaker + Inline Volume · Expand (⤢) -->
		<div class="dock-extras flex shrink-0 items-center justify-end gap-2.5">
			<div class="flex shrink-0 items-center gap-1">
				<!-- Microphone (Paroles) -->
				<button
					type="button"
					onclick={() => ui.togglePanel('lyrics')}
					disabled={!cur && ui.panel !== 'lyrics'}
					aria-label={t('player.lyrics')}
					title={t('player.lyrics')}
					aria-pressed={ui.panel === 'lyrics'}
					class={[
						utilBtn,
						ui.panel === 'lyrics' ? 'bg-primary/14 text-primary' : 'text-on-surface-variant hover:text-on-surface'
					]}
				>
					<MicVocal size={15} />
				</button>

				<!-- Queue (File d'attente) -->
				<button
					type="button"
					onclick={() => ui.togglePanel('queue')}
					aria-label={t('player.queue')}
					title={t('player.queue')}
					aria-pressed={ui.panel === 'queue'}
					class={[
						utilBtn,
						ui.panel === 'queue' ? 'bg-primary/14 text-primary' : 'text-on-surface-variant hover:text-on-surface'
					]}
				>
					<ListMusic size={15} />
				</button>
			</div>

			<!-- Output Indicator (`• <Hostname>` pill above 800px; compact device icon below 800px) -->
			<button
				type="button"
				data-desktop-output-pill
				data-desktop-devices-trigger
				onclick={toggleDevicesPopover}
				aria-label={t('desktop.rail.devices')}
				title="{t('desktop.rail.devices')} · {connect.activeOutputLabel}"
				aria-expanded={ui.desktopDevicesOpen}
				class={[
					'state hidden @[800px]/player:inline-flex h-7.5 max-w-[136px] shrink-0 items-center gap-1.5 rounded-full px-2.5 text-[11.5px] leading-snug font-medium transition-colors cursor-pointer',
					ui.desktopDevicesOpen || connect.isRemoteMode
						? 'bg-primary/12 text-primary'
						: 'text-on-surface-variant hover:bg-on-surface/[0.06] hover:text-on-surface'
				]}
			>
				<span
					aria-hidden="true"
					class="size-[6px] shrink-0 rounded-full bg-[var(--seaow-color-success)]"
				></span>
				<span class="truncate">{connect.activeOutputLabel}</span>
			</button>

			<button
				type="button"
				data-desktop-devices-trigger
				onclick={toggleDevicesPopover}
				aria-label={t('desktop.rail.devices')}
				title="{t('desktop.rail.devices')} · {connect.activeOutputLabel}"
				aria-expanded={ui.desktopDevicesOpen}
				class={[
					utilBtn,
					'@[800px]/player:hidden',
					ui.desktopDevicesOpen || connect.isRemoteMode
						? 'bg-primary/14 text-primary'
						: 'text-on-surface-variant hover:text-on-surface'
				]}
			>
				<PhosphorIcon name={connect.activeOutputIcon} size={15} />
			</button>

			<!-- Volume Speaker + Strictly Separated Static Inline Slider (>= 940px) / Hover Popover (< 940px) -->
			<div class="group/volume relative flex shrink-0 items-center gap-2">
				<button
					type="button"
					aria-label={player.muted ? t('player.unmute') : t('player.mute')}
					title={player.muted ? t('player.unmute') : t('player.mute')}
					aria-pressed={player.muted}
					onclick={() => {
						if (player.muted && player.volume === 0) player.volume = 50;
						player.muted = !player.muted;
					}}
					class={[utilBtn, 'text-on-surface-variant hover:text-on-surface']}
				>
					{#if vol === 0}<VolumeX size={15} />{:else if vol < 50}<Volume1 size={15} />{:else}<Volume2 size={15} />{/if}
				</button>

				<!-- Static inline volume track (>= 940px): zero absolute positioning, zero translate, impossible to overlap speaker -->
				<div data-dock-volume-inline class="hidden @[940px]/player:flex w-[84px] shrink-0 items-center pr-0.5">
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

				<!-- Compact-window hover popover (< 940px only) -->
				<div
					data-dock-volume-popover
					class="@[940px]/player:hidden invisible pointer-events-none absolute bottom-[calc(100%+12px)] left-1/2 z-50 w-36 -translate-x-1/2 rounded-2xl border border-outline-variant/75 bg-surface-container-high p-3 opacity-0 shadow-elevation-3 transition-opacity group-hover/volume:visible group-hover/volume:pointer-events-auto group-hover/volume:opacity-100 group-focus-within/volume:visible group-focus-within/volume:pointer-events-auto group-focus-within/volume:opacity-100 before:absolute before:inset-x-0 before:top-full before:h-3"
				>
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

			<!-- Expand Sanctuary Player (`⤢`) -->
			<button
				type="button"
				onclick={() => ui.setExpanded(!ui.expanded)}
				disabled={!cur}
				aria-label={ui.expanded ? t('player.hidePlayer') : t('player.showPlayer')}
				title={ui.expanded ? t('player.hidePlayer') : t('player.showPlayer')}
				aria-expanded={ui.expanded}
				aria-controls="expanded-player"
				class={[
					utilBtn,
					ui.expanded ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
				]}
			>
				<svg width="14" height="14" viewBox="0 0 24 24" fill="none" aria-hidden="true">
					<path
						d="M14.5 4.5h5v5M19.2 4.8l-5.7 5.7M9.5 19.5h-5v-5M4.8 19.2l5.7-5.7"
						stroke="currentColor"
						stroke-width="2"
						stroke-linecap="round"
						stroke-linejoin="round"
					/>
				</svg>
			</button>
		</div>
	</div>
</footer>

<style>
	@container player (max-width: 700px) {
		.dock-grid {
			grid-template-columns: minmax(0, 1fr) auto;
			row-gap: 6px;
		}
		.dock-track {
			grid-column: 1;
			grid-row: 1;
		}
		.dock-extras {
			grid-column: 2;
			grid-row: 1;
		}
		.dock-center {
			grid-column: 1 / -1;
			grid-row: 2;
		}
	}
</style>
