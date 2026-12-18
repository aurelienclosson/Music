<script lang="ts">
	import { afterNavigate } from '$app/navigation';
	import { ChevronLeft, ChevronRight } from '#lib/icons/index.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';

	// Position inside this session's history, so the arrows know when there is somewhere to go.
	let index = $state(0);
	let top = $state(0);
	let firstEntry: number | undefined;

	// Chromium exposes the actual entry indices, including replacements and shallow navigation.
	// Keep the counter below as a fallback for desktop engines without the Navigation API.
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
		// The webview may also handle Alt+Arrow natively; one key press must move only one entry.
		e.preventDefault();
		if (e.key === 'ArrowLeft' && index > 0) history.back();
		else if (e.key === 'ArrowRight' && index < top) history.forward();
	}

	const btn =
		'state flex h-full flex-1 items-center justify-center rounded-full text-on-surface-variant transition-colors hover:bg-on-surface/12 hover:text-on-surface active:bg-on-surface/18 disabled:pointer-events-none disabled:opacity-35';
	const size = 16;
</script>

<svelte:window onkeydown={onKey} />

<!-- Fixed to the window's top-left corner: clean 34px floating pill matching the 44px TopBar height. -->
<nav class="fixed top-[15px] left-[16px] z-[60] hidden md:flex h-[34px] w-[70px] items-center justify-center gap-0.5 rounded-full border border-outline-variant/75 bg-surface-container/90 p-0.5 backdrop-blur-xl [box-shadow:var(--seaow-shadow-floating)]" aria-label={t('nav.label')}>
	<button type="button" class={btn} disabled={index === 0} onclick={() => history.back()} aria-label={t('nav.back')} title={t('nav.back') + ' (Alt+←)'}>
		<ChevronLeft {size} />
	</button>
	<button type="button" class={btn} disabled={index >= top} onclick={() => history.forward()} aria-label={t('nav.forward')} title={t('nav.forward') + ' (Alt+→)'}>
		<ChevronRight {size} />
	</button>
</nav>
