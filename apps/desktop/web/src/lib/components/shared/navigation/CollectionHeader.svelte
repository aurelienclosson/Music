<script lang="ts">
	import { untrack } from 'svelte';
	import { ArrowDown, CircleCheck, Ellipsis, Pencil, Play, Shuffle } from '#lib/icons/index.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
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
		/** Collection id, used by the copy-link action. */
		id: string;
		kind: string;
		title: string;
		byline: string;
		bylineHref?: string;
		hue: number;
		mosaic?: number[];
		/** Artwork address, when there is a picture. */
		cover?: string | null;
		tracks: Track[];
		/** Optional filtered/sorted playback list; collection actions still use all tracks. */
		playbackTracks?: Track[];
		count?: number;
		/** Text under the byline when the service gives one ("13 songs • 1 hour"); replaces the computed count. */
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

	const total = $derived(tracks.reduce((s, t) => s + t.duration, 0));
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
		const items = collectionMenu({ id, tracks, title, subtitle: byline, description, hue, cover: cover ?? library.getCover(id) ?? null, kind: collectionKind });
		// Keep menu and primary download actions on the same complete-list path.
		const download = items.find((item) => item.label === t('offline.download') || item.label === t('offline.remove'));
		if (download) download.onselect = handleDownload;
		return items;
	}

	let loadingPlay = $state(false);
	let loadingShuffle = $state(false);
	let loadingDownload = $state(false);
	const downloadingCollection = $derived((dlProgress.downloading && dlProgress.transferStarted) || (dlProgress.syncing && !dlProgress.downloaded));
	const preparingDownload = $derived(loadingDownload && !downloadingCollection && !dlProgress.downloaded);
	const downloadAction = $derived(
		dlProgress.downloaded ? t('offline.remove') : downloadingCollection ? t('offline.cancelDownload') : preparingDownload ? t('offline.preparingDownload') : t('offline.download')
	);
	const downloadHint = $derived(dlProgress.reusedCount > 0 ? tn('offline.reusedTracks', dlProgress.reusedCount) : undefined);
	const downloadHintId = $derived(`collection-download-hint-${encodeURIComponent(id)}`);
	let generation = 0;
	$effect(() => {
		id;
		playlistId;
		void auth.epoch;
		generation += 1;
		loadingPlay = loadingShuffle = loadingDownload = false;
		return () => { generation += 1; };
	});

	async function handleDownload() {
		if (loadingDownload) return;
		const request = generation;
		const collectionId = id;
		let allTracks = tracks;
		const needsAllTracks = !dlProgress.downloaded && !(dlProgress.downloading && dlProgress.transferStarted) && !dlProgress.syncing && hasMore;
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
					const curIdx = full.findIndex((t) => t.id === curId);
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

<!-- Seaow Desktop immersive collection / artist showcase header (Penpot N04/D04 & N05/D05) -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<header
	oncontextmenu={(e) => menu.openAt(buildMenu(), e)}
	class={[
		'@container rise relative mb-6 overflow-hidden rounded-[20px] border border-outline-variant/65 text-on-surface [box-shadow:var(--seaow-shadow-floating)]',
		round
			? 'flex min-h-[218px] items-end bg-[#12121a] p-6 md:px-8 md:py-7 text-white'
			: 'flex flex-col items-center text-center gap-5 bg-surface-container-low/92 p-5 md:flex-row md:items-end md:text-left md:p-6'
	]}
	style={round
		? `background-image: linear-gradient(125deg, hsl(${hue} 70% 24%) 0%, hsl(${(hue + 35) % 360} 62% 16%) 55%, #0c0c12 100%)`
		: `background-image: linear-gradient(125deg, hsl(${hue} 78% 46% / 0.22) 0%, hsl(${(hue + 38) % 360} 72% 42% / 0.1) 48%, transparent 86%)`}
>
	{#if round && (cover ?? library.getCover(id))}
		<div class="pointer-events-none absolute inset-0 -z-20 overflow-hidden">
			<Cover {hue} {mosaic} src={cover ?? library.getCover(id)} px={960} class="size-full !rounded-none object-cover opacity-80" />
		</div>
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0 -z-10"
			style="background: linear-gradient(96deg, rgba(10, 10, 14, 0.92) 0%, rgba(10, 10, 14, 0.68) 46%, rgba(10, 10, 14, 0.22) 100%)"
		></div>
	{/if}

	{#if !round}
		{#if canEditCover}
			<button
				type="button"
				onclick={() => ui.openCoverDialog(id, title, tracks, description ?? '')}
				class="group relative size-36 sm:size-44 md:size-40 md:@[680px]:size-44 shrink-0 overflow-hidden rounded-2xl text-left cursor-pointer transition-transform duration-200 active:scale-[0.98] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
				title={t('library.editPlaylist')}
				aria-label={t('library.editPlaylist')}
			>
				<Cover {hue} {mosaic} src={library.hasPendingCover(id) ? (library.getCover(id) ?? cover) : (cover ?? library.getCover(id))} px={320} {round} class="size-full rounded-2xl ring-1 ring-on-surface/12 shadow-elevation-2" />
				<div class="absolute inset-0 flex flex-col items-center justify-center gap-2 bg-black/45 opacity-0 backdrop-blur-[2px] transition-opacity duration-200 will-change-[opacity] group-hover:opacity-100 group-focus-visible:opacity-100 text-white rounded-2xl">
					<div class="grid size-11 place-items-center rounded-full bg-white/20 text-white backdrop-blur-md shadow-elevation-2 transition-transform duration-200 group-hover:scale-110">
						<Pencil size={20} />
					</div>
					<span class="text-label-md font-semibold tracking-wide drop-shadow-md">{t('library.editPlaylist')}</span>
				</div>
			</button>
		{:else}
			<Cover
				{hue}
				{mosaic}
				src={library.hasPendingCover(id) ? (library.getCover(id) ?? cover) : (cover ?? library.getCover(id))}
				px={320}
				{round}
				class="size-36 sm:size-44 md:size-40 md:@[680px]:size-44 shrink-0 ring-1 ring-on-surface/12 shadow-elevation-2 rounded-2xl"
			/>
		{/if}
	{/if}

	<div class="w-full min-w-0 pb-0.5 md:flex-1 md:pb-0.5">
		<p class={['mb-1.5 text-[10.5px] font-bold uppercase tracking-[0.12em]', round ? 'text-white/75' : dlProgress.downloaded ? 'text-success' : 'text-on-surface-variant']}>
			{kind}{#if !round && dlProgress.downloaded}{' · '}{t('desktop.playlist.offlineAvailable')}{/if}
		</p>
		{#if canEditCover}
			<button
				type="button"
				onclick={() => ui.openCoverDialog(id, title, tracks, description ?? '')}
				title={t('library.editPlaylist')}
				aria-label="{title} — {t('library.editPlaylist')}"
				class="group/title inline-flex max-w-full items-center justify-center md:justify-start gap-2.5 text-center md:text-left cursor-pointer rounded-lg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
			>
				<h1 class="line-clamp-2 text-[28px] md:text-[34px] leading-[1.1] md:break-words font-extrabold tracking-[-0.03em] transition-colors group-hover/title:text-primary">{title}</h1>
				<span class="hidden md:grid size-8 shrink-0 place-items-center rounded-full bg-on-surface/8 text-on-surface-variant opacity-0 transition-opacity group-hover/title:opacity-100 group-focus-visible/title:opacity-100">
					<Pencil size={15} />
				</span>
			</button>
		{:else}
			<h1 title={title} class={['line-clamp-2 text-[28px] md:text-[36px] leading-[1.1] md:break-words font-extrabold tracking-[-0.03em]', round && 'text-white']}>{title}</h1>
		{/if}
		{#if description}
			<p class={['mt-1.5 line-clamp-2 max-w-2xl text-[13.5px] mx-auto md:mx-0', round ? 'text-white/80' : 'text-on-surface-variant']}>{description}</p>
		{/if}
		<p class={['mt-1.5 text-[13px] md:break-words', round ? 'text-white/75' : 'text-on-surface-variant']}>
			{#if byline && !round}
				{#if bylineHref}<a href={bylineHref} class="font-semibold text-on-surface hover:text-primary transition-colors">{byline}</a>{:else}<span class="font-semibold text-on-surface">{byline}</span>{/if}
			{/if}
			{#if stats}
				{#if byline && !round}<span class="mx-1.5 opacity-50">·</span>{/if}{stats}
			{:else if showCount}
				{#if byline && !round}<span class="mx-1.5 opacity-50">·</span>{/if}{tn('collection.tracks', n)}<span class="mx-1.5 opacity-50">·</span>{t('collection.minutes', { n: Math.round(total / 60) })}
			{/if}
		</p>
		<div class="mt-4 flex flex-wrap items-center justify-center md:justify-start gap-2.5">
			<Button
				variant="filled"
				onclick={handlePlay}
				disabled={queueTracks.length === 0 || (!isAndroid && loadingPlay)}
				class={round ? '!bg-white !text-[#0a0a0e] !shadow-md' : '!bg-[var(--seaow-play-cta-bg)] !text-[var(--seaow-play-cta-ink)] !shadow-md'}
			>
				{#snippet icon()}<Play size={17} fill="currentColor" class="translate-x-[1px]" />{/snippet}
				{round ? t('mobile.listen') : t('mobile.play')}
			</Button>
			<Button
				variant="tonal"
				onclick={handleShuffle}
				disabled={loadingShuffle || queueTracks.length === 0}
				class={round ? '!bg-white/14 !border-white/20 !text-white backdrop-blur-md hover:!bg-white/22' : ''}
			>
				{#snippet icon()}<Shuffle size={16} />{/snippet}
				{t('collection.shuffle')}
			</Button>
			{#if !round && inTauri && (tracks.length > 0 || dlProgress.registered)}
				<div class="inline-flex max-w-full items-center gap-2">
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
						'state grid size-10 place-items-center rounded-full border transition-colors cursor-pointer disabled:opacity-50',
						dlProgress.downloaded
							? 'border-success/35 bg-[var(--seaow-color-success-soft)] text-success hover:brightness-110'
							: 'border-outline-variant/75 bg-surface-container-highest/85 text-on-surface-variant hover:text-on-surface'
					]}
				>
					{#if dlProgress.downloaded}
						<CircleCheck size={18} class="text-success" />
					{:else if downloadingCollection || preparingDownload}
						<ProgressRing percent={dlProgress.percent} size={20} indeterminate={preparingDownload || dlProgress.syncing || dlProgress.transferTotalCount <= 0} class="text-primary" />
					{:else}
						<ArrowDown size={18} />
					{/if}
				</button>
				{#if downloadHint}<span id={downloadHintId} class="sr-only">{downloadHint}</span>{/if}
				{#if dlProgress.downloading && dlProgress.transferStarted && dlProgress.transferTotalCount > 0}
					<span role="status" aria-live="polite" aria-atomic="true" class="whitespace-nowrap text-label-md font-medium tabular-nums text-on-surface-variant">
						<span aria-hidden="true">{dlProgress.transferDownloadedCount} / {dlProgress.transferTotalCount}</span>
						<span class="sr-only">{t('offline.collectionProgress', { n: dlProgress.transferDownloadedCount, total: dlProgress.transferTotalCount })}</span>
					</span>
				{/if}
				</div>
			{/if}
			<button
				type="button"
				aria-label={t('common.moreOptions')}
				aria-haspopup="menu"
				onclick={(e) => menu.openFrom(buildMenu(), e.currentTarget)}
				class={[
					'state grid size-10 place-items-center rounded-full border transition-colors cursor-pointer',
					round
						? 'border-white/20 bg-white/14 text-white backdrop-blur-md hover:bg-white/22'
						: 'border-outline-variant/75 bg-surface-container-highest/85 text-on-surface-variant hover:text-on-surface'
				]}
			>
				<Ellipsis size={20} />
			</button>
		</div>
	</div>
</header>
