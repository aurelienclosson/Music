<script lang="ts">
	import { Play } from '#lib/icons/index.ts';
	import { api, isAbort, type ShelfView } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import PageState from '#lib/components/shared/layout/PageState.svelte';
	import TrackList from '#lib/components/shared/tracks/TrackList.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { untrack } from 'svelte';
	import MobileTrackRow from '#lib/components/mobile/ui/MobileTrackRow.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	// The account's listening history, one section per period ("Today", "Yesterday"…). Signed out
	// there is nothing to show; in a browser the demo data stands in.
	const cached = api.getCached<ShelfView[]>('history');
	let status = $state<'loading' | 'ready' | 'error'>(
		auth.ready && !auth.signedIn ? 'ready' : cached ? 'ready' : 'loading'
	);
	let days = $state.raw<ShelfView[]>(cached ? cached.filter((d) => d.tracks?.length) : []);
	let attempt = $state(0);

	$effect(() => {
		void attempt;
		if (!auth.ready) return;
		if (!auth.signedIn) {
			days = [];
			status = 'ready';
			return;
		}

		const hasDays = untrack(() => days.length > 0);
		if (!hasDays || attempt > 0) status = 'loading';

		const ctl = new AbortController();

		const unsub = api.subscribe<ShelfView[]>('history', (fresh) => {
			try {
				if (Array.isArray(fresh)) {
					days = fresh.filter((d) => d.tracks && d.tracks.length > 0);
				}
				status = 'ready';
			} catch (err) {
				console.error('[History] subscribe error:', err);
				if (untrack(() => days.length === 0)) status = 'error';
			}
		});

		(async () => {
			try {
				const v = await api.history(ctl.signal);
				if (ctl.signal.aborted) return;
				days = (v ?? []).filter((d) => d.tracks && d.tracks.length > 0);
				status = 'ready';
			} catch (e: unknown) {
				if (ctl.signal.aborted || isAbort(e)) return;
				console.error('[History] Failed to load history:', e);
				const currentDays = untrack(() => days.length);
				if (currentDays === 0 || attempt > 0) {
					status = 'error';
				}
			}
		})();

		return () => {
			ctl.abort();
			unsub();
		};
	});
</script>

<svelte:boundary>
{#if ui.mobile}
	<div class="mob-page-in min-w-0 space-y-6 pb-8 pt-2 text-[var(--mob-ink-primary)]" data-mobile-history>
		{#if status === 'error'}
			<div class="flex flex-col items-center gap-3 px-6 py-16 text-center">
				<p class="text-[16px] font-bold">{t('page.error.title')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">{t('page.error.hint')}</p>
				<button
					type="button"
					onclick={() => attempt++}
					class="h-11 rounded-full bg-[var(--mob-play-cta-bg)] px-6 text-[14px] font-semibold text-[var(--mob-play-cta-ink)]"
				>
					{t('common.retry')}
				</button>
			</div>
		{:else if status !== 'ready'}
			<div class="space-y-3 px-4" role="status" aria-label={t('common.loading')}>
				{#each [0, 1, 2, 3, 4] as i (i)}
					<div class="flex h-14 items-center gap-3">
						<div class="size-10 animate-pulse rounded-[10px] bg-[var(--mob-bg-surface)]"></div>
						<div class="flex-1 space-y-1.5">
							<div class="h-3.5 w-2/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
							<div class="h-2.5 w-1/3 animate-pulse rounded bg-[var(--mob-bg-surface)]"></div>
						</div>
					</div>
				{/each}
			</div>
		{:else if days.length === 0}
			<div class="flex flex-col items-center gap-2 px-6 py-16 text-center">
				<PhosphorIcon name="clock-fill" size={32} class="text-[var(--mob-ink-muted)]" />
				<p class="text-[16px] font-bold">{t('history.empty')}</p>
				<p class="text-[13px] text-[var(--mob-ink-secondary)]">
					{t(isAndroid && auth.signedIn ? 'history.mobileEmptyHint' : 'history.emptyHint')}
				</p>
			</div>
		{:else}
			{#each days as day, i (i)}
				{@const tracks = day.tracks ?? []}
				{#if tracks.length > 0}
					<section class="px-3">
						<div class="mb-1.5 flex items-center justify-between px-1">
							<h2 class="text-[19px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
								{day.title}
							</h2>
							<button
								type="button"
								onclick={() => player.play(tracks, 0)}
								class="min-h-11 px-2 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-70"
							>
								{t('common.playAll')}
							</button>
						</div>
						<div class="divide-y divide-[var(--mob-border-hairline)]">
							{#each tracks as track, idx (track.id + ':' + idx)}
								<MobileTrackRow
									{track}
									index={idx}
									action="heart"
									onplay={() => player.play(tracks, idx)}
								/>
							{/each}
						</div>
					</section>
				{/if}
			{/each}
		{/if}
	</div>
{:else}
	<h1 class="rise mb-6 text-headline-md">{t('nav.history')}</h1>

	<div class="space-y-9 pb-6">
		{#if status !== 'ready'}
			<PageState {status} onretry={() => attempt++} />
		{:else if days.length === 0}
			<div class="grid justify-items-center gap-2 py-16 text-center">
				<p class="text-title-md">{t('history.empty')}</p>
				<p class="text-body-md text-on-surface-variant">{t(isAndroid && auth.signedIn ? 'history.mobileEmptyHint' : 'history.emptyHint')}</p>
			</div>
		{:else}
			{#each days as day, i (i)}
				{@const tracks = day.tracks ?? []}
				{#if tracks.length > 0}
					<section>
						<div class="mb-2 flex items-center gap-3">
							<h2 class="text-title-lg">{day.title}</h2>
							<Button variant="text" onclick={() => player.play(tracks, 0)}>
								{#snippet icon()}<Play size={18} fill="currentColor" />{/snippet}
								{t('common.playAll')}
							</Button>
						</div>
						<TrackList {tracks} showAlbum />
					</section>
				{/if}
			{/each}
		{/if}
	</div>
{/if}
	{#snippet failed(error, reset)}
		<div class="space-y-9 pb-6">
			<PageState status="error" onretry={() => { attempt++; reset(); }} />
		</div>
	{/snippet}
</svelte:boundary>
