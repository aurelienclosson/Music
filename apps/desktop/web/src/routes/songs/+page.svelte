<script lang="ts">
	import { untrack } from 'svelte';
	import { Heart } from '#lib/icons/index.ts';
	import MobileSongsView from '#lib/components/mobile/views/MobileSongsView.svelte';
	import CollectionHeader from '#lib/components/shared/navigation/CollectionHeader.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import { api, isAbort, type PageView } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const cached = api.getCached<PageView>('page:playlist:LM');
	let tracks = $state.raw<Track[]>(
		cached ? membership.reconcile('LM', cached.tracks, 'newest-first') : []
	);
	let continuation = $state<string | null>(cached?.continuation ?? null);
	let loading = $state(false);
	let error = $state(false);
	let loadingMore = $state(false);
	let moreError = $state(false);
	let attempt = $state(0);
	let moreController: AbortController | null = null;
	let orderedTracks = $state.raw<Track[]>([]);
	const playableTracks = $derived(orderedTracks.length > 0 ? orderedTracks : tracks);

	let seenEdit = untrack(() => membership.last?.seq ?? 0);
	$effect(() => {
		const edit = membership.last;
		if (!edit || edit.seq <= seenEdit) return;
		seenEdit = edit.seq;
		if (playlistKey(edit.playlist) === 'LM') {
			if (edit.add) {
				if (!tracks.some((tr) => tr.id === edit.track.id)) {
					tracks = [edit.track, ...tracks];
				}
			} else {
				tracks = tracks.filter((tr) => tr.id !== edit.track.id);
			}
		}
	});

	$effect(() => {
		void attempt;
		if (inTauri && auth.ready && !auth.signedIn) {
			tracks = [];
			continuation = null;
			loading = false;
			error = false;
			return;
		}
		const ctl = new AbortController();
		if (tracks.length === 0) loading = true;
		error = false;
		moreError = false;

		api
			.page('playlist', 'LM', ctl.signal)
			.then((v) => {
				if (ctl.signal.aborted) return;
				const first = membership.reconcile('LM', v.tracks, 'newest-first');
				membership.seed('LM', first.map((tr) => tr.id));
				tracks = first;
				continuation = v.continuation;
			})
			.catch((e: unknown) => {
				if (!ctl.signal.aborted && !isAbort(e) && tracks.length === 0) {
					const offlineLm = offline.getCollection('LM');
					if (offlineLm) {
						const fallback = offlineLm.trackIds
							.map((tid) => offline.getTrack(tid))
							.filter((tr): tr is Track => tr !== null);
						if (fallback.length > 0) {
							tracks = fallback;
							continuation = null;
							return;
						}
					}
					error = true;
				}
			})
			.finally(() => {
				if (!ctl.signal.aborted) loading = false;
			});

		return () => {
			ctl.abort();
			moreController?.abort();
			moreController = null;
			loadingMore = false;
		};
	});

	async function loadMore() {
		if (!continuation || loadingMore) return;
		const token = continuation;
		const ctl = new AbortController();
		moreController = ctl;
		loadingMore = true;
		moreError = false;
		try {
			const res = await api.more(token, ctl.signal);
			if (ctl.signal.aborted || continuation !== token) return;
			const seen = new Set(tracks.map((tr) => tr.id));
			const extra = res.tracks.filter((tr) => {
				if (seen.has(tr.id)) return false;
				seen.add(tr.id);
				return true;
			});
			tracks = membership.reconcile('LM', [...tracks, ...extra], 'newest-first');
			membership.seed('LM', tracks.map((tr) => tr.id));
			continuation = res.continuation;
			moreError = res.continuation === token;
			const cur = api.getCached<PageView>('page:playlist:LM');
			if (cur) {
				api.setCached('page:playlist:LM', { ...cur, tracks, continuation });
			}
		} catch (e) {
			if (!ctl.signal.aborted && !isAbort(e)) moreError = true;
		} finally {
			if (moreController === ctl) {
				moreController = null;
				loadingMore = false;
			}
		}
	}
</script>

{#if ui.mobile}
	<MobileSongsView
		{tracks}
		{loading}
		{error}
		hasMore={Boolean(continuation)}
		{loadingMore}
		{moreError}
		onretry={() => attempt++}
		onloadmore={() => void loadMore()}
	/>
{:else}
	<CollectionHeader
		id="LM"
		kind={t('kind.playlist')}
		title={t('library.liked')}
		byline=""
		hue={345}
		cover={null}
		{tracks}
		playbackTracks={playableTracks}
		hasMore={Boolean(continuation)}
		onplay={() => {
			if (playableTracks.length) {
				player.shuffle = false;
				player.play(playableTracks, 0);
			}
		}}
		onshuffle={() => {
			if (playableTracks.length) player.playShuffled(playableTracks);
		}}
		onalltracksloaded={(raw) => {
			const all = membership.reconcile('LM', raw, 'newest-first');
			tracks = all;
			continuation = null;
		}}
	/>

	{#if tracks.length > 0}
		<TrackList {tracks} showAlbum toolbar warm={2} bind:ordered={orderedTracks} />
		<InfiniteScroll hasMore={Boolean(continuation)} loading={loadingMore} error={moreError} onloadmore={() => void loadMore()} />
	{:else if !loading}
		<EmptyState title={t('empty.likedTitle')} description={t('empty.likedHint')}>
			{#snippet icon()}<Heart size={24} />{/snippet}
			{#snippet action()}
				<Button href="/explore">{t('nav.explore')}</Button>
			{/snippet}
		</EmptyState>
	{/if}
{/if}
