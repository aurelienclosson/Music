<script lang="ts">
	import { flip } from 'svelte/animate';
	import { cubicOut } from 'svelte/easing';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import MobileAccountAvatar from '#lib/components/mobile/ui/MobileAccountAvatar.svelte';
	import MobileQuickPlayCover from '#lib/components/mobile/ui/MobileQuickPlayCover.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { api } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { i18n, t, tn, type Key } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { openMobileTileActions } from '#lib/mobile/tileActions.ts';
	import { tileHref } from '#lib/shared/links.ts';
	import type { Collection, Tile, Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	type MobileTab = 'playlists' | 'tracks' | 'albums' | 'artists' | 'downloads';

	let {
		tab,
		sort,
		sortedPlaylists,
		likedTracks,
		likedLoading,
		likedError,
		likedHasMore,
		loadingMoreTracks,
		moreTracksError,
		albumTiles,
		artistTiles,
		browseLoading,
		browseError,
		browseHasMore,
		loadingMoreBrowse,
		moreBrowseError,
		dragId = null,
		playlistGridEl = $bindable<HTMLElement | null>(null),
		onselecttab,
		ontogglesort,
		onretryTracks,
		onloadMoreTracks,
		onretryBrowse,
		onloadMoreBrowse,
		onPlaylistPointerDown,
		onPlaylistClickCapture,
		onPlaylistContextMenu,
		onauthstate
	}: {
		tab: string;
		sort: 'recent' | 'alphabetical';
		sortedPlaylists: Collection[];
		likedTracks: Track[];
		likedLoading: boolean;
		likedError: boolean;
		likedHasMore: boolean;
		loadingMoreTracks: boolean;
		moreTracksError: boolean;
		albumTiles: Tile[];
		artistTiles: Tile[];
		browseLoading: boolean;
		browseError: boolean;
		browseHasMore: boolean;
		loadingMoreBrowse: boolean;
		moreBrowseError: boolean;
		dragId?: string | null;
		playlistGridEl?: HTMLElement | null;
		onselecttab: (next: MobileTab) => void;
		ontogglesort: () => void;
		onretryTracks: () => void;
		onloadMoreTracks: () => void;
		onretryBrowse: () => void;
		onloadMoreBrowse: () => void;
		onPlaylistPointerDown: (e: PointerEvent, pl: Collection) => void;
		onPlaylistClickCapture: (e: MouseEvent) => void;
		onPlaylistContextMenu: (e: MouseEvent, pl: Collection) => void;
		onauthstate?: (signedIn: boolean) => void;
	} = $props();

	$effect(() => {
		onauthstate?.(auth.signedIn);
	});

	const chips: { id: MobileTab; label: Key }[] = [
		{ id: 'playlists', label: 'search.tab.playlists' },
		{ id: 'tracks', label: 'search.tab.tracks' },
		{ id: 'albums', label: 'search.tab.albums' },
		{ id: 'artists', label: 'search.tab.artists' },
		{ id: 'downloads', label: 'library.downloads' }
	];

	const INITIAL_TRACK_BATCH = 36;
	const TRACK_BATCH_STEP = 48;
	let visibleTrackCount = $state(INITIAL_TRACK_BATCH);
	let trackSentinel = $state<HTMLElement | null>(null);

	$effect(() => {
		void tab;
		void sort;
		visibleTrackCount = INITIAL_TRACK_BATCH;
	});

	$effect(() => {
		const el = trackSentinel;
		if (!el || typeof IntersectionObserver === 'undefined') return;
		const obs = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) {
					visibleTrackCount += TRACK_BATCH_STEP;
				}
			},
			{ rootMargin: '650px 0px' }
		);
		obs.observe(el);
		return () => obs.disconnect();
	});

	const collator = $derived(new Intl.Collator(i18n.locale, { numeric: true, sensitivity: 'base' }));

	const hasHiddenPlaylists = $derived(library.playlists.some((p) => library.isHidden(p.id)));

	const sortedLikedTracks = $derived.by(() => {
		if (sort === 'alphabetical') {
			return [...likedTracks].sort((a, b) => collator.compare(a.title, b.title));
		}
		return likedTracks;
	});

	const downloadedTracks = $derived.by(() => {
		const list = offline.tracks.map((item) => item.track);
		if (sort === 'alphabetical') {
			return [...list].sort((a, b) => collator.compare(a.title, b.title));
		}
		return list;
	});

	const downloadedCollections = $derived.by(() => {
		const list = offline.collections;
		if (sort === 'alphabetical') {
			return [...list].sort((a, b) => collator.compare(a.title, b.title));
		}
		return list;
	});
</script>

{#snippet signedOutPrompt()}
	<div class="mx-4 mt-4 flex flex-col items-center gap-3.5 rounded-[22px] bg-[var(--mob-bg-subtle)] px-6 py-10 text-center">
		<div class="grid size-14 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)]">
			<PhosphorIcon name="user-fill" size={26} />
		</div>
		<div class="space-y-1">
			<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">
				{t('mobile.settings.notConnected')}
			</p>
			<p class="text-[13px] leading-relaxed text-[var(--mob-ink-secondary)]">
				{t('mobile.connectAccountPrompt')}
			</p>
		</div>
		<button
			type="button"
			onclick={() => (ui.mobileAccountSheetOpen = true)}
			class="mt-1 inline-flex h-11 items-center gap-2 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-95"
		>
			<PhosphorIcon name="sign-in-bold" size={16} />
			<span>{t('mobile.settings.connectGoogle')}</span>
		</button>
	</div>
{/snippet}

<div class="mob-page-in min-w-0 pb-6 text-[var(--mob-ink-primary)]" data-mobile-library>
	<!-- Validated Penpot Screen D03/N03 Header: Bibliothèque + Circular Avatar -->
	<header class="flex h-[58px] items-center justify-between px-4 pt-1">
		<h1 class="text-[28px] font-bold tracking-[-0.025em] text-[var(--mob-ink-primary)]">
			{t('library.title')}
		</h1>
		<MobileAccountAvatar size={36} />
	</header>

	<!-- Minimalist Penpot Text Tabs with Crimson Active Dot: Playlists · Titres · Albums · Artistes · Téléchargés -->
	<div role="tablist" aria-label={t('library.title')} class="flex items-center justify-between gap-3 overflow-x-auto px-4 pb-1 no-scrollbar">
		{#each chips as chip (chip.id)}
			{@const selected = tab === chip.id}
			<button
				type="button"
				role="tab"
				aria-selected={selected}
				onclick={() => onselecttab(chip.id)}
				class={[
					'relative flex h-11 shrink-0 flex-col items-center justify-center text-[15px] transition-colors outline-none focus-visible:underline',
					selected ? 'font-bold text-[var(--mob-ink-primary)]' : 'font-medium text-[var(--mob-ink-muted)]'
				]}
			>
				<span>{t(chip.label)}</span>
				<span
					aria-hidden="true"
					class={[
						'mt-1 size-[5px] rounded-full transition-all duration-200',
						selected ? 'scale-100 bg-[var(--mob-accent-crimson)] opacity-100' : 'scale-50 opacity-0'
					]}
				></span>
			</button>
		{/each}
	</div>

	<!-- Penpot N03 Sub-bar: Sort label left + Create playlist (+) right -->
	<div class="flex h-10 items-center justify-between px-4">
		<button
			type="button"
			onclick={ontogglesort}
			aria-label={t('list.sort')}
			aria-pressed={sort === 'alphabetical'}
			class="inline-flex min-h-10 items-center gap-1.5 text-[13px] font-medium text-[var(--mob-ink-secondary)] transition-colors active:opacity-70"
		>
			<PhosphorIcon name="arrows-down-up-bold" size={14} class={sort === 'alphabetical' ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-muted)]'} />
			<span class={sort === 'alphabetical' ? 'font-semibold text-[var(--mob-ink-primary)]' : ''}>
				{sort === 'alphabetical' ? t('mobile.library.alphabetical') : t('mobile.library.recentlyAdded')}
			</span>
		</button>
		<div class="flex items-center gap-1">
			{#if tab === 'playlists' && (hasHiddenPlaylists || library.showHidden)}
				<button
					type="button"
					onclick={() => (library.showHidden = !library.showHidden)}
					aria-pressed={library.showHidden}
					aria-label={library.showHidden ? t('library.hideHidden') : t('library.showHidden')}
					class={[
						'grid size-10 place-items-center rounded-full transition-colors active:scale-90',
						library.showHidden ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-muted)]'
					]}
				>
					<PhosphorIcon name={library.showHidden ? 'eye-fill' : 'eye-slash-fill'} size={17} />
				</button>
			{/if}
			<button
				type="button"
				onclick={() => {
					if (!auth.signedIn) {
						ui.mobileAccountSheetOpen = true;
						return;
					}
					ui.openMobileCreatePlaylist();
				}}
				aria-label={t('library.newPlaylist')}
				class="grid size-10 -mr-1.5 place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90"
			>
				<PhosphorIcon name="plus-bold" size={19} />
			</button>
		</div>
	</div>

	{#if tab === 'downloads'}
		<!-- Téléchargés tab (available offline even without a signed-in account) -->
		<div class="mt-2 space-y-4">
			<div class="px-4 space-y-3">
				<div class="flex items-center justify-between gap-3">
					<p class="text-[13px] font-medium tabular-nums text-[var(--mob-ink-secondary)]">
						{t('mobile.settings.offlineCount', {
							tracks: tn('collection.tracks', downloadedTracks.length),
							size: offline.formatBytes(offline.totalBytes)
						})}
					</p>
					<a
						href="/downloads"
						class="inline-flex min-h-11 items-center gap-1 px-1 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
					>
						<span>{t('mobile.manage')}</span>
						<PhosphorIcon name="caret-right-bold" size={13} />
					</a>
				</div>

				{#if downloadedTracks.length > 0}
					<div class="grid grid-cols-2 gap-2.5">
						<button
							type="button"
							onclick={() => {
								player.shuffle = false;
								player.play(downloadedTracks, 0);
							}}
							class="flex h-11 items-center justify-center gap-2 rounded-[22px] bg-[var(--mob-play-cta-bg)] text-[14px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-[0.98]"
						>
							<PhosphorIcon name="play-fill" size={16} />
							<span>{t('common.playAll')}</span>
						</button>
						<button
							type="button"
							onclick={() => player.playShuffled(downloadedTracks)}
							class="flex h-11 items-center justify-center gap-2 rounded-[22px] bg-[var(--mob-bg-surface)] text-[14px] font-semibold text-[var(--mob-ink-primary)] active:scale-[0.98]"
						>
							<PhosphorIcon name="shuffle-bold" size={16} />
							<span>{t('collection.shuffle')}</span>
						</button>
					</div>
				{/if}
			</div>

			{#if offline.queueIds.length > 0}
				<div role="status" class="mx-4 flex items-center gap-3 rounded-[16px] bg-[var(--mob-bg-subtle)] px-4 py-3 text-[13px] text-[var(--mob-ink-secondary)]">
					<span aria-hidden="true" class="size-4 shrink-0 animate-spin rounded-full border-2 border-[var(--mob-accent-crimson)]/30 border-t-[var(--mob-accent-crimson)]"></span>
					<span>{tn('library.mobilePendingDownloads', offline.queueIds.length)}</span>
				</div>
			{/if}

			{#if downloadedCollections.length === 0 && downloadedTracks.length === 0 && offline.queueIds.length === 0}
				<div class="flex flex-col items-center gap-2.5 px-6 py-14 text-center">
					<PhosphorIcon name="download-simple-fill" size={34} class="text-[var(--mob-ink-muted)]" />
					<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('library.noDownloadsTitle')}</p>
					<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('mobile.downloads.emptyHint')}</p>
					<div class="mt-1 flex flex-wrap justify-center gap-2.5">
						<a
							href="/downloads"
							class="inline-flex h-11 items-center rounded-full bg-[var(--mob-bg-surface)] px-5 text-[14px] font-semibold text-[var(--mob-ink-primary)]"
						>
							{t('mobile.downloadsTitle')}
						</a>
						<a
							href="/explore"
							class="inline-flex h-11 items-center rounded-full bg-[var(--mob-play-cta-bg)] px-5 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
						>
							{t('empty.chooseDownloads')}
						</a>
					</div>
				</div>
			{:else}
				{#if downloadedCollections.length > 0}
					<section class="space-y-3 px-4">
						<h2 class="text-[16px] font-bold text-[var(--mob-ink-primary)]">
							{t('offline.collections')}
						</h2>
						<div class="grid grid-cols-2 gap-3.5">
							{#each downloadedCollections as col (col.id)}
								{@const colTracks = col.trackIds.map((tid) => offline.getTrack(tid)).filter((tr): tr is Track => tr !== null)}
								<!-- svelte-ignore a11y_no_static_element_interactions -->
								<div
									data-mob-card
									oncontextmenu={(e) => {
										e.preventDefault();
										ui.openMobileCollectionActions({
											id: col.id,
											title: col.title,
											subtitle: col.subtitle,
											hue: col.hue,
											cover: col.cover ?? null,
											tracks: colTracks,
											kind: col.kind
										});
									}}
									class="relative flex min-w-0 flex-col gap-2"
								>
									<MobileQuickPlayCover
										hue={col.hue}
										src={col.cover}
										px={320}
										downloaded
										playLabel={t('common.playTitle', { title: col.title })}
										onquickplay={() => {
											if (colTracks.length > 0) player.play(colTracks, 0);
										}}
									/>
									<div class="min-w-0 px-0.5">
										<a
											href={col.kind === 'album' ? `/album/${encodeURIComponent(col.id)}` : `/playlist/${encodeURIComponent(col.id)}`}
											class="block truncate text-[14px] font-semibold text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[16px] after:content-[''] active:opacity-80"
										>
											{col.title}
										</a>
										<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">
											{col.subtitle || tn('collection.tracks', col.trackIds.length)}
										</p>
									</div>
								</div>
							{/each}
						</div>
					</section>
				{/if}

				{#if downloadedTracks.length > 0}
					<section class="space-y-1.5 px-3">
						<h2 class="px-1 text-[16px] font-bold text-[var(--mob-ink-primary)]">
							{t('offline.tracks')}
						</h2>
						<div class="divide-y divide-[var(--mob-border-hairline)]">
							{#each downloadedTracks.slice(0, visibleTrackCount) as track, i (track.id)}
								<MobileTrackRow
									{track}
									index={i}
									action="download"
									onplay={() => player.play(downloadedTracks, i)}
								/>
							{/each}
						</div>
						{#if visibleTrackCount < downloadedTracks.length}
							<div bind:this={trackSentinel} class="h-4 w-full" aria-hidden="true"></div>
						{/if}
					</section>
				{/if}
			{/if}
		</div>
	{:else if !auth.signedIn}
		{@render signedOutPrompt()}
	{:else if tab === 'playlists'}
		<div class="mt-2 space-y-4">
			{#if library.isLoading && library.playlists.length === 0}
				<div class="grid grid-cols-2 gap-3.5 px-4">
					{#each [0, 1, 2, 3] as i (i)}
						<div class="space-y-2">
							<div class="aspect-square animate-pulse rounded-[18px] bg-[var(--mob-bg-surface)]"></div>
							<div class="h-3.5 w-2/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
						</div>
					{/each}
				</div>
			{:else if library.loadError && library.playlists.length === 0}
				<div class="flex flex-col items-center gap-3 px-6 py-14 text-center">
					<p class="text-[15px] font-semibold text-[var(--mob-ink-primary)]">{t('page.error.title')}</p>
					<button
						type="button"
						onclick={() => void library.retry()}
						class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
					>
						{t('common.retry')}
					</button>
				</div>
			{:else if sortedPlaylists.length > 0}
				<div
					bind:this={playlistGridEl}
					class="grid grid-cols-2 gap-3.5 px-4 select-none"
				>
					{#each sortedPlaylists as pl (pl.id)}
						{@const isLikedPl = library.normId(pl.id) === 'LM'}
						{@const isHidden = library.isHidden(pl.id)}
						{@const cover = library.customCover(pl.id) ?? pl.cover}
						{@const sub = pl.subtitle ?? (pl.count ? tn('collection.tracks', pl.count) : '')}
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<div
							animate:flip={{ duration: 220, easing: cubicOut }}
							data-playlist-id={pl.id}
							onpointerdown={(e) => onPlaylistPointerDown(e, pl)}
							onclickcapture={onPlaylistClickCapture}
							oncontextmenu={(e) => onPlaylistContextMenu(e, pl)}
							class={[
								'min-w-0 transition-opacity',
								dragId === pl.id ? 'opacity-30' : isHidden ? 'opacity-50' : ''
							]}
						>
							<div data-mob-card class="relative flex min-w-0 flex-col gap-2">
								{#if isLikedPl && !cover}
									<div class="relative grid aspect-square w-full place-items-center rounded-[18px] bg-gradient-to-br from-[#fa2d48] to-[#b80028] text-white shadow-sm">
										<PhosphorIcon name="heart-fill" size={42} />
										<button
											type="button"
											onclick={(e) => {
												e.preventDefault();
												e.stopPropagation();
												if (likedTracks.length > 0) player.play(likedTracks, 0);
												else void api.page('playlist', 'LM').then((v) => { if (v.tracks.length > 0) player.play(v.tracks, 0); }).catch(() => {});
											}}
											aria-label={t('common.playTitle', { title: t('library.liked') })}
											class="absolute right-2.5 bottom-2.5 z-10 grid size-[32px] place-items-center rounded-full border border-white/15 bg-[#121218]/78 text-white shadow-md transition-transform active:scale-90"
										>
											<PhosphorIcon name="play-fill" size={13} class="translate-x-[1px]" />
										</button>
									</div>
								{:else}
									<MobileQuickPlayCover
										hue={pl.hue}
										mosaic={pl.mosaic}
										src={cover}
										px={320}
										downloaded={offline.collectionStatus(pl.id).state === 'downloaded'}
										playLabel={t('common.playTitle', { title: isLikedPl ? t('library.liked') : pl.title })}
										onquickplay={() => {
											if (pl.tracks.length > 0) player.play(pl.tracks, 0);
											else void api.page('playlist', pl.id).then((v) => { if (v.tracks.length > 0) player.play(v.tracks, 0); }).catch(() => {});
										}}
										class="rounded-[18px]"
									/>
								{/if}
								<div class="min-w-0 px-0.5">
									<a
										href={isLikedPl ? '/songs' : `/playlist/${encodeURIComponent(pl.id)}`}
										draggable="false"
										class="block truncate text-[14px] font-semibold leading-tight text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[18px] after:content-[''] active:opacity-80"
									>
										{isLikedPl ? t('library.liked') : pl.title}
									</a>
									{#if sub}
										<p class="mt-0.5 truncate text-[12px] leading-tight text-[var(--mob-ink-secondary)]">
											{sub}
										</p>
									{/if}
								</div>
							</div>
						</div>
					{/each}
				</div>
			{:else}
				<div class="flex flex-col items-center gap-3 px-6 py-16 text-center">
					<PhosphorIcon name={library.playlists.length > 0 ? 'eye-slash-fill' : 'books-fill'} size={34} class="text-[var(--mob-ink-muted)]" />
					<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">
						{t(library.playlists.length > 0 ? 'empty.hiddenTitle' : 'empty.playlistsTitle')}
					</p>
					<p class="text-[13px] text-[var(--mob-ink-secondary)]">
						{t(library.playlists.length > 0 ? 'empty.hiddenHint' : 'empty.playlistsHint')}
					</p>
					{#if library.playlists.length > 0}
						<button
							type="button"
							onclick={() => (library.showHidden = true)}
							class="mt-1 h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
						>
							{t('library.showHidden')}
						</button>
					{:else}
						<button
							type="button"
							onclick={() => ui.openMobileCreatePlaylist()}
							class="mt-1 h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
						>
							{t('library.newPlaylist')}
						</button>
					{/if}
				</div>
			{/if}
		</div>
	{:else if tab === 'tracks'}
		<!-- Titres tab inside Bibliothèque: Tout lire / Aléatoire pills + MobileTrackRow list + link to /songs -->
		<div class="mt-2 space-y-3">
			{#if sortedLikedTracks.length > 0}
				<div class="space-y-2.5 px-4">
					<div class="flex items-center justify-between gap-3">
						<p class="text-[13px] font-medium text-[var(--mob-ink-secondary)]">
							{tn('collection.tracks', likedTracks.length)}
						</p>
						<a
							href="/songs"
							class="inline-flex min-h-11 items-center gap-1 px-1 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
						>
							<span>{t('mobile.seeAll')}</span>
							<PhosphorIcon name="caret-right-bold" size={13} />
						</a>
					</div>
					<div class="grid grid-cols-2 gap-2.5">
						<button
							type="button"
							onclick={() => {
								player.shuffle = false;
								player.play(sortedLikedTracks, 0);
							}}
							class="flex h-11 items-center justify-center gap-2 rounded-[22px] bg-[var(--mob-play-cta-bg)] text-[14px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-[0.98]"
						>
							<PhosphorIcon name="play-fill" size={16} />
							<span>{t('common.playAll')}</span>
						</button>
						<button
							type="button"
							onclick={() => player.playShuffled(sortedLikedTracks)}
							class="flex h-11 items-center justify-center gap-2 rounded-[22px] bg-[var(--mob-bg-surface)] text-[14px] font-semibold text-[var(--mob-ink-primary)] active:scale-[0.98]"
						>
							<PhosphorIcon name="shuffle-bold" size={16} />
							<span>{t('collection.shuffle')}</span>
						</button>
					</div>
				</div>
			{/if}

			<div class="px-3">
				{#if likedLoading && likedTracks.length === 0}
					<div class="space-y-3 px-1 pt-2" role="status" aria-label={t('common.loading')}>
						{#each [0, 1, 2, 3, 4] as i (i)}
							<div class="flex h-14 items-center gap-3">
								<div class="size-10 animate-pulse rounded-[10px] bg-[var(--mob-bg-surface)]"></div>
								<div class="flex-1 space-y-1.5">
									<div class="h-3.5 w-2/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
									<div class="h-2.5 w-1/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
								</div>
							</div>
						{/each}
					</div>
				{:else if likedError && likedTracks.length === 0}
					<div class="flex flex-col items-center gap-3 px-4 py-14 text-center">
						<p class="text-[15px] font-semibold text-[var(--mob-ink-primary)]">{t('page.error.title')}</p>
						<button
							type="button"
							onclick={onretryTracks}
							class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
						>
							{t('common.retry')}
						</button>
					</div>
				{:else if sortedLikedTracks.length > 0}
					<div class="divide-y divide-[var(--mob-border-hairline)]">
						{#each sortedLikedTracks.slice(0, visibleTrackCount) as track, i (track.id + ':' + i)}
							<MobileTrackRow
								{track}
								index={i}
								action="heart"
								onplay={() => player.play(sortedLikedTracks, i)}
							/>
						{/each}
					</div>
					{#if visibleTrackCount < sortedLikedTracks.length}
						<div bind:this={trackSentinel} class="h-4 w-full" aria-hidden="true"></div>
					{/if}
					<InfiniteScroll hasMore={likedHasMore} loading={loadingMoreTracks} error={moreTracksError} onloadmore={onloadMoreTracks} />
				{:else}
					<div class="flex flex-col items-center gap-2.5 px-6 py-14 text-center">
						<PhosphorIcon name="heart-fill" size={32} class="text-[var(--mob-ink-muted)]" />
						<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('empty.likedTitle')}</p>
						<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('empty.likedHint')}</p>
						<a
							href="/songs"
							class="mt-1 inline-flex h-11 items-center rounded-full bg-[var(--mob-bg-surface)] px-5 text-[14px] font-semibold text-[var(--mob-ink-primary)]"
						>
							{t('mobile.tracksTitle')}
						</a>
					</div>
				{/if}
			</div>
		</div>
	{:else if tab === 'albums'}
		{#if browseLoading && albumTiles.length === 0}
			<div class="mt-3 grid grid-cols-2 gap-3.5 px-4">
				{#each [0, 1, 2, 3] as i (i)}
					<div class="aspect-square animate-pulse rounded-[16px] bg-[var(--mob-bg-surface)]"></div>
				{/each}
			</div>
		{:else if browseError && albumTiles.length === 0}
			<div class="flex flex-col items-center gap-3 px-6 py-14 text-center">
				<p class="text-[15px] font-semibold text-[var(--mob-ink-primary)]">{t('page.error.title')}</p>
				<button type="button" onclick={onretryBrowse} class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]">
					{t('common.retry')}
				</button>
			</div>
		{:else if albumTiles.length > 0}
			<div class="mt-3 grid grid-cols-2 gap-3.5 px-4">
				{#each albumTiles as tile (`${tile.kind}:${tile.id}`)}
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<div
						data-mob-card
						oncontextmenu={(e) => openMobileTileActions(tile, e)}
						class="relative flex min-w-0 flex-col gap-2"
					>
						<MobileQuickPlayCover
							hue={tile.hue}
							mosaic={tile.mosaic}
							src={tile.cover}
							px={320}
							downloaded={offline.collectionStatus(tile.id).state === 'downloaded'}
							playLabel={t('common.playTitle', { title: tile.title })}
							onquickplay={() => void playTile(tile)}
						/>
						<div class="min-w-0 px-0.5">
							<a
								href={tileHref(tile) ?? `/album/${encodeURIComponent(tile.id)}`}
								class="block truncate text-[14px] font-semibold text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[16px] after:content-[''] active:opacity-80"
							>
								{tile.title}
							</a>
							{#if tile.subtitle}
								<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">{tile.subtitle}</p>
							{/if}
						</div>
					</div>
				{/each}
			</div>
			<InfiniteScroll hasMore={browseHasMore} loading={loadingMoreBrowse} error={moreBrowseError} onloadmore={onloadMoreBrowse} />
		{:else}
			<div class="flex flex-col items-center gap-2 px-6 py-16 text-center">
				<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('empty.albumsTitle')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('empty.albumsHint')}</p>
			</div>
		{/if}
	{:else}
		<!-- Artistes (2-column grid, includes Profiles merged cleanly) -->
		{#if browseLoading && artistTiles.length === 0}
			<div class="mt-3 grid grid-cols-2 gap-3.5 px-4">
				{#each [0, 1, 2, 3] as i (i)}
					<div class="aspect-square animate-pulse rounded-full bg-[var(--mob-bg-surface)]"></div>
				{/each}
			</div>
		{:else if browseError && artistTiles.length === 0}
			<div class="flex flex-col items-center gap-3 px-6 py-14 text-center">
				<p class="text-[15px] font-semibold text-[var(--mob-ink-primary)]">{t('page.error.title')}</p>
				<button type="button" onclick={onretryBrowse} class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]">
					{t('common.retry')}
				</button>
			</div>
		{:else if artistTiles.length > 0}
			<div class="mt-3 grid grid-cols-2 gap-3.5 px-4">
				{#each artistTiles as tile (`${tile.kind}:${tile.id}`)}
					<a
						data-mob-card
						href={tileHref(tile) ?? `/artist/${encodeURIComponent(tile.id)}`}
						oncontextmenu={(e) => openMobileTileActions(tile, e)}
						class="flex min-w-0 flex-col items-center gap-2 text-center outline-none active:opacity-80"
					>
						<Cover hue={tile.hue} src={tile.cover} px={300} round class="aspect-square w-full rounded-full" />
						<div class="min-w-0 w-full px-0.5">
							<p class="truncate text-[14px] font-semibold text-[var(--mob-ink-primary)]">{tile.title}</p>
							{#if tile.subtitle}
								<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">{tile.subtitle}</p>
							{/if}
						</div>
					</a>
				{/each}
			</div>
			<InfiniteScroll hasMore={browseHasMore} loading={loadingMoreBrowse} error={moreBrowseError} onloadmore={onloadMoreBrowse} />
		{:else}
			<div class="flex flex-col items-center gap-2 px-6 py-16 text-center">
				<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('empty.artistsTitle')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('empty.artistsHint')}</p>
			</div>
		{/if}
	{/if}
</div>
