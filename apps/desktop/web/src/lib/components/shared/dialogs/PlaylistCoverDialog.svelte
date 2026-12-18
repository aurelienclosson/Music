<script lang="ts">
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import TextField from '#lib/components/shared/ui/TextField.svelte';
	import { onDestroy, untrack } from 'svelte';
	import { api } from '#lib/shared/api.ts';
	import { RotateCcw, Upload } from '#lib/icons/index.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { inTauri, isAndroid } from '#lib/shared/settings.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let fileInput = $state<HTMLInputElement>();
	let titleInput = $state('');
	let descriptionInput = $state('');
	let initialDescription = $state<string | undefined>(undefined);
	let descriptionDirty = $state(false);
	let selectedCover = $state<string | null>(null);
	let processing = $state(false);
	let saving = $state(false);
	let error = $state<'image' | 'size' | 'save' | null>(null);
	let generation = 0;
	let uploadedImage: HTMLImageElement | null = null;
	let uploadUrl: string | null = null;
	const MAX_IMAGE_BYTES = 20 * 1024 * 1024;
	const desktopSync = inTauri && !isAndroid;
	let currentCover = $derived(library.getCover(ui.coverDialog.playlistId));
	let previewCover = $derived(selectedCover ?? currentCover ?? null);
	let trimmedTitle = $derived(titleInput.trim());
	let titleChanged = $derived(trimmedTitle.length > 0 && trimmedTitle !== ui.coverDialog.playlistTitle.trim());
	let descriptionChanged = $derived(
		descriptionDirty && descriptionInput.trim() !== (initialDescription ?? '').trim()
	);
	let metadataChanged = $derived(titleChanged || descriptionChanged);
	let canSave = $derived(
		!processing && !saving && !auth.switching && trimmedTitle.length > 0 && (metadataChanged || Boolean(selectedCover))
	);

	function stopProcessing() {
		generation += 1;
		if (uploadedImage) {
			uploadedImage.onload = null;
			uploadedImage.onerror = null;
			uploadedImage.src = '';
			uploadedImage = null;
		}
		if (uploadUrl) URL.revokeObjectURL(uploadUrl);
		uploadUrl = null;
		processing = false;
	}

	// Only reset editor state when the dialog opens/closes, switches playlist, or switches account —
	// never when tracks or description hydrate asynchronously in the background.
	let lastSessionKey = '';
	$effect(() => {
		const open = ui.coverDialog.open;
		const id = ui.coverDialog.playlistId;
		const sessionKey = `${open ? 1 : 0}:${id}:${auth.epoch}`;
		if (sessionKey === lastSessionKey) return;
		lastSessionKey = sessionKey;
		stopProcessing();
		selectedCover = null;
		saving = false;
		error = null;
		titleInput = open && id ? untrack(() => ui.coverDialog.playlistTitle) : '';
		initialDescription = open && id ? untrack(() => ui.coverDialog.playlistDescription) : undefined;
		descriptionInput = initialDescription ?? '';
		descriptionDirty = false;
	});

	$effect(() => {
		const hydrated = ui.coverDialog.playlistDescription;
		if (ui.coverDialog.open && hydrated !== undefined && initialDescription === undefined && !descriptionDirty) {
			initialDescription = hydrated;
			descriptionInput = hydrated;
		}
	});
	onDestroy(stopProcessing);

	function close() {
		if (saving) return;
		stopProcessing();
		ui.coverDialog = { open: false, playlistId: '', playlistTitle: '', playlistDescription: undefined, tracks: [] };
		selectedCover = null;
		titleInput = '';
		descriptionInput = '';
		initialDescription = undefined;
		descriptionDirty = false;
		error = null;
	}

	function handleFile(e: Event) {
		const target = e.target as HTMLInputElement;
		const file = target.files?.[0];
		target.value = '';
		if (!file) return;
		stopProcessing();
		error = null;
		if (file.size > MAX_IMAGE_BYTES) { error = 'size'; return; }
		if (file.type && !file.type.startsWith('image/')) { error = 'image'; return; }
		const owner = generation;
		processing = true;
		const img = uploadedImage = new window.Image();
		img.onload = () => {
			if (owner !== generation) return;
			try {
				const canvas = document.createElement('canvas');
				canvas.width = canvas.height = 512;
				const ctx = canvas.getContext('2d');
				if (!ctx || !img.naturalWidth || !img.naturalHeight) throw new Error('Image cannot be rendered');
				const min = Math.min(img.naturalWidth, img.naturalHeight);
				ctx.drawImage(img, (img.naturalWidth - min) / 2, (img.naturalHeight - min) / 2, min, min, 0, 0, 512, 512);
				selectedCover = canvas.toDataURL('image/jpeg', 0.88);
			} catch { error = 'image'; }
			finally { stopProcessing(); }
		};
		img.onerror = () => {
			if (owner !== generation) return;
			error = 'image';
			stopProcessing();
		};
		try { img.src = uploadUrl = URL.createObjectURL(file); }
		catch { error = 'image'; stopProcessing(); }
	}

	async function ensureDataUrl(src: string, timeoutMs = 6000): Promise<string> {
		if (src.startsWith('data:')) return src;

		return new Promise((resolve) => {
			let done = false;
			const timer = setTimeout(() => {
				if (!done) {
					done = true;
					resolve(src);
				}
			}, timeoutMs);

			const img = new window.Image();
			img.crossOrigin = 'anonymous';

			img.onload = () => {
				if (done) return;
				done = true;
				clearTimeout(timer);

				try {
					const canvas = document.createElement('canvas');
					const size = 512;
					canvas.width = size;
					canvas.height = size;
					const ctx = canvas.getContext('2d');
					if (!ctx) return resolve(src);

					const min = Math.min(img.width, img.height);
					const sx = (img.width - min) / 2;
					const sy = (img.height - min) / 2;
					ctx.drawImage(img, sx, sy, min, min, 0, 0, size, size);

					resolve(canvas.toDataURL('image/jpeg', 0.88));
				} catch (err) {
					console.warn('Canvas export failed (likely CORS restricted):', err);
					resolve(src);
				}
			};

			img.onerror = () => {
				if (done) return;
				done = true;
				clearTimeout(timer);
				resolve(src);
			};

			img.src = src;
		});
	}

	function reportSyncFailure(reason: unknown, resetting = false) {
		if (!desktopSync) { toast.show(t('library.coverSyncFailed')); return; }
		const unconfirmed = String(reason).includes('cover_sync_unconfirmed:');
		toast.show(t(resetting
			? unconfirmed ? 'library.coverResetSyncUnconfirmed' : 'library.coverResetSyncFailed'
			: unconfirmed ? 'library.coverSyncUnconfirmed' : 'library.coverSyncFailed'));
	}

	function applyCoverSave(id: string, rawCover: string, account: number, announceLocal: boolean) {
		let savedCover = rawCover;
		const ownsCover = () => account === auth.epoch && !auth.switching && library.getCover(id) === savedCover;

		// 1. Instant local cover update: immediate, non-blocking UI update
		library.setCover(id, rawCover);
		window.dispatchEvent(new CustomEvent('seaow:cover-updated', { detail: { id, cover: rawCover } }));
		if (announceLocal) {
			toast.show(t(desktopSync ? 'library.coverSavedLocally' : 'library.coverUpdated'));
		}

		// 2. Non-blocking background processing & cloud sync
		if (rawCover.startsWith('data:')) {
			if (inTauri) {
				api.setPlaylistCover(id, rawCover).then(() => {
					if (desktopSync && ownsCover()) toast.show(t('library.coverSynced'));
				}).catch((err) => {
					console.warn('Background YouTube cover sync failed:', err);
					if (ownsCover()) reportSyncFailure(err);
				});
			}
		} else {
			// Remote track cover: ensure data URL asynchronously with timeout & CORS protection
			ensureDataUrl(rawCover)
				.then((finalCover) => {
					if (!ownsCover()) return;
					if (finalCover && finalCover !== rawCover) {
						savedCover = finalCover;
						library.setCover(id, finalCover);
						window.dispatchEvent(new CustomEvent('seaow:cover-updated', { detail: { id, cover: finalCover } }));
					}
					if (desktopSync && !finalCover.startsWith('data:image/')) {
						reportSyncFailure('cover_sync_unconfirmed:image_conversion');
						return;
					}
					if (inTauri) {
						return api.setPlaylistCover(id, finalCover).then(() => {
							if (desktopSync && ownsCover()) toast.show(t('library.coverSynced'));
						});
					}
				})
				.catch((err) => {
					console.warn('Background cover processing/sync failed:', err);
					if (ownsCover()) reportSyncFailure(err);
				});
		}
	}

	function save() {
		const id = ui.coverDialog.playlistId;
		const rawCover = selectedCover;
		if (!id || processing || saving || auth.switching) return;
		const account = auth.epoch;

		// Cover-only save stays synchronous for instant feedback and zero dialog lag.
		if (!metadataChanged) {
			if (!rawCover) return;
			applyCoverSave(id, rawCover, account, true);
			close();
			return;
		}

		const nextTitle = trimmedTitle;
		if (!nextTitle) return;
		const nextDesc = descriptionInput.trim();
		const updateTitle = titleChanged;
		const updateDesc = descriptionChanged;
		const owner = ++generation;
		saving = true;
		error = null;

		const isCurrent = () =>
			owner === generation &&
			account === auth.epoch &&
			!auth.switching &&
			ui.coverDialog.open &&
			ui.coverDialog.playlistId === id;

		return api
			.updatePlaylist(id, {
				...(updateTitle ? { title: nextTitle } : {}),
				...(updateDesc ? { description: nextDesc } : {})
			})
			.then(() => {
				if (!isCurrent()) return;
				if (updateTitle) {
					library.rename(id, nextTitle);
				}
				window.dispatchEvent(
					new CustomEvent('seaow:playlist-updated', {
						detail: {
							id,
							...(updateTitle ? { title: nextTitle } : {}),
							...(updateDesc ? { description: nextDesc } : {})
						}
					})
				);
				if (rawCover) {
					applyCoverSave(id, rawCover, account, false);
				}
				toast.show(t('library.playlistUpdated'));
				saving = false;
				close();
			})
			.catch((err) => {
				console.warn('Failed to update playlist metadata:', err);
				if (isCurrent()) {
					error = 'save';
					saving = false;
				}
			});
	}

	function reset() {
		const id = ui.coverDialog.playlistId;
		if (!id || processing || saving || auth.switching) return;
		const account = auth.epoch;

		library.setCover(id, null);
		window.dispatchEvent(new CustomEvent('seaow:cover-updated', { detail: { id, cover: null } }));
		toast.show(t(desktopSync ? 'library.coverResetLocally' : 'library.coverReset'));
		close();

		if (inTauri) {
			api.setPlaylistCover(id, null).then(() => {
				if (desktopSync && account === auth.epoch && !auth.switching && !library.getCover(id)) toast.show(t('library.coverResetSynced'));
			}).catch((err) => {
				console.warn('Background YouTube cover reset failed:', err);
				if (account === auth.epoch && !auth.switching && !library.getCover(id)) reportSyncFailure(err, true);
			});
		}
	}

	// Distinct covers from the tracks in this playlist
	const trackCovers = $derived.by(() => {
		const seen = new Set<string>();
		const list: { cover: string; title: string }[] = [];
		for (const tr of ui.coverDialog.tracks) {
			if (tr.cover && !seen.has(tr.cover)) {
				seen.add(tr.cover);
				list.push({ cover: tr.cover, title: tr.title });
			}
		}
		return list.slice(0, 12);
	});
</script>

<Dialog open={ui.coverDialog.open} busy={saving} title={t('library.editPlaylistTitle')} onclose={close}>
	<form
		onsubmit={(e) => {
			e.preventDefault();
			void save();
		}}
		class="space-y-4 pt-1"
	>
		<fieldset disabled={saving} class="min-w-0 space-y-4 border-0 p-0">
			<div class="flex items-center gap-4">
				<div class="relative shrink-0">
					<Cover src={previewCover} hue={350} px={256} class="size-24 sm:size-28 rounded-xl shadow-elevation-1" />
					{#if processing}<div role="status" class="absolute inset-0 grid place-items-center rounded-xl bg-scrim/55"><span class="size-8 animate-spin rounded-full border-2 border-white border-t-transparent"></span><span class="sr-only">{t('common.loading')}</span></div>{/if}
				</div>
				<div class="min-w-0 flex-1 space-y-2">
					<p class="text-label-lg text-on-surface-variant">{t('library.changeCover')}</p>
					<div class="flex flex-wrap gap-2">
						<Button variant="tonal" disabled={processing || saving} onclick={() => fileInput?.click()}>
							{#snippet icon()}<Upload size={18} />{/snippet}
							{t('library.uploadImage')}
						</Button>
						{#if currentCover || selectedCover}
							<Button variant="text" disabled={processing || saving || auth.switching} onclick={reset}>
								{#snippet icon()}<RotateCcw size={18} />{/snippet}
								{t('library.resetCover')}
							</Button>
						{/if}
					</div>
				</div>
			</div>

			<TextField
				bind:value={titleInput}
				label={t('newPlaylist.title')}
				placeholder={t('newPlaylist.placeholder')}
				maxlength={150}
				oninput={() => { if (error === 'save') error = null; }}
				onkeydown={(e) => {
					if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229 && !e.repeat) {
						e.preventDefault();
						void save();
					}
				}}
			/>

			<TextField
				bind:value={descriptionInput}
				type="textarea"
				rows={2}
				label={t('newPlaylist.description')}
				maxlength={5000}
				oninput={() => {
					descriptionDirty = true;
					if (error === 'save') error = null;
				}}
			/>

			<input bind:this={fileInput} type="file" accept="image/*" aria-label={t('library.uploadImage')} class="hidden" onchange={handleFile} />
			{#if error}
				<p role="alert" class="text-body-md text-error">
					{error === 'size'
						? t('library.coverImageTooLarge')
						: error === 'save'
							? t('library.playlistUpdateFailed')
							: t('library.coverImageFailed')}
				</p>
			{/if}

			{#if trackCovers.length > 0}
				<div class="space-y-2 pt-1">
					<p class="text-label-lg text-on-surface-variant">{t('library.orFromTracks')}</p>
					<div class="flex flex-wrap gap-2 overflow-x-auto py-1">
						{#each trackCovers as tc (tc.cover)}
							<button
								type="button"
								title={tc.title}
								aria-label={tc.title}
								aria-pressed={selectedCover === tc.cover}
								disabled={processing || saving}
								onclick={() => { selectedCover = tc.cover; error = null; }}
								class={['state overflow-hidden rounded-lg transition-transform hover:scale-105', selectedCover === tc.cover && 'ring-2 ring-primary ring-offset-2 ring-offset-surface']}
							>
								<Cover src={tc.cover} hue={350} px={96} class="size-14 rounded-lg" />
							</button>
						{/each}
					</div>
				</div>
			{/if}
		</fieldset>
	</form>

	{#snippet actions()}
		<Button variant="text" disabled={saving} onclick={close}>{t('common.cancel')}</Button>
		<Button variant="filled" disabled={!canSave} onclick={() => void save()}>
			{saving ? t('common.saving') : t('common.save')}
		</Button>
	{/snippet}
</Dialog>
