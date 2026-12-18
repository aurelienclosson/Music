<!--
  Desktop v3 inline `<` `>` history navigation cluster for TopBar.
  Tracks browser Navigation API indices (with popstate fallback) and binds Alt+Left / Alt+Right.
-->
<script lang="ts">
	import { afterNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import { ChevronLeft, ChevronRight } from '#lib/icons/index.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let index = $state(0);
	let top = $state(0);
	let firstEntry: number | undefined;

	type BrowserNavigation = {
		currentEntry: { index: number } | null;
		entries(): { index: number }[];
	};

	afterNavigate((nav) => {
		const navigation = (window as Window & { navigation?: BrowserNavigation }).navigation;
		const current = navigation?.currentEntry?.index;
		if (current !== undefined && current >= 0) {
			if (nav.type === 'enter' || firstEntry === undefined) firstEntry = current;
			index = Math.max(0, current - firstEntry);
			top = Math.max(index, (navigation?.entries().at(-1)?.index ?? current) - firstEntry);
			return;
		}
		if (nav.type === 'enter') {
			index = 0;
			top = 0;
		} else if (nav.type === 'popstate') {
			index = Math.min(top, Math.max(0, index + (nav.delta ?? 0)));
		} else {
			index += 1;
			top = index;
		}
	});

	function onKey(e: KeyboardEvent) {
		if (e.defaultPrevented || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
		if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
		e.preventDefault();
		if (e.key === 'ArrowLeft' && index > 0) history.back();
		else if (e.key === 'ArrowRight' && index < top) history.forward();
	}

	const path = $derived(page.url.pathname);
	const onPodcasts = $derived(
		(path.startsWith('/browse/podcasts') ||
			path.startsWith('/podcast/') ||
			path.startsWith('/playlist/MPSP')) &&
			!ui.expanded
	);

	const btn =
		'state grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant transition-colors hover:bg-on-surface/[0.07] hover:text-on-surface active:scale-95 disabled:pointer-events-none disabled:opacity-30 cursor-pointer';
</script>

<svelte:window onkeydown={onKey} />

<nav data-top-nav aria-label={t('nav.label')} class="flex items-center gap-0.5">
	<button
		type="button"
		class={btn}
		disabled={index === 0}
		onclick={() => history.back()}
		aria-label={t('nav.back')}
		title="{t('nav.back')} (Alt+←)"
	>
		<ChevronLeft size={16} />
	</button>
	<button
		type="button"
		class={btn}
		disabled={index >= top}
		onclick={() => history.forward()}
		aria-label={t('nav.forward')}
		title="{t('nav.forward')} (Alt+→)"
	>
		<ChevronRight size={16} />
	</button>
	<a
		href="/browse/podcasts"
		tabindex="-1"
		aria-hidden="true"
		aria-current={onPodcasts ? 'page' : undefined}
		class="sr-only"
	>
		{t('search.tab.podcasts')}
	</a>
</nav>
