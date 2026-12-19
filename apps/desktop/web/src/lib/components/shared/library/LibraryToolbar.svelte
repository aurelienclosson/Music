<!--
  Desktop Library header, tab bar, sort selector, and contextual action toolbar.
  Pure presentation component extracted from `routes/library/+page.svelte` with zero visual changes.
-->
<script lang="ts">
	import { ArrowDown, Eye, EyeOff, MicVocal, Play, Plus, Shuffle } from '#lib/icons/index.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import ProgressRing from '#lib/components/shared/ui/ProgressRing.svelte';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import Select from '#lib/components/shared/ui/Select.svelte';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import type { LibraryTabDef } from '#lib/shared/libraryData.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { offline, type OfflineCollectionProgress } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		tabs,
		tab = $bindable(),
		sort = $bindable(),
		likedTracksCount,
		playableLikedTracks,
		loadingLikedDownload,
		downloadingLikedCollection,
		preparingLikedDownload,
		likedDlProgress,
		likedDownloadAction,
		likedDownloadHint,
		downloadedTracksCount,
		playableDownloadedTracks,
		onlikeddownload
	}: {
		tabs: LibraryTabDef[];
		tab: string;
		sort: 'recent' | 'alphabetical';
		likedTracksCount: number;
		playableLikedTracks: Track[];
		loadingLikedDownload: boolean;
		downloadingLikedCollection: boolean;
		preparingLikedDownload: boolean;
		likedDlProgress: OfflineCollectionProgress;
		likedDownloadAction: string;
		likedDownloadHint: string | undefined;
		downloadedTracksCount: number;
		playableDownloadedTracks: Track[];
		onlikeddownload: () => void;
	} = $props();
</script>

<h1 class="rise mb-4 truncate pb-[0.04em] text-[28px] leading-[1.24] font-extrabold tracking-[-0.03em] text-on-surface md:text-[30px]">
	{t('library.title')}
</h1>

<div class="mb-5 flex min-w-0 max-w-full flex-wrap gap-6 max-md:flex-nowrap max-md:overflow-x-auto max-md:overscroll-x-contain max-md:py-1 no-scrollbar" role="tablist">
	{#each tabs as item (item.id)}
		{@const selected = tab === item.id}
		<button
			type="button"
			role="tab"
			aria-selected={selected}
			onclick={() => (tab = item.id)}
			class={[
				'relative shrink-0 pb-2 text-[14px] tracking-[-0.01em] transition-colors duration-150 cursor-pointer outline-none focus-visible:text-on-surface',
				selected ? 'font-bold text-on-surface' : 'font-medium text-on-surface-variant hover:text-on-surface'
			]}
		>
			<span>{t(item.label)}</span>
			{#if selected}
				<span aria-hidden="true" class="pointer-events-none absolute bottom-0 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
			{/if}
		</button>
	{/each}
</div>

<!-- Toolbar: Sort selector and primary actions -->
<div class="mb-6 flex min-w-0 flex-wrap items-center justify-between gap-3">
	{#if tab !== 'tracks'}
		<div class="flex items-center gap-2">
			<Select
				label={t('list.sort')}
				value={sort}
				options={[
					{ id: 'recent', label: t('library.sort.recent') },
					{ id: 'alphabetical', label: t('library.sort.alphabetical') }
				]}
				onchange={(v) => (sort = v)}
			/>
		</div>
	{:else if likedTracksCount > 0}
		<div class="flex flex-wrap items-center gap-3">
			<button
				type="button"
				onclick={() => {
					player.shuffle = false;
					player.play(playableLikedTracks, 0);
				}}
				class="inline-flex h-10 items-center justify-center gap-2 rounded-full bg-[var(--seaow-play-cta-bg)] px-5 text-[13px] font-bold text-[var(--seaow-play-cta-ink)] shadow-sm transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] cursor-pointer"
			>
				<Play size={16} fill="currentColor" class="translate-x-[0.5px]" />
				<span>{t('common.playAll')}</span>
			</button>
			<Button
				variant="tonal"
				onclick={() => {
					player.playShuffled(playableLikedTracks);
				}}
			>
				{#snippet icon()}<Shuffle size={17} />{/snippet}
				{t('collection.shuffle')}
			</Button>
			{#if inTauri}
				<div class="inline-flex max-w-full items-center gap-2">
				<button
					type="button"
					disabled={loadingLikedDownload}
					aria-busy={loadingLikedDownload || downloadingLikedCollection || undefined}
					aria-pressed={likedDlProgress.registered}
					aria-label={likedDownloadAction}
					aria-describedby={likedDownloadHint ? 'liked-download-hint' : undefined}
					title={likedDownloadHint ? `${likedDownloadAction} · ${likedDownloadHint}` : likedDownloadAction}
					onclick={onlikeddownload}
					class={[
						'state grid size-10 max-md:size-11 place-items-center rounded-full border transition-colors cursor-pointer disabled:opacity-50',
						likedDlProgress.downloaded
							? 'border-[var(--seaow-color-success)]/35 bg-[var(--seaow-color-success-soft)] text-[var(--seaow-color-success)] hover:bg-[var(--seaow-color-success)]/20'
							: 'border-outline-variant/70 bg-surface-container-low text-on-surface-variant hover:text-on-surface'
					]}
				>
					{#if likedDlProgress.downloaded}
						<MobileStatusIcon kind="download-done" size={18} />
					{:else if downloadingLikedCollection || preparingLikedDownload}
						<ProgressRing percent={likedDlProgress.percent} size={20} indeterminate={preparingLikedDownload || likedDlProgress.syncing || likedDlProgress.transferTotalCount <= 0} class="text-primary" />
					{:else}
						<ArrowDown size={18} />
					{/if}
				</button>
				{#if likedDownloadHint}<span id="liked-download-hint" class="sr-only">{likedDownloadHint}</span>{/if}
				{#if likedDlProgress.downloading && likedDlProgress.transferStarted && likedDlProgress.transferTotalCount > 0}
					<span role="status" aria-live="polite" aria-atomic="true" class="whitespace-nowrap text-label-md font-medium tabular-nums text-on-surface-variant">
						<span aria-hidden="true">{likedDlProgress.transferDownloadedCount} / {likedDlProgress.transferTotalCount}</span>
						<span class="sr-only">{t('offline.collectionProgress', { n: likedDlProgress.transferDownloadedCount, total: likedDlProgress.transferTotalCount })}</span>
					</span>
				{/if}
				</div>
			{/if}
			<span class="text-body-md text-on-surface-variant">
				{tn('collection.tracks', likedTracksCount)}
			</span>
		</div>
	{/if}

	{#if tab === 'playlists'}
		<div class="flex min-w-0 flex-wrap items-center gap-2">
			<button
				type="button"
				onclick={() => (library.showHidden = !library.showHidden)}
				aria-label={library.showHidden ? t('library.hideHidden') : t('library.showHidden')}
				title={library.showHidden ? t('library.hideHidden') : t('library.showHidden')}
				class="grid size-9 shrink-0 place-items-center rounded-full border border-outline-variant/65 bg-surface-container-low/90 transition-colors cursor-pointer {library.showHidden
					? 'text-primary border-primary/30 bg-primary/10'
					: 'text-on-surface-variant hover:bg-on-surface/8 hover:text-on-surface'}"
			>
				{#if library.showHidden}
					<Eye size={16} />
				{:else}
					<EyeOff size={16} />
				{/if}
			</button>
			<button
				type="button"
				onclick={() => {
					ui.newPlaylistOpen = true;
					ui.newPlaylistTrack = null;
				}}
				class="inline-flex h-9 items-center justify-center gap-1.5 rounded-full bg-[var(--seaow-play-cta-bg)] px-4 text-[13px] font-bold text-[var(--seaow-play-cta-ink)] shadow-xs transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] cursor-pointer"
			>
				<Plus size={15} strokeWidth={2.4} />
				<span>{t('library.newPlaylist')}</span>
			</button>
		</div>
	{:else if tab === 'downloads' && downloadedTracksCount > 0}
		<div class="flex flex-wrap items-center gap-2.5">
			<button
				type="button"
				onclick={() => {
					player.shuffle = false;
					player.play(playableDownloadedTracks, 0);
				}}
				class="inline-flex h-10 items-center justify-center gap-2 rounded-full bg-[var(--seaow-play-cta-bg)] px-5 text-[13px] font-bold text-[var(--seaow-play-cta-ink)] shadow-sm transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98] cursor-pointer"
			>
				<Play size={16} fill="currentColor" class="translate-x-[0.5px]" />
				<span>{t('common.playAll')}</span>
			</button>
			<Button
				variant="tonal"
				onclick={() => {
					player.playShuffled(playableDownloadedTracks);
				}}
			>
				{#snippet icon()}<Shuffle size={17} />{/snippet}
				{t('collection.shuffle')}
			</Button>
			<span class="text-body-sm text-on-surface-variant">
				{tn('collection.tracks', downloadedTracksCount)} · {offline.formatBytes(offline.totalBytes)}
			</span>
		</div>
	{:else if tab === 'podcasts'}
		<Button variant="tonal" href="/browse/podcasts">
			{#snippet icon()}<MicVocal size={17} />{/snippet}
			{t('library.browsePodcasts')}
		</Button>
	{/if}
</div>
