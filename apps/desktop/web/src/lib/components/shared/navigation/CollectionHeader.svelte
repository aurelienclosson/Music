<!--
  Desktop v3 full-bleed atmospheric collection header (Penpot N03 v3 · Playlist & Album)
  plus circular artist banner (`round`). Renders edge-to-edge blurred cover wash fading into
  the page canvas, top-right circular [ ↓✓ / ↓ ] & [ ••• ] controls, centered monumental title,
  metadata, optical [ 🔀 ] [ ▶ Écouter ] [ + ] triptych, and centered description.
-->
<script lang="ts">
	import { untrack } from 'svelte';
	import { ArrowDown, CircleCheck, Ellipsis, Pencil, Play, Shuffle } from '#lib/icons/index.ts';
	import ProgressRing from '#lib/components/shared/ui/ProgressRing.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import { api } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { collectionMenu, tileMenu } from '#lib/shared/menus.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player, shuffle } from '#lib/shared/player.svelte.ts';
	import { inTauri, isAndroid } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		id,
		kind,
		title,
		byline,
		bylineHref,
		hue,
		mosaic,
		cover,
		tracks,
		playbackTracks,
		count,
		stats,
		description,
		showCount = true,
		round = false,
		hasMore = false,
		playlistId,
		onplay,
		onshuffle,
		onalltracksloaded
	}: {
		/** Collection id, used by offline pin & copy-link actions. */
		id: string;
		kind: string;
		title: string;
		byline: string;
		bylineHref?: string;
		hue: number;
		mosaic?: number[];
		/** Artwork URL, when available. */
		cover?: string | null;
		tracks: Track[];
		/** Optional filtered/sorted playback list; collection actions still use all tracks. */
		playbackTracks?: Track[];
		count?: number;
		/** Server stats string ("13 songs • 1 hour"); supplements or replaces computed count. */
		stats?: string;
		description?: string;
		showCount?: boolean;
		round?: boolean;
		hasMore?: boolean;
		/** Optional underlying playlist ID when loading all tracks for an artist catalog. */
		playlistId?: string;
		onplay?: () => void | Promise<void>;
		onshuffle?: () => void | Promise<void>;
		onalltracksloaded?: (all: Track[]) => void;
	} = $props();

	const total = $derived(tracks.reduce((s, tr) => s + (tr.duration || 0), 0));
	const n = $derived(count ?? tracks.length);
	const queueTracks = $derived(playbackTracks ?? tracks);

	const normId = $derived(library.normId(id));
	const isOwnPlaylist = $derived(
		!round &&
			normId !== 'LM' &&
			normId !== 'SE' &&
			!normId.startsWith('RD') &&
			!normId.startsWith('MPSP') &&
			(kind === t('kind.playlist') || kind?.toLowerCase().includes('playlist')) &&
			library.playlists.some((p) => library.normId(p.id) === normId)
	);
	const canEditCover = $derived(isOwnPlaylist);

	const collectionKind = $derived<'album' | 'playlist' | 'podcast'>(
		id.startsWith('MPSP') || kind === t('kind.podcast')
			? 'podcast'
			: isOwnPlaylist ||
				  id === 'LM' ||
				  id.startsWith('VL') ||
				  id.startsWith('PL') ||
				  id.startsWith('RD') ||
				  kind === t('kind.playlist') ||
				  kind?.toLowerCase().includes('playlist')
				? 'playlist'
				: 'album'
	);

	const effectiveCover = $derived(
		!round && library.hasPendingCover(id)
			? (library.getCover(id) ?? cover)
			: (cover ?? library.getCover(id))
	);

	const formattedDuration = $derived.by(() => {
		const mins = Math.max(1, Math.round(total / 60));
		if (mins >= 60) {
			const h = Math.floor(mins / 60);
			const m = mins % 60;
			return m > 0 ? t('mobile.durationHoursMinutes', { h, m }) : `${h} h`;
		}
		return t('collection.minutes', { n: mins });
	});

	const effectiveDescription = $derived(
		(description ?? '').trim() || (!round && normId === 'LM' ? t('mobile.likedDescription') : '')
	);

	const dlProgress = $derived(offline.getCollectionProgress(id, tracks));
	$effect(() => {
		const collectionId = id;
		const visibleTracks = tracks;
		const complete = !hasMore;
		if (inTauri && !round && dlProgress.registered) {
			untrack(() => offline.observeCollection(collectionId, visibleTracks, { complete }));
		}
	});

	function buildMenu() {
		if (round) {
			return tileMenu({ id, kind: 'artist', title, subtitle: byline, hue, cover: cover ?? undefined });
		}
		const items = collectionMenu({
			id,
			tracks,
			title,
			subtitle: byline,
			description,
			hue,
			cover: cover ?? library.getCover(id) ?? null,
			kind: collectionKind
		});
		// Keep menu and primary download actions on the same complete-list path.
		const download = items.find(
			(item) => item.label === t('offline.download') || item.label === t('offline.remove')
		);
		if (download) download.onselect = handleDownload;
		return items;
	}

	function handlePlus(anchor: Element) {
		const items = buildMenu();
		const pickerItem = Array.isArray(items) ? items.find((item) => Boolean(item.submenu)) : undefined;
		if (pickerItem?.submenu) {
			menu.openFrom(pickerItem.submenu, anchor);
		} else if (Array.isArray(items)) {
			menu.openFrom(items, anchor);
		}
	}

	let loadingPlay = $state(false);
	let loadingShuffle = $state(false);
	let loadingDownload = $state(false);
	const downloadingCollection = $derived(
		(dlProgress.downloading && dlProgress.transferStarted) ||
			(dlProgress.syncing && !dlProgress.downloaded)
	);
	const preparingDownload = $derived(loadingDownload && !downloadingCollection && !dlProgress.downloaded);
	const downloadAction = $derived(
		dlProgress.downloaded
			? t('offline.remove')
			: downloadingCollection
				? t('offline.cancelDownload')
				: preparingDownload
					? t('offline.preparingDownload')
					: t('offline.download')
	);
	const downloadHint = $derived(
		dlProgress.reusedCount > 0 ? tn('offline.reusedTracks', dlProgress.reusedCount) : undefined
	);
	const downloadHintId = $derived(`collection-download-hint-${encodeURIComponent(id)}`);
	let generation = 0;
	$effect(() => {
		id;
		playlistId;
		void auth.epoch;
		generation += 1;
		loadingPlay = loadingShuffle = loadingDownload = false;
		return () => {
			generation += 1;
		};
	});

	async function handleDownload() {
		if (loadingDownload) return;
		const request = generation;
		const collectionId = id;
		let allTracks = tracks;
		const needsAllTracks =
			!dlProgress.downloaded &&
			!(dlProgress.downloading && dlProgress.transferStarted) &&
			!dlProgress.syncing &&
			hasMore;
		loadingDownload = true;
		try {
			if (needsAllTracks) {
				try {
					const full = await api.playlistTracks(playlistId ?? id);
					if (request !== generation || collectionId !== id) return;
					if (full.length === 0) throw new Error('Empty playlist response');
					if (isAndroid || full.length > tracks.length) {
						onalltracksloaded?.(full);
						allTracks = full;
					}
				} catch (e) {
					console.warn('Failed to load all playlist tracks for download:', e);
					if (request === generation && collectionId === id) toast.show(t('toast.loadFailed'));
					return;
				}
			}
			if (request !== generation || collectionId !== id) return;
			await offline.toggleCollection({
				id,
				kind: collectionKind,
				title,
				subtitle: byline,
				hue,
				cover: cover ?? library.getCover(id) ?? null,
				tracks: allTracks
			});
		} finally {
			if (request === generation) loadingDownload = false;
		}
	}

	async function handlePlay() {
		if (onplay) return onplay();
		if (queueTracks.length === 0 || loadingPlay) return;
		player.shuffle = false;
		player.play(queueTracks, 0);
		const queueVersion = player.queueVersion;
		const request = generation;
		const collectionId = id;
		if (hasMore) {
			loadingPlay = true;
			try {
				const all = await api.playlistTracks(playlistId ?? id);
				if (request !== generation || collectionId !== id) return;
				if (all.length > tracks.length) {
					onalltracksloaded?.(all);
					if (queueVersion !== player.queueVersion) return;
					player.setOriginalQueue(all);
					player.setQueue(all, player.index);
				}
			} catch (e) {
				console.warn('Failed to load all playlist tracks for play:', e);
			} finally {
				if (request === generation) loadingPlay = false;
			}
		}
	}

	async function handleShuffle() {
		if (onshuffle) return onshuffle();
		if (queueTracks.length === 0 || loadingShuffle) return;
		player.playShuffled(queueTracks);
		const queueVersion = player.queueVersion;
		const request = generation;
		const collectionId = id;
		if (hasMore) {
			loadingShuffle = true;
			try {
				const full = await api.playlistTracks(playlistId ?? id);
				if (request !== generation || collectionId !== id) return;
				if (full.length > tracks.length && player.current) {
					onalltracksloaded?.(full);
					if (queueVersion !== player.queueVersion) return;
					player.setOriginalQueue(full);
					const curId = player.current.id;
					const curIdx = full.findIndex((tr) => tr.id === curId);
					const rest = curIdx >= 0 ? full.filter((_, i) => i !== curIdx) : full;
					player.setQueue([player.current, ...shuffle(rest)], 0);
				}
			} catch (e) {
				console.warn('Failed to load all playlist tracks for shuffle:', e);
			} finally {
				if (request === generation) loadingShuffle = false;
			}
		}
	}
</script>

{#if round}
	<!-- Artist showcase banner (`round`) -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<header
		oncontextmenu={(e) => menu.openAt(buildMenu(), e)}
		class="@container rise relative mb-6 flex min-h-[224px] items-end overflow-hidden rounded-[20px] bg-[#12121a] p-6 text-white ring-1 ring-on-surface/[0.08] [box-shadow:var(--seaow-shadow-floating)] md:px-8 md:py-7"
		style="background-image: linear-gradient(125deg, hsl({hue} 70% 24%) 0%, hsl({(hue + 35) % 360} 62% 16%) 55%, #0c0c12 100%)"
	>
		{#if effectiveCover}
			<div class="pointer-events-none absolute inset-0 -z-20 overflow-hidden">
				<Cover {hue} {mosaic} src={effectiveCover} px={960} class="size-full !rounded-none object-cover opacity-80" />
			</div>
			<div
				aria-hidden="true"
				class="pointer-events-none absolute inset-0 -z-10"
				style="background: linear-gradient(96deg, rgba(10, 10, 14, 0.92) 0%, rgba(10, 10, 14, 0.68) 46%, rgba(10, 10, 14, 0.22) 100%)"
			></div>
		{/if}

		<div class="w-full min-w-0">
			<p class="mb-1.5 text-[10.5px] font-bold uppercase tracking-[0.14em] text-white/75">{kind}</p>
			<h1 title={title} class="line-clamp-2 text-[30px] md:text-[38px] leading-[1.08] font-extrabold tracking-[-0.03em] text-white">
				{title}
			</h1>
			{#if description}
				<p class="mt-1.5 line-clamp-2 max-w-2xl text-[13.5px] text-white/80">{description}</p>
			{/if}
			<div class="mt-5 flex flex-wrap items-center gap-3">
				<button
					type="button"
					onclick={handlePlay}
					disabled={queueTracks.length === 0 || (!isAndroid && loadingPlay)}
					class="inline-flex h-[42px] items-center justify-center gap-2.5 rounded-full bg-white px-6 text-[14px] leading-none font-bold text-[#0A0A0E] shadow-md transition-transform duration-150 hover:scale-[1.03] active:scale-[0.96] disabled:opacity-50 cursor-pointer"
				>
					<Play size={15} fill="currentColor" class="translate-x-[1px]" />
					<span>{t('mobile.listen')}</span>
				</button>
				<button
					type="button"
					onclick={handleShuffle}
					disabled={loadingShuffle || queueTracks.length === 0}
					aria-label={t('collection.shuffle')}
					title={t('collection.shuffle')}
					class="grid size-[42px] place-items-center rounded-full border border-white/18 bg-white/14 text-white backdrop-blur-md transition-colors hover:bg-white/24 disabled:opacity-50 cursor-pointer"
				>
					<Shuffle size={16} />
				</button>
				<button
					type="button"
					aria-label={t('common.moreOptions')}
					aria-haspopup="menu"
					onclick={(e) => menu.openFrom(buildMenu(), e.currentTarget)}
					class="grid size-[42px] place-items-center rounded-full border border-white/18 bg-white/14 text-white backdrop-blur-md transition-colors hover:bg-white/24 cursor-pointer"
				>
					<Ellipsis size={20} />
				</button>
			</div>
		</div>
	</header>
{:else}
	<!-- Desktop v3 Full-Bleed Atmospheric Playlist / Album Header (Penpot N03 v3) -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<header
		data-desktop-collection-header
		oncontextmenu={(e) => menu.openAt(buildMenu(), e)}
		class="rise relative isolate -mx-3 md:-mx-5 -mt-2 mb-3 overflow-hidden px-5 pt-5 pb-7 text-on-surface md:px-8 md:pt-7 md:pb-8"
	>
		<!-- Full-bleed blurred & saturated cover wash fading smoothly into the page canvas -->
		<div class="pointer-events-none absolute inset-0 -z-20 overflow-hidden" aria-hidden="true">
			{#if effectiveCover || (mosaic && mosaic.length > 0)}
				<Cover
					{hue}
					{mosaic}
					src={effectiveCover}
					px={720}
					class="size-full !rounded-none object-cover scale-[1.24] blur-[46px] saturate-[1.45] opacity-38 dark:opacity-62"
				/>
			{:else}
				<div
					class="size-full opacity-45 dark:opacity-65"
					style="background: radial-gradient(70% 95% at 50% 10%, hsl({hue} 72% 46% / 0.55) 0%, hsl({(hue + 38) % 360} 64% 34% / 0.25) 54%, transparent 100%)"
				></div>
			{/if}
		</div>

		<!-- Smooth edge-to-edge Daylight & Nocturne canvas dissolve -->
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0 -z-10 dark:hidden"
			style="background: linear-gradient(180deg, rgba(248, 248, 250, 0.22) 0%, rgba(248, 248, 250, 0.68) 58%, var(--seaow-color-background) 100%)"
		></div>
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0 -z-10 hidden dark:block"
			style="background: linear-gradient(180deg, rgba(10, 10, 14, 0.14) 0%, rgba(10, 10, 14, 0.56) 58%, var(--seaow-color-background) 100%)"
		></div>

		<!-- Top-right circular [ ↓✓ / ↓ ] offline download & [ ••• ] overflow controls -->
		<div class="absolute top-4 right-4 z-20 flex items-center gap-2.5 md:top-5 md:right-7">
			{#if inTauri && (tracks.length > 0 || dlProgress.registered)}
				{#if dlProgress.downloading && dlProgress.transferStarted && dlProgress.transferTotalCount > 0}
					<span
						role="status"
						aria-live="polite"
						aria-atomic="true"
						class="rounded-full border border-on-surface/10 bg-surface-container/75 px-3 py-1 text-[12px] font-semibold tabular-nums text-on-surface-variant backdrop-blur-md dark:border-white/14 dark:bg-black/38 dark:text-white/85"
					>
						<span aria-hidden="true">{dlProgress.transferDownloadedCount} / {dlProgress.transferTotalCount}</span>
						<span class="sr-only">{t('offline.collectionProgress', { n: dlProgress.transferDownloadedCount, total: dlProgress.transferTotalCount })}</span>
					</span>
				{/if}
				<button
					type="button"
					disabled={loadingDownload}
					aria-busy={loadingDownload || downloadingCollection}
					aria-pressed={dlProgress.registered}
					aria-label={downloadAction}
					aria-describedby={downloadHint ? downloadHintId : undefined}
					title={downloadHint ? `${downloadAction} · ${downloadHint}` : downloadAction}
					onclick={handleDownload}
					class={[
						'state grid size-10 place-items-center rounded-full border backdrop-blur-md transition-colors cursor-pointer disabled:opacity-50',
						dlProgress.downloaded
							? 'border-on-surface/12 bg-on-surface/[0.07] text-success hover:bg-on-surface/[0.12] dark:border-white/14 dark:bg-black/42 dark:hover:bg-black/56'
							: 'border-on-surface/12 bg-on-surface/[0.07] text-on-surface hover:bg-on-surface/[0.12] dark:border-white/14 dark:bg-black/42 dark:text-white dark:hover:bg-black/56'
					]}
				>
					{#if dlProgress.downloaded}
						<span class="sr-only"><CircleCheck size={1} /></span>
						<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
							<path
								d="M11 3.75v9.75m0 0-3.5-3.5m3.5 3.5 3.5-3.5M4.5 16.5v1.75A1.75 1.75 0 0 0 6.25 20h6.25"
								stroke="var(--seaow-color-success, #22c55e)"
								stroke-width="2.1"
								stroke-linecap="round"
								stroke-linejoin="round"
							/>
							<circle cx="17.5" cy="17.5" r="5.5" fill="var(--seaow-color-success, #22c55e)" />
							<path
								d="M15.1 17.55l1.65 1.65 3.25-3.4"
								stroke="#ffffff"
								stroke-width="2"
								stroke-linecap="round"
								stroke-linejoin="round"
							/>
						</svg>
					{:else if downloadingCollection || preparingDownload}
						<ProgressRing
							percent={dlProgress.percent}
							size={20}
							indeterminate={preparingDownload || dlProgress.syncing || dlProgress.transferTotalCount <= 0}
							class="text-primary"
						/>
					{:else}
						<ArrowDown size={18} />
					{/if}
				</button>
				{#if downloadHint}<span id={downloadHintId} class="sr-only">{downloadHint}</span>{/if}
			{/if}

			<button
				type="button"
				aria-label={t('common.moreOptions')}
				aria-haspopup="menu"
				onclick={(e) => menu.openFrom(buildMenu(), e.currentTarget)}
				class="state grid size-10 place-items-center rounded-full border border-on-surface/12 bg-on-surface/[0.07] text-on-surface backdrop-blur-md transition-colors hover:bg-on-surface/[0.12] dark:border-white/14 dark:bg-black/42 dark:text-white dark:hover:bg-black/56 cursor-pointer"
			>
				<Ellipsis size={20} />
			</button>
		</div>

		<!-- Centered Monumental Stack -->
		<div class="relative z-10 mx-auto flex max-w-3xl flex-col items-center pt-7 text-center md:pt-10">
			{#if canEditCover}
				<button
					type="button"
					onclick={() => ui.openCoverDialog(id, title, tracks, description ?? '')}
					title={t('library.editPlaylist')}
					aria-label="{title} — {t('library.editPlaylist')}"
					class="group/title relative inline-flex max-w-full items-center justify-center gap-2.5 rounded-xl px-2 text-center cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-primary"
				>
					<h1 class="line-clamp-2 text-[34px] md:text-[46px] lg:text-[50px] leading-[1.06] font-extrabold tracking-[-0.035em] text-on-surface transition-colors group-hover/title:text-primary">
						{title}
					</h1>
					<span class="hidden md:grid size-8 shrink-0 place-items-center rounded-full bg-on-surface/10 text-on-surface-variant opacity-0 transition-opacity group-hover/title:opacity-100 group-focus-visible/title:opacity-100">
						<Pencil size={15} />
					</span>
				</button>
			{:else}
				<h1
					title={title}
					class="line-clamp-2 text-[34px] md:text-[46px] lg:text-[50px] leading-[1.06] font-extrabold tracking-[-0.035em] text-on-surface"
				>
					{title}
				</h1>
			{/if}

			<p class="mt-2.5 flex flex-wrap items-center justify-center gap-x-2 gap-y-1 text-[14px] font-medium text-on-surface-variant">
				{#if byline}
					{#if bylineHref}
						<a href={bylineHref} class="font-semibold text-on-surface transition-colors hover:text-primary">
							{byline}
						</a>
					{:else}
						<span class="font-semibold text-on-surface/92">{byline}</span>
					{/if}
				{/if}
				{#if stats}
					{#if byline}<span aria-hidden="true" class="opacity-55">·</span>{/if}
					<span>{stats.replace(/\s*•\s*/g, '  ·  ')}</span>
				{:else if showCount}
					{#if byline}<span aria-hidden="true" class="opacity-55">·</span>{/if}
					<span>{tn('collection.tracks', n)}</span>
					{#if total > 0}
						<span aria-hidden="true" class="opacity-55">·</span>
						<span>{formattedDuration}</span>
					{/if}
				{/if}
			</p>

			<!-- Centered Optical Button Triptych: [ 🔀 ]  [ ▶ Écouter ]  [ + ] -->
			<div class="mt-6 flex items-center justify-center gap-3.5">
				<button
					type="button"
					onclick={handleShuffle}
					disabled={loadingShuffle || queueTracks.length === 0}
					aria-label={t('collection.shuffle')}
					title={t('collection.shuffle')}
					class="state grid size-11 shrink-0 place-items-center rounded-full border border-on-surface/12 bg-on-surface/[0.07] text-on-surface backdrop-blur-md transition-[background-color,transform] duration-150 hover:bg-on-surface/[0.13] active:scale-[0.95] disabled:opacity-45 dark:border-white/14 dark:bg-white/[0.11] dark:text-white dark:hover:bg-white/[0.19] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-primary"
				>
					<Shuffle size={17} />
				</button>

				<button
					type="button"
					onclick={handlePlay}
					disabled={queueTracks.length === 0 || (!isAndroid && loadingPlay)}
					class="inline-flex h-11 items-center justify-center gap-2.5 rounded-full bg-[var(--seaow-play-cta-bg)] px-7 text-[14.5px] leading-none font-bold text-[var(--seaow-play-cta-ink)] shadow-md transition-transform duration-150 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.03] active:scale-[0.96] disabled:opacity-45 cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-primary focus-visible:ring-offset-2 focus-visible:ring-offset-background"
				>
					<Play size={16} fill="currentColor" class="translate-x-[1px]" />
					<span>{t('mobile.listen')}</span>
				</button>

				<button
					type="button"
					aria-label={t('menu.addToPlaylist')}
					title={t('menu.addToPlaylist')}
					aria-haspopup="menu"
					onclick={(e) => handlePlus(e.currentTarget)}
					class="state grid size-11 shrink-0 place-items-center rounded-full border border-on-surface/12 bg-on-surface/[0.07] text-on-surface backdrop-blur-md transition-[background-color,transform] duration-150 hover:bg-on-surface/[0.13] active:scale-[0.95] dark:border-white/14 dark:bg-white/[0.11] dark:text-white dark:hover:bg-white/[0.19] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-primary"
				>
					<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
						<path d="M12 5v14M5 12h14" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" />
					</svg>
				</button>
			</div>

			{#if effectiveDescription}
				<p class="mt-4 line-clamp-2 max-w-xl text-center text-[13.5px] leading-relaxed text-on-surface-variant">
					{effectiveDescription}
				</p>
			{/if}
		</div>
	</header>
{/if}
