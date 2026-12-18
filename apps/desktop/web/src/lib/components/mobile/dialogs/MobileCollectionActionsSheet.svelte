<script lang="ts">
	import { goto } from '$app/navigation';
	import { cubicOut } from 'svelte/easing';
	import { fade, fly } from 'svelte/transition';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { api, type MoreView } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { collectionUrl } from '#lib/shared/links.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const target = $derived(ui.mobileCollectionActions);
	const normId = $derived(target ? library.normId(target.id) : '');
	const isOwnPlaylist = $derived(
		Boolean(
			target &&
				(target.isOwnPlaylist ??
					(target.kind === 'playlist' &&
						normId !== 'LM' &&
						normId !== 'SE' &&
						!normId.startsWith('RD') &&
						!normId.startsWith('MPSP') &&
						library.playlists.some((p) => library.normId(p.id) === normId)))
		)
	);
	const canSaveToLibrary = $derived(
		Boolean(
			target &&
				((target.kind === 'album') ||
					(target.kind === 'playlist' && !isOwnPlaylist && normId !== 'LM' && normId !== 'SE') ||
					target.kind === 'artist')
		)
	);
	const isSavedOrFollowed = $derived.by(() => {
		if (!target) return false;
		if (target.kind === 'artist') {
			if (typeof target.subscribed === 'boolean') return target.subscribed;
			const cached = api.getCached<MoreView>('browse:library_artists');
			return Boolean(cached?.shelves.some((s) => s.tiles.some((x) => x.id === target.id)));
		}
		if (typeof target.inLibrary === 'boolean') return target.inLibrary;
		if (target.kind === 'album') {
			const cached = api.getCached<MoreView>('browse:library_albums');
			return Boolean(cached?.shelves.some((s) => s.tiles.some((x) => x.id === target.id)));
		}
		return library.playlists.some((p) => library.normId(p.id) === normId);
	});
	const hidden = $derived(target && target.kind === 'playlist' ? library.isHidden(target.id) : false);
	const dlStatus = $derived(target && target.kind !== 'artist' ? offline.collectionStatus(target.id) : { state: 'none' as const });
	const isDownloaded = $derived(dlStatus.state === 'downloaded' || dlStatus.state === 'downloading');

	let busyAction = $state<string | null>(null);

	function close() {
		ui.closeMobileCollectionActions();
	}

	async function resolveTracks(): Promise<Track[]> {
		if (!target) return [];
		if (target.tracks && target.tracks.length > 0) return target.tracks;
		try {
			const pageKind = target.kind === 'podcast' ? 'playlist' : target.kind;
			const view = await api.page(pageKind, target.id);
			return view.tracks;
		} catch {
			return [];
		}
	}

	async function handlePlayNext() {
		if (!target || busyAction) return;
		busyAction = 'playNext';
		try {
			const tracks = await resolveTracks();
			if (tracks.length === 0) {
				toast.show(t('toast.loadFailed'));
				return;
			}
			player.playNext(tracks);
			toast.show(t('toast.playNext'));
			close();
		} finally {
			busyAction = null;
		}
	}

	async function handleAddToQueue() {
		if (!target || busyAction) return;
		busyAction = 'queue';
		try {
			const tracks = await resolveTracks();
			if (tracks.length === 0) {
				toast.show(t('toast.loadFailed'));
				return;
			}
			player.enqueue(tracks);
			toast.show(t('toast.addedToQueue'));
			close();
		} finally {
			busyAction = null;
		}
	}

	async function handleAddTracksToPlaylist() {
		if (!target || busyAction) return;
		busyAction = 'playlist';
		try {
			const tracks = await resolveTracks();
			if (tracks.length === 0) {
				toast.show(t('toast.loadFailed'));
				return;
			}
			close();
			ui.openMobileAddToPlaylist(tracks);
		} finally {
			busyAction = null;
		}
	}

	async function handleToggleLibrary() {
		if (!target || busyAction) return;
		if (target.onToggleLibrary) {
			close();
			await target.onToggleLibrary();
			return;
		}
		if (inTauri && !auth.signedIn) {
			close();
			ui.mobileAccountSheetOpen = true;
			return;
		}
		busyAction = 'library';
		try {
			const next = !isSavedOrFollowed;
			if (target.kind === 'artist') {
				await api.toggleSubscribe(target.id, next);
				toast.show(t(next ? 'mobile.toast.artistFollowed' : 'mobile.toast.artistUnfollowed'));
			} else if (target.kind === 'album') {
				let targetPlId = target.audioPlaylistId;
				if (!targetPlId && inTauri) {
					const page = await api.page('album', target.id);
					targetPlId = page.audioPlaylistId ?? undefined;
				}
				if (!targetPlId && inTauri) {
					throw new Error('missing audioPlaylistId');
				}
				await api.saveToLibrary(targetPlId ?? target.id, next);
				toast.show(t(next ? 'mobile.toast.albumSaved' : 'mobile.toast.albumRemoved'));
			} else {
				await api.saveToLibrary(normId, next);
				void library.load();
				toast.show(t(next ? 'mobile.toast.playlistSaved' : 'mobile.toast.playlistRemoved'));
			}
			close();
		} catch {
			toast.show(t('mobile.toast.libraryActionFailed'));
		} finally {
			busyAction = null;
		}
	}

	async function handleToggleDownload() {
		if (!target || target.kind === 'artist' || busyAction) return;
		if (target.onToggleDownload) {
			close();
			await target.onToggleDownload();
			return;
		}
		busyAction = 'download';
		try {
			const tracks = await resolveTracks();
			await offline.toggleCollection({
				kind: target.kind,
				id: target.id,
				title: target.title,
				subtitle: target.subtitle ?? '',
				hue: target.hue,
				cover: target.cover ?? undefined,
				tracks
			});
			close();
		} catch {
			toast.show(t('toast.loadFailed'));
		} finally {
			busyAction = null;
		}
	}

	function handleAddSongs() {
		if (!target) return;
		const pid = target.id;
		const ptitle = target.title;
		close();
		ui.openMobileAddSongsToPlaylist(pid, ptitle);
	}

	function handleEditPlaylist() {
		if (!target) return;
		const { id, title, tracks, description } = target;
		close();
		ui.openCoverDialog(id, title, tracks ?? [], description ?? '');
	}

	function handleToggleHide() {
		if (!target) return;
		library.setHidden(target.id, !hidden);
		close();
	}

	function handleDeletePlaylist() {
		if (!target) return;
		const { id, title } = target;
		close();
		ui.openDeleteDialog(id, title);
	}

	function handleGoToArtist() {
		if (!target?.bylineHref) return;
		const href = target.bylineHref;
		close();
		void goto(href);
	}

	async function handleShare() {
		if (!target) return;
		const url = collectionUrl(target.id);
		const shareTitle = target.title;
		const shareText = target.subtitle ? `${target.title} — ${target.subtitle}` : target.title;
		close();
		try {
			if (typeof navigator !== 'undefined' && typeof navigator.share === 'function') {
				await navigator.share({ title: shareTitle, text: shareText, url });
				return;
			}
		} catch {}
		try {
			await navigator.clipboard.writeText(url);
			toast.show(t('toast.linkCopied'));
		} catch {
			toast.show(t('toast.copyFailed'));
		}
	}
</script>

{#if target}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		class="fixed inset-0 z-[82] flex items-end justify-center bg-[var(--mob-scrim-modal)]"
		onclick={(e) => {
			if (e.target === e.currentTarget) close();
		}}
		onkeydown={(e) => {
			if (e.key === 'Escape') {
				e.preventDefault();
				e.stopPropagation();
				close();
			}
		}}
	>
		<div
			transition:fly={{ y: 340, duration: 260, easing: cubicOut }}
			use:swipeSheet={{ onClose: close }}
			role="dialog"
			aria-modal="true"
			aria-label={target.title}
			data-mobile-sheet="collection-actions"
			class="sheet-scroll max-h-[88dvh] w-full max-w-[480px] overflow-y-auto rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-4 pt-3 shadow-2xl"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 20px)"
		>
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--mob-ink-muted)]/35"></div>

			<!-- Header -->
			<div class="mb-4 flex items-center gap-3 px-1">
				<Cover
					hue={target.hue}
					mosaic={target.mosaic}
					src={target.cover ?? undefined}
					px={96}
					round={target.kind === 'artist'}
					class={`size-12 shrink-0 ${target.kind === 'artist' ? 'rounded-full' : 'rounded-[12px]'}`}
				/>
				<div class="min-w-0 flex-1">
					<p class="truncate text-[15px] font-bold leading-snug text-[var(--mob-ink-primary)]">{target.title}</p>
					{#if target.subtitle}
						<p class="truncate text-[13px] font-medium text-[var(--mob-ink-secondary)]">{target.subtitle}</p>
					{/if}
				</div>
				<button
					type="button"
					onclick={close}
					aria-label={t('common.close')}
					class="grid size-10 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)]"
				>
					<PhosphorIcon name="x-bold" size={16} />
				</button>
			</div>

			<!-- Group 1: Queue & Library / Playlist actions -->
			<div class="overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)]">
				<button
					type="button"
					disabled={busyAction !== null}
					onclick={() => void handlePlayNext()}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] disabled:opacity-50"
				>
					<PhosphorIcon name="play-fill" size={19} class="text-[var(--mob-ink-secondary)]" />
					<span class="min-w-0 flex-1 truncate">{t('mobile.actions.playNext')}</span>
				</button>

				<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>

				<button
					type="button"
					disabled={busyAction !== null}
					onclick={() => void handleAddToQueue()}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] disabled:opacity-50"
				>
					<PhosphorIcon name="queue-fill" size={20} class="text-[var(--mob-ink-secondary)]" />
					<span class="min-w-0 flex-1 truncate">{t('menu.addToQueue')}</span>
				</button>

				{#if canSaveToLibrary}
					<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>
					<button
						type="button"
						disabled={busyAction !== null}
						onclick={() => void handleToggleLibrary()}
						class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] disabled:opacity-50"
					>
						<PhosphorIcon
							name={isSavedOrFollowed ? 'check-circle-fill' : 'plus-bold'}
							size={20}
							class={isSavedOrFollowed ? 'text-[var(--mob-accent-success)]' : 'text-[var(--mob-ink-secondary)]'}
						/>
						<span class="min-w-0 flex-1 truncate">
							{#if target.kind === 'artist'}
								{isSavedOrFollowed ? t('mobile.actions.unfollowArtist') : t('mobile.actions.followArtist')}
							{:else}
								{isSavedOrFollowed ? t('mobile.actions.removeFromLibrary') : t('mobile.actions.addToLibrary')}
							{/if}
						</span>
					</button>
				{/if}

				{#if isOwnPlaylist || normId === 'LM'}
					<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>
					<button
						type="button"
						onclick={handleAddSongs}
						class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)]"
					>
						<PhosphorIcon name="plus-bold" size={19} class="text-[var(--mob-ink-secondary)]" />
						<span class="min-w-0 flex-1 truncate">{t('mobile.actions.addSongs')}</span>
					</button>
				{:else}
					<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>
					<button
						type="button"
						disabled={busyAction !== null}
						onclick={() => void handleAddTracksToPlaylist()}
						class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] disabled:opacity-50"
					>
						<MobileStatusIcon kind="list-plus" size={20} class="text-[var(--mob-ink-secondary)]" />
						<span class="min-w-0 flex-1 truncate">{t('mobile.actions.addTracksToPlaylist')}</span>
					</button>
				{/if}
			</div>

			<!-- Group 2: Download (when applicable) & Own Playlist management -->
			{#if (inTauri && target.kind !== 'artist') || isOwnPlaylist}
				<div class="mt-3 overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)]">
					{#if inTauri && target.kind !== 'artist'}
						<button
							type="button"
							disabled={busyAction !== null}
							onclick={() => void handleToggleDownload()}
							class={[
								'flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium disabled:opacity-50',
								isDownloaded ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-primary)]'
							]}
						>
							{#if isDownloaded}
								<PhosphorIcon name="trash-fill" size={19} />
								<span class="min-w-0 flex-1 truncate">{t('mobile.actions.removeDownload')}</span>
							{:else}
								<MobileStatusIcon kind="download-idle" size={20} class="text-[var(--mob-ink-secondary)]" />
								<span class="min-w-0 flex-1 truncate">{t('mobile.collection.downloadAll')}</span>
							{/if}
						</button>
					{/if}

					{#if isOwnPlaylist}
						{#if inTauri}
							<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>
						{/if}
						<button
							type="button"
							onclick={handleEditPlaylist}
							class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)]"
						>
							<PhosphorIcon name="sliders-horizontal-bold" size={19} class="text-[var(--mob-ink-secondary)]" />
							<span class="min-w-0 flex-1 truncate">{t('mobile.actions.editPlaylist')}</span>
						</button>

						<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>

						<button
							type="button"
							onclick={handleToggleHide}
							class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)]"
						>
							<PhosphorIcon
								name={hidden ? 'eye-fill' : 'eye-slash-fill'}
								size={19}
								class="text-[var(--mob-ink-secondary)]"
							/>
							<span class="min-w-0 flex-1 truncate">
								{hidden ? t('mobile.actions.unhidePlaylist') : t('mobile.actions.hidePlaylist')}
							</span>
						</button>

						<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>

						<button
							type="button"
							onclick={handleDeletePlaylist}
							class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-semibold text-[var(--mob-accent-crimson)]"
						>
							<PhosphorIcon name="trash-fill" size={19} />
							<span class="min-w-0 flex-1 truncate">{t('mobile.actions.deletePlaylist')}</span>
						</button>
					{/if}
				</div>
			{/if}

			<!-- Group 3: Artist & Share -->
			<div class="mt-3 overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)]">
				{#if target.kind === 'album' && target.bylineHref}
					<button
						type="button"
						onclick={handleGoToArtist}
						class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)]"
					>
						<PhosphorIcon name="user-fill" size={20} class="text-[var(--mob-ink-secondary)]" />
						<div class="min-w-0 flex-1">
							<p class="truncate">{t('menu.goToArtist')}</p>
							{#if target.subtitle}
								<p class="truncate text-[12px] text-[var(--mob-ink-muted)]">{target.subtitle}</p>
							{/if}
						</div>
					</button>
					<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>
				{/if}

				<button
					type="button"
					onclick={() => void handleShare()}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)]"
				>
					<PhosphorIcon name="share-network-bold" size={20} class="text-[var(--mob-ink-secondary)]" />
					<span class="min-w-0 flex-1 truncate">{t('mobile.actions.share')}</span>
				</button>
			</div>
		</div>
	</div>
{/if}
