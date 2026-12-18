<!--
  Root Home route (`/`): delegates mobile viewports (< 768px or height < 500px) to MobileHomeView
  and desktop viewports to DesktopHomeView while owning account-epoch SWR home feed loading.
-->
<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { api, isAbort, type MoreView } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import DesktopHomeView from '#lib/components/desktop/home/DesktopHomeView.svelte';
	import MobileHomeView from '#lib/components/mobile/views/MobileHomeView.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let cached = api.getCached<MoreView>('home');
	let status = $state<'loading' | 'ready' | 'error'>(cached ? 'ready' : 'loading');
	let view = $state.raw<MoreView | null>(cached ?? null);
	let loadingMore = $state(false);
	let moreError = $state(false);
	let moreController: AbortController | null = null;
	let attempt = $state(0);
	let lastEpoch = auth.epoch;
	let wasSwitching = false;

	let hour = $state(new Date().getHours());
	onMount(() => {
		const timer = setInterval(() => {
			hour = new Date().getHours();
		}, 60_000);
		return () => clearInterval(timer);
	});
	const greeting = $derived(
		hour >= 5 && hour < 12
			? t('home.morning')
			: hour >= 12 && hour < 18
				? t('home.afternoon')
				: t('home.evening')
	);
	const who = $derived(ui.displayName.trim() || (auth.signedIn ? auth.name : ''));

	// The language is part of the request, so changing it reloads the page.
	// When auth.epoch changes or account switching completes, reset completely and re-fetch.
	$effect(() => {
		void attempt;
		const currentEpoch = auth.epoch;
		const switching = auth.switching;

		if (switching) {
			wasSwitching = true;
			view = null;
			status = 'loading';
			api.invalidate('home');
			return;
		}

		const epochChanged = currentEpoch !== lastEpoch;
		const forceReload = epochChanged || wasSwitching;
		if (forceReload) {
			lastEpoch = currentEpoch;
			wasSwitching = false;
			view = null;
			status = 'loading';
			api.invalidate('home');
		}

		const ctl = new AbortController();
		moreError = false;
		if (!untrack(() => view) || (isAndroid && attempt > 0)) status = 'loading';
		const unsub = api.subscribe<MoreView>('home', (fresh) => {
			view = fresh;
			status = 'ready';
		});
		api
			.home(ctl.signal, forceReload || (isAndroid && attempt > 0))
			.then((v) => {
				if (ctl.signal.aborted) return;
				view = v;
				status = 'ready';
			})
			.catch((e: unknown) => {
				if (!ctl.signal.aborted && !isAbort(e) && (!untrack(() => view) || (isAndroid && attempt > 0))) {
					status = 'error';
				}
			});
		return () => {
			ctl.abort();
			unsub();
			moreController?.abort();
			moreController = null;
			loadingMore = false;
		};
	});

	const homeShelves = $derived.by(() => {
		const shelves =
			isAndroid && view?.tracks.length
				? [{ title: t('home.quick'), tiles: [], tracks: view.tracks }, ...view.shelves]
				: (view?.shelves ?? []);
		return shelves.map((shelf) => {
			const lower = shelf.title.toLowerCase();
			const isLibraryShelf =
				lower.includes('bibliothèque') ||
				lower.includes('bibliotheque') ||
				lower.includes('from your library') ||
				lower.includes('de votre');
			if (isLibraryShelf && shelf.tiles.length > 10) {
				return { ...shelf, tiles: shelf.tiles.slice(0, 10) };
			}
			return shelf;
		});
	});

	async function more() {
		const v = view;
		if (!v?.continuation || loadingMore) return;
		const ctl = new AbortController();
		moreController = ctl;
		loadingMore = true;
		moreError = false;
		try {
			const next = await api.more(v.continuation, ctl.signal);
			if (ctl.signal.aborted || view !== v) return;
			const seen = new Set(v.tracks.map((track) => track.id));
			const extra = next.tracks.filter((track) => {
				if (seen.has(track.id)) return false;
				seen.add(track.id);
				return true;
			});
			view = {
				tracks: isAndroid || ui.mobile ? [...v.tracks, ...extra] : [],
				shelves: [...v.shelves, ...next.shelves],
				continuation: next.continuation
			};
			if (isAndroid) {
				moreError =
					next.continuation === v.continuation && next.shelves.length === 0 && extra.length === 0;
			}
			api.setCached('home', view);
		} catch (error) {
			if (!ctl.signal.aborted && !isAbort(error) && view === v) moreError = true;
		} finally {
			if (moreController === ctl) {
				moreController = null;
				loadingMore = false;
			}
		}
	}
</script>

{#if ui.mobile}
	<MobileHomeView
		{view}
		{status}
		{loadingMore}
		moreError={isAndroid && moreError}
		onretry={() => attempt++}
		onloadmore={more}
	/>
{:else}
	<DesktopHomeView
		{view}
		{status}
		{greeting}
		{who}
		shelves={homeShelves}
		{loadingMore}
		moreError={false}
		onretry={() => attempt++}
		onloadmore={more}
	/>
{/if}
