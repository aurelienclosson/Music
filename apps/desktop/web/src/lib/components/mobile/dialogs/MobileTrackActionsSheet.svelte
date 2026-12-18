<script lang="ts">
	import { goto } from '$app/navigation';
	import { cubicOut } from 'svelte/easing';
	import { fade, fly } from 'svelte/transition';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { sleepTimer } from '#lib/mobile/sleepTimer.svelte.ts';
	import { api } from '#lib/shared/api.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { artistHref, trackUrl } from '#lib/shared/links.ts';
	import { albumIdOf } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { isTrackInAnyPlaylist, toggleTrackInPlaylist } from '#lib/shared/picker.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const state = $derived(ui.mobileTrackActions);
	const track = $derived(state?.track ?? null);
	const cover = $derived(track ? (offline.getTrack(track.id)?.cover ?? track.cover) : undefined);
	const downloaded = $derived(track ? offline.isDownloaded(track.id) : false);
	const downloading = $derived(track ? offline.isDownloading(track.id) : false);
	const inPlaylist = $derived(track ? isTrackInAnyPlaylist(track.id) : false);
	const albumId = $derived(
		track ? (track.albumId?.trim() || (!inTauri ? albumIdOf(track) : undefined)) : undefined
	);
	const artistId = $derived(
		track ? (track.artistId?.trim() || track.artists?.find((c) => c.id?.trim())?.id?.trim()) : undefined
	);

	function close() {
		ui.closeMobileTrackActions();
	}

	function handleAddToQueue() {
		if (!track) return;
		player.enqueue([track]);
		toast.show(t('toast.addedToQueue'));
		close();
	}

	function handleAddToPlaylist() {
		if (!track) return;
		const target = track;
		close();
		ui.openMobileAddToPlaylist(target);
	}

	function handleRemoveFromCurrentPlaylist() {
		if (!track || !state?.playlistId) return;
		toggleTrackInPlaylist(state.playlistId, state.playlistTitle ?? '', track, false);
		close();
	}

	function handleToggleDownload() {
		if (!track) return;
		void offline.toggleTrack(track);
		close();
	}

	function handleSleepTimer() {
		close();
		ui.mobileSleepTimerOpen = true;
	}

	function handleTogether() {
		close();
		ui.togetherOpen = true;
	}

	function handleGoToAlbum() {
		const targetAlbumId = albumId;
		if (!targetAlbumId) return;
		close();
		ui.setExpanded(false);
		const isPodcast = targetAlbumId.startsWith('MPSP') || targetAlbumId.startsWith('VLMPSP');
		void goto(
			isPodcast
				? `/playlist/${encodeURIComponent(targetAlbumId.replace(/^VL/, ''))}`
				: `/album/${encodeURIComponent(targetAlbumId)}`
		);
	}

	async function handleGoToArtist() {
		const targetTrack = track;
		const targetArtistId = artistId;
		if (!targetTrack) return;
		const artistName = targetTrack.artist.trim();
		if (!targetArtistId && !artistName) return;
		close();
		ui.setExpanded(false);
		if (targetArtistId || !inTauri) {
			void goto(artistHref(artistName, targetArtistId));
			return;
		}
		const primaryArtist =
			artistName.split(/,|&|\bfeat\.?\b|\bft\.?\b/i)[0]?.trim() || artistName;
		try {
			const res = await api.search(primaryArtist);
			const match =
				(res.top?.kind === 'artist' ? res.top : null) ??
				res.artists[0] ??
				null;
			if (match?.id) {
				void goto(artistHref(match.title || primaryArtist, match.id));
				return;
			}
		} catch {}
		void goto(`/search?q=${encodeURIComponent(primaryArtist)}`);
	}

	async function handleShare() {
		const targetTrack = track;
		if (!targetTrack) return;
		const url = trackUrl(targetTrack.id);
		const shareTitle = targetTrack.title;
		const shareText = `${targetTrack.title} — ${targetTrack.artist}`;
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

{#if track}
	<!-- Validated Penpot Screen 20: Actions ··· (8 rows in 3 groups, zero Son & Égaliseur) -->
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
			aria-label={track.title}
			data-mobile-sheet="track-actions"
			class="sheet-scroll max-h-[88dvh] w-full max-w-[480px] overflow-y-auto rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-4 pt-3 shadow-2xl"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 20px)"
		>
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--mob-ink-muted)]/35"></div>

			<!-- Track header -->
			<div class="mb-4 flex items-center gap-3 px-1">
				<Cover hue={track.hue} src={cover} px={96} class="size-12 shrink-0 rounded-[12px]" />
				<div class="min-w-0 flex-1">
					<p class="truncate text-[15px] font-bold leading-snug text-[var(--mob-ink-primary)]">{track.title}</p>
					<p class="truncate text-[13px] font-medium text-[var(--mob-ink-secondary)]">{track.artist}</p>
				</div>
				<button
					type="button"
					onclick={close}
					aria-label={t('common.close')}
					class="grid size-10 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95"
				>
					<PhosphorIcon name="x-bold" size={16} />
				</button>
			</div>

			<!-- Group 1: Queue, Playlist, Download (and contextual Remove from playlist when inside own playlist) -->
			<div class="overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)]">
				<button
					type="button"
					onclick={handleAddToQueue}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] active:bg-[var(--mob-bg-surface-high)]"
				>
					<PhosphorIcon name="queue-fill" size={20} class="text-[var(--mob-ink-secondary)]" />
					<span class="min-w-0 flex-1 truncate">{t('menu.addToQueue')}</span>
				</button>

				<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>

				<button
					type="button"
					onclick={handleAddToPlaylist}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] active:bg-[var(--mob-bg-surface-high)]"
				>
					<MobileStatusIcon kind={inPlaylist ? 'playlist-done' : 'list-plus'} size={20} class="text-[var(--mob-ink-secondary)]" />
					<span class="min-w-0 flex-1 truncate">{t('menu.addToPlaylist')}</span>
				</button>

				{#if state?.playlistId}
					<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>
					<button
						type="button"
						onclick={handleRemoveFromCurrentPlaylist}
						class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-accent-crimson)] active:bg-[var(--mob-accent-soft)]"
					>
						<PhosphorIcon name="trash-fill" size={19} />
						<span class="min-w-0 flex-1 truncate">{t('mobile.actions.removeFromPlaylist')}</span>
					</button>
				{/if}

				<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>

				<button
					type="button"
					onclick={handleToggleDownload}
					class={[
						'flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium active:bg-[var(--mob-bg-surface-high)]',
						downloaded || downloading ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-primary)]'
					]}
				>
					{#if downloaded || downloading}
						<PhosphorIcon name="trash-fill" size={19} />
						<span class="min-w-0 flex-1 truncate">{t('mobile.actions.removeDownload')}</span>
					{:else}
						<MobileStatusIcon kind="download-idle" size={20} class="text-[var(--mob-ink-secondary)]" />
						<span class="min-w-0 flex-1 truncate">{t('offline.download')}</span>
					{/if}
				</button>
			</div>

			<!-- Group 2: Sleep Timer & Listen Together -->
			<div class="mt-3 overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)]">
				<button
					type="button"
					onclick={handleSleepTimer}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left active:bg-[var(--mob-bg-surface-high)]"
				>
					<PhosphorIcon
						name="timer-bold"
						size={20}
						class={sleepTimer.active ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-secondary)]'}
					/>
					<span class="min-w-0 flex-1 truncate text-[15px] font-medium text-[var(--mob-ink-primary)]">
						{t('mobile.sleepTimer.title')}
					</span>
					<span
						class={[
							'shrink-0 text-[13px] font-medium tabular-nums',
							sleepTimer.active ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-muted)]'
						]}
					>
						{sleepTimer.active ? sleepTimer.formattedRemaining : t('mobile.sleepTimer.subtitle')}
					</span>
				</button>

				<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>

				<button
					type="button"
					onclick={handleTogether}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] active:bg-[var(--mob-bg-surface-high)]"
				>
					<PhosphorIcon name="users-fill" size={20} class="text-[var(--mob-ink-secondary)]" />
					<span class="min-w-0 flex-1 truncate">{t('player.together')}</span>
				</button>
			</div>

			<!-- Group 3: Go to album, Go to artist, Share -->
			<div class="mt-3 overflow-hidden rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)]">
				<button
					type="button"
					disabled={!albumId}
					onclick={handleGoToAlbum}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left active:bg-[var(--mob-bg-surface-high)] disabled:opacity-40"
				>
					<PhosphorIcon name="disc-bold" size={20} class="text-[var(--mob-ink-secondary)]" />
					<div class="min-w-0 flex-1">
						<p class="truncate text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('menu.goToAlbum')}</p>
						{#if track.album}
							<p class="truncate text-[12px] text-[var(--mob-ink-muted)]">{track.album}</p>
						{/if}
					</div>
				</button>

				<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>

				<button
					type="button"
					disabled={!artistId && !track.artist.trim()}
					onclick={handleGoToArtist}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left active:bg-[var(--mob-bg-surface-high)] disabled:opacity-40"
				>
					<PhosphorIcon name="user-fill" size={20} class="text-[var(--mob-ink-secondary)]" />
					<div class="min-w-0 flex-1">
						<p class="truncate text-[15px] font-medium text-[var(--mob-ink-primary)]">{t('menu.goToArtist')}</p>
						{#if track.artist}
							<p class="truncate text-[12px] text-[var(--mob-ink-muted)]">{track.artist}</p>
						{/if}
					</div>
				</button>

				<div class="mx-4 h-px bg-[var(--mob-border-hairline)]"></div>

				<button
					type="button"
					onclick={handleShare}
					class="flex min-h-[52px] w-full items-center gap-3.5 px-4 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] active:bg-[var(--mob-bg-surface-high)]"
				>
					<PhosphorIcon name="share-network-bold" size={20} class="text-[var(--mob-ink-secondary)]" />
					<span class="min-w-0 flex-1 truncate">{t('mobile.actions.share')}</span>
				</button>
			</div>
		</div>
	</div>
{/if}
