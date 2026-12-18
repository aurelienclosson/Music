<!--
  Playlist & Podcast collection route (`/playlist/[id]`): delegates mobile (< 768px or height < 500px)
  to MobileCollectionView and renders the Desktop v3 full-bleed atmospheric header + borderless
  editorial track table (`# / TITRE / ALBUM / DURÉE` — Penpot N03 v3) with dock clearance.
-->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onMount, untrack } from 'svelte';
	import { api } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import CollectionHeader from '#lib/components/shared/navigation/CollectionHeader.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import { Heart, ListMusic, MicVocal, Search, X } from '#lib/icons/index.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { PageLoader } from '#lib/shared/page.svelte.ts';
	import { player, shuffle } from '#lib/shared/player.svelte.ts';
	import { filterRank, pageSearch } from '#lib/shared/search.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import MobileCollectionView from '#lib/components/mobile/views/MobileCollectionView.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';

	const id = $derived(page.params.id ?? '');
	const loader = new PageLoader('playlist', page.params.id);
	let attempt = $state(0);
	let prevEpoch = untrack(() => auth.epoch);
	$effect(() => {
		void attempt;
		const epoch = auth.epoch;
		if (epoch !== prevEpoch) {
			prevEpoch = epoch;
			loader.view = null;
			loader.status = 'loading';
		}
		orderedTracks = [];
		autoLoadAttemptedFor = '';
		allTracksError = false;
		const dispose = loader.load('playlist', id);
		return () => {
			dispose();
			allTracksInFlight?.controller.abort();
			allTracksInFlight = null;
			loadingAll = false;
		};
	});

	let seen = untrack(() => membership.last?.seq ?? 0);
	$effect(() => {
		const edit = membership.last;
		if (!edit || edit.seq <= seen) return;
		seen = edit.seq;
		if (playlistKey(edit.playlist) === playlistKey(id)) loader.applyEdit(edit.add, edit.track);
	});

	$effect(() => pageSearch.use('playlist:' + id, t('playlist.fallback')));

	const v = $derived(loader.view);

	$effect(() => {
		const cover = v?.cover;
		if (v) untrack(() => library.setServerCover(id, cover));
	});

	onMount(() => {
		const handleCoverUpdate = (e: Event) => {
			const detail = (e as CustomEvent<{ id: string; cover: string | null }>).detail;
			if (detail && library.normId(detail.id) === library.normId(id) && loader.view) {
				loader.view = { ...loader.view, cover: detail.cover ?? null };
			}
		};
		const handlePlaylistUpdate = (e: Event) => {
			const detail = (e as CustomEvent<{ id: string; title?: string; description?: string }>).detail;
			if (detail && library.normId(detail.id) === library.normId(id) && loader.view) {
				loader.view = {
					...loader.view,
					...(detail.title !== undefined ? { title: detail.title } : {}),
					...(detail.description !== undefined ? { description: detail.description } : {})
				};
				api.setCached(`page:playlist:${playlistKey(id)}`, loader.view);
			}
		};
		window.addEventListener('seaow:cover-updated', handleCoverUpdate);
		window.addEventListener('seaow:playlist-updated', handlePlaylistUpdate);
		return () => {
			window.removeEventListener('seaow:cover-updated', handleCoverUpdate);
			window.removeEventListener('seaow:playlist-updated', handlePlaylistUpdate);
		};
	});

	const needle = $derived(pageSearch.query.trim());
	const addedOrder = $derived<'newest-first' | 'oldest-first'>(
		playlistKey(v?.id ?? id) === 'LM' ? 'newest-first' : (v?.addedOrder ?? 'newest-first')
	);

	let sorting = $state(false);
	let loadingAll = $state(false);
	let allTracksError = $state(false);
	let orderedTracks = $state.raw<Track[]>([]);
	let allTracksInFlight: { id: string; epoch: number; controller: AbortController; promise: Promise<Track[]> } | null = null;
	let autoLoadAttemptedFor = '';

	const defaultOrdered = $derived(
		addedOrder === 'oldest-first' ? [...(v?.tracks ?? [])].reverse() : (v?.tracks ?? [])
	);
	const shown = $derived(filterRank(v?.tracks ?? [], needle, (tr) => [tr.title, tr.artist, tr.album]));
	const playableTracks = $derived(orderedTracks.length > 0 ? orderedTracks : needle ? shown : defaultOrdered);

	async function ensureAllLoaded(fallbackToMore = false): Promise<Track[]> {
		const targetId = playlistKey(id);
		const targetView = v;
		const epoch = auth.epoch;
		if (!targetView || playlistKey(targetView.id) !== targetId) return [];
		if (!targetView.continuation) return targetView.tracks;
		if (allTracksInFlight?.id === targetId && allTracksInFlight.epoch === epoch) return allTracksInFlight.promise;

		allTracksInFlight?.controller.abort();
		loadingAll = true;
		allTracksError = false;
		const controller = new AbortController();
		const stale = () => controller.signal.aborted || playlistKey(id) !== targetId || auth.epoch !== epoch;
		const promise = (async () => {
			try {
				const raw = await api.playlistTracks(targetId, controller.signal);
				if (stale()) return [];
				const all = membership.reconcile(targetId, raw, targetView.addedOrder);
				membership.seed(targetId, all.map((tr) => tr.id));
				if (!stale() && loader.view && playlistKey(loader.view.id) === targetId) {
					loader.view = { ...loader.view, tracks: all, continuation: null };
					api.setCached(`page:playlist:${targetId}`, loader.view);
					return all;
				}
			} catch (e) {
				if (controller.signal.aborted || auth.epoch !== epoch) return [];
				console.warn('Failed to load full playlist tracks:', e);
				if (playlistKey(id) === targetId) allTracksError = true;
				if (fallbackToMore && !stale() && !loader.loadingMore) {
					const previousContinuation = loader.view?.continuation;
					await loader.more();
					if (!stale()) {
						allTracksError = loader.view?.continuation === previousContinuation;
					}
				}
			} finally {
				if (allTracksInFlight?.controller === controller) {
					loadingAll = false;
					allTracksInFlight = null;
				}
			}
			return !stale() ? (loader.view?.tracks ?? []) : [];
		})();

		allTracksInFlight = { id: targetId, epoch, controller, promise };
		return promise;
	}

	function handleShuffle() {
		const tracks = playableTracks;
		if (tracks.length === 0) return;
		player.playShuffled(tracks);
	}

	function handlePlay() {
		const tracks = playableTracks;
		if (tracks.length === 0) return;
		player.shuffle = false;
		player.play(tracks, 0);
	}

	$effect(() => {
		const cont = v?.continuation;
		const viewId = v ? playlistKey(v.id) : '';
		if (cont && viewId && autoLoadAttemptedFor !== viewId) {
			autoLoadAttemptedFor = viewId;
			untrack(() => void ensureAllLoaded(false));
		}
	});

	$effect(() => {
		const curId = player.current?.id;
		const hasCont = Boolean(v?.continuation);
		const shuffleEnabled = player.shuffle;
		if (curId && hasCont) {
			untrack(() => {
				if (!v?.continuation || !v.tracks.some((tr) => tr.id === curId)) return;
				const expected = defaultOrdered;
				if (needle || player.queue.length !== expected.length) return;
				const queuedIds = player.queue.map((track) => track.id);
				const expectedIds = expected.map((track) => track.id);
				if (shuffleEnabled) {
					queuedIds.sort();
					expectedIds.sort();
				}
				const sameQueue = shuffleEnabled
					? queuedIds.every((trackId, index) => trackId === expectedIds[index])
					: expectedIds.some((_, offset) =>
							queuedIds.every((trackId, index) => trackId === expectedIds[(index + offset) % expectedIds.length])
						);
				if (!sameQueue) return;
				const queueVersion = player.queueVersion;
				const targetId = playlistKey(id);
				const epoch = auth.epoch;
				const order = addedOrder;
				const prevLen = v.tracks.length;
				void ensureAllLoaded(false).then((all) => {
					if (
						auth.epoch === epoch &&
						all.length > prevLen &&
						playlistKey(id) === targetId &&
						player.queueVersion === queueVersion &&
						player.current?.id === curId
					) {
						const fullOrdered = order === 'oldest-first' ? [...all].reverse() : all;
						player.setOriginalQueue(fullOrdered);
						if (player.shuffle) {
							const curIdx = fullOrdered.findIndex((tr) => tr.id === curId);
							const rest = curIdx >= 0 ? fullOrdered.filter((_, i) => i !== curIdx) : fullOrdered;
							player.setQueue([player.current!, ...shuffle(rest)], 0);
						} else {
							const curIdx = fullOrdered.findIndex((tr) => tr.id === curId);
							player.setQueue(fullOrdered, curIdx >= 0 ? curIdx : player.index);
						}
					}
				});
			});
		}
	});
</script>

{#if loader.status === 'ready' && v}
	{#if ui.mobile}
		<MobileCollectionView
			kind="playlist"
			id={v.id}
			title={v.title}
			byline={v.byline}
			subtitle={v.subtitle}
			stats={v.stats}
			description={v.description}
			hue={v.hue}
			mosaic={v.mosaic}
			cover={v.cover}
			inLibrary={v.inLibrary}
			tracks={playableTracks}
			allTracks={defaultOrdered}
			count={v.count}
			{needle}
			hasMore={Boolean(v.continuation)}
			loadingMore={loader.loadingMore || loadingAll}
			moreError={allTracksError}
			onplay={handlePlay}
			onshuffle={handleShuffle}
			onloadmore={() => void ensureAllLoaded(true)}
			onalltracksloaded={(raw) => {
				const all = membership.reconcile(id, raw, v?.addedOrder);
				if (loader.view && playlistKey(loader.view.id) === playlistKey(id)) {
					loader.view = { ...loader.view, tracks: all, continuation: null };
					api.setCached(`page:playlist:${playlistKey(id)}`, loader.view);
				}
			}}
		/>
	{:else}
		<div class="min-w-0 pb-24">
			<CollectionHeader
				id={v.id}
				kind={v.id.startsWith('MPSP') ? t('kind.podcast') : t('kind.playlist')}
				title={v.title}
				byline={v.byline}
				hue={v.hue}
				mosaic={v.mosaic}
				cover={v.cover}
				tracks={isAndroid ? (needle ? defaultOrdered : playableTracks) : defaultOrdered}
				playbackTracks={playableTracks}
				count={v.count}
				stats={v.stats}
				description={v.description}
				hasMore={Boolean(v.continuation)}
				onplay={handlePlay}
				onshuffle={handleShuffle}
				onalltracksloaded={(raw) => {
					const all = membership.reconcile(id, raw, v?.addedOrder);
					if (loader.view && playlistKey(loader.view.id) === playlistKey(id)) {
						loader.view = { ...loader.view, tracks: all, continuation: null };
						api.setCached(`page:playlist:${playlistKey(id)}`, loader.view);
					}
				}}
			/>

			{#if pageSearch.query}
				<div class="mb-3 flex items-center justify-end">
					<div class="inline-flex h-8 items-center gap-2 rounded-full border border-on-surface/10 bg-surface-container-low/85 px-3 text-[12.5px] text-on-surface">
						<Search size={13} class="shrink-0 text-on-surface-variant" />
						<span class="max-w-[200px] truncate">{pageSearch.query}</span>
						<button
							type="button"
							onclick={() => (pageSearch.query = '')}
							aria-label={t('search.clear')}
							class="grid size-5 shrink-0 place-items-center rounded-full text-on-surface-variant hover:bg-on-surface/10 hover:text-on-surface cursor-pointer"
						>
							<X size={12} />
						</button>
					</div>
				</div>
			{/if}

			{#key v.id}
				<TrackList
					tracks={shown}
					showAlbum
					warm={2}
					added={needle ? undefined : addedOrder}
					bind:sorting
					bind:ordered={orderedTracks}
				/>
			{/key}

			{#if v.tracks.length === 0 && !v.continuation}
				<EmptyState
					title={t(v.id.startsWith('MPSP') ? 'empty.podcastEpisodesTitle' : playlistKey(id) === 'LM' ? 'empty.likedTitle' : 'empty.playlistTitle')}
					description={t(v.id.startsWith('MPSP') ? 'empty.podcastEpisodesHint' : playlistKey(id) === 'LM' ? 'empty.likedHint' : 'empty.playlistHint')}
				>
					{#snippet icon()}
						{#if v.id.startsWith('MPSP')}<MicVocal size={24} />{:else if playlistKey(id) === 'LM'}<Heart size={24} />{:else}<ListMusic size={24} />{/if}
					{/snippet}
					{#snippet action()}
						<Button href={v.id.startsWith('MPSP') ? '/browse/podcasts' : '/explore'}>
							{t(v.id.startsWith('MPSP') ? 'library.browsePodcasts' : 'nav.explore')}
						</Button>
					{/snippet}
				</EmptyState>
			{:else if needle && shown.length === 0 && !v.continuation}
				<p role="status" class="py-10 text-center text-body-lg text-on-surface-variant">{t('page.noMatch', { q: needle })}</p>
			{/if}

			<InfiniteScroll
				hasMore={Boolean(v.continuation)}
				loading={loader.loadingMore || loadingAll}
				error={allTracksError}
				onloadmore={() => void ensureAllLoaded(true)}
			/>
		</div>
	{/if}
{:else if ui.mobile}
	<div class="min-h-full bg-[var(--mob-bg-canvas)] px-4 pt-[max(0.25rem,env(safe-area-inset-top,0px))] pb-8 text-[var(--mob-ink-primary)]">
		<div class="flex h-[44px] items-center">
			<button
				type="button"
				onclick={() => {
					if (typeof history !== 'undefined' && history.length > 1) history.back();
					else void goto('/');
				}}
				aria-label={t('nav.back')}
				class="grid size-11 -ml-2 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90"
			>
				<PhosphorIcon name="caret-left-bold" size={20} />
			</button>
		</div>
		{#if loader.status === 'error'}
			<div class="flex flex-col items-center gap-3 py-20 text-center">
				<p class="text-[16px] font-bold">{t('page.error.title')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('page.error.hint')}</p>
				<button
					type="button"
					onclick={() => {
						autoLoadAttemptedFor = '';
						attempt++;
					}}
					class="mt-1 h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
				>
					{t('common.retry')}
				</button>
			</div>
		{:else}
			<div class="flex flex-col items-center gap-4 pt-12" role="status" aria-label={t('common.loading')}>
				<div class="size-44 animate-pulse rounded-[20px] bg-[var(--mob-bg-surface)]"></div>
				<div class="h-6 w-48 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
				<div class="h-4 w-32 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
			</div>
		{/if}
	</div>
{:else}
	<PageState
		status={loader.status === 'error' ? 'error' : 'loading'}
		onretry={() => {
			autoLoadAttemptedFor = '';
			attempt++;
		}}
	/>
{/if}
