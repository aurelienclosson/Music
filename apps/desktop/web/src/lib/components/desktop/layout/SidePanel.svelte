<!--
  Desktop v3 SidePanel content for `Paroles` (Lyrics) and `File d'attente` (Queue).
  Opened from the Floating Dock Player triggers without leaving the active route.
-->
<script lang="ts">
	import { ChevronLeft, Heart, Maximize, Trash2, X } from '#lib/icons/index.ts';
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
	<section
		class="flex min-h-0 w-full min-w-[310px] xl:min-w-[334px] flex-1 flex-col"
		aria-label={shownPanel === 'queue' ? t('player.queue') : t('player.lyrics')}
	>
		<header class="flex h-[52px] shrink-0 items-center justify-between gap-2 px-3.5 whitespace-nowrap">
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
				<div role="tablist" class="inline-flex h-8 items-center rounded-full border border-outline-variant/65 bg-surface-container-high/85 p-0.5">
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
					class="size-7.5"
					onclick={() => {
						ui.panel = null;
						if (drawer) ui.libraryOpen = false;
					}}
				>
					<X size={15} />
				</IconButton>
			</div>
		</header>

		{#if cur}
			<div class="mx-3.5 mb-2.5 flex shrink-0 items-center gap-2.5 rounded-xl border border-on-surface/[0.06] bg-surface-container-high/65 p-2">
				<Cover hue={cur.hue} src={offline.getTrack(cur.id)?.cover ?? cur.cover} px={48} class="size-9 shrink-0 rounded-[8px] ring-1 ring-on-surface/10" />
				<div class="min-w-0 flex-1">
					<p class="truncate text-[12.5px] font-semibold leading-tight text-on-surface">{cur.title}</p>
					<p class="mt-0.5 truncate text-[11px] leading-tight text-on-surface-variant">{cur.artist}</p>
				</div>
				<button
					type="button"
					onclick={() => ui.toggleLike(cur)}
					aria-label={liked ? t('common.unlike') : t('common.like')}
					aria-pressed={liked}
					class={['state grid size-7.5 shrink-0 place-items-center rounded-full transition-colors cursor-pointer', liked ? 'text-primary' : 'text-on-surface-variant hover:text-on-surface']}
				>
					<Heart size={14} fill={liked ? 'currentColor' : 'none'} />
				</button>
			</div>
		{/if}

		{#if shownPanel === 'lyrics'}
			<div class="relative min-h-0 flex-1"><LyricsView /></div>
		{:else}
			<div
				class={[
					'min-h-0 flex-1 overflow-y-auto px-3 pt-1 pb-24 overscroll-contain will-change-[scroll-position] transition-opacity duration-150',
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

		<footer class="grid shrink-0 grid-cols-2 gap-2 border-t border-on-surface/[0.06] p-3">
			<button
				type="button"
				disabled={!cur}
				onclick={() => ui.openDesktopFocus()}
				class="state flex h-8.5 items-center justify-center gap-1.5 rounded-full border border-outline-variant/65 bg-surface-container-high/85 px-3 text-[11.5px] font-semibold text-on-surface transition-colors hover:bg-surface-container-highest disabled:opacity-35 cursor-pointer"
			>
				<PhosphorIcon name="crosshair-fill" size={13} class="text-primary" />
				<span class="truncate">{t('desktop.rail.focus')}</span>
			</button>
			<button
				type="button"
				disabled={!cur}
				onclick={() => ui.setExpanded(true)}
				class="state flex h-8.5 items-center justify-center gap-1.5 rounded-full border border-outline-variant/65 bg-surface-container-high/85 px-3 text-[11.5px] font-semibold text-on-surface transition-colors hover:bg-surface-container-highest disabled:opacity-35 cursor-pointer"
			>
				<Maximize size={13} />
				<span class="truncate">{t('desktop.rail.fullscreen')}</span>
			</button>
		</footer>
	</section>
{/if}
