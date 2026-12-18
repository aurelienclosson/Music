<!--
  Desktop v3 Zen Focus Mode (`N07 v3 · Mode Focus`).
  - Top header: collapse chevron `⌄` left, subtle uppercase `MODE FOCUS · <CONTEXT>` centered, window controls right
  - Center stack: floating artwork (`~320–350px`), live active karaoke lyric line in large bold white/ink + next line
    in soft muted fade below, bold track title + muted artist, centered PixelWave scrubber (`1:42 ~~~|─── 3:54`),
    and minimal 5-control row (`♥   ⏮   [⏸]   ⏭   ≣✓`)
  - Bottom center: symmetric `Paroles · Focus · File d'attente` pill centered directly beneath `Pause`
-->
<script lang="ts">
	import { ChevronDown, Heart, Pause, Play } from '#lib/icons/index.ts';
	import DesktopSanctuaryPill from '#lib/components/desktop/player/DesktopSanctuaryPill.svelte';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import PixelWaveProgress from '#lib/components/mobile/ui/PixelWaveProgress.svelte';
	import ArtistLinks from '#lib/components/shared/ui/ArtistLinks.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import { appWindow } from '#lib/desktop/window.ts';
	import { api, isAbort, type Lyrics } from '#lib/shared/api.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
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
		tab = 'lyrics',
		ontriggerlike,
		onselectdesktoptab
	}: {
		cur: Track;
		curCover: string | undefined;
		liked: boolean;
		curInPlaylist: boolean;
		waiting: boolean;
		tab?: 'next' | 'lyrics';
		ontriggerlike: () => void;
		onselectdesktoptab: (v: 'next' | 'lyrics') => void;
	} = $props();

	const LEAD_MS = 120;
	let lyricsData = $state<Lyrics | null>(null);

	$effect(() => {
		const trackId = cur.id;
		lyricsData = null;
		const ctl = new AbortController();
		api
			.lyrics(trackId, ctl.signal)
			.then((res) => {
				if (!ctl.signal.aborted && cur.id === trackId) {
					lyricsData = res;
				}
			})
			.catch((err) => {
				if (!isAbort(err) && !ctl.signal.aborted && cur.id === trackId) {
					lyricsData = null;
				}
			});
		return () => ctl.abort();
	});

	function findActiveIndex(lines: Lyrics['lines'], nowMs: number): number {
		const len = lines.length;
		if (len === 0 || nowMs < (lines[0].startMs ?? 0)) return -1;
		if (nowMs >= (lines[len - 1].startMs ?? 0)) return len - 1;
		let low = 0;
		let high = len - 1;
		let result = -1;
		while (low <= high) {
			const mid = (low + high) >> 1;
			if ((lines[mid].startMs ?? 0) <= nowMs) {
				result = mid;
				low = mid + 1;
			} else {
				high = mid - 1;
			}
		}
		return result;
	}

	const timedLines = $derived(
		lyricsData?.synced && lyricsData.lines.some((l) => l.startMs != null)
			? lyricsData.lines
			: []
	);

	const activeIdx = $derived(
		timedLines.length > 0 ? findActiveIndex(timedLines, player.elapsed * 1000 + LEAD_MS) : -1
	);

	const currentLyricLine = $derived.by(() => {
		if (timedLines.length > 0) {
			if (activeIdx >= 0) return (timedLines[activeIdx]?.text ?? '').trim() || '· · ·';
			return (timedLines[0]?.text ?? '').trim();
		}
		if (lyricsData && lyricsData.lines.length > 0) {
			const first = lyricsData.lines.find((l) => l.text.trim().length > 0);
			return first?.text.trim() ?? '';
		}
		return '';
	});

	const nextLyricLine = $derived.by(() => {
		if (timedLines.length > 0) {
			const nextStart = activeIdx >= 0 ? activeIdx + 1 : 1;
			for (let i = nextStart; i < timedLines.length; i++) {
				const txt = (timedLines[i]?.text ?? '').trim();
				if (txt) return txt;
			}
			return '';
		}
		if (lyricsData && lyricsData.lines.length > 1) {
			const nonEmpty = lyricsData.lines.map((l) => l.text.trim()).filter(Boolean);
			return nonEmpty[1] ?? '';
		}
		return '';
	});

	const focusContext = $derived(cur.album || cur.artist || t('player.nowPlaying'));
</script>

<div
	data-desktop-focus-cinema
	data-tauri-drag-region
	class="relative z-10 flex h-full w-full flex-col justify-between overflow-hidden px-8 pb-5 select-none"
>
	<!-- Top Header: Collapse Chevron `⌄` · `MODE FOCUS · <CONTEXT>` · WindowControls slot -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<header
		data-tauri-drag-region
		ondblclick={(e) => {
			if (!(e.target as Element | null)?.closest?.('button, a')) {
				appWindow.toggleMaximize();
			}
		}}
		class="grid h-[52px] shrink-0 grid-cols-[1fr_auto_1fr] items-center gap-4"
	>
		<div class="flex items-center">
			<button
				data-desktop-player-close
				type="button"
				aria-label={t('player.hidePlayer')}
				title={t('player.hidePlayer')}
				onclick={() => {
					ui.setFocusMode(false);
					ui.expanded = false;
				}}
				class="state grid size-9 place-items-center rounded-full text-on-surface-variant transition-colors hover:bg-on-surface/[0.07] hover:text-on-surface cursor-pointer"
			>
				<ChevronDown size={19} />
			</button>
		</div>

		<p class="max-w-[460px] truncate text-center text-[11px] font-semibold tracking-[0.22em] uppercase text-on-surface-variant/75">
			{t('desktop.rail.focus')} &nbsp;·&nbsp; {focusContext}
		</p>

		<div class={[appWindow.available && 'pr-[108px]']}></div>
	</header>

	<!-- Centered Zen Stack -->
	<div class="mx-auto flex min-h-0 w-full max-w-[660px] flex-1 flex-col items-center justify-center gap-4 text-center">
		<Cover
			hue={cur.hue}
			src={curCover}
			px={640}
			class="aspect-square w-[clamp(180px,calc(100dvh-445px),340px)] shrink-0 rounded-[24px] shadow-2xl ring-1 ring-on-surface/10"
		/>

		{#if currentLyricLine}
			<div class="flex min-h-[60px] w-full max-w-[620px] flex-col items-center justify-center px-4">
				<p class="line-clamp-2 text-[22px] lg:text-[26px] leading-[1.24] font-extrabold tracking-[-0.025em] text-on-surface transition-opacity duration-300">
					{currentLyricLine}
				</p>
				{#if nextLyricLine}
					<p class="mt-1.5 line-clamp-1 text-[14px] lg:text-[15px] font-medium text-on-surface-variant/65 transition-opacity duration-300">
						{nextLyricLine}
					</p>
				{/if}
			</div>
		{/if}

		<!-- Track Title + Muted Artist -->
		<div class="w-full max-w-[440px] min-w-0 pt-0.5">
			<h2 class="truncate text-[17px] leading-snug font-bold tracking-[-0.018em] text-on-surface">
				{cur.title}
			</h2>
			<p class="mt-0.5 truncate text-[13.5px] font-medium text-on-surface-variant">
				<ArtistLinks
					track={cur}
					onnavigate={() => {
						ui.setFocusMode(false);
						ui.expanded = false;
					}}
				/>
			</p>
		</div>

		<!-- Centered Living PixelWave Scrubber -->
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

		<!-- Minimal 5-Control Row (`♥   ⏮   [⏸]   ⏭   ≣✓`) -->
		<div class="flex items-center justify-center gap-6 pt-0.5">
			<button
				type="button"
				onclick={ontriggerlike}
				aria-label={liked ? t('common.unlike') : t('common.like')}
				title={liked ? t('common.unlike') : t('common.like')}
				aria-pressed={liked}
				class={[
					'state grid size-10 place-items-center rounded-full transition-colors cursor-pointer',
					liked ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface'
				]}
			>
				<Heart size={19} fill={liked ? 'currentColor' : 'none'} />
			</button>

			<button
				type="button"
				onclick={() => player.prev()}
				aria-label={t('player.prev')}
				title={t('player.prev')}
				class="state grid size-10 place-items-center rounded-full text-on-surface transition-transform hover:scale-105 active:scale-92 cursor-pointer"
			>
				<PhosphorIcon name="skip-back-fill" size={20} />
			</button>

			<button
				type="button"
				onclick={() => player.toggle()}
				aria-label={player.playing ? t('player.pause') : t('player.play')}
				title={player.playing ? t('player.pause') : t('player.play')}
				aria-pressed={player.playing}
				aria-busy={waiting}
				class="grid size-[52px] place-items-center rounded-full bg-[var(--seaow-play-cta-bg)] text-[var(--seaow-play-cta-ink)] shadow-xl transition-transform duration-150 hover:scale-105 active:scale-95 cursor-pointer"
			>
				<span class={[waiting && 'animate-pulse']}>
					{#if player.playing}
						<Pause size={22} fill="currentColor" />
					{:else}
						<Play size={22} fill="currentColor" class="translate-x-[1px]" />
					{/if}
				</span>
			</button>

			<button
				type="button"
				onclick={() => player.next()}
				aria-label={t('player.next')}
				title={t('player.next')}
				class="state grid size-10 place-items-center rounded-full text-on-surface transition-transform hover:scale-105 active:scale-92 cursor-pointer"
			>
				<PhosphorIcon name="skip-forward-fill" size={20} />
			</button>

			<button
				type="button"
				onclick={(e) => menu.openFrom(playlistMenu(cur), e.currentTarget)}
				aria-label={t('menu.addToPlaylist')}
				title={t('menu.addToPlaylist')}
				aria-pressed={curInPlaylist}
				class="state grid size-10 place-items-center rounded-full text-on-surface-variant transition-colors hover:text-on-surface cursor-pointer"
			>
				<MobileStatusIcon kind={curInPlaylist ? 'playlist-done' : 'list-plus'} size={19} />
			</button>
		</div>
	</div>

	<!-- Bottom Symmetric 3-Tab Pill (`Paroles · Focus · File d'attente`) centered directly below Pause -->
	<div class="flex shrink-0 justify-center pt-1">
		<DesktopSanctuaryPill
			{tab}
			focusMode={true}
			onselecttab={onselectdesktoptab}
			ontogglefocus={() => ui.toggleFocusMode()}
		/>
	</div>
</div>
