<script lang="ts">
	import { cubicOut } from 'svelte/easing';
	import { fade, fly } from 'svelte/transition';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { api, isAbort, type MoreView, type PageView } from '#lib/shared/api.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { toggleTrackInPlaylist } from '#lib/shared/picker.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const target = $derived(ui.mobileAddSongsToPlaylist);
	const normPlaylistId = $derived(target ? playlistKey(target.playlistId) : '');

	let query = $state('');
	let results = $state<Track[]>([]);
	let loading = $state(false);
	let searchError = $state(false);
	let addedPopId = $state<string | null>(null);
	let searchInput = $state<HTMLInputElement>();

	let searchCtl: AbortController | null = null;
	let debounceTimer: ReturnType<typeof setTimeout> | null = null;

	// Clean local suggestions before the user types: recent queue, liked songs, home quick picks, or offline tracks.
	const suggestions = $derived.by(() => {
		if (!target) return [] as Track[];
		const seen = new Set<string>();
		const out: Track[] = [];
		const push = (list: readonly Track[] | undefined) => {
			if (!list) return;
			for (const tr of list) {
				if (!tr?.id || seen.has(tr.id)) continue;
				seen.add(tr.id);
				out.push(tr);
				if (out.length >= 20) return;
			}
		};
		const liked = api.getCached<PageView>('page:playlist:LM');
		if (normPlaylistId !== 'LM') push(liked?.tracks);
		const home = api.getCached<MoreView>('home');
		if (home) {
			for (const s of home.shelves) {
				if (s.tracks) push(s.tracks);
			}
		}
		push(player.queue);
		push(offline.tracks.map((item) => item.track));
		return out;
	});

	$effect(() => {
		if (!target) {
			query = '';
			results = [];
			loading = false;
			searchError = false;
			searchCtl?.abort();
			searchCtl = null;
			if (debounceTimer) clearTimeout(debounceTimer);
			debounceTimer = null;
			return;
		}
		const trimmed = query.trim();
		if (!trimmed) {
			searchCtl?.abort();
			searchCtl = null;
			if (debounceTimer) clearTimeout(debounceTimer);
			debounceTimer = null;
			results = [];
			loading = false;
			searchError = false;
			return;
		}
		loading = true;
		searchError = false;
		if (debounceTimer) clearTimeout(debounceTimer);
		debounceTimer = setTimeout(() => {
			searchCtl?.abort();
			const ctl = (searchCtl = new AbortController());
			void api
				.search(trimmed, ctl.signal)
				.then((res) => {
					if (ctl.signal.aborted) return;
					results = res.tracks.slice(0, 25);
					loading = false;
				})
				.catch((e) => {
					if (isAbort(e) || ctl.signal.aborted) return;
					results = [];
					loading = false;
					searchError = true;
				});
		}, 260);
		return () => {
			if (debounceTimer) clearTimeout(debounceTimer);
		};
	});

	const displayedTracks = $derived(query.trim() ? results : suggestions);

	function close() {
		ui.closeMobileAddSongsToPlaylist();
	}

	function toggleSong(track: Track) {
		if (!target) return;
		const inList = membership.has(target.playlistId, track.id);
		const next = !inList;
		if (next) {
			addedPopId = null;
			requestAnimationFrame(() => {
				addedPopId = track.id;
			});
		}
		toggleTrackInPlaylist(target.playlistId, target.playlistTitle, track, next);
	}
</script>

{#if target}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		class="fixed inset-0 z-[84] flex items-end justify-center bg-[var(--mob-scrim-modal)]"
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
			transition:fly={{ y: 380, duration: 260, easing: cubicOut }}
			use:swipeSheet={{ onClose: close }}
			role="dialog"
			aria-modal="true"
			aria-label={t('mobile.addSongs.title')}
			data-mobile-sheet="add-songs"
			class="flex max-h-[86dvh] w-full max-w-[480px] flex-col rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] pt-3 shadow-2xl"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 16px)"
		>
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 shrink-0 rounded-full bg-[var(--mob-ink-muted)]/35"></div>

			<div class="flex shrink-0 items-center justify-between gap-2 px-5 pb-3">
				<div class="min-w-0">
					<h2 class="truncate text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('mobile.addSongs.title')}
					</h2>
					<p class="truncate text-[12px] font-medium text-[var(--mob-ink-secondary)]">
						{target.playlistTitle}
					</p>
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

			<!-- Search Input -->
			<div class="shrink-0 px-4 pb-3">
				<div class="flex h-[44px] items-center gap-2.5 rounded-full border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-4 focus-within:border-[var(--mob-accent-crimson)]">
					<PhosphorIcon name="magnifying-glass-bold" size={16} class="shrink-0 text-[var(--mob-ink-muted)]" />
					<input
						bind:this={searchInput}
						type="search"
						bind:value={query}
						placeholder={t('mobile.addSongs.searchPlaceholder')}
						aria-label={t('mobile.addSongs.searchPlaceholder')}
						class="h-full min-w-0 flex-1 bg-transparent text-[14px] text-[var(--mob-ink-primary)] placeholder:text-[var(--mob-ink-muted)] outline-none"
					/>
					{#if query}
						<button
							type="button"
							onclick={() => {
								query = '';
								searchInput?.focus();
							}}
							aria-label={t('search.clear')}
							class="grid size-8 -mr-1.5 shrink-0 place-items-center rounded-full text-[var(--mob-ink-muted)]"
						>
							<PhosphorIcon name="x-bold" size={14} />
						</button>
					{/if}
				</div>
			</div>

			<!-- Track Results / Suggestions -->
			<div class="sheet-scroll min-h-[240px] flex-1 overflow-y-auto px-4">
				{#if !query.trim() && displayedTracks.length > 0}
					<p class="mb-2 px-1 text-[11px] font-bold tracking-[0.08em] text-[var(--mob-ink-muted)] uppercase">
						{t('mobile.addSongs.suggestions')}
					</p>
				{/if}

				{#if loading}
					<div class="space-y-2.5 py-2" role="status" aria-label={t('common.loading')}>
						{#each [0, 1, 2, 3, 4] as idx (idx)}
							<div class="flex h-14 items-center gap-3">
								<div class="size-11 animate-pulse rounded-[10px] bg-[var(--mob-bg-surface)]"></div>
								<div class="flex-1 space-y-1.5">
									<div class="h-3.5 w-2/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
									<div class="h-2.5 w-1/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
								</div>
							</div>
						{/each}
					</div>
				{:else if searchError}
					<p class="py-10 text-center text-[13px] text-[var(--mob-ink-secondary)]">
						{t('page.error.title')}
					</p>
				{:else if displayedTracks.length > 0}
					<div class="divide-y divide-[var(--mob-border-hairline)]">
						{#each displayedTracks as track (track.id)}
							{@const inList = membership.has(target.playlistId, track.id)}
							<div class="flex h-[60px] items-center gap-3">
								<Cover
									hue={track.hue}
									src={offline.getTrack(track.id)?.cover ?? track.cover}
									px={96}
									class="size-11 shrink-0 rounded-[10px]"
								/>
								<div class="min-w-0 flex-1">
									<p class="truncate text-[14px] font-semibold text-[var(--mob-ink-primary)]">{track.title}</p>
									<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">{track.artist}</p>
								</div>
								<button
									type="button"
									onclick={() => toggleSong(track)}
									aria-label={inList ? t('mobile.actions.removeFromPlaylist') : t('mobile.addSongs.title')}
									aria-pressed={inList}
									class={[
										'grid size-10 shrink-0 place-items-center rounded-full border transition-colors',
										inList
											? 'border-[var(--mob-accent-success)]/30 bg-[var(--mob-accent-success)]/14 text-[var(--mob-accent-success)]'
											: 'border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] text-[var(--mob-ink-primary)]',
										addedPopId === track.id && 'mob-check-pop'
									]}
								>
									<PhosphorIcon name={inList ? 'check-bold' : 'plus-bold'} size={17} />
								</button>
							</div>
						{/each}
					</div>
				{:else}
					<p class="py-12 text-center text-[13px] text-[var(--mob-ink-secondary)]">
						{query.trim() ? t('page.noMatch', { q: query.trim() }) : t('mobile.addSongs.searchPlaceholder')}
					</p>
				{/if}
			</div>

			<div class="shrink-0 px-4 pt-3">
				<button
					type="button"
					onclick={close}
					class="flex h-12 w-full items-center justify-center rounded-full bg-[var(--mob-play-cta-bg)] text-[15px] font-semibold text-[var(--mob-play-cta-ink)]"
				>
					{t('mobile.addToPlaylist.done')}
				</button>
			</div>
		</div>
	</div>
{/if}
