<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { api } from '#lib/shared/api.ts';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { isTrackInPlaylist, toggleTrackInPlaylist } from '#lib/shared/picker.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const targets = $derived(ui.mobileAddToPlaylist ?? []);
	const primaryTrack = $derived(targets[0] ?? null);
	const isBatch = $derived(targets.length > 1);
	const cover = $derived(primaryTrack ? (offline.getTrack(primaryTrack.id)?.cover ?? primaryTrack.cover) : undefined);

	let fetchedChoices = $state.raw<{ id: string; title: string }[] | null>(null);
	let loading = $state(false);
	const busyPlaylists = new Set<string>();

	$effect(() => {
		const track = primaryTrack;
		if (!track) {
			fetchedChoices = null;
			return;
		}
		if (!inTauri) {
			fetchedChoices = null;
			return;
		}
		loading = true;
		api
			.playlistsFor(track.id)
			.then((list) => {
				fetchedChoices = list.map(({ id, title }) => ({ id, title }));
				for (const item of list) {
					if (item.contains) membership.seed(item.id, [track.id]);
					void membership.read(item.id);
				}
			})
			.catch(() => {
				fetchedChoices = null;
			})
			.finally(() => {
				loading = false;
			});
	});

	const playlists = $derived.by(() => {
		const userPlaylists = library.playlists.filter((p) => {
			const k = playlistKey(p.id);
			return k !== 'LM' && k !== 'liked' && k !== 'on-repeat' && k !== 'SE' && !k.startsWith('RD') && !k.startsWith('MPSP');
		});
		if (!inTauri || !fetchedChoices) {
			return userPlaylists.map((p) => ({
				id: p.id,
				title: p.title,
				cover: p.cover,
				hue: p.hue,
				mosaic: p.mosaic,
				subtitle: p.subtitle
			}));
		}
		const byKey = new Map(userPlaylists.map((p) => [playlistKey(p.id), p]));
		return fetchedChoices.map((c) => {
			const local = byKey.get(playlistKey(c.id));
			return {
				id: c.id,
				title: c.title,
				cover: local?.cover,
				hue: local?.hue ?? 220,
				mosaic: local?.mosaic,
				subtitle: local?.subtitle
			};
		});
	});

	const summaryText = $derived.by(() => {
		if (!primaryTrack) return '';
		if (isBatch) return tn('mobile.tracksCount', targets.length);
		const parts: string[] = [];
		if (primaryTrack.artist) parts.push(primaryTrack.artist);
		if (ui.isLiked(primaryTrack.id)) parts.push(t('mobile.addToPlaylist.liked'));
		const count = inTauri
			? membership.playlistCountFor(primaryTrack.id)
			: playlists.filter((p) => isTrackInPlaylist(p.id, primaryTrack.id)).length;
		if (count > 0) parts.push(tn('mobile.addToPlaylist.playlistsCount', count));
		return parts.join(' · ');
	});

	function isChecked(playlistId: string): boolean {
		if (targets.length === 0) return false;
		return targets.every((tr) => isTrackInPlaylist(playlistId, tr.id));
	}

	async function handleToggle(playlistId: string, playlistTitle: string) {
		if (targets.length === 0) return;
		if (targets.length === 1) {
			toggleTrackInPlaylist(playlistId, playlistTitle, targets[0]);
			return;
		}
		const key = playlistKey(playlistId);
		if (busyPlaylists.has(key)) return;
		const seen = new Set<string>();
		const uniqueTargets = targets.filter((tr) => {
			if (!tr?.id || seen.has(tr.id)) return false;
			seen.add(tr.id);
			return true;
		});
		const allPresent = isChecked(playlistId);
		if (allPresent) {
			for (const tr of uniqueTargets) {
				toggleTrackInPlaylist(playlistId, playlistTitle, tr, false);
			}
			return;
		}
		const missing = uniqueTargets.filter((tr) => !isTrackInPlaylist(playlistId, tr.id));
		if (missing.length === 0) return;
		if (!inTauri) {
			for (const tr of missing) {
				toggleTrackInPlaylist(playlistId, playlistTitle, tr, true);
			}
			toast.show(t('toast.tracksAddedToPlaylist', { name: playlistTitle }));
			return;
		}
		busyPlaylists.add(key);
		try {
			await api.addTracksToPlaylist(
				playlistId,
				missing.map((tr) => tr.id)
			);
			for (const tr of missing) {
				membership.set(playlistId, tr.id, true);
				membership.announce(playlistId, tr, true);
			}
			toast.show(t('toast.tracksAddedToPlaylist', { name: playlistTitle }));
		} catch {
			toast.show(t('toast.playlistEditFailed', { name: playlistTitle }));
		} finally {
			busyPlaylists.delete(key);
		}
	}

	function close() {
		ui.closeMobileAddToPlaylist();
	}

	function openCreateNew() {
		const list = [...targets];
		close();
		ui.openMobileCreatePlaylist(list);
	}
</script>

{#if primaryTrack}
	<!-- Validated Penpot Screen 17: Ajouter à une playlist -->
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
			transition:fly={{ y: 340, duration: 260, easing: cubicOut }}
			use:swipeSheet={{ onClose: close }}
			role="dialog"
			aria-modal="true"
			aria-label={t('mobile.addToPlaylist.title')}
			data-mobile-sheet="add-to-playlist"
			class="flex max-h-[86dvh] w-full max-w-[480px] flex-col rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-5 pt-3 shadow-2xl"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 20px)"
		>
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 shrink-0 rounded-full bg-[var(--mob-ink-muted)]/35"></div>

			<!-- Track summary header -->
			<div class="mb-4 flex items-center gap-3">
				<Cover hue={primaryTrack.hue} src={cover} px={96} class="size-11 shrink-0 rounded-[10px]" />
				<div class="min-w-0 flex-1">
					<p class="truncate text-[15px] font-bold text-[var(--mob-ink-primary)]">
						{isBatch ? tn('mobile.tracksCount', targets.length) : primaryTrack.title}
					</p>
					{#if summaryText}
						<p class="truncate text-[12px] font-medium text-[var(--mob-ink-secondary)]">{summaryText}</p>
					{/if}
				</div>
			</div>

			<!-- Title row + Nouvelle pill -->
			<div class="mb-3 flex items-center justify-between gap-2">
				<h2 class="text-[18px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
					{t('mobile.addToPlaylist.title')}
				</h2>
				<button
					type="button"
					onclick={openCreateNew}
					class="inline-flex min-h-9 items-center justify-center gap-1.5 rounded-full bg-[var(--mob-bg-surface)] px-3.5 text-[13px] font-semibold text-[var(--mob-ink-primary)] active:scale-95"
				>
					<PhosphorIcon name="plus-bold" size={14} />
					<span>{t('mobile.addToPlaylist.new')}</span>
				</button>
			</div>

			<!-- Playlist list -->
			<div class="sheet-scroll flex-1 overflow-y-auto py-1">
				{#if loading && playlists.length === 0}
					<p class="py-8 text-center text-[14px] text-[var(--mob-ink-muted)]">{t('common.loading')}…</p>
				{:else if playlists.length === 0}
					<p class="py-8 text-center text-[14px] text-[var(--mob-ink-muted)]">{t('empty.playlistsTitle')}</p>
				{:else}
					<div class="flex flex-col gap-1">
						{#each playlists as pl (pl.id)}
							{@const checked = isChecked(pl.id)}
							<button
								type="button"
								role="checkbox"
								aria-checked={checked}
								onclick={() => void handleToggle(pl.id, pl.title)}
								class="flex min-h-[58px] w-full items-center gap-3 rounded-[16px] px-2 py-1.5 text-left active:bg-[var(--mob-bg-surface)]"
							>
								<Cover hue={pl.hue} src={pl.cover} mosaic={pl.mosaic} px={96} class="size-11 shrink-0 rounded-[10px]" />
								<div class="min-w-0 flex-1">
									<p class="truncate text-[14px] font-semibold text-[var(--mob-ink-primary)]">{pl.title}</p>
									{#if pl.subtitle}
										<p class="truncate text-[12px] text-[var(--mob-ink-muted)]">{pl.subtitle}</p>
									{/if}
								</div>
								<span
									class={[
										'grid size-6 shrink-0 place-items-center rounded-full border-2 transition-colors',
										checked
											? 'border-[var(--mob-accent-success)] bg-[var(--mob-accent-success)] text-white'
											: 'border-[var(--mob-ink-muted)]/40 bg-transparent text-transparent'
									]}
								>
									<PhosphorIcon name="check-bold" size={13} />
								</span>
							</button>
						{/each}
					</div>
				{/if}
			</div>

			<!-- Terminé CTA -->
			<button
				type="button"
				onclick={close}
				class="mt-4 flex min-h-12 w-full shrink-0 items-center justify-center rounded-full bg-[var(--mob-play-cta-bg)] text-[15px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-[0.98]"
			>
				{t('mobile.addToPlaylist.done')}
			</button>
		</div>
	</div>
{/if}
