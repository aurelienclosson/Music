<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { ExternalLink, UserRound } from '#lib/icons/index.ts';
	import Avatar from '#lib/components/shared/auth/Avatar.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import Shelves from '#lib/components/shared/cards/Shelves.svelte';
	import EmptyState from '#lib/components/shared/layout/EmptyState.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import MobileQuickPlayCover from '#lib/components/mobile/ui/MobileQuickPlayCover.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { openMobileTileActions } from '#lib/mobile/tileActions.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { tileHref, YTM_ORIGIN } from '#lib/shared/links.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { openExternal } from '#lib/shared/open.ts';
	import { PageLoader } from '#lib/shared/page.svelte.ts';
	import { playTile } from '#lib/shared/play.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const id = $derived(page.params.id ?? '');
	const validProfile = $derived(/^UC[A-Za-z0-9_-]{22}$/.test(id));
	const loader = new PageLoader('profile', page.params.id);
	let attempt = $state(0);
	let moreError = $state(false);
	$effect(() => {
		void attempt;
		moreError = false;
		return loader.load('profile', id);
	});

	const v = $derived(loader.view);
	const isOwnProfile = $derived(validProfile && auth.signedIn && id === auth.channelId);
	const title = $derived(v?.title.trim() || (isOwnProfile ? auth.name.trim() : '') || t('kind.profile'));
	const avatar = $derived(v?.cover || (isOwnProfile ? auth.avatar : null));
	const shelves = $derived((v?.shelves ?? []).filter((shelf) => shelf.tiles.length > 0 || (shelf.tracks?.length ?? 0) > 0));
	const hasContent = $derived((v?.tracks.length ?? 0) > 0 || shelves.length > 0);

	function retry() {
		attempt++;
	}

	function openOfficialProfile() {
		if (validProfile) void openExternal(`${YTM_ORIGIN}/channel/${encodeURIComponent(id)}`);
	}

	async function loadMore() {
		if (loader.loadingMore || !v?.continuation) return;
		const requestId = id;
		const token = v.continuation;
		moreError = false;
		await loader.more();
		if (requestId === id) moreError = loader.view?.continuation === token;
	}
</script>

{#snippet officialAction()}
	<Button variant="tonal" onclick={openOfficialProfile} class="max-md:min-h-11">
		{#snippet icon()}<ExternalLink size={18} />{/snippet}
		{t('profile.openYouTube')}
	</Button>
{/snippet}

{#if loader.status === 'ready' && v}
	{#if ui.mobile}
		<div class="mob-page-in min-h-full w-full bg-[var(--mob-bg-canvas)] pb-8 text-[var(--mob-ink-primary)]" data-mobile-profile>
			<header class="flex h-[44px] items-center justify-between px-2">
				<button
					type="button"
					onclick={() => {
						if (typeof history !== 'undefined' && history.length > 1) history.back();
						else void goto('/');
					}}
					aria-label={t('nav.back')}
					class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)]"
				>
					<PhosphorIcon name="caret-left-bold" size={20} />
				</button>
			</header>

			<div class="flex flex-col items-center px-5 pt-3 text-center">
				<Avatar letter={title.charAt(0)} src={avatar} class="size-28 text-[36px] shadow-md" />
				<h1 class="mt-4 break-words text-[26px] font-bold leading-tight tracking-[-0.025em] text-[var(--mob-ink-primary)]">
					{title}
				</h1>
				{#if v.stats}
					<p class="mt-1 text-[13px] font-medium text-[var(--mob-ink-secondary)]">{v.stats}</p>
				{/if}
				{#if v.description}
					<p class="mt-2 line-clamp-3 text-[12px] leading-relaxed text-[var(--mob-ink-secondary)]">{v.description}</p>
				{/if}
			</div>

			<div class="mt-6 space-y-6">
				{#if v.tracks.length > 0}
					<section class="px-3">
						<div class="divide-y divide-[var(--mob-border-hairline)]">
							{#each v.tracks as track, i (track.id + ':' + i)}
								<MobileTrackRow
									{track}
									index={i}
									action="heart"
									onplay={() => player.play(v.tracks, i)}
								/>
							{/each}
						</div>
					</section>
				{/if}

				{#each shelves as shelf, sIdx (shelf.title + ':' + sIdx)}
					{#if shelf.tracks?.length}
						<section class="px-3">
							<h2 class="mb-2 px-1 text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
								{shelf.title}
							</h2>
							<div class="divide-y divide-[var(--mob-border-hairline)]">
								{#each shelf.tracks as track, i (track.id + ':' + i)}
									<MobileTrackRow
										{track}
										index={i}
										action="heart"
										onplay={() => player.play(shelf.tracks ?? [], i)}
									/>
								{/each}
							</div>
						</section>
					{:else if shelf.tiles.length > 0}
						<section class="space-y-3">
							<h2 class="px-4 text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
								{shelf.title}
							</h2>
							<div class="flex gap-3 overflow-x-auto px-4 no-scrollbar">
								{#each shelf.tiles as tile, tIdx (tile.kind + ':' + tile.id + ':' + tIdx)}
									{@const href = tileHref(tile)}
									{@const round = tile.kind === 'artist'}
									<!-- svelte-ignore a11y_no_static_element_interactions -->
									<div
										data-mob-card
										oncontextmenu={(e) => openMobileTileActions(tile, e)}
										class="relative flex w-[132px] shrink-0 flex-col gap-2"
									>
										{#if round}
											<Cover hue={tile.hue} mosaic={tile.mosaic} src={tile.cover} px={260} round class="size-[132px] rounded-full" />
										{:else}
											<MobileQuickPlayCover
												hue={tile.hue}
												mosaic={tile.mosaic}
												src={tile.cover}
												px={260}
												downloaded={offline.collectionStatus(tile.id).state === 'downloaded'}
												playLabel={t('common.playTitle', { title: tile.title })}
												onquickplay={() => void playTile(tile)}
												class="size-[132px]"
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
												class="block truncate text-[13px] font-semibold text-[var(--mob-ink-primary)] outline-none after:absolute after:inset-0 after:z-0 after:rounded-[16px] after:content-['']"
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

				{#if !hasContent && !v.continuation}
					<div class="flex flex-col items-center gap-3 px-6 py-12 text-center">
						<PhosphorIcon name="user-fill" size={32} class="text-[var(--mob-ink-muted)]" />
						<p class="text-[16px] font-bold">{t('profile.emptyTitle')}</p>
						<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('profile.emptyHint')}</p>
					</div>
				{/if}
				<InfiniteScroll hasMore={Boolean(v.continuation)} loading={loader.loadingMore} error={moreError} onloadmore={() => void loadMore()} />
			</div>
		</div>
	{:else}
	<header class="mb-6 flex flex-col items-center gap-5 rounded-2xl border border-on-surface/10 bg-surface-container-low/85 p-5 text-center md:flex-row md:items-end md:text-left">
		<Avatar letter={title.charAt(0)} src={avatar} class="size-32 text-headline-lg md:size-40 md:text-display-sm" />
		<div class="min-w-0 flex-1">
			<h1 class="break-words text-headline-md md:text-headline-lg">{title}</h1>
			{#if v.stats}<p class="mt-2 text-body-md text-on-surface-variant">{v.stats}</p>{/if}
			{#if v.description}<p class="mt-2 max-w-2xl whitespace-pre-line text-body-md text-on-surface-variant">{v.description}</p>{/if}
			{#if hasContent && validProfile}<div class="mt-4">{@render officialAction()}</div>{/if}
		</div>
	</header>
	{#if v.tracks.length > 0}
		<TrackList tracks={v.tracks} showArt showAlbum toolbar />
	{/if}
	{#if shelves.length > 0}
		<div class="space-y-8 {v.tracks.length > 0 ? 'mt-8' : ''}"><Shelves {shelves} /></div>
	{/if}
	{#if !hasContent && !v.continuation}
		<EmptyState title={t('profile.emptyTitle')} description={t('profile.emptyHint')}>
			{#snippet icon()}<UserRound size={24} />{/snippet}
			{#snippet action()}
				{#if validProfile}{@render officialAction()}{/if}
				<Button variant="text" onclick={retry} class="max-md:min-h-11">{t('common.retry')}</Button>
			{/snippet}
		</EmptyState>
	{/if}
	<InfiniteScroll hasMore={Boolean(v.continuation)} loading={loader.loadingMore} error={moreError} onloadmore={() => void loadMore()} />
	{/if}
{:else}
	<PageState status={loader.status === 'error' ? 'error' : 'loading'} onretry={retry} round />
	{#if loader.status === 'error' && validProfile}
		<div class="mt-4 flex justify-center">{@render officialAction()}</div>
	{/if}
{/if}
