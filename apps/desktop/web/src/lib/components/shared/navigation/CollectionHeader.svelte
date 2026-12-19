<!--
  Desktop v3 zero-cropping full-bleed animated cover wallpaper header (Playlist, Album, Podcast & Artist).
  Eliminates boxed square thumbnails: renders a borderless `1200x1200` HD animated cover wallpaper
  (`ImmersiveCoverStage` with live RGB palette extraction, 3D cursor parallax, mirrored lateral wings,
  and specular light sheen) bleeding behind TopBar and melting deep behind the tracklist, paired with
  descender-safe monumental typography and the optical `[ 🔀 ] [ ▶ Écouter ] [ + ]` triptych.
-->
<script lang="ts">
	import { untrack } from 'svelte';
	import { ArrowDown, CircleCheck, Ellipsis, Pencil, Play, Shuffle } from '#lib/icons/index.ts';
	import ImmersiveCoverStage from '#lib/components/shared/ui/ImmersiveCoverStage.svelte';
	import ProgressRing from '#lib/components/shared/ui/ProgressRing.svelte';
	import { mobileDark } from '#lib/mobile/darkMode.svelte.ts';
	import { hiResCover } from '#lib/shared/catalog.ts';
	import {
		fallbackCoverPalette,
		rgbCss,
		type CoverPalette
	} from '#lib/shared/coverPalette.ts';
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
			: (cover ?? (!round ? library.getCover(id) : null))
	);
	const hdCover = $derived(hiResCover(effectiveCover, 1200) ?? effectiveCover ?? undefined);

	let extractedPalette = $state<CoverPalette | null>(null);
	const palette = $derived(extractedPalette ?? fallbackCoverPalette(hue));
	let parallaxX = $state(0);
	let parallaxY = $state(0);

	function handlePointerMove(e: PointerEvent) {
		const el = e.currentTarget as HTMLElement;
		const rect = el.getBoundingClientRect();
		if (rect.width <= 0 || rect.height <= 0) return;
		parallaxX = Math.max(-1, Math.min(1, ((e.clientX - rect.left) / rect.width - 0.5) * 2));
		parallaxY = Math.max(-1, Math.min(1, ((e.clientY - rect.top) / rect.height - 0.5) * 2));
	}

	function handlePointerLeave() {
		parallaxX = 0;
		parallaxY = 0;
	}

	const deepTailGradient = $derived(
		`radial-gradient(85% 95% at 50% 0%, ${rgbCss(palette.bottomRgb, mobileDark.dark ? 0.34 : 0.2)}, ${rgbCss(palette.vibrantRgb, mobileDark.dark ? 0.14 : 0.08)} 52%, transparent 100%)`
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

<!-- svelte-ignore a11y_no_static_element_interactions -->
<header
	data-desktop-collection-header
	data-light-top={palette.isLightTop ? 'true' : 'false'}
	data-light-bottom={palette.isLightBottom ? 'true' : 'false'}
	oncontextmenu={(e) => menu.openAt(buildMenu(), e)}
	onpointermove={handlePointerMove}
	onpointerleave={handlePointerLeave}
	class="relative isolate -mx-3 md:-mx-5 -mt-2 mb-4 flex min-h-[388px] flex-col justify-end overflow-visible px-5 pt-16 pb-7 text-on-surface md:min-h-[432px] md:px-8 md:pt-20 md:pb-8"
>
	<!-- Deep atmospheric color tail melting seamlessly behind the tracklist with zero horizontal seam -->
	<div
		aria-hidden="true"
		class="pointer-events-none absolute -inset-x-6 top-[62%] -bottom-[280px] -z-20 transition-[background] duration-700"
		style:background={deepTailGradient}
	></div>

	<!-- Full-Bleed Borderless Living Animated Cover Wallpaper Stage (bleeds behind TopBar, zero boxed card) -->
	<div
		aria-hidden="true"
		data-collection-living-wallpaper
		class="pointer-events-none absolute -inset-x-6 inset-y-0 -z-10 overflow-hidden"
	>
		<ImmersiveCoverStage
			variant="desktopHeader"
			src={hdCover}
			{hue}
			{mosaic}
			alt={title}
			dark={mobileDark.dark}
			playing={true}
			{parallaxX}
			{parallaxY}
			onpalette={(p) => (extractedPalette = p)}
			class="size-full"
		/>
	</div>

	<!-- Top-right circular [ ✎ ] [ ↓✓ / ↓ ] & [ ••• ] controls (clears TopBar at top: 60px right-6) -->
	<div class="absolute top-4 right-5 z-20 flex items-center gap-2.5 md:right-6">
		{#if canEditCover}
			<button
				type="button"
				onclick={() => ui.openCoverDialog(id, title, tracks, description ?? '')}
				aria-label={t('library.editPlaylist')}
				title={t('library.editPlaylist')}
				class={[
					'state grid size-10 place-items-center rounded-full border text-on-surface backdrop-blur-md transition-colors cursor-pointer',
					palette.isLightTop
						? 'border-on-surface/16 bg-white/86 hover:bg-white/95 dark:border-white/22 dark:bg-black/68 dark:text-white dark:hover:bg-black/80'
						: 'border-on-surface/12 bg-white/82 hover:bg-white/92 dark:border-white/14 dark:bg-black/46 dark:text-white dark:hover:bg-black/60'
				]}
			>
				<Pencil size={17} />
			</button>
		{/if}
		{#if !round && inTauri && (tracks.length > 0 || dlProgress.registered)}
			{#if dlProgress.downloading && dlProgress.transferStarted && dlProgress.transferTotalCount > 0}
				<span
					role="status"
					aria-live="polite"
					aria-atomic="true"
					class="rounded-full border border-on-surface/14 bg-white/86 px-3 py-1 text-[12px] font-semibold tabular-nums text-on-surface/85 backdrop-blur-md dark:border-white/20 dark:bg-black/64 dark:text-white/92"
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
						? 'border-on-surface/14 bg-white/86 text-success hover:bg-white/95 dark:border-white/20 dark:bg-black/64 dark:hover:bg-black/78'
						: palette.isLightTop
							? 'border-on-surface/16 bg-white/86 text-on-surface hover:bg-white/95 dark:border-white/22 dark:bg-black/68 dark:text-white dark:hover:bg-black/80'
							: 'border-on-surface/12 bg-white/82 text-on-surface hover:bg-white/92 dark:border-white/14 dark:bg-black/46 dark:text-white dark:hover:bg-black/60'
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
			class={[
				'state grid size-10 place-items-center rounded-full border text-on-surface backdrop-blur-md transition-colors cursor-pointer',
				palette.isLightTop
					? 'border-on-surface/16 bg-white/86 hover:bg-white/95 dark:border-white/22 dark:bg-black/68 dark:text-white dark:hover:bg-black/80'
					: 'border-on-surface/12 bg-white/82 hover:bg-white/92 dark:border-white/14 dark:bg-black/46 dark:text-white dark:hover:bg-black/60'
			]}
		>
			<Ellipsis size={20} />
		</button>
	</div>

	<!-- Monumental Editorial Typography & Action Triptych Floating Inside the Dissolved Living Cover Wallpaper -->
	<div class="rise relative z-10 mx-auto flex max-w-3xl flex-col items-center pt-28 text-center md:pt-36">
		{#if canEditCover}
			<button
				type="button"
				onclick={() => ui.openCoverDialog(id, title, tracks, description ?? '')}
				title={t('library.editPlaylist')}
				aria-label="{title} — {t('library.editPlaylist')}"
				class="group/title relative inline-flex max-w-full items-center justify-center gap-2.5 rounded-xl px-2 text-center cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-primary"
			>
				<h1 class="line-clamp-2 pb-[0.06em] text-[34px] md:text-[44px] lg:text-[48px] leading-[1.2] font-extrabold tracking-[-0.035em] text-on-surface drop-shadow-xs transition-colors group-hover/title:text-primary">
					{title}
				</h1>
				<span class="hidden md:grid size-8 shrink-0 place-items-center rounded-full bg-on-surface/10 text-on-surface/80 opacity-0 transition-opacity group-hover/title:opacity-100 group-focus-visible/title:opacity-100">
					<Pencil size={15} />
				</span>
			</button>
		{:else}
			<h1
				title={title}
				class="line-clamp-2 pb-[0.06em] text-[34px] md:text-[44px] lg:text-[48px] leading-[1.2] font-extrabold tracking-[-0.035em] text-on-surface drop-shadow-xs"
			>
				{title}
			</h1>
		{/if}

		<p class="mt-2 flex flex-wrap items-center justify-center gap-x-2 gap-y-1 text-[14px] font-medium text-on-surface/80">
			{#if round}
				<span class="font-semibold text-on-surface/94">{kind}</span>
				{#if stats}
					<span aria-hidden="true" class="opacity-60">·</span>
					<span>{stats.replace(/\s*•\s*/g, '  ·  ')}</span>
				{/if}
			{:else}
				{#if byline}
					{#if bylineHref}
						<a href={bylineHref} class="font-semibold text-on-surface transition-colors hover:text-primary">
							{byline}
						</a>
					{:else}
						<span class="font-semibold text-on-surface/94">{byline}</span>
					{/if}
				{/if}
				{#if stats}
					{#if byline}<span aria-hidden="true" class="opacity-60">·</span>{/if}
					<span>{stats.replace(/\s*•\s*/g, '  ·  ')}</span>
				{:else if showCount}
					{#if byline}<span aria-hidden="true" class="opacity-60">·</span>{/if}
					<span>{tn('collection.tracks', n)}</span>
					{#if total > 0}
						<span aria-hidden="true" class="opacity-60">·</span>
						<span>{formattedDuration}</span>
					{/if}
				{/if}
			{/if}
		</p>

		<!-- Centered Optical Button Triptych: [ 🔀 ]  [ ▶ Écouter ]  [ + ] -->
		<div class="mt-5 flex items-center justify-center gap-3.5">
			<button
				type="button"
				onclick={handleShuffle}
				disabled={loadingShuffle || queueTracks.length === 0}
				aria-label={t('collection.shuffle')}
				title={t('collection.shuffle')}
				class={[
					'state grid size-11 shrink-0 place-items-center rounded-full border text-on-surface backdrop-blur-md transition-[background-color,transform] duration-150 active:scale-[0.95] disabled:opacity-45 cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-primary',
					palette.isLightBottom
						? 'border-on-surface/16 bg-white/86 hover:bg-white/95 dark:border-white/22 dark:bg-black/58 dark:text-white dark:hover:bg-black/72'
						: 'border-on-surface/12 bg-white/82 hover:bg-white/92 dark:border-white/16 dark:bg-white/[0.12] dark:text-white dark:hover:bg-white/[0.2]'
				]}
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

			{#if !round}
				<button
					type="button"
					aria-label={t('menu.addToPlaylist')}
					title={t('menu.addToPlaylist')}
					aria-haspopup="menu"
					onclick={(e) => handlePlus(e.currentTarget)}
					class={[
						'state grid size-11 shrink-0 place-items-center rounded-full border text-on-surface backdrop-blur-md transition-[background-color,transform] duration-150 active:scale-[0.95] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-primary',
						palette.isLightBottom
							? 'border-on-surface/16 bg-white/86 hover:bg-white/95 dark:border-white/22 dark:bg-black/58 dark:text-white dark:hover:bg-black/72'
							: 'border-on-surface/12 bg-white/82 hover:bg-white/92 dark:border-white/16 dark:bg-white/[0.12] dark:text-white dark:hover:bg-white/[0.2]'
					]}
				>
					<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
						<path d="M12 5v14M5 12h14" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" />
					</svg>
				</button>
			{/if}
		</div>

		{#if effectiveDescription}
			<p class="mt-4 line-clamp-2 max-w-xl text-center text-[13.5px] leading-relaxed text-on-surface/78">
				{effectiveDescription}
			</p>
		{/if}
	</div>
</header>
