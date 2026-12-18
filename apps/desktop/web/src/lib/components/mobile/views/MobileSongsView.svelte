<script lang="ts">
	import { goto } from '$app/navigation';
	import InfiniteScroll from '#lib/components/shared/ui/InfiniteScroll.svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { edgeBackSwipe } from '#lib/mobile/gestures.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { i18n, t, tn } from '#lib/shared/i18n.svelte.ts';
	import type { Track } from '#lib/shared/mock.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		tracks,
		loading = false,
		error = false,
		hasMore = false,
		loadingMore = false,
		moreError = false,
		onretry,
		onloadmore
	}: {
		tracks: Track[];
		loading?: boolean;
		error?: boolean;
		hasMore?: boolean;
		loadingMore?: boolean;
		moreError?: boolean;
		onretry: () => void;
		onloadmore: () => void;
	} = $props();

	let query = $state('');
	let sort = $state<'recent' | 'alphabetical'>('recent');

	const INITIAL_TRACK_BATCH = 36;
	const TRACK_BATCH_STEP = 48;
	let visibleTrackCount = $state(INITIAL_TRACK_BATCH);
	let trackSentinel = $state<HTMLElement | null>(null);

	$effect(() => {
		void query;
		void sort;
		visibleTrackCount = INITIAL_TRACK_BATCH;
	});

	$effect(() => {
		const el = trackSentinel;
		if (!el || typeof IntersectionObserver === 'undefined') return;
		const obs = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) {
					visibleTrackCount += TRACK_BATCH_STEP;
				}
			},
			{ rootMargin: '650px 0px' }
		);
		obs.observe(el);
		return () => obs.disconnect();
	});

	const collator = $derived(new Intl.Collator(i18n.locale, { numeric: true, sensitivity: 'base' }));

	const filteredTracks = $derived.by(() => {
		const needle = query.trim().toLowerCase();
		const base = needle
			? tracks.filter(
					(tr) =>
						tr.title.toLowerCase().includes(needle) ||
						tr.artist.toLowerCase().includes(needle) ||
						tr.album.toLowerCase().includes(needle)
				)
			: tracks;
		if (sort === 'alphabetical') {
			return [...base].sort((a, b) => collator.compare(a.title, b.title));
		}
		return base;
	});

	const totalSeconds = $derived(tracks.reduce((sum, tr) => sum + (tr.duration || 0), 0));
	const totalDuration = $derived.by(() => {
		const mins = Math.round(totalSeconds / 60);
		if (mins >= 60) {
			return t('mobile.durationHoursMinutes', { h: Math.floor(mins / 60), m: mins % 60 });
		}
		return t('collection.minutes', { n: Math.max(0, mins) });
	});

	function goBack() {
		if (typeof history !== 'undefined' && history.length > 1) {
			history.back();
		} else {
			void goto('/library');
		}
	}
</script>

<div use:edgeBackSwipe={{ onBack: goBack }} class="mob-page-in min-w-0 pb-6 text-[var(--mob-ink-primary)]" data-mobile-songs>
	<!-- Topbar (44px): Back + Sort Toggle -->
	<header class="flex h-[44px] items-center justify-between px-2">
		<button
			type="button"
			onclick={goBack}
			aria-label={t('nav.back')}
			class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
		>
			<PhosphorIcon name="caret-left-bold" size={20} />
		</button>
		<button
			type="button"
			onclick={() => (sort = sort === 'recent' ? 'alphabetical' : 'recent')}
			aria-label={t('list.sort')}
			aria-pressed={sort === 'alphabetical'}
			class={[
				'grid size-11 place-items-center rounded-full active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
				sort === 'alphabetical' ? 'text-[var(--mob-accent-crimson)]' : 'text-[var(--mob-ink-primary)]'
			]}
		>
			<PhosphorIcon name="arrows-down-up-bold" size={19} />
		</button>
	</header>

	<div class="px-4 pt-1">
		<h1 class="text-[28px] font-bold tracking-[-0.025em] text-[var(--mob-ink-primary)]">
			{t('mobile.tracksTitle')}
		</h1>
		<p class="mt-0.5 text-[13px] font-medium text-[var(--mob-ink-secondary)] tabular-nums">
			{t('mobile.tracksSummary', {
				tracks: tn('collection.tracks', tracks.length),
				duration: totalDuration
			})}
		</p>

		<!-- Filter Input Pill (h-38px, rounded-19px) -->
		<div class="mt-3 flex h-[38px] items-center gap-2 rounded-[19px] bg-[var(--mob-bg-surface)] px-3.5 focus-within:ring-2 focus-within:ring-[var(--mob-accent-crimson)]">
			<PhosphorIcon name="magnifying-glass-bold" size={15} class="shrink-0 text-[var(--mob-ink-muted)]" />
			<input
				type="search"
				value={query}
				placeholder={t('mobile.tracksFilter')}
				aria-label={t('mobile.tracksFilter')}
				oninput={(e) => (query = (e.currentTarget as HTMLInputElement).value)}
				class="h-full min-w-0 flex-1 bg-transparent text-[13px] text-[var(--mob-ink-primary)] placeholder:text-[var(--mob-ink-muted)] outline-none"
			/>
			{#if query}
				<button
					type="button"
					onclick={() => (query = '')}
					aria-label={t('search.clear')}
					class="grid size-11 -mr-2 shrink-0 place-items-center rounded-full text-[var(--mob-ink-muted)] active:scale-90"
				>
					<PhosphorIcon name="x-bold" size={14} />
				</button>
			{/if}
		</div>

		<!-- Action Pills: Tout lire + Aléatoire -->
		<div class="mt-3 grid grid-cols-2 gap-2.5">
			<button
				type="button"
				disabled={filteredTracks.length === 0}
				onclick={() => {
					player.shuffle = false;
					player.play(filteredTracks, 0);
				}}
				class="flex h-11 items-center justify-center gap-2 rounded-[22px] bg-[var(--mob-play-cta-bg)] text-[14px] font-semibold text-[var(--mob-play-cta-ink)] disabled:opacity-40 active:scale-[0.98]"
			>
				<PhosphorIcon name="play-fill" size={16} />
				<span>{t('common.playAll')}</span>
			</button>
			<button
				type="button"
				disabled={filteredTracks.length === 0}
				onclick={() => player.playShuffled(filteredTracks)}
				class="flex h-11 items-center justify-center gap-2 rounded-[22px] bg-[var(--mob-bg-surface)] text-[14px] font-semibold text-[var(--mob-ink-primary)] disabled:opacity-40 active:scale-[0.98]"
			>
				<PhosphorIcon name="shuffle-bold" size={16} />
				<span>{t('collection.shuffle')}</span>
			</button>
		</div>
	</div>

	<div class="mt-3 px-3">
		{#if loading && tracks.length === 0}
			<div class="space-y-3 px-1 pt-2" role="status" aria-label={t('common.loading')}>
				{#each [0, 1, 2, 3, 4, 5] as i (i)}
					<div class="flex h-14 items-center gap-3">
						<div class="size-10 animate-pulse rounded-[10px] bg-[var(--mob-bg-surface)]"></div>
						<div class="flex-1 space-y-1.5">
							<div class="h-3.5 w-2/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
							<div class="h-2.5 w-1/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
						</div>
					</div>
				{/each}
			</div>
		{:else if inTauri && !auth.signedIn && tracks.length === 0}
			<div class="flex flex-col items-center gap-3 px-6 py-16 text-center">
				<PhosphorIcon name="user-fill" size={34} class="text-[var(--mob-ink-muted)]" />
				<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">{t('account.signIn')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('mobile.connectAccountPrompt')}</p>
				<button
					type="button"
					onclick={() => (ui.mobileAccountSheetOpen = true)}
					class="mt-1 h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-95"
				>
					{t('mobile.settings.connectGoogle')}
				</button>
			</div>
		{:else if error && tracks.length === 0}
			<div class="flex flex-col items-center gap-3 px-4 py-14 text-center">
				<p class="text-[15px] font-semibold text-[var(--mob-ink-primary)]">{t('page.error.title')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('page.error.hint')}</p>
				<button
					type="button"
					onclick={onretry}
					class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
				>
					{t('common.retry')}
				</button>
			</div>
		{:else if filteredTracks.length > 0}
			<div class="divide-y divide-[var(--mob-border-hairline)]">
				{#each filteredTracks.slice(0, visibleTrackCount) as track, i (track.id + ':' + i)}
					<MobileTrackRow
						{track}
						index={i}
						action="heart"
						onplay={() => player.play(filteredTracks, i)}
					/>
				{/each}
			</div>
			{#if visibleTrackCount < filteredTracks.length}
				<div bind:this={trackSentinel} class="h-6 w-full" aria-hidden="true"></div>
			{/if}
			<InfiniteScroll {hasMore} loading={loadingMore} error={moreError} {onloadmore} />
		{:else}
			<div class="flex flex-col items-center gap-2 px-6 py-14 text-center">
				<PhosphorIcon name="heart-fill" size={32} class="text-[var(--mob-ink-muted)]" />
				<p class="text-[16px] font-bold text-[var(--mob-ink-primary)]">
					{query.trim() ? t('page.noMatch', { q: query.trim() }) : t('empty.likedTitle')}
				</p>
				{#if !query.trim()}
					<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('empty.likedHint')}</p>
				{/if}
			</div>
		{/if}
	</div>
</div>
