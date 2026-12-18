<script lang="ts">
	import { RotateCcw } from '#lib/icons/index.ts';
	import { untrack } from 'svelte';
	import Button from '#lib/components/shared/ui/Button.svelte';
	import Dialog from '#lib/components/shared/ui/Dialog.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { customCss, MAX_CSS } from '#lib/desktop/customCss.svelte.ts';
	import { originalCss } from '#lib/desktop/originalCss.ts';
	import { openPreview } from '#lib/desktop/preview.ts';
	import { hasTauri, isAndroid } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	let draft = $state('');
	let previewBusy = $state(false);
	let previewFailed = $state(false);
	$effect(() => {
		if (!ui.cssOpen) return;
		// The local draft may intentionally be empty; store normalization must not replace the editor text.
		draft = untrack(() => customCss.text || originalCss);
		previewFailed = false;
	});

	function reset() {
		customCss.reset();
		draft = originalCss;
	}

	async function preview() {
		if (previewBusy) return;
		previewBusy = true;
		previewFailed = false;
		try { await openPreview(t('settings.cssPreviewTitle')); }
		catch { previewFailed = true; }
		finally { previewBusy = false; }
	}

	// The interface editor. It opens with Seaow Music's own CSS (the colour variables of both themes, the page, the
	// glow, the animations): the user changes what they like and sees it at once, in the app and, if they
	// open it, in a second window that shows the interface with demonstration data.
</script>

<Dialog open={ui.cssOpen} title={t('css.title')} onclose={() => ui.closeSubDialog('css')} wide>
	<div class="space-y-3 pt-3">
		<p class="text-[13px] text-on-surface-variant">{t('css.hint')}</p>

		<div class="overflow-hidden rounded-[18px] border border-outline-variant/65 bg-surface-container-lowest/95 transition-colors focus-within:border-primary/60">
			<div class="flex items-center justify-between border-b border-outline-variant/45 bg-surface-container-low/80 px-4 py-2">
				<span class="font-mono text-[11.5px] font-semibold text-on-surface">custom.css</span>
				<span class="font-mono text-[11px] tabular-nums text-on-surface-variant">
					{t('css.characters', { n: draft.length.toLocaleString(), max: MAX_CSS.toLocaleString() })}
				</span>
			</div>
			<!-- An independent draft keeps selection, whitespace and a deliberately empty editor intact. -->
			<textarea
				bind:value={draft}
				oninput={(e) => customCss.set(e.currentTarget.value)}
				maxlength={MAX_CSS}
				rows="13"
				spellcheck="false"
				autocapitalize="off"
				autocomplete="off"
				aria-label={t('settings.cssLabel')}
				class="block h-[clamp(200px,42dvh,380px)] max-h-[55dvh] min-h-[180px] w-full resize-y bg-transparent p-4 font-mono text-[12.5px] leading-relaxed text-on-surface outline-none"
			></textarea>
		</div>

		<p class="text-[12px] text-on-surface-variant">{t('settings.cssRecovery')}</p>
		{#if previewFailed}<p role="alert" class="text-[13px] font-medium text-error">{t('toast.cssPreviewFailed')}</p>{/if}
	</div>
	{#snippet actions()}
		<Button variant="text" disabled={!customCss.text && draft === originalCss} onclick={reset}>
			{#snippet icon()}<RotateCcw size={16} />{/snippet}
			{t('settings.cssReset')}
		</Button>
		{#if hasTauri && !isAndroid}
			<Button variant="tonal" disabled={previewBusy} onclick={() => void preview()}>{previewBusy ? t('common.loading') : t('settings.cssPreview')}</Button>
		{/if}
		<button
			type="button"
			onclick={() => ui.closeSubDialog('css')}
			class="inline-flex h-9 items-center justify-center rounded-full bg-[var(--seaow-play-cta-bg)] px-5 text-[13px] font-bold text-[var(--seaow-play-cta-ink)] shadow-xs transition-transform hover:scale-[1.02] active:scale-[0.98] cursor-pointer"
		>
			{t('common.close')}
		</button>
	{/snippet}
</Dialog>
