<!--
  Seaow Music Library route shell.
  Coordinates liked-songs/browse pagination, offline auto-fallback, playlist drag-and-drop
  reordering, and mobile/desktop view switching while delegating desktop UI sections to
  `components/shared/library/` and pure geometry/data helpers to `libraryDrag.ts` & `libraryData.ts`.
-->
<script lang="ts">
	import { untrack } from 'svelte';
	import { Heart } from '#lib/icons/index.ts';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import LibraryToolbar from '#lib/components/shared/library/LibraryToolbar.svelte';
	import LibraryPlaylistsTab from '#lib/components/shared/library/LibraryPlaylistsTab.svelte';
	import LibraryDownloadsTab from '#lib/components/shared/library/LibraryDownloadsTab.svelte';
	import LibraryBrowseTab from '#lib/components/shared/library/LibraryBrowseTab.svelte';
	import MobileLibraryView from '#lib/components/mobile/views/MobileLibraryView.svelte';
	import { api, isAbort, type MoreView, type PageView } from '#lib/shared/api.ts';
	import { i18n, t, tn } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import {
		buildMobilePlaylistSheetPayload,
		LIBRARY_TABS as tabs,
		runBrowseSectionFetch,
		runLikedTracksFetch,
		sortByTitleIfNeeded
	} from '#lib/shared/libraryData.ts';
	import {
		computeAutoScrollVelocity,
		measurePlaylistGridLayout,
		resolvePlaylistHoverTargetIndex,
		type PlaylistDragState,
		type PlaylistGridLayout
	} from '#lib/shared/libraryDrag.ts';
	import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { collectionMenu } from '#lib/shared/menus.ts';
	import type { Collection, Tile, Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { inTauri, isAndroid } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const initialOfflineDownloads =
		typeof navigator !== 'undefined' &&
		!navigator.onLine &&
		(offline.tracks.length > 0 || offline.collections.length > 0);
	let tab = $state<string>(
		initialOfflineDownloads ? 'downloads' : ui.mobile ? ui.libraryTab || 'playlists' : 'playlists'
	);
	let sort = $state<'recent' | 'alphabetical'>('recent');
	let mobileSignedIn = $state(false);
	let profilesLoading = $state(false);

	// Liked songs (Titres) cache & loading
	const cachedLiked = api.getCached<PageView>('page:playlist:LM');
	let likedTracks = $state.raw<Track[]>(cachedLiked ? membership.reconcile('LM', cachedLiked.tracks, 'newest-first') : []);
	let orderedLikedTracks = $state.raw<Track[]>([]);
	const playableLikedTracks = $derived(orderedLikedTracks.length > 0 ? orderedLikedTracks : likedTracks);
	let likedContinuation = $state<string | null>(cachedLiked?.continuation ?? null);
	let likedLoading = $state(false);
	let likedError = $state(false);
	let loadingMoreTracks = $state(false);
	let moreTracksError = $state(false);
	let likedAttempt = $state(0);
	let likedMoreController: AbortController | null = null;
	const likedDlProgress = $derived(offline.getCollectionProgress('LM', likedTracks));
	$effect(() => {
		const visibleTracks = likedTracks;
		const complete = !likedContinuation && !likedLoading && !likedError;
		if (inTauri && likedDlProgress.registered) {
			untrack(() => offline.observeCollection('LM', visibleTracks, { complete }));
		}
	});
	let loadingLikedDownload = $state(false);
	const downloadingLikedCollection = $derived(
		Boolean(
			(likedDlProgress.downloading && likedDlProgress.transferStarted) ||
				(likedDlProgress.syncing && !likedDlProgress.downloaded)
		)
	);
	const preparingLikedDownload = $derived(loadingLikedDownload && !downloadingLikedCollection && !likedDlProgress.downloaded);
	const likedDownloadAction = $derived(
		likedDlProgress.downloaded
			? t('offline.remove')
			: downloadingLikedCollection
				? t('offline.cancelDownload')
				: preparingLikedDownload
					? t('offline.preparingDownload')
					: t('offline.download')
	);
	const likedDownloadHint = $derived(
		likedDlProgress.reusedCount > 0 ? tn('offline.reusedTracks', likedDlProgress.reusedCount) : undefined
	);

	async function handleLikedDownload() {
		if (loadingLikedDownload) return;
		loadingLikedDownload = true;
		try {
			await offline.toggleCollection({
				id: 'LM', kind: 'playlist', title: t('library.liked'), subtitle: '', hue: 310, cover: null,
				// The native downloader resolves the complete list when pagination is still pending.
				tracks: likedContinuation ? undefined : likedTracks
			});
		} finally {
			loadingLikedDownload = false;
		}
	}

	let orderedDownloadedTracks = $state.raw<Track[]>([]);

	let seenEdit = untrack(() => membership.last?.seq ?? 0);
	$effect(() => {
		const edit = membership.last;
		if (!edit || edit.seq <= seenEdit) return;
		seenEdit = edit.seq;
		if (playlistKey(edit.playlist) === 'LM') {
			if (edit.add) {
				if (!likedTracks.some((x) => x.id === edit.track.id)) likedTracks = [edit.track, ...likedTracks];
			} else {
				likedTracks = likedTracks.filter((x) => x.id !== edit.track.id);
			}
		}
	});

	// Browse cache per section
	let browseData = $state.raw<Record<string, { view: MoreView; tiles: Tile[] }>>({});
	let browseLoading = $state(false);
	let browseError = $state(false);
	let loadingMoreBrowse = $state(false);
	let moreBrowseError = $state(false);
	let browseAttempt = $state(0);
	let browseMoreController: AbortController | null = null;

	const activeTab = $derived(tabs.find((item) => item.id === tab));
	const currentSection = $derived(activeTab?.section);

	function uniqueTiles(tiles: Tile[]): Tile[] {
		const seen = new Set<string>();
		return tiles.filter((tile) => {
			const key = `${tile.kind}:${tile.kind === 'playlist' ? playlistKey(tile.id) : tile.id}`;
			if (seen.has(key)) return false;
			seen.add(key);
			return true;
		});
	}

	function uniqueTracks(tracks: Track[]): Track[] {
		const seen = new Set<string>();
		return tracks.filter((track) => {
			if (seen.has(track.id)) return false;
			seen.add(track.id);
			return true;
		});
	}

	// Pagination belongs to the visible tab and must not update a later page/account.
	$effect(() => {
		void tab;
		moreTracksError = false;
		moreBrowseError = false;
		return () => {
			likedMoreController?.abort(); likedMoreController = null;
			browseMoreController?.abort(); browseMoreController = null;
			loadingMoreTracks = false; loadingMoreBrowse = false;
		};
	});

	// Load liked songs when Titres tab is selected
	$effect(() => {
		void likedAttempt;
		if (tab !== 'tracks' || (ui.mobile && !mobileSignedIn)) return;
		return untrack(() => {
			const cached = api.getCached<PageView>('page:playlist:LM');
			if (cached && likedTracks.length === 0) {
				const rec = membership.reconcile('LM', cached.tracks, 'newest-first');
				membership.seed('LM', rec.map((tr) => tr.id));
				likedTracks = rec; likedContinuation = cached.continuation;
			}
			if (likedTracks.length > 0 && !likedContinuation && !likedError) return;

			const ctl = new AbortController();
			if (likedTracks.length === 0) likedLoading = true;
			likedError = false;
			runLikedTracksFetch({
				signal: ctl.signal, api, membership, offline, isAbort,
				hasExisting: () => likedTracks.length > 0,
				onFirstPage: (tracks, cont) => { likedTracks = tracks; likedContinuation = cont; },
				onFullPage: (tracks) => { likedTracks = tracks; likedContinuation = null; },
				onLoadingMore: (v) => { loadingMoreTracks = v; },
				onMoreError: () => { moreTracksError = true; },
				onError: () => { likedError = true; },
				onDone: () => { likedLoading = false; }
			});
			return () => { ctl.abort(); likedLoading = false; loadingMoreTracks = false; };
		});
	});

	// Load section (albums, artists, profiles, podcasts) when tab is selected
	$effect(() => {
		void browseAttempt;
		const sec = currentSection;
		if (!sec || (ui.mobile && !mobileSignedIn)) return;
		return untrack(() => {
			const cached = api.getCached<MoreView>('browse:' + sec);
			if (cached && !browseData[sec]) {
				browseData = { ...browseData, [sec]: { view: cached, tiles: uniqueTiles(cached.shelves.flatMap((s) => s.tiles)) } };
			}
			if (browseData[sec] && !browseError) return;

			const ctl = new AbortController();
			if (!browseData[sec]) browseLoading = true;
			browseError = false;
			runBrowseSectionFetch({
				section: sec, signal: ctl.signal, browse: (s, sig) => api.browse(s, sig), isAbort, uniqueTiles,
				onData: (view, tiles) => { browseData = { ...browseData, [sec]: { view, tiles } }; },
				onError: () => { if (!browseData[sec]) browseError = true; },
				onDone: () => { browseLoading = false; }
			});
			return () => { ctl.abort(); browseLoading = false; };
		});
	});

	async function loadMoreTracks() {
		if (!likedContinuation || loadingMoreTracks) return;
		const token = likedContinuation;
		const ctl = new AbortController();
		likedMoreController = ctl;
		loadingMoreTracks = true;
		moreTracksError = false;
		try {
			const res = await api.more(token, ctl.signal);
			if (ctl.signal.aborted || likedContinuation !== token) return;
			const seen = new Set(likedTracks.map((track) => track.id));
			const extra = res.tracks.filter((track) => {
				if (seen.has(track.id)) return false;
				seen.add(track.id);
				return true;
			});
			likedTracks = membership.reconcile('LM', [...likedTracks, ...extra], 'newest-first');
			membership.seed('LM', likedTracks.map((track) => track.id));
			likedContinuation = res.continuation;
			moreTracksError = res.continuation === token;
			const current = api.getCached<PageView>('page:playlist:LM');
			if (current) api.setCached('page:playlist:LM', { ...current, tracks: likedTracks, continuation: likedContinuation });
		} catch (e) {
			if (!ctl.signal.aborted && !isAbort(e)) {
				moreTracksError = true;
				console.warn('Failed to load more tracks:', e);
			}
		} finally {
			if (likedMoreController === ctl) {
				likedMoreController = null;
				loadingMoreTracks = false;
			}
		}
	}

	async function loadMoreBrowse() {
		const sec = currentSection;
		if (!sec || !browseData[sec]?.view.continuation || loadingMoreBrowse) return;
		const previous = browseData[sec];
		const token = previous.view.continuation!;
		const ctl = new AbortController();
		browseMoreController = ctl;
		loadingMoreBrowse = true;
		moreBrowseError = false;
		try {
			const res = await api.more(token, ctl.signal);
			if (ctl.signal.aborted || browseData[sec] !== previous) return;
			const updatedTiles = uniqueTiles([...previous.tiles, ...res.shelves.flatMap((s) => s.tiles)]);
			const updatedView = {
				...res,
				tracks: uniqueTracks([...previous.view.tracks, ...res.tracks]),
				shelves: [...previous.view.shelves, ...res.shelves]
			};
			browseData = { ...browseData, [sec]: { view: updatedView, tiles: updatedTiles } };
			moreBrowseError = res.continuation === token;
			api.setCached('browse:' + sec, updatedView);
		} catch (e) {
			if (!ctl.signal.aborted && !isAbort(e)) {
				moreBrowseError = true;
				console.warn('Failed to load more items:', e);
			}
		} finally {
			if (browseMoreController === ctl) {
				browseMoreController = null;
				loadingMoreBrowse = false;
			}
		}
	}

	const collator = $derived(new Intl.Collator(i18n.locale, { numeric: true, sensitivity: 'base' }));
	const sortedPlaylists = $derived(sortByTitleIfNeeded(library.shown, sort, collator));
	const activeBrowseTiles = $derived(currentSection ? (browseData[currentSection]?.tiles ?? []) : []);
	const activeBrowseTracks = $derived.by(() => {
		if (!currentSection) return [];
		const v = browseData[currentSection]?.view;
		return v ? uniqueTracks([...v.tracks, ...v.shelves.flatMap((s) => s.tracks ?? [])]) : [];
	});
	const sortedBrowseTiles = $derived(sortByTitleIfNeeded(activeBrowseTiles, sort, collator));
	const sortedDownloadedCollections = $derived(sortByTitleIfNeeded(offline.collections, sort, collator));
	const downloadedTrackList = $derived(offline.tracks.map((item) => item.track));
	const playableDownloadedTracks = $derived(orderedDownloadedTracks.length > 0 ? orderedDownloadedTracks : downloadedTrackList);

	// Sync external mobile library tab switches while preserving offline auto-open on Téléchargés (including async offline.init())
	let appliedInitialOffline = false;
	let userPickedTab = false;
	$effect(() => {
		if (!ui.mobile) return;
		const isOfflineWithDownloads =
			typeof navigator !== 'undefined' &&
			!navigator.onLine &&
			(offline.tracks.length > 0 || offline.collections.length > 0);
		if (isOfflineWithDownloads && !appliedInitialOffline && !userPickedTab) {
			appliedInitialOffline = true;
			if (ui.libraryTab !== 'downloads') ui.libraryTab = 'downloads';
			tab = 'downloads';
			return;
		}
		if (tab === 'profiles') { tab = 'artists'; ui.libraryTab = 'artists'; }
		else if (tab === 'podcasts' || tab === 'all') { tab = 'playlists'; ui.libraryTab = 'playlists'; }
		const requested = ui.libraryTab;
		if (requested && requested !== tab) tab = requested;
	});

	// On Mobile, Artists merges Profiles cleanly so the library has no separate Profils tab
	$effect(() => {
		if (!ui.mobile || tab !== 'artists' || !mobileSignedIn) { profilesLoading = false; return; }
		return untrack(() => {
			if (browseData['library_profiles']) { profilesLoading = false; return; }
			const cached = api.getCached<MoreView>('browse:library_profiles');
			if (cached) {
				browseData = { ...browseData, library_profiles: { view: cached, tiles: uniqueTiles(cached.shelves.flatMap((s) => s.tiles)) } };
				profilesLoading = false;
				return;
			}
			const ctl = new AbortController();
			profilesLoading = true;
			runBrowseSectionFetch({
				section: 'library_profiles', signal: ctl.signal, browse: (s, sig) => api.browse(s, sig), isAbort, uniqueTiles,
				onData: (view, tiles) => { browseData = { ...browseData, library_profiles: { view, tiles } }; },
				onError: () => {},
				onDone: () => { profilesLoading = false; }
			});
			return () => { ctl.abort(); profilesLoading = false; };
		});
	});

	const mobileAlbumTiles = $derived(sortByTitleIfNeeded(browseData['library_albums']?.tiles ?? [], sort, collator));
	const mobileArtistTiles = $derived(
		sortByTitleIfNeeded(
			uniqueTiles([...(browseData['library_artists']?.tiles ?? []), ...(browseData['library_profiles']?.tiles ?? [])]),
			sort,
			collator
		)
	);

	function selectMobileTab(next: 'playlists' | 'tracks' | 'downloads' | 'albums' | 'artists') {
		userPickedTab = true;
		appliedInitialOffline = true;
		ui.libraryTab = next;
		tab = next;
	}

	function openMobilePlaylistSheet(pl: Collection) {
		ui.openMobileCollectionActions(
			buildMobilePlaylistSheetPayload(pl, (id) => library.normId(id), (id) => library.customCover(id), t('library.liked'))
		);
	}

	function playlistMenu(e: MouseEvent, pl: Collection) {
		e.stopPropagation();
		if (ui.mobile) {
			e.preventDefault();
			openMobilePlaylistSheet(pl);
			return;
		}
		menu.openAt(collectionMenu(pl), e);
	}

	// --- Long-press / Pointer Drag-and-Drop for Playlists ---
	const HOLD_MS = 180;
	let playlistGridEl = $state<HTMLElement | null>(null);
	let ghostEl: HTMLElement | null = null;
	let ghostOffsetX = 0;
	let ghostOffsetY = 0;
	let ghostPointerX = 0;
	let ghostPointerY = 0;
	let drag = $state.raw<PlaylistDragState | null>(null);
	let suppressClick = false;
	let cleanupPointerDrag: (() => void) | null = null;

	function mountGhost(node: HTMLElement) {
		document.body.appendChild(node);
		ghostEl = node;
		node.style.transform = `translate3d(${ghostPointerX - ghostOffsetX}px, ${ghostPointerY - ghostOffsetY}px, 0) scale(1.03)`;
		return {
			destroy() {
				if (ghostEl === node) ghostEl = null;
				node.remove();
			}
		};
	}

	function findScrollParent(node: HTMLElement | null): HTMLElement | null {
		let cur = node?.parentElement ?? null;
		while (cur) {
			if (
				cur.classList.contains('overflow-y-auto') ||
				cur.classList.contains('overflow-y-scroll') ||
				cur.classList.contains('gpu-scroll')
			) {
				return cur;
			}
			const oy = getComputedStyle(cur).overflowY;
			if (oy === 'auto' || oy === 'scroll') return cur;
			cur = cur.parentElement;
		}
		return null;
	}

	$effect(() => () => { cleanupPointerDrag?.(); });

	function startPlaylistHold(e: PointerEvent, pl: Collection) {
		if (isAndroid && !e.isPrimary) return;
		if (e.pointerType === 'mouse' && e.button !== 0) return;
		const target = e.target as HTMLElement | null;
		if (target?.closest('button')) return;

		cleanupPointerDrag?.();

		const cardEl = e.currentTarget as HTMLElement;
		const scrollParent = findScrollParent(cardEl);
		const startX = e.clientX;
		const startY = e.clientY;
		let lastX = startX;
		let lastY = startY;
		let offsetX = 0;
		let offsetY = 0;
		let cardWidth = 0;
		let cardHeight = 0;
		let currentScrollTop = 0;
		let layout: PlaylistGridLayout | null = null;
		const isTouch = e.pointerType !== 'mouse';
		let hasMoved = !isTouch;
		let holdTimer: ReturnType<typeof setTimeout> | null = null;
		let scrollRaf = 0;
		let scrollVel = 0;

		function measureLayout() {
			if (!playlistGridEl) return;
			layout = measurePlaylistGridLayout(playlistGridEl, scrollParent);
			currentScrollTop = layout.startScrollTop;
		}

		function tickScroll() {
			if (!drag || !scrollParent || scrollVel === 0) { scrollRaf = 0; return; }
			const prev = scrollParent.scrollTop;
			scrollParent.scrollTop += scrollVel;
			const next = scrollParent.scrollTop;
			if (next !== prev) {
				currentScrollTop = next;
				updateHoveredPlaylist(lastX, lastY);
				scrollRaf = requestAnimationFrame(tickScroll);
			} else {
				scrollRaf = 0;
			}
		}

		function updateAutoScroll(clientY: number) {
			if (!scrollParent || !layout?.scrollRect) return;
			scrollVel = computeAutoScrollVelocity(clientY, layout.scrollRect, scrollParent);
			if (scrollVel !== 0 && !scrollRaf) scrollRaf = requestAnimationFrame(tickScroll);
		}

		function updateHoveredPlaylist(clientX: number, clientY: number) {
			if (!drag || !layout || layout.slots.length < 2) return;
			const shown = library.shown;
			const targetIdx = resolvePlaylistHoverTargetIndex({
				dragId: drag.id, shown, layout, currentScrollTop, clientX, clientY, offsetX, offsetY, cardWidth, cardHeight
			});
			if (targetIdx < 0) return;
			const targetPl = shown[targetIdx];
			if (!targetPl || targetPl.id === drag.id) return;
			const fullTo = library.playlists.findIndex((p) => p.id === targetPl.id);
			if (fullTo >= 0) { hasMoved = true; library.move(drag.id, fullTo); }
		}

		function onTouchMoveNonPassive(te: TouchEvent) { if (drag && te.cancelable) te.preventDefault(); }
		function onScrollSync() { if (scrollParent) currentScrollTop = scrollParent.scrollTop; }

		function activateDrag(cx: number, cy: number) {
			holdTimer = null;
			if (sort !== 'recent') { library.setVisualOrder(sortedPlaylists); sort = 'recent'; }
			const rect = cardEl.getBoundingClientRect();
			cardWidth = rect.width; cardHeight = rect.height;
			offsetX = Math.max(0, Math.min(cardWidth, startX - rect.left));
			offsetY = Math.max(0, Math.min(cardHeight, startY - rect.top));
			ghostOffsetX = offsetX; ghostOffsetY = offsetY; ghostPointerX = cx; ghostPointerY = cy;

			measureLayout();
			scrollParent?.addEventListener('scroll', onScrollSync, { passive: true });
			window.addEventListener('resize', measureLayout);

			hasMoved = !isTouch;
			drag = { id: pl.id, pl, width: cardWidth, initialX: cx - offsetX, initialY: cy - offsetY };
			if (isTouch && typeof navigator !== 'undefined' && navigator.vibrate) {
				try { navigator.vibrate(18); } catch {}
			}
		}

		if (isTouch) {
			holdTimer = setTimeout(() => { activateDrag(lastX, lastY); }, HOLD_MS);
			window.addEventListener('touchmove', onTouchMoveNonPassive, { passive: false });
		}

		function onMove(ev: PointerEvent) {
			if (isAndroid && ev.pointerId !== e.pointerId) return;
			lastX = ev.clientX; lastY = ev.clientY;
			ghostPointerX = lastX; ghostPointerY = lastY;
			const dist = Math.hypot(lastX - startX, lastY - startY);

			if (!drag) {
				if (isTouch) { if (dist > 12) cleanup(); }
				else if (dist > 5) { activateDrag(lastX, lastY); updateHoveredPlaylist(lastX, lastY); }
				return;
			}

			if (ev.cancelable) ev.preventDefault();
			if (ghostEl) ghostEl.style.transform = `translate3d(${lastX - offsetX}px, ${lastY - offsetY}px, 0) scale(1.03)`;
			if (dist > 8) hasMoved = true;
			updateHoveredPlaylist(lastX, lastY);
			updateAutoScroll(lastY);
		}

		function onEnd(ev: PointerEvent) {
			if (isAndroid && ev.pointerId !== e.pointerId) return;
			const [active, moved, endX, endY] = [drag, hasMoved, lastX, lastY];
			cleanup();
			if (active) {
				suppressClick = true;
				setTimeout(() => { suppressClick = false; }, 250);
				if (moved) library.save();
				else if (isTouch && (!isAndroid || ev.type !== 'pointercancel')) {
					if (ui.mobile) openMobilePlaylistSheet(active.pl);
					else menu.openAt(collectionMenu(active.pl), { clientX: endX, clientY: endY } as MouseEvent);
				}
			}
		}

		function cleanup() {
			if (holdTimer !== null) { clearTimeout(holdTimer); holdTimer = null; }
			if (scrollRaf) { cancelAnimationFrame(scrollRaf); scrollRaf = 0; }
			scrollVel = 0; drag = null;
			scrollParent?.removeEventListener('scroll', onScrollSync);
			window.removeEventListener('resize', measureLayout);
			window.removeEventListener('pointermove', onMove);
			window.removeEventListener('pointerup', onEnd);
			window.removeEventListener('pointercancel', onEnd);
			window.removeEventListener('touchmove', onTouchMoveNonPassive);
			cleanupPointerDrag = null;
		}

		cleanupPointerDrag = cleanup;
		window.addEventListener('pointermove', onMove);
		window.addEventListener('pointerup', onEnd);
		window.addEventListener('pointercancel', onEnd);
	}

	function handlePlaylistClickCapture(e: MouseEvent) {
		if (suppressClick || drag) { e.preventDefault(); e.stopPropagation(); suppressClick = false; }
	}

	function handlePlaylistContextMenu(e: MouseEvent, pl: Collection) {
		if (drag || cleanupPointerDrag) { e.preventDefault(); e.stopPropagation(); return; }
		playlistMenu(e, pl);
	}
</script>

{#if ui.mobile}
	<MobileLibraryView
		{tab}
		{sort}
		{sortedPlaylists}
		{likedTracks}
		{likedLoading}
		{likedError}
		likedHasMore={Boolean(likedContinuation)}
		{loadingMoreTracks}
		{moreTracksError}
		albumTiles={mobileAlbumTiles}
		artistTiles={mobileArtistTiles}
		browseLoading={browseLoading || (tab === 'artists' && profilesLoading)}
		{browseError}
		browseHasMore={Boolean(currentSection && browseData[currentSection]?.view.continuation)}
		{loadingMoreBrowse}
		{moreBrowseError}
		dragId={drag?.id ?? null}
		bind:playlistGridEl
		onselecttab={selectMobileTab}
		ontogglesort={() => (sort = sort === 'recent' ? 'alphabetical' : 'recent')}
		onretryTracks={() => likedAttempt++}
		onloadMoreTracks={loadMoreTracks}
		onretryBrowse={() => browseAttempt++}
		onloadMoreBrowse={loadMoreBrowse}
		onPlaylistPointerDown={startPlaylistHold}
		onPlaylistClickCapture={handlePlaylistClickCapture}
		onPlaylistContextMenu={handlePlaylistContextMenu}
		onauthstate={(signedIn) => (mobileSignedIn = signedIn)}
	/>
	{#if drag}
		<div
			use:mountGhost
			style="width: {drag.width}px; transform: translate3d({drag.initialX}px, {drag.initialY}px, 0) scale(1.03);"
			class="pointer-events-none fixed top-0 left-0 z-[200] origin-center rounded-[18px] border border-[var(--mob-accent-crimson)]/40 bg-[var(--mob-bg-canvas)] p-2 text-[var(--mob-ink-primary)] shadow-2xl will-change-transform"
		>
			<Cover
				hue={drag.pl.hue}
				mosaic={drag.pl.mosaic}
				src={library.customCover(drag.pl.id) ?? drag.pl.cover}
				px={220}
				class="aspect-square w-full rounded-[14px]"
			/>
			<span class="mt-2 block w-full truncate px-1 text-left text-[13px] font-semibold text-[var(--mob-ink-primary)]">
				{drag.pl.title}
			</span>
		</div>
	{/if}
{:else}
	<LibraryToolbar
		{tabs}
		bind:tab
		bind:sort
		likedTracksCount={likedTracks.length}
		{playableLikedTracks}
		{loadingLikedDownload}
		{downloadingLikedCollection}
		{preparingLikedDownload}
		{likedDlProgress}
		{likedDownloadAction}
		{likedDownloadHint}
		downloadedTracksCount={downloadedTrackList.length}
		{playableDownloadedTracks}
		onlikeddownload={handleLikedDownload}
	/>

	{#if tab === 'playlists'}
		<LibraryPlaylistsTab
			{sortedPlaylists}
			{drag}
			bind:playlistGridEl
			{mountGhost}
			onPlaylistPointerDown={startPlaylistHold}
			onPlaylistClickCapture={handlePlaylistClickCapture}
			onPlaylistContextMenu={handlePlaylistContextMenu}
			onPlaylistMenu={playlistMenu}
		/>
	{:else if tab === 'tracks'}
		{#if likedLoading && likedTracks.length === 0}
			<PageState status="loading" onretry={() => {}} />
		{:else if likedError && likedTracks.length === 0}
			<PageState status="error" onretry={() => likedAttempt++} />
		{:else if likedTracks.length === 0 && !likedContinuation}
			<EmptyState title={t('empty.likedTitle')} description={t('empty.likedHint')}>
				{#snippet icon()}<Heart size={24} />{/snippet}
				{#snippet action()}<Button href="/explore">{t('nav.explore')}</Button>{/snippet}
			</EmptyState>
		{:else}
			<TrackList tracks={likedTracks} showAlbum showArt added="newest-first" toolbar warm={1} bind:ordered={orderedLikedTracks} />
			<InfiniteScroll hasMore={Boolean(likedContinuation)} loading={loadingMoreTracks} error={moreTracksError} onloadmore={loadMoreTracks} />
		{/if}
	{:else if tab === 'downloads'}
		<LibraryDownloadsTab
			{sortedDownloadedCollections}
			{downloadedTrackList}
			bind:orderedDownloadedTracks
		/>
	{:else}
		<LibraryBrowseTab
			{tab}
			hasSection={Boolean(currentSection)}
			{browseLoading}
			{browseError}
			{activeBrowseTiles}
			{sortedBrowseTiles}
			{activeBrowseTracks}
			hasMore={Boolean(currentSection && browseData[currentSection]?.view.continuation)}
			{loadingMoreBrowse}
			{moreBrowseError}
			onretry={() => browseAttempt++}
			onloadmore={loadMoreBrowse}
		/>
	{/if}
{/if}
