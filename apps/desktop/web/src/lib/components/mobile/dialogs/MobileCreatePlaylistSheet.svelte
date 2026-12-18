<script lang="ts">
	import { goto } from '$app/navigation';
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { api } from '#lib/shared/api.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { membership } from '#lib/shared/membership.svelte.ts';
	import { clearPickerCache } from '#lib/shared/picker.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let name = $state('');
	let description = $state('');
	let coverPreview = $state<string | null>(null);
	let busy = $state(false);
	let fileInput = $state<HTMLInputElement>();

	$effect(() => {
		if (ui.mobileCreatePlaylistOpen) {
			name = '';
			description = '';
			coverPreview = null;
			busy = false;
		}
	});

	const canSubmit = $derived(name.trim().length > 0 && !busy);

	function close() {
		ui.closeMobileCreatePlaylist();
	}

	function handleFileChange(e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		if (!file) return;
		if (!/^image\/(png|jpeg|webp)$/i.test(file.type)) {
			input.value = '';
			return;
		}
		if (file.size > 5 * 1024 * 1024) {
			toast.show(t('mobile.createPlaylist.coverTooLarge'));
			input.value = '';
			return;
		}
		const reader = new FileReader();
		reader.onload = () => {
			if (typeof reader.result === 'string' && reader.result.startsWith('data:image/')) {
				coverPreview = reader.result;
			}
		};
		reader.readAsDataURL(file);
	}

	async function handleSubmit(e: SubmitEvent) {
		e.preventDefault();
		const trimmed = name.trim();
		if (!trimmed || busy) return;
		busy = true;
		const initialTracks = [...ui.mobileCreatePlaylistTracks];
		try {
			if (!inTauri) {
				const pl = library.create(trimmed);
				for (const tr of initialTracks) {
					library.add(pl.id, tr);
					membership.set(pl.id, tr.id, true);
					membership.announce(pl.id, tr, true);
				}
				close();
				toast.show(t('toast.playlistCreated', { name: trimmed }));
				void goto(`/playlist/${encodeURIComponent(pl.id)}`);
				return;
			}
			const first = initialTracks[0];
			const newId = await api.createPlaylist({
				title: trimmed,
				description: description.trim(),
				privacy: 'PRIVATE',
				trackId: first?.id
			});
			if (first) {
				membership.set(newId, first.id, true);
				membership.announce(newId, first, true);
			}
			if (initialTracks.length > 1) {
				const extra = initialTracks.slice(1);
				await api.addTracksToPlaylist(
					newId,
					extra.map((tr) => tr.id)
				);
				for (const tr of extra) {
					membership.set(newId, tr.id, true);
					membership.announce(newId, tr, true);
				}
			}
			if (coverPreview) {
				await api.setPlaylistCover(newId, coverPreview).catch(() => undefined);
			}
			clearPickerCache();
			await library.load().catch(() => undefined);
			close();
			toast.show(t('toast.playlistCreated', { name: trimmed }));
			if (initialTracks.length === 0) {
				void goto(`/playlist/${encodeURIComponent(newId)}`);
			}
		} catch {
			toast.show(t('toast.playlistCreateFailed'));
		} finally {
			busy = false;
		}
	}
</script>

{#if ui.mobileCreatePlaylistOpen}
	<!-- Validated Penpot Screen 25: Créer une playlist -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		class="fixed inset-0 z-[88] flex items-end justify-center bg-[var(--mob-scrim-modal)] sm:items-center"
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
			aria-label={t('mobile.createPlaylist.title')}
			data-mobile-sheet="create-playlist"
			class="sheet-scroll max-h-[90dvh] w-full max-w-[460px] overflow-y-auto rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] px-5 pt-3 shadow-2xl sm:rounded-[28px] sm:border"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 22px)"
		>
		<form onsubmit={handleSubmit}>
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--mob-ink-muted)]/35"></div>

			<div class="mb-5 flex items-center justify-between">
				<h2 class="text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
					{t('mobile.createPlaylist.title')}
				</h2>
				<button
					type="button"
					onclick={close}
					aria-label={t('common.close')}
					class="grid size-10 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95"
				>
					<PhosphorIcon name="x-bold" size={16} />
				</button>
			</div>

			<!-- Cover preview & picker -->
			<div class="mb-5 flex flex-col items-center">
				<button
					type="button"
					onclick={() => fileInput?.click()}
					class="relative grid size-[132px] place-items-center overflow-hidden rounded-[22px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] text-[var(--mob-ink-muted)] active:scale-[0.98]"
				>
					{#if coverPreview}
						<img src={coverPreview} alt="" class="size-full object-cover" />
					{:else}
						<PhosphorIcon name="image-bold" size={34} />
					{/if}
				</button>
				<input
					bind:this={fileInput}
					type="file"
					accept="image/png,image/jpeg,image/webp"
					onchange={handleFileChange}
					class="hidden"
				/>
				<button
					type="button"
					onclick={() => fileInput?.click()}
					class="mt-2.5 min-h-9 rounded-full px-3 text-[13px] font-semibold text-[var(--mob-accent-crimson)] active:opacity-75"
				>
					{t('mobile.createPlaylist.changeCover')}
				</button>
			</div>

			<!-- NOM -->
			<label class="block">
				<span class="mb-1.5 block px-1 text-[11px] font-bold tracking-[0.08em] text-[var(--mob-ink-muted)] uppercase">
					{t('mobile.createPlaylist.nameLabel')}
				</span>
				<input
					type="text"
					required
					maxlength="150"
					bind:value={name}
					placeholder={t('mobile.createPlaylist.namePlaceholder')}
					class="min-h-12 w-full rounded-[16px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-4 text-[15px] font-medium text-[var(--mob-ink-primary)] outline-none placeholder:text-[var(--mob-ink-muted)] focus:border-[var(--mob-accent-crimson)]"
				/>
			</label>

			<!-- DESCRIPTION -->
			<label class="mt-4 block">
				<span class="mb-1.5 block px-1 text-[11px] font-bold tracking-[0.08em] text-[var(--mob-ink-muted)] uppercase">
					{t('mobile.createPlaylist.descLabel')}
				</span>
				<textarea
					rows="3"
					maxlength="500"
					bind:value={description}
					placeholder={t('mobile.createPlaylist.descPlaceholder')}
					class="w-full resize-none rounded-[16px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-4 py-3 text-[14px] text-[var(--mob-ink-primary)] outline-none placeholder:text-[var(--mob-ink-muted)] focus:border-[var(--mob-accent-crimson)]"
				></textarea>
			</label>

			<div class="mt-5 grid grid-cols-2 gap-3">
				<button
					type="button"
					onclick={close}
					class="flex min-h-12 items-center justify-center rounded-full bg-[var(--mob-bg-surface)] text-[15px] font-semibold text-[var(--mob-ink-primary)] active:scale-95"
				>
					{t('common.cancel')}
				</button>
				<button
					type="submit"
					disabled={!canSubmit}
					class="flex min-h-12 items-center justify-center rounded-full bg-[var(--mob-play-cta-bg)] text-[15px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-95 disabled:opacity-40"
				>
					{busy ? `${t('common.loading')}…` : t('mobile.createPlaylist.create')}
				</button>
			</div>
		</form>
		</div>
	</div>
{/if}
