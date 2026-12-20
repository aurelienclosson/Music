<!--
  Compact Desktop Queue popover trigger and dropdown dialog.
  Provides inline upcoming-queue inspection and clear-upcoming controls in compact player contexts.
-->
<script lang="ts">
	import { ListMusic, X } from '#lib/icons/index.ts';
	import { tick } from 'svelte';
	import { fly } from 'svelte/transition';
	import IconButton from '#lib/components/shared/ui/IconButton.svelte';
	import QueueList from '#lib/components/shared/tracks/QueueList.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';

	// Queue access stays in the dock at every desktop width, independently of the library layout.

	const id = $props.id();
	let open = $state(false);
	let root = $state<HTMLElement>();
	let trigger = $state<HTMLButtonElement>();
	let dialog = $state<HTMLDivElement>();
	const visibleCount = $derived((player.current ? 1 : 0) + player.upNext.length);

	async function toggle() {
		open = !open;
		if (!open) return;
		await tick();
		if (open) dialog?.focus();
	}

	function close(restoreFocus = false) {
		open = false;
		if (restoreFocus) trigger?.focus();
	}

	function outside(e: PointerEvent) {
		if (open && root && !root.contains(e.target as Node)) close();
	}

	function key(e: KeyboardEvent) {
		if (!open || e.key !== 'Escape') return;
		e.preventDefault();
		e.stopPropagation();
		close(true);
	}

	function blur(e: FocusEvent) {
		if (open && e.relatedTarget instanceof Node && !root?.contains(e.relatedTarget)) close();
	}

	function clearUpcoming() {
		player.clearUpcoming();
		toast.show(t('toast.queueCleared'));
		// Clearing removes this action; keep keyboard focus inside the open queue.
		dialog?.focus();
	}
</script>

<svelte:window onpointerdown={outside} onkeydown={key} />

<div class="relative" bind:this={root} onfocusout={blur}>
	<button
		bind:this={trigger}
		type="button"
		onclick={() => void toggle()}
		aria-label={t('player.queue')}
		title={t('player.queue')}
		aria-haspopup="dialog"
		aria-expanded={open}
		aria-controls={open ? `${id}-queue` : undefined}
		class={['player-extra state relative grid size-9 shrink-0 place-items-center rounded-full transition-[transform,background-color,color,box-shadow] duration-250 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.06] active:scale-[0.92]', open ? 'bg-primary/15 text-primary ring-1 ring-primary/35' : 'text-on-surface-variant hover:text-on-surface']}
	>
		<ListMusic size={21} fill={open ? 'currentColor' : 'none'} />
		{#if open}<span aria-hidden="true" class="absolute bottom-1 left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>{/if}
	</button>

	{#if open}
		<div
			bind:this={dialog}
			id={`${id}-queue`}
			role="dialog"
			tabindex="-1"
			aria-labelledby={`${id}-title`}
			onkeydown={key}
			transition:fly={{ y: 8, duration: 150 }}
			class="absolute right-0 bottom-[calc(100%+24px)] z-50 flex max-h-[min(60vh,460px)] w-[360px] max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-2xl border border-on-surface/12 bg-surface-container-high/96 dark:bg-[#221c19]/96 [box-shadow:var(--seaow-shadow-floating,0_16px_42px_-8px_rgb(33_26_22/0.22)),var(--seaow-glass-inset,inset_0_1px_0_0_rgb(255_255_255/0.12))] backdrop-blur-2xl"
		>
			<div class="flex shrink-0 items-center justify-between gap-2 pl-5 pr-3 pt-3 pb-2">
				<div class="flex min-w-0 items-center gap-2">
					<h2 id={`${id}-title`} class="truncate text-title-md">{t('player.queue')}</h2>
					{#if visibleCount > 0}<span class="shrink-0 rounded-full bg-on-surface/7 px-2 py-0.5 text-label-sm tabular-nums text-on-surface-variant">{visibleCount}</span>{/if}
				</div>
				<div class="flex shrink-0 items-center gap-1">
				{#if player.upNext.length > 0}
					<button
						type="button"
						onclick={clearUpcoming}
						class="state rounded-full px-2.5 py-1 text-label-sm text-on-surface-variant hover:text-error transition-colors"
					>
						{t('queue.clear')}
					</button>
				{/if}
					<IconButton label={t('panel.close')} class="size-8" onclick={() => close(true)}><X size={18} /></IconButton>
				</div>
			</div>
			<div class="min-h-0 flex-1 overflow-y-auto overscroll-contain px-2 pb-3 [scrollbar-width:none]">
				{#if player.current}
					<p class="px-4 pb-1 text-label-lg text-on-surface-variant">{t('queue.nowPlaying')}</p>
				{:else}
					<div class="flex flex-col items-center px-5 py-6 text-center">
						<ListMusic size={28} class="mb-3 text-on-surface-variant/50" />
						<p class="text-body-md font-medium text-on-surface">{t('player.nothing')}</p>
						<p class="mt-1 text-body-sm text-on-surface-variant">{t('queue.emptyHint')}</p>
					</div>
				{/if}
				<QueueList variant="dropdown" />
				{#if player.current && player.upNext.length === 0}
					<div class="mx-3 mt-3 border-t border-on-surface/8 px-2 pt-4 pb-2 text-center">
						<p class="text-body-md text-on-surface-variant">{t('queue.empty')}</p>
						<p class="mt-1 text-body-sm text-on-surface-variant/70">{t('queue.emptyHint')}</p>
					</div>
				{/if}
			</div>
		</div>
	{/if}
</div>
