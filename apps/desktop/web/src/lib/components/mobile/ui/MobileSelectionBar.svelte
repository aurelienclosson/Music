<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { mobileSelection } from '#lib/mobile/selection.svelte.ts';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { toggleTrackInPlaylist } from '#lib/shared/picker.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let actionsOpen = $state(false);

	const canRemoveFromPlaylist = $derived(
		Boolean(mobileSelection.context?.removable && mobileSelection.context?.playlistId)
	);

	$effect(() => {
		if (!mobileSelection.active) {
			actionsOpen = false;
		}
	});

	$effect(() => {
		if (!actionsOpen) return;
		return registerMobileOverlay(() => {
			actionsOpen = false;
		});
	});

	function closeActions() {
		actionsOpen = false;
	}

	function exitSelection() {
		actionsOpen = false;
		mobileSelection.exit();
	}

	function enqueueSelected() {
		const list = [...mobileSelection.tracks];
		if (list.length === 0) return;
		player.enqueue(list);
		toast.show(t('toast.addedToQueue'));
		exitSelection();
	}

	function addToPlaylistSelected() {
		const list = [...mobileSelection.tracks];
		if (list.length === 0) return;
		exitSelection();
		ui.openMobileAddToPlaylist(list);
	}

	function downloadSelected() {
		const list = [...mobileSelection.tracks];
		if (list.length === 0) return;
		for (const tr of list) {
			if (!offline.isDownloaded(tr.id) && !offline.isDownloading(tr.id)) {
				void offline.toggleTrack(tr);
			}
		}
		exitSelection();
	}

	function removeFromPlaylistSelected() {
		const ctx = mobileSelection.context;
		if (!ctx?.playlistId) return;
		const list = [...mobileSelection.tracks];
		const title = ctx.playlistTitle ?? '';
		for (const tr of list) {
			toggleTrackInPlaylist(ctx.playlistId, title, tr, false);
		}
		exitSelection();
	}
</script>

{#if mobileSelection.active}
	<!-- Validated Penpot Screen D18/N18: Fixed Viewport-Root Top Bar ([<] N titre(s) sélectionné(s) [⋮]) -->
	<div
		transition:fly={{ y: -32, duration: 220, easing: cubicOut }}
		data-mobile-selection-bar
		class="fixed inset-x-0 top-0 z-[72] border-b border-[var(--mob-border-hairline)] bg-[var(--mob-bg-nav-glass)] pt-[env(safe-area-inset-top,0px)] text-[var(--mob-ink-primary)] backdrop-blur-2xl saturate-180 [box-shadow:0_8px_24px_-8px_var(--mob-shadow-soft)]"
	>
		<div class="grid h-[56px] grid-cols-[44px_minmax(0,1fr)_44px] items-center gap-2 px-3">
			<button
				type="button"
				onclick={exitSelection}
				aria-label={t('common.close')}
				class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="caret-left-bold" size={20} />
			</button>

			<span class="truncate text-center text-[17px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
				{tn('mobile.selection.count', mobileSelection.count)}
			</span>

			<button
				type="button"
				onclick={() => (actionsOpen = !actionsOpen)}
				aria-label={t('mobile.selection.actionsTitle')}
				aria-expanded={actionsOpen}
				data-mobile-selection-actions-btn
				class="grid size-11 place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
			>
				<PhosphorIcon name="dots-three-vertical-bold" size={20} />
			</button>
		</div>
	</div>

	{#if actionsOpen}
		<!-- Spring Bulk Actions Sheet opened from top-right ⋮ (never obscures the list while picking tracks) -->
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			transition:fade={{ duration: 180 }}
			class="fixed inset-0 z-[82] flex items-end justify-center bg-[var(--mob-scrim-modal)] backdrop-blur-sm"
			onclick={(e) => {
				if (e.target === e.currentTarget) closeActions();
			}}
			onkeydown={(e) => {
				if (e.key === 'Escape') {
					e.preventDefault();
					e.stopPropagation();
					closeActions();
				}
			}}
		>
			<div
				transition:fly={{ y: 320, duration: 280, easing: cubicOut }}
				role="dialog"
				aria-modal="true"
				aria-label={t('mobile.selection.actionsTitle')}
				data-mobile-sheet="selection-actions"
				class="w-full max-w-[480px] rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-5 pt-3 text-[var(--mob-ink-primary)] shadow-2xl"
				style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 22px)"
			>
				<div class="mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--mob-border-hairline)]" aria-hidden="true"></div>

				<div class="mb-3 flex items-center justify-between gap-2 px-1">
					<h2 class="truncate text-[18px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{tn('mobile.selection.count', mobileSelection.count)}
					</h2>
					<button
						type="button"
						onclick={closeActions}
						aria-label={t('common.close')}
						class="grid size-9 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95"
					>
						<PhosphorIcon name="x-bold" size={15} />
					</button>
				</div>

				<div class="flex flex-col gap-0.5">
					<button
						type="button"
						onclick={enqueueSelected}
						class="flex min-h-[52px] w-full items-center gap-3.5 rounded-[16px] px-3 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] transition-colors active:bg-[var(--mob-bg-surface)]"
					>
						<PhosphorIcon name="queue-fill" size={20} class="shrink-0 text-[var(--mob-ink-secondary)]" />
						<span class="truncate">{t('menu.addToQueue')}</span>
					</button>

					<button
						type="button"
						onclick={addToPlaylistSelected}
						class="flex min-h-[52px] w-full items-center gap-3.5 rounded-[16px] px-3 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] transition-colors active:bg-[var(--mob-bg-surface)]"
					>
						<PhosphorIcon name="list-plus-bold" size={20} class="shrink-0 text-[var(--mob-ink-secondary)]" />
						<span class="truncate">{t('menu.addToPlaylist')}</span>
					</button>

					<button
						type="button"
						onclick={downloadSelected}
						class="flex min-h-[52px] w-full items-center gap-3.5 rounded-[16px] px-3 text-left text-[15px] font-medium text-[var(--mob-ink-primary)] transition-colors active:bg-[var(--mob-bg-surface)]"
					>
						<PhosphorIcon name="download-simple-fill" size={20} class="shrink-0 text-[var(--mob-ink-secondary)]" />
						<span class="truncate">{t('mobile.selection.download')}</span>
					</button>

					{#if canRemoveFromPlaylist}
						<div class="my-1.5 h-px bg-[var(--mob-border-hairline)]"></div>
						<button
							type="button"
							onclick={removeFromPlaylistSelected}
							class="flex min-h-[52px] w-full items-center gap-3.5 rounded-[16px] px-3 text-left text-[15px] font-semibold text-[var(--mob-accent-crimson)] transition-colors active:bg-[var(--mob-accent-soft)]"
						>
							<PhosphorIcon name="trash-fill" size={20} class="shrink-0" />
							<span class="truncate">{t('mobile.actions.removeFromPlaylist')}</span>
						</button>
					{/if}
				</div>
			</div>
		</div>
	{/if}
{/if}
