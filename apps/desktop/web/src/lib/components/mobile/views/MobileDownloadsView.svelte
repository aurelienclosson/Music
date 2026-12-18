<script lang="ts">
	import { goto } from '$app/navigation';
	import MobileQuickPlayCover from '#lib/components/mobile/ui/MobileQuickPlayCover.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { edgeBackSwipe } from '#lib/mobile/gestures.ts';
	import { t, tn, type Key } from '#lib/shared/i18n.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';

	let managing = $state(false);
	let subtab = $state<'tracks' | 'albums' | 'playlists'>('tracks');

	const downloadedTracks = $derived(offline.tracks.map((item) => item.track));
	const downloadedAlbums = $derived(offline.collections.filter((c) => c.kind === 'album'));
	const downloadedPlaylists = $derived(offline.collections.filter((c) => c.kind !== 'album'));
	const hasAnyDownloads = $derived(offline.tracks.length > 0 || offline.collections.length > 0);

	$effect(() => {
		if (!hasAnyDownloads && managing) {
			managing = false;
		}
	});

	function goBack() {
		if (typeof history !== 'undefined' && history.length > 1) {
			history.back();
		} else {
			void goto('/library');
		}
	}

	function playOfflineCollection(col: (typeof offline.collections)[number]) {
		const tracks = col.trackIds
			.map((id) => offline.getTrack(id))
			.filter((tr): tr is NonNullable<typeof tr> => Boolean(tr));
		if (tracks.length > 0) {
			player.play(tracks, 0);
		}
	}
</script>

<div use:edgeBackSwipe={{ onBack: goBack }} class="mob-page-in min-w-0 pb-6 text-[var(--mob-ink-primary)]" data-mobile-downloads>
	<!-- Topbar (44px): Back + Gérer / Terminé -->
	<header class="flex h-[44px] items-center justify-between px-2">
		<button
			type="button"
			onclick={goBack}
			aria-label={t('nav.back')}
			class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
		>
			<PhosphorIcon name="caret-left-bold" size={20} />
		</button>

		{#if hasAnyDownloads}
			<button
				type="button"
				onclick={() => (managing = !managing)}
				aria-pressed={managing}
				class="h-11 rounded-full px-3 text-[14px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
			>
				{managing ? t('mobile.done') : t('mobile.manage')}
			</button>
		{/if}
	</header>

	<div class="px-4 pt-1">
		<h1 class="text-[28px] font-bold tracking-[-0.025em] text-[var(--mob-ink-primary)]">
			{t('mobile.downloadsTitle')}
		</h1>
		<p class="mt-0.5 text-[13px] font-medium text-[var(--mob-ink-secondary)] tabular-nums">
			{t('mobile.settings.offlineCount', {
				tracks: tn('collection.tracks', downloadedTracks.length),
				size: offline.formatBytes(offline.totalBytes)
			})}
		</p>

		{#if offline.queueIds.length > 0}
			<p class="mt-1.5 text-[12px] font-medium text-[var(--mob-accent-crimson)]">
				{tn('library.mobilePendingDownloads', offline.queueIds.length)}
			</p>
		{/if}

		<!-- Action Pills: Tout lire + Aléatoire -->
		<div class="mt-3.5 grid grid-cols-2 gap-2.5">
			<button
				type="button"
				disabled={downloadedTracks.length === 0}
				onclick={() => {
					player.shuffle = false;
					player.play(downloadedTracks, 0);
				}}
				class="flex h-[46px] items-center justify-center gap-2 rounded-[23px] bg-[var(--mob-play-cta-bg)] text-[14px] font-semibold text-[var(--mob-play-cta-ink)] disabled:opacity-40 active:scale-[0.98]"
			>
				<PhosphorIcon name="play-fill" size={16} />
				<span>{t('common.playAll')}</span>
			</button>
			<button
				type="button"
				disabled={downloadedTracks.length === 0}
				onclick={() => player.playShuffled(downloadedTracks)}
				class="flex h-[46px] items-center justify-center gap-2 rounded-[23px] bg-[var(--mob-bg-surface)] text-[14px] font-semibold text-[var(--mob-ink-primary)] disabled:opacity-40 active:scale-[0.98]"
			>
				<PhosphorIcon name="shuffle-bold" size={16} />
				<span>{t('collection.shuffle')}</span>
			</button>
		</div>

		<!-- Sub-filter Chips: Titres / Albums / Playlists -->
		<div role="tablist" class="mt-3.5 flex gap-2 overflow-x-auto no-scrollbar">
			{#each [
				{ id: 'tracks' as const, label: 'search.tab.tracks' as Key },
				{ id: 'albums' as const, label: 'search.tab.albums' as Key },
				{ id: 'playlists' as const, label: 'search.tab.playlists' as Key }
			] as tabItem (tabItem.id)}
				{@const selected = subtab === tabItem.id}
				<button
					type="button"
					role="tab"
					aria-selected={selected}
					onclick={() => (subtab = tabItem.id)}
					class={[
						'h-11 shrink-0 rounded-[20px] px-4 text-[13px] font-semibold transition-colors',
						selected
							? 'bg-[var(--mob-play-cta-bg)] text-[var(--mob-play-cta-ink)]'
							: 'bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)]'
					]}
				>
					{t(tabItem.label)}
				</button>
			{/each}
		</div>
	</div>

	<div class="mt-3">
		{#if subtab === 'tracks'}
			{#if downloadedTracks.length > 0}
				<div class="divide-y divide-[var(--mob-border-hairline)] px-3">
					{#each downloadedTracks as track, i (track.id)}
						<MobileTrackRow
							{track}
							index={i}
							action="download"
							manageRemove={managing}
							onplay={() => player.play(downloadedTracks, i)}
							onremove={() => void offline.removeTrack(track.id)}
						/>
					{/each}
				</div>
			{:else}
				<div class="flex flex-col items-center gap-2 px-6 py-16 text-center">
					<PhosphorIcon name="download-simple-fill" size={34} class="text-[var(--mob-ink-muted)]" />
					<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('library.noDownloadsTitle')}</p>
					<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('mobile.downloads.emptyHint')}</p>
				</div>
			{/if}
		{:else}
			{@const cols = subtab === 'albums' ? downloadedAlbums : downloadedPlaylists}
			{#if cols.length > 0}
				<div class="grid grid-cols-2 gap-3.5 px-4 pt-1">
					{#each cols as col (col.id)}
						<div data-mob-card class="relative flex min-w-0 flex-col gap-2">
							<MobileQuickPlayCover
								hue={col.hue}
								src={col.cover}
								px={320}
								downloaded
								playLabel={t('common.playTitle', { title: col.title })}
								onquickplay={managing ? undefined : () => playOfflineCollection(col)}
							/>
							<div class="min-w-0">
								<a
									href={col.kind === 'album' ? `/album/${encodeURIComponent(col.id)}` : `/playlist/${encodeURIComponent(col.id)}`}
									class="block truncate text-[14px] font-semibold text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[16px] after:content-[''] active:opacity-80"
								>
									{col.title}
								</a>
								<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">
									{tn('collection.tracks', col.downloadedCount)}
								</p>
							</div>
							{#if managing}
								<button
									type="button"
									onclick={() => void offline.removeCollection(col.id)}
									aria-label={t('offline.remove')}
									class="absolute right-1.5 top-1.5 z-10 grid size-11 place-items-center rounded-full bg-[var(--mob-bg-canvas)]/90 text-[var(--mob-accent-crimson)] shadow-md active:scale-90"
								>
									<PhosphorIcon name="trash-fill" size={18} />
								</button>
							{/if}
						</div>
					{/each}
				</div>
			{:else}
				<div class="flex flex-col items-center gap-2 px-6 py-16 text-center">
					<PhosphorIcon name="download-simple-fill" size={34} class="text-[var(--mob-ink-muted)]" />
					<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('library.noDownloadsTitle')}</p>
					<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('mobile.downloads.emptyHint')}</p>
				</div>
			{/if}
		{/if}
	</div>
</div>
