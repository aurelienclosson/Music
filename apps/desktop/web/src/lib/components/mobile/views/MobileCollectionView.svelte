<!--
  Mobile Playlist & Album Collection View (< 768px or height < 500px).
  Renders 100% uncropped 1200x1200 HD top artwork (edge-to-edge 1:1 square or natural wide aspect)
  dissolving seamlessly into a living 22s GPU-animated cover wallpaper aura across title, actions, and tracks.
-->
<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import MobileQuickPlayCover from '#lib/components/mobile/ui/MobileQuickPlayCover.svelte';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import ProgressRing from '#lib/components/shared/ui/ProgressRing.svelte';
	import { classifyArtworkRatio, type ArtworkShape } from '#lib/components/desktop/views/immersiveArtwork.ts';
	import { buildAlbumMetaSuffix, buildPlaylistMeta, cleanAuthor } from '#lib/mobile/collectionMeta.ts';
	import { mobileDark } from '#lib/mobile/darkMode.svelte.ts';
	import { edgeBackSwipe } from '#lib/mobile/gestures.ts';
	import { immersiveColors, mosaicField } from '#lib/mobile/immersive.ts';
	import { api, type MoreView, type PageView, type ShelfView } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { coverSrc, hiResCover } from '#lib/shared/catalog.ts';
	import { i18n, t, tn } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { artistHref, tileHref } from '#lib/shared/links.ts';
	import { playlistKey } from '#lib/shared/membership.svelte.ts';
	import type { Tile, Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		kind, id, title, byline = '', bylineHref = undefined, subtitle = '', stats = '', description = '',
		hue, mosaic = undefined, cover = null, audioPlaylistId = null, inLibrary = null, tracks,
		allTracks = undefined, count = undefined, needle = '', shelves = [], hasMore = false,
		loadingMore = false, moreError = false, onplay, onshuffle, onloadmore, onalltracksloaded
	}: {
		kind: 'playlist' | 'album'; id: string; title: string; byline?: string; bylineHref?: string;
		subtitle?: string; stats?: string; description?: string; hue: number; mosaic?: number[];
		cover?: string | null; audioPlaylistId?: string | null; inLibrary?: boolean | null;
		tracks: Track[]; allTracks?: Track[]; count?: number; needle?: string; shelves?: ShelfView[];
		hasMore?: boolean; loadingMore?: boolean; moreError?: boolean; onplay: () => void;
		onshuffle: () => void; onloadmore?: () => void; onalltracksloaded?: (all: Track[]) => void;
	} = $props();

	let blurbExpanded = $state(false);
	let dlBusy = $state(false);
	let libBusy = $state(false);
	let libraryOverride = $state<boolean | null>(null);
	let plusPop = $state(false);
	let generation = 0;

	const INITIAL_TRACK_BATCH = 36;
	const TRACK_BATCH_STEP = 48;
	let visibleTrackCount = $state(INITIAL_TRACK_BATCH);
	let trackSentinel = $state<HTMLElement | null>(null);

	$effect(() => {
		id;
		void needle;
		void auth.epoch;
		generation += 1;
		dlBusy = false;
		libBusy = false;
		libraryOverride = null;
		visibleTrackCount = INITIAL_TRACK_BATCH;
		return () => {
			generation += 1;
		};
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

	const sourceTracks = $derived(allTracks ?? tracks);
	const normId = $derived(library.normId(id));
	const isOwnPlaylist = $derived(
		kind === 'playlist' &&
			normId !== 'LM' &&
			normId !== 'SE' &&
			!normId.startsWith('RD') &&
			!normId.startsWith('MPSP') &&
			library.playlists.some((p) => library.normId(p.id) === normId)
	);
	const collectionKind = $derived<'album' | 'playlist' | 'podcast'>(
		kind === 'album' ? 'album' : normId.startsWith('MPSP') ? 'podcast' : 'playlist'
	);
	const isAddSongsMode = $derived(kind === 'playlist' && (isOwnPlaylist || normId === 'LM'));
	const savedInLibrary = $derived.by(() => {
		if (libraryOverride !== null) return libraryOverride;
		if (typeof inLibrary === 'boolean') return inLibrary;
		if (kind === 'album') {
			const cached = api.getCached<MoreView>('browse:library_albums');
			return Boolean(cached?.shelves.some((s) => s.tiles.some((x) => x.id === id)));
		}
		return library.playlists.some((p) => library.normId(p.id) === normId);
	});

	const effectiveCover = $derived(
		kind === 'playlist'
			? library.hasPendingCover(id)
				? (library.getCover(id) ?? cover)
				: (cover ?? library.getCover(id))
			: cover
	);
	const heroUrl = $derived(hiResCover(effectiveCover, 1200) || coverSrc(effectiveCover, 1024) || effectiveCover || '');
	let heroFailed = $state(false);
	let heroRatio = $state(1);
	let heroShape = $state<ArtworkShape>('square');

	$effect(() => {
		void heroUrl;
		heroFailed = false;
		heroRatio = 1;
		heroShape = 'square';
	});

	function syncHeroAspect(img: HTMLImageElement) {
		if (img.naturalWidth > 0 && img.naturalHeight > 0) {
			const res = classifyArtworkRatio(img.naturalWidth, img.naturalHeight);
			heroRatio = res.ratio;
			heroShape = res.shape;
		}
	}

	function observeHeroImg(node: HTMLImageElement) {
		if (node.complete && node.naturalWidth > 0) syncHeroAspect(node);
	}

	const imm = $derived(immersiveColors(hue, mobileDark.dark));

	const dlProgress = $derived(offline.getCollectionProgress(id, sourceTracks));
	const isDownloading = $derived(
		(dlProgress.downloading && dlProgress.transferStarted) || (dlProgress.syncing && !dlProgress.downloaded)
	);
	const validSourceTracks = $derived(sourceTracks.filter((tr) => Boolean(tr.id)));
	const allTracksDownloaded = $derived(
		!hasMore &&
			validSourceTracks.length > 0 &&
			validSourceTracks.some((tr) => offline.isDownloaded(tr.id)) &&
			validSourceTracks.every((tr) => offline.isDownloaded(tr.id) || offline.isUnavailable(tr.id))
	);
	const isCollectionDownloaded = $derived(
		dlProgress.downloaded || (!isDownloading && !dlBusy && allTracksDownloaded)
	);
	const renderedTracks = $derived(
		tracks.length > visibleTrackCount ? tracks.slice(0, visibleTrackCount) : tracks
	);

	$effect(() => {
		const collectionId = id;
		const visibleTracks = sourceTracks;
		const complete = !hasMore;
		if (inTauri && dlProgress.registered) {
			untrack(() => offline.observeCollection(collectionId, visibleTracks, { complete }));
		}
	});

	const totalSeconds = $derived(sourceTracks.reduce((sum, tr) => sum + (tr.duration || 0), 0));
	const isLikedPlaylist = $derived(kind === 'playlist' && normId === 'LM');
	const librarySubtitle = $derived(
		kind === 'playlist'
			? (library.playlists.find((p) => library.normId(p.id) === normId)?.subtitle ?? '')
			: ''
	);
	const fallbackOwnerName = $derived(
		cleanAuthor(librarySubtitle) || (isOwnPlaylist ? (ui.displayName.trim() || auth.name.trim()) : '')
	);

	const playlistBylineText = $derived(
		buildPlaylistMeta({
			byline, fallbackAuthor: fallbackOwnerName, isLiked: isLikedPlaylist, stats, count,
			loadedTrackCount: sourceTracks.length, totalSeconds, hasMore, locale: i18n.locale,
			formatTrackCount: (n) => tn('collection.tracks', n)
		})
	);

	const resolvedArtistHref = $derived(
		kind === 'album' && byline ? (bylineHref ?? artistHref(byline)) : bylineHref
	);

	const albumMetaSuffix = $derived(
		buildAlbumMetaSuffix({
			subtitle, stats, count, loadedTrackCount: sourceTracks.length, totalSeconds,
			locale: i18n.locale, formatTrackCount: (n) => tn('collection.tracks', n)
		})
	);

	const effectiveDescription = $derived(
		description.trim() || (isLikedPlaylist ? t('mobile.likedDescription') : '')
	);

	function goBack() {
		if (typeof history !== 'undefined' && history.length > 1) history.back();
		else void goto('/');
	}

	async function toggleDownload() {
		if (dlBusy) return;
		const request = generation;
		const collectionId = id;
		let fullTracks = sourceTracks;
		const needsAll =
			!dlProgress.downloaded &&
			!(dlProgress.downloading && dlProgress.transferStarted) &&
			!dlProgress.syncing &&
			hasMore;

		dlBusy = true;
		try {
			if (!dlProgress.registered && allTracksDownloaded) {
				const pinnedElsewhere = new Set(
					offline.collections
						.filter((c) => offline.normId(c.id) !== normId)
						.flatMap((c) => c.trackIds)
				);
				const standaloneIds = [...new Set(sourceTracks.map((tr) => tr.id))].filter(
					(tid) => !pinnedElsewhere.has(tid)
				);
				if (standaloneIds.length > 0) {
					for (const tid of standaloneIds) await offline.removeTrack(tid);
					return;
				}
			}
			if (needsAll) {
				try {
					const full = await api.playlistTracks(id);
					if (request !== generation || collectionId !== id) return;
					if (full.length === 0) throw new Error('Empty playlist response');
					onalltracksloaded?.(full);
					fullTracks = full;
				} catch {
					if (request === generation && collectionId === id) toast.show(t('toast.loadFailed'));
					return;
				}
			}
			if (request !== generation || collectionId !== id) return;
			await offline.toggleCollection({
				kind: collectionKind,
				id,
				title,
				subtitle: byline,
				hue,
				cover: effectiveCover,
				tracks: fullTracks
			});
		} finally {
			if (request === generation) dlBusy = false;
		}
	}

	async function toggleLibrarySave() {
		if (libBusy) return;
		if (inTauri && !auth.signedIn) {
			ui.mobileAccountSheetOpen = true;
			return;
		}
		const prev = savedInLibrary;
		const next = !prev;
		const targetPlId = kind === 'album' ? (audioPlaylistId ?? null) : normId;
		if (kind === 'album' && inTauri && !targetPlId) {
			toast.show(t('mobile.toast.libraryActionFailed'));
			return;
		}
		libBusy = true;
		libraryOverride = next;
		plusPop = false;
		requestAnimationFrame(() => {
			plusPop = true;
		});
		try {
			await api.saveToLibrary(targetPlId ?? id, next);
			const cacheKey = kind === 'album' ? `page:album:${id}` : `page:playlist:${normId}`;
			const cachedPage = api.getCached<PageView>(cacheKey);
			if (cachedPage) api.setCached(cacheKey, { ...cachedPage, inLibrary: next });
			if (kind === 'playlist') void library.load();
			toast.show(
				t(
					kind === 'album'
						? next
							? 'mobile.toast.albumSaved'
							: 'mobile.toast.albumRemoved'
						: next
							? 'mobile.toast.playlistSaved'
							: 'mobile.toast.playlistRemoved'
				)
			);
		} catch {
			libraryOverride = prev;
			toast.show(t('mobile.toast.libraryActionFailed'));
		} finally {
			libBusy = false;
		}
	}

	function openCollectionMenu() {
		ui.openMobileCollectionActions({
			kind: collectionKind, id, title, subtitle: byline, description, hue, mosaic, cover: effectiveCover,
			tracks: sourceTracks, bylineHref: resolvedArtistHref, isOwnPlaylist, audioPlaylistId,
			inLibrary: savedInLibrary, onToggleLibrary: isAddSongsMode ? undefined : toggleLibrarySave,
			onToggleDownload: toggleDownload
		});
	}

	function handlePlusAction() {
		if (isAddSongsMode) return ui.openMobileAddSongsToPlaylist(id, title);
		void toggleLibrarySave();
	}

	function openTileSheet(tile: Tile, e: MouseEvent) {
		e.preventDefault();
		if (tile.track) return ui.openMobileTrackActions(tile.track);
		if (tile.kind === 'album' || tile.kind === 'playlist' || tile.kind === 'artist') {
			ui.openMobileCollectionActions({
				kind: tile.kind === 'playlist' && tile.id.startsWith('MPSP') ? 'podcast' : tile.kind,
				id: tile.id, title: tile.title, subtitle: tile.subtitle, hue: tile.hue, mosaic: tile.mosaic,
				cover: tile.cover ?? null
			});
		}
	}
</script>

<div
	use:edgeBackSwipe={{ onBack: goBack }}
	class="mob-page-in relative isolate min-h-full w-full overflow-x-hidden bg-[var(--mob-bg-canvas)] pb-8 text-[var(--mob-ink-primary)]"
	data-mobile-immersive={kind}
>
	<!-- Layer 1: Full-Page Living Ambient Cover Wallpaper dissolving seamlessly behind metadata & tracklist -->
	<div
		aria-hidden="true"
		data-mobile-living-wallpaper
		class="mob-wallpaper-mask pointer-events-none absolute inset-x-0 top-0 -z-10 h-[min(100%,960px)] overflow-hidden"
	>
		{#if heroUrl && !heroFailed}
			<img
				src={heroUrl}
				alt=""
				draggable="false"
				class="mob-ambient-drift size-full scale-[1.32] object-cover blur-[64px] saturate-[1.55] opacity-48 dark:opacity-78"
			/>
		{:else}
			<div class="mob-ambient-drift size-full opacity-55 dark:opacity-80" style:background={imm.fallbackArtBg}></div>
		{/if}
		<div
			class="absolute inset-0"
			style:background={mobileDark.dark
				? `linear-gradient(180deg, hsl(${hue} 28% 8% / 0.12) 0%, hsl(${hue} 26% 8% / 0.48) 54%, var(--mob-bg-canvas) 100%)`
				: `linear-gradient(180deg, rgba(255,255,255,0.16) 0%, rgba(248,248,250,0.58) 56%, var(--mob-bg-canvas) 100%)`}
		></div>
	</div>

	<!-- Floating Translucent Overlay Topbar (< and [↓✓] [•••]) right over top edge of uncropped cover -->
	<header class="pointer-events-none absolute inset-x-0 top-0 z-30 px-3 pt-[max(0.25rem,env(safe-area-inset-top,0px))]">
		<div class="flex h-[44px] items-center justify-between">
			<button
				type="button"
				onclick={goBack}
				aria-label={t('nav.back')}
				class="mob-glass-pill pointer-events-auto grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="caret-left-bold" size={20} />
			</button>

			<div class="pointer-events-auto flex items-center gap-2">
				{#if inTauri && (sourceTracks.length > 0 || dlProgress.registered)}
					<button
						type="button"
						disabled={dlBusy}
						onclick={() => void toggleDownload()}
						aria-label={isCollectionDownloaded ? t('offline.remove') : t('mobile.collection.downloadAll')}
						aria-pressed={dlProgress.registered || isCollectionDownloaded}
						data-collection-download-btn
						data-downloaded={isCollectionDownloaded ? 'true' : 'false'}
						class={[
							'mob-glass-pill grid size-11 place-items-center rounded-full focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
							isCollectionDownloaded ? 'text-[var(--mob-accent-success)]' : 'text-[var(--mob-ink-primary)]'
						]}
					>
						{#if isCollectionDownloaded}
							<MobileStatusIcon kind="download-done" size={20} />
						{:else if isDownloading || dlBusy}
							<ProgressRing
								size={20}
								percent={dlProgress.percent}
								indeterminate={dlBusy || dlProgress.syncing || dlProgress.transferTotalCount <= 0}
								class="text-[var(--mob-accent-success)]"
							/>
						{:else}
							<MobileStatusIcon kind="download-idle" size={20} />
						{/if}
					</button>
				{/if}

				<button
					type="button"
					onclick={openCollectionMenu}
					aria-label={t('common.moreOptions')}
					aria-haspopup="menu"
					data-mobile-collection-more
					class="mob-glass-pill grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
				>
					<PhosphorIcon name="dots-three-bold" size={20} />
				</button>
			</div>
		</div>
	</header>

	<!-- Layer 2: Zero-Cropping HD Hero Stage (1:1 edge-to-edge square or natural wide aspect) with 22% bottom dissolve -->
	<div
		data-mobile-uncropped-stage={heroShape}
		class={[
			'mob-hero-bottom-melt relative z-10 w-full overflow-hidden',
			heroShape === 'wide'
				? 'min-h-[212px] max-h-[60dvh]'
				: 'aspect-square max-h-[62dvh]'
		]}
		style:aspect-ratio={heroShape === 'wide' ? `${Math.min(2.3, Math.max(1.24, heroRatio))}` : undefined}
	>
		{#if heroUrl && !heroFailed}
			<img
				src={heroUrl}
				alt=""
				draggable="false"
				use:observeHeroImg
				onload={(e) => syncHeroAspect(e.currentTarget as HTMLImageElement)}
				onerror={() => (heroFailed = true)}
				class={[
					'size-full',
					heroShape === 'wide'
						? 'object-contain object-[center_25%]'
						: heroShape === 'portrait'
							? 'object-contain object-center'
							: 'object-cover object-center [@media(max-height:500px)]:object-contain'
				]}
			/>
		{:else if mosaic && mosaic.length > 0}
			{@const hues =
				mosaic.length >= 4
					? mosaic.slice(0, 4)
					: [mosaic[0], (mosaic[1] ?? mosaic[0] + 70) % 360, (mosaic[2] ?? mosaic[0] + 160) % 360, (mosaic[3] ?? mosaic[0] + 230) % 360]}
			<div class="grid size-full grid-cols-2 grid-rows-2">
				{#each hues as h, idx (idx)}
					<div class="size-full" style:background={mosaicField(h)}></div>
				{/each}
			</div>
		{:else}
			<div class="size-full" style:background={imm.fallbackArtBg}></div>
		{/if}
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-x-0 top-0 h-20"
			style:background={mobileDark.dark
				? 'linear-gradient(180deg, rgba(8,8,12,0.38) 0%, transparent 100%)'
				: 'linear-gradient(180deg, rgba(255,255,255,0.36) 0%, transparent 100%)'}
		></div>
	</div>

	<!-- Foreground Metadata, Triptych & Tracklist floating seamlessly over the dissolved cover aura -->
	<div class="relative z-20 -mt-3">
		<div class="px-5 text-center">
			<h1 class="text-[30px] font-bold leading-[1.12] tracking-[-0.025em] text-[var(--mob-ink-primary)] break-words">
				{title}
			</h1>
			{#if kind === 'album'}
				{#if byline || albumMetaSuffix}
					<p data-collection-meta class="mt-1.5 text-[14px] font-medium text-[var(--mob-ink-secondary)]">
						{#if byline}
							{#if resolvedArtistHref}
								<a href={resolvedArtistHref} class="font-semibold text-[var(--mob-accent-crimson)] hover:underline">{byline}</a>
							{:else}
								<span class="font-semibold text-[var(--mob-ink-primary)]">{byline}</span>
							{/if}
						{/if}
						{#if byline && albumMetaSuffix}{' · '}{/if}{#if albumMetaSuffix}{albumMetaSuffix}{/if}
					</p>
				{/if}
			{:else if playlistBylineText}
				<p data-collection-meta class="mt-1.5 text-[14px] font-medium text-[var(--mob-ink-secondary)]">
					{playlistBylineText}
				</p>
			{/if}
		</div>

		<!-- Centered Optical Action Triptych: [Shuffle 46px] [Écouter 148x48] [+ 46px] -->
		<div class="mt-5 flex items-center justify-center gap-3.5 px-5">
			<button
				type="button"
				disabled={tracks.length === 0}
				onclick={onshuffle}
				aria-label={t('collection.shuffle')}
				class="mob-glass-pill grid size-[46px] shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] disabled:opacity-40 active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="shuffle-bold" size={19} />
			</button>

			<button
				type="button"
				disabled={tracks.length === 0}
				onclick={onplay}
				data-collection-play-cta
				class="flex h-[48px] w-[148px] shrink-0 items-center justify-center gap-2 rounded-full bg-[var(--mob-play-cta-bg)] text-[15px] font-bold text-[var(--mob-play-cta-ink)] shadow-md disabled:opacity-40 active:scale-95 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="play-fill" size={18} />
				<span>{t('mobile.listen')}</span>
			</button>

			<button
				type="button"
				disabled={libBusy}
				onclick={handlePlusAction}
				aria-label={isAddSongsMode
					? t('mobile.actions.addSongs')
					: savedInLibrary
						? t('mobile.actions.removeFromLibrary')
						: t('mobile.actions.addToLibrary')}
				aria-pressed={!isAddSongsMode ? savedInLibrary : undefined}
				data-collection-library-btn
				class={[
					'mob-glass-pill grid size-[46px] shrink-0 place-items-center rounded-full transition-colors disabled:opacity-50 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
					!isAddSongsMode && savedInLibrary
						? 'text-[var(--mob-accent-success)]'
						: 'text-[var(--mob-ink-primary)]',
					plusPop && 'mob-check-pop'
				]}
			>
				<PhosphorIcon name={!isAddSongsMode && savedInLibrary ? 'check-bold' : 'plus-bold'} size={19} />
			</button>
		</div>

		{#if effectiveDescription}
			<button
				type="button"
				onclick={() => (blurbExpanded = !blurbExpanded)}
				class="mt-4 block w-full px-6 text-center text-[12px] leading-relaxed text-[var(--mob-ink-secondary)]"
			>
				<span class={blurbExpanded ? '' : 'line-clamp-2'}>{effectiveDescription}</span>
			</button>
		{/if}

		<!-- Track List -->
		<div class="mt-6 space-y-6">
			{#if tracks.length > 0}
				<section class="px-3">
					<div class={kind === 'album' ? '' : 'divide-y divide-[var(--mob-border-hairline)]'}>
						{#each renderedTracks as track, i (track.id + ':' + i)}
							<MobileTrackRow
								{track}
								index={i}
								numbered={kind === 'album'}
								playlistId={kind === 'playlist' ? id : undefined}
								playlistTitle={title}
								removableFromPlaylist={isOwnPlaylist}
								onplay={() => player.play(tracks, i)}
							/>
						{/each}
					</div>
					{#if renderedTracks.length < tracks.length}
						<div bind:this={trackSentinel} class="h-6 w-full" aria-hidden="true"></div>
					{/if}
				</section>
			{:else if !hasMore}
				<div class="flex flex-col items-center gap-2 px-6 py-12 text-center">
					{#if needle}
						<p class="text-[15px] font-semibold text-[var(--mob-ink-primary)]">{t('page.noMatch', { q: needle })}</p>
					{:else if kind === 'playlist' && playlistKey(id) === 'LM'}
						<PhosphorIcon name="heart-fill" size={30} class="text-[var(--mob-ink-muted)]" />
						<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('empty.likedTitle')}</p>
						<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('empty.likedHint')}</p>
					{:else if kind === 'playlist'}
						<PhosphorIcon name="music-notes-fill" size={30} class="text-[var(--mob-ink-muted)]" />
						<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('empty.playlistTitle')}</p>
						<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('empty.playlistHint')}</p>
					{:else}
						<p class="text-[14px] text-[var(--mob-ink-secondary)]">{t('collection.mobileEmpty')}</p>
					{/if}
				</div>
			{/if}

			{#if hasMore && onloadmore}
				<div class="px-4">
					<InfiniteScroll {hasMore} loading={loadingMore} error={moreError} {onloadmore} />
				</div>
			{/if}

			{#each shelves as shelf, sIdx (shelf.title + ':' + sIdx)}
				{#if shelf.tiles.length > 0}
					<section class="space-y-3">
						<h2 class="px-4 text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">{shelf.title}</h2>
						<div class="flex gap-3 overflow-x-auto px-4 no-scrollbar">
							{#each shelf.tiles as tile, tIdx (tile.kind + ':' + tile.id + ':' + tIdx)}
								{@const href = tileHref(tile)}
								{@const round = tile.kind === 'artist'}
								<!-- svelte-ignore a11y_no_static_element_interactions -->
								<div data-mob-card oncontextmenu={(e) => openTileSheet(tile, e)} class="relative flex w-[122px] shrink-0 flex-col gap-2">
									{#if round}
										<Cover hue={tile.hue} mosaic={tile.mosaic} src={tile.cover} px={260} round class="size-[122px] rounded-full" />
									{:else}
										<MobileQuickPlayCover
											hue={tile.hue}
											mosaic={tile.mosaic}
											src={tile.cover}
											px={260}
											downloaded={offline.collectionStatus(tile.id).state === 'downloaded'}
											playLabel={t('common.playTitle', { title: tile.title })}
											onquickplay={() => void playTile(tile)}
											class="size-[122px]"
										/>
									{/if}
									<div class={['min-w-0 px-0.5', round && 'text-center']}>
										<a
											href={href ?? '#'}
											onclick={(e) => {
												if (!href) {
													e.preventDefault();
													void playTile(tile);
												}
											}}
											class="block truncate text-[13px] font-semibold text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[16px] after:content-[''] active:opacity-80"
										>
											{tile.title}
										</a>
										{#if tile.subtitle}
											<p class="mt-0.5 truncate text-[11px] text-[var(--mob-ink-secondary)]">{tile.subtitle}</p>
										{/if}
									</div>
								</div>
							{/each}
						</div>
					</section>
				{/if}
			{/each}
		</div>
	</div>
</div>

<style>
	.mob-hero-bottom-melt {
		-webkit-mask-image: linear-gradient(180deg, #000 0%, #000 78%, rgba(0, 0, 0, 0.5) 90%, transparent 100%);
		mask-image: linear-gradient(180deg, #000 0%, #000 78%, rgba(0, 0, 0, 0.5) 90%, transparent 100%);
	}
	.mob-wallpaper-mask {
		-webkit-mask-image: linear-gradient(180deg, #000 0%, #000 54%, rgba(0, 0, 0, 0.45) 80%, transparent 100%);
		mask-image: linear-gradient(180deg, #000 0%, #000 54%, rgba(0, 0, 0, 0.45) 80%, transparent 100%);
	}
	@keyframes mobAmbientDrift {
		0% {
			transform: translate3d(-2%, -1.5%, 0) scale(1.32);
		}
		100% {
			transform: translate3d(2.5%, 2%, 0) scale(1.4);
		}
	}
	.mob-ambient-drift {
		animation: mobAmbientDrift 22s ease-in-out infinite alternate;
		will-change: transform;
	}
	@media (prefers-reduced-motion: reduce) {
		.mob-ambient-drift {
			animation: none;
		}
	}
</style>
