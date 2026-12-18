<script lang="ts">
	import { ChevronLeft, ChevronUp, Heart, Trash2, X } from '#lib/icons/index.ts';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import IconButton from '#lib/components/shared/ui/IconButton.svelte';
	import QueueList from '#lib/components/shared/tracks/QueueList.svelte';
	import LyricsView from '#lib/components/shared/player/LyricsView.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui, type Panel } from '#lib/shared/ui.svelte.ts';

	let { drawer = false, panel = null }: { drawer?: boolean; panel?: Panel | null } = $props();
	// Rail passes its keyed mode so closing/switching can finish the outgoing content transition.
	const shownPanel = $derived(panel ?? ui.panel);
	const cur = $derived(player.current);
	const liked = $derived(cur ? ui.isLiked(cur.id) : false);

	let isClearing = $state(false);

	function handleClearQueue() {
		if (isClearing || player.upNext.length === 0) return;
		isClearing = true;
		setTimeout(() => {
			player.clearUpcoming();
			isClearing = false;
			toast.show(t('toast.queueCleared'));
		}, 140);
	}
</script>

{#if shownPanel}
	<section class="flex min-h-0 w-full min-w-[310px] xl:min-w-[334px] flex-1 flex-col" aria-label={shownPanel === 'queue' ? t('player.queue') : t('player.lyrics')}>
		<!-- Header: segmented [ Paroles | File d'attente ] + clear + close (Penpot N08/D08) -->
		<header class="flex shrink-0 items-center justify-between gap-2 px-3.5 pt-3.5 pb-2.5 whitespace-nowrap">
			<div class="flex min-w-0 items-center gap-1.5">
				{#if drawer && shownPanel === 'queue'}
					<IconButton
						label={t('nav.back')}
						class="size-8"
						onclick={() => {
							ui.panel = null;
							ui.libraryOpen = true;
						}}
					>
						<ChevronLeft size={18} />
					</IconButton>
				{/if}
				<div role="tablist" class="inline-flex h-8.5 items-center rounded-full border border-outline-variant/65 bg-surface-container-high/85 p-0.5">
					<button
						type="button"
						role="tab"
						aria-selected={shownPanel === 'lyrics'}
						onclick={() => (ui.panel = 'lyrics')}
						class={[
							'inline-flex h-full items-center justify-center rounded-full px-3 text-[12px] transition-colors cursor-pointer',
							shownPanel === 'lyrics'
								? 'bg-surface-container-highest font-semibold text-on-surface shadow-xs'
								: 'font-medium text-on-surface-variant hover:text-on-surface'
						]}
					>
						{t('player.lyrics')}
					</button>
					<button
						type="button"
						role="tab"
						aria-selected={shownPanel === 'queue'}
						onclick={() => (ui.panel = 'queue')}
						class={[
							'inline-flex h-full items-center justify-center gap-1.5 rounded-full px-3 text-[12px] transition-colors cursor-pointer',
							shownPanel === 'queue'
								? 'bg-surface-container-highest font-semibold text-on-surface shadow-xs'
								: 'font-medium text-on-surface-variant hover:text-on-surface'
						]}
					>
						<span>{t('mobile.queueTab')}</span>
					</button>
				</div>
			</div>
			<div class="flex shrink-0 items-center gap-1">
				{#if shownPanel === 'queue' && player.upNext.length > 0}
					<IconButton
						label={t('queue.clear')}
						disabled={isClearing}
						class="size-7.5"
						onclick={handleClearQueue}
					>
						<Trash2 size={15} class={['transition-all duration-150', isClearing ? 'scale-90 text-error' : 'hover:text-error active:scale-90']} />
					</IconButton>
				{/if}
				<IconButton
					label={t('panel.close')}
					class="size-7.5 bg-surface-container-high border border-outline-variant/55"
					onclick={() => {
						ui.panel = null;
						if (drawer) ui.libraryOpen = false;
					}}
				>
					<X size={15} />
				</IconButton>
			</div>
		</header>

		<!-- Active Track Mini-Card (Penpot N08/D08) -->
		{#if cur}
			<div class="mx-3.5 mb-2.5 flex shrink-0 items-center gap-2.5 rounded-2xl border border-outline-variant/60 bg-surface-container-high/75 p-2">
				<Cover hue={cur.hue} src={offline.getTrack(cur.id)?.cover ?? cur.cover} px={48} class="size-10 shrink-0 rounded-[9px] ring-1 ring-on-surface/10" />
				<div class="min-w-0 flex-1">
					<p class="truncate text-[13px] font-semibold leading-tight text-on-surface">{cur.title}</p>
					<p class="mt-0.5 truncate text-[11.5px] leading-tight text-on-surface-variant">{cur.artist}</p>
				</div>
				<button
					type="button"
					onclick={() => ui.toggleLike(cur)}
					aria-label={liked ? t('common.unlike') : t('common.like')}
					aria-pressed={liked}
					class={['state grid size-8 shrink-0 place-items-center rounded-full transition-colors cursor-pointer', liked ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface']}
				>
					<Heart size={15} fill={liked ? 'currentColor' : 'none'} />
				</button>
			</div>
		{/if}

		{#if shownPanel === 'lyrics'}
			<div class="relative min-h-0 flex-1"><LyricsView /></div>
		{:else}
			<div
				class={[
					'min-h-0 flex-1 overflow-y-auto px-3 pt-1 pb-3 overscroll-contain will-change-[scroll-position] transition-opacity duration-150',
					isClearing && 'opacity-40 pointer-events-none'
				]}
			>
				{#if player.current}
					<p class="px-3 pb-1 text-[10.5px] font-semibold uppercase tracking-[0.08em] text-on-surface-variant">{t('desktop.queue.nowPlayingTitle')}</p>
				{:else}
					<p class="px-4 py-6 text-center text-[13px] text-on-surface-variant">{t('player.nothing')}</p>
				{/if}
				<QueueList variant="panel" />
				{#if player.current && player.upNext.length === 0}
					<p class="px-4 py-6 text-center text-[12.5px] text-on-surface-variant/65">
						{t('queue.next')}: {t('library.empty')}
					</p>
				{/if}
			</div>
		{/if}

		<!-- Bottom Quick-Action Pills: Mode Focus · Plein écran (Penpot N08/D08) -->
		<footer class="grid shrink-0 grid-cols-2 gap-2 border-t border-outline-variant/50 p-3">
			<button
				type="button"
				disabled={!cur}
				onclick={() => ui.openDesktopFocus()}
				class="state flex h-9 items-center justify-center gap-1.5 rounded-full border border-outline-variant/65 bg-surface-container-high/85 px-3 text-[12px] font-semibold text-on-surface transition-colors hover:bg-surface-container-highest disabled:opacity-35 cursor-pointer"
			>
				<PhosphorIcon name="crosshair-fill" size={14} />
				<span class="truncate">{t('desktop.rail.focus')}</span>
			</button>
			<button
				type="button"
				disabled={!cur}
				onclick={() => ui.setExpanded(true)}
				class="state flex h-9 items-center justify-center gap-1.5 rounded-full border border-outline-variant/65 bg-surface-container-high/85 px-3 text-[12px] font-semibold text-on-surface transition-colors hover:bg-surface-container-highest disabled:opacity-35 cursor-pointer"
			>
				<ChevronUp size={15} />
				<span class="truncate">{t('desktop.rail.fullscreen')}</span>
			</button>
		</footer>
	</section>
{/if}
