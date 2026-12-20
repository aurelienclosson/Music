<script module lang="ts">
	// Shared by the header/home instances: clear once per account/language, never on each keystroke.
	let suggestionScope: string | null = null;
</script>

<script lang="ts">
	import { tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { scale } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import { Clock, Compass, Disc3, ListMusic, Music2, Search, User, X } from '#lib/icons/index.ts';
	import { api } from '#lib/shared/api.ts';
	import { i18n, t } from '#lib/shared/i18n.svelte.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { highlight, pageSearch, recentSearches, registerSearchInput, SEARCH_DEBOUNCE_MS, searchShortcutLabel, suggestionCache } from '#lib/shared/search.svelte.ts';
	import { inTauri, isAndroid } from '#lib/shared/settings.ts';
	import { fitMobileMenu, visibleViewport } from '#lib/mobile/viewport.ts';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { kindLabel, suggest } from '#lib/shared/suggest.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import IconButton from './IconButton.svelte';

	// Search field shared by the top bar and the home header. On the home page (`explore`) it also
	// carries the Explorer button on the right. `active` is true while the field has focus or text,
	// so a parent can keep it visible. Besides the global search (Enter), what is typed also filters
	// the page being viewed live when it registered a scope (playlist, album, artist), and a dropdown
	// proposes similar titles, artists, albums and playlists, or the recent searches while empty.
	let {
		size = 'md',
		hidden = false,
		explore = false,
		embedded = false,
		active = $bindable(false),
		class: klass = ''
	}: { size?: 'md' | 'lg'; hidden?: boolean; explore?: boolean; embedded?: boolean; active?: boolean; class?: string } = $props();

	const listId = $props.id();

	let q = $state('');
	let focused = $state(false);
	let input = $state<HTMLInputElement>();
	let dropdownEl = $state<HTMLElement>();
	let formEl = $state<HTMLFormElement>();
	let mobileMenuStyle = $state<string | undefined>();
	let desktopMaxHeight = $state<number | undefined>();
	/** Highlighted row; -1 = none (Enter then runs the global search). */
	let sel = $state(-1);
	/** Closed with Escape or after a pick, until the text changes again. */
	let dismissed = $state(false);

	$effect(() => {
		if (input) return registerSearchInput(input);
	});

	const onExplore = $derived(page.url.pathname.startsWith('/explore'));
	const typed = $derived(q.trim().length > 0);
	// In the app the proposals are the queries YouTube Music suggests; in a browser, the demo catalogue.
	let remote = $state<string[]>([]);
	const results = $derived(typed && !inTauri ? suggest(q) : []);
	const queries = $derived(typed && inTauri ? remote : []);
	const total = $derived(results.length + queries.length);
	const recents = $derived(typed ? [] : recentSearches.items);
	// Rows are the suggestions followed by "see all results", or just the recent searches.
	const count = $derived(typed ? total + 1 : recents.length);
	const open = $derived(focused && !dismissed && (typed ? total > 0 : recents.length > 0));

	$effect(() => {
		if (!isAndroid && sel >= count) sel = count - 1;
	});

	$effect(() => {
		if (isAndroid && open) return registerMobileOverlay(close);
	});

	function refreshSuggestionScope() {
		const scope = `${auth.epoch}:${i18n.locale}`;
		if (suggestionScope !== scope) {
			suggestionScope = scope;
			suggestionCache.clear();
		}
		return scope;
	}

	function suggestionsCurrent(scope: string, text: string, signal: AbortSignal) {
		return !signal.aborted && q.trim() === text && scope === `${auth.epoch}:${i18n.locale}`;
	}

	$effect(() => {
		if (!inTauri) return;
		const scope = refreshSuggestionScope();
		const text = q.trim();
		if (!text) {
			remote = [];
			return;
		}

		// 1. Synchronous exact cache check: identical query returns immediately with 0ms latency
		// and avoids duplicate network requests.
		const exact = suggestionCache.get(text);
		if (exact) {
			remote = exact;
			return;
		}

		// 2. Synchronous prefix cache check: backspacing (e.g. "queen" -> "que") or typing
		// reuses cached suggestions instantly (0ms latency), keeping the dropdown fully responsive.
		const prefixMatches = suggestionCache.getPrefix(text);
		if (prefixMatches && prefixMatches.length > 0) {
			remote = prefixMatches;
		} else {
			remote = [];
		}

		// 3. Debounce of 150ms (optimal responsiveness) before querying the network for new/full suggestions
		const ctl = new AbortController();
		const id = setTimeout(() => {
			suggestionCache
				.fetch(text, ctl.signal)
				.then((r) => {
					if (!suggestionsCurrent(scope, text, ctl.signal)) return;
					remote = r;
				})
				.catch(() => {});
		}, SEARCH_DEBOUNCE_MS);

		return () => {
			clearTimeout(id);
			ctl.abort();
		};
	});

	$effect(() => {
		if (!open || !formEl) return;
		const updatePosition = () => {
			if (!formEl) return;
			if (!isAndroid && window.innerWidth >= 768) {
				mobileMenuStyle = undefined;
				desktopMaxHeight = Math.max(1, window.innerHeight - formEl.getBoundingClientRect().bottom - 20);
				return;
			}
			desktopMaxHeight = undefined;
			const bounds = visibleViewport();
			const fit = fitMobileMenu(formEl.getBoundingClientRect(), bounds.width - 20, Math.min(480, bounds.height - 20), bounds, 10, 8);
			mobileMenuStyle = `position: fixed; inset: auto; top: ${fit.top}px; left: ${fit.left}px; width: ${fit.width}px; max-height: ${fit.maxHeight}px; margin-top: 0; overflow-y: auto;`;
		};
		updatePosition();
		window.addEventListener('resize', updatePosition);
		window.visualViewport?.addEventListener('resize', updatePosition);
		window.visualViewport?.addEventListener('scroll', updatePosition);
		return () => {
			window.removeEventListener('resize', updatePosition);
			window.visualViewport?.removeEventListener('resize', updatePosition);
			window.visualViewport?.removeEventListener('scroll', updatePosition);
		};
	});

	let qPath = $state(page.url.pathname);

	// What was typed belongs to the page it was typed on: a new page starts with an empty field, so a
	// search does not silently filter the artist or playlist it leads to.
	let lastPath = page.url.pathname;
	$effect(() => {
		const path = page.url.pathname;
		if (path === lastPath) return;
		lastPath = path;
		q = '';
		qPath = path;
		pageSearch.query = '';
	});

	// On the results page the field shows what was searched.
	$effect(() => {
		if (size === 'md' && page.url.pathname === '/search' && !focused) {
			q = page.url.searchParams.get('q') ?? '';
			qPath = '/search';
		}
	});

	// Only the visible top-bar field (md) drives the page filter, and only for text typed on the current non-search page.
	$effect(() => {
		const path = page.url.pathname;
		if (input && input.getClientRects().length === 0) return;
		pageSearch.query = size === 'md' && !explore && path !== '/search' && qPath === path ? q : '';
	});

	$effect(() => {
		active = focused || q.length > 0;
	});

	$effect(() => {
		if (size !== 'md' || explore) return;
		if (input && input.getClientRects().length === 0) return;
		if (!open || !dropdownEl) {
			pageSearch.suggestionsBottom = 0;
			return;
		}
		void count;
		void queries;
		void results;
		void recents;

		const updateBottom = () => {
			if (!dropdownEl || !open) {
				pageSearch.suggestionsBottom = 0;
				return;
			}
			const rect = dropdownEl.getBoundingClientRect();
			pageSearch.suggestionsBottom = Math.round(rect.top + dropdownEl.offsetHeight);
		};

		updateBottom();
		let ro: ResizeObserver | undefined;
		if (typeof ResizeObserver !== 'undefined') {
			ro = new ResizeObserver(updateBottom);
			ro.observe(dropdownEl);
		}
		window.addEventListener('resize', updateBottom, { passive: true });
		return () => {
			ro?.disconnect();
			window.removeEventListener('resize', updateBottom);
			pageSearch.suggestionsBottom = 0;
		};
	});

	function setQ(v: string) {
		q = v;
		qPath = page.url.pathname;
		sel = -1;
		dismissed = false;
	}

	function searchAll(text = q) {
		const value = text.trim();
		if (!value) return;
		q = value;
		recentSearches.add(value);
		ui.expanded = false;
		ui.libraryOpen = false;
		goto(`/search?q=${encodeURIComponent(value)}`);
		close();
	}

	function close() {
		dismissed = true;
		sel = -1;
		input?.blur();
	}

	function pick(i: number) {
		if (!typed) return searchAll(recents[i]);
		if (i >= total) return searchAll();
		if (i >= results.length) return searchAll(queries[i - results.length]);
		const s = results[i];
		recentSearches.add(s.title);
		ui.expanded = false;
		ui.libraryOpen = false;
		if (s.track) player.play([s.track]);
		else if (s.href) goto(s.href);
		q = '';
		close();
	}

	function submit(e: SubmitEvent) {
		e.preventDefault();
		if (open && sel >= 0) pick(sel);
		else searchAll();
	}

	function clear() {
		setQ('');
		input?.focus();
	}

	function clearRecents() {
		recentSearches.clear();
		sel = -1;
		input?.focus({ preventScroll: true });
	}

	function popupKey(e: KeyboardEvent) {
		if (isAndroid || e.key !== 'Escape' || e.isComposing || e.defaultPrevented) return;
		e.preventDefault();
		e.stopPropagation();
		dismissed = true;
		sel = -1;
		input?.focus({ preventScroll: true });
	}

	function blurInput(e: FocusEvent) {
		// A touch may focus the suggestion button before its click. Keep the popup alive until that click.
		if (e.relatedTarget instanceof Node && dropdownEl?.contains(e.relatedTarget)) return;
		focused = false;
	}

	function onKey(e: KeyboardEvent) {
		if (e.isComposing || e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
		if (e.key === 'Escape') {
			if (!isAndroid) {
				e.preventDefault();
				e.stopPropagation();
			}
			if (open) {
				dismissed = true;
				sel = -1;
			} else {
				q = '';
				input?.blur();
			}
		} else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			if (!count) return;
			e.preventDefault();
			dismissed = false;
			const step = e.key === 'ArrowDown' ? 1 : -1;
			sel = sel === -1 ? (step === 1 ? 0 : count - 1) : (sel + step + count) % count;
			if (!isAndroid) {
				e.stopPropagation();
				void tick().then(() => {
					const selected = document.getElementById(`${listId}-${sel}`);
					if (selected && dropdownEl?.contains(selected)) selected.scrollIntoView({ block: 'nearest' });
				});
			}
		} else if (e.key === 'Delete' && open && !typed && sel >= 0) {
			e.preventDefault();
			e.stopPropagation();
			recentSearches.remove(recents[sel]);
			sel = -1;
		}
	}

	const icons = { track: Music2, artist: User, album: Disc3, playlist: ListMusic };
	const tab = $derived(hidden ? -1 : 0);
	// A suggestion row: 56 px, state layer on hover; the keyboard / hover selection takes a heavier veil.
	const row = 'state mx-1 my-0.5 flex min-h-14 w-[calc(100%-8px)] items-center gap-4 rounded-2xl px-4 py-2.5 text-left transition-colors duration-150';
</script>

{#snippet marked(text: string)}
	{#each highlight(text, q) as part, i (i)}{#if part.hit}<mark class="bg-transparent text-primary">{part.text}</mark>{:else}{part.text}{/if}{/each}
{/snippet}

<form
	bind:this={formEl}
	role="search"
	onsubmit={submit}
	class={[
		'@container relative flex items-center rounded-full text-on-surface',
		embedded
			? 'h-[34px] gap-2 pl-3 pr-2'
			: ['gap-2.5 md:gap-3 pr-2.5 pl-3.5 md:pr-3 md:pl-4', size === 'lg' ? 'h-13' : 'h-11 md:h-12'],
		klass
	]}
>
	<div
		class={[
			'pointer-events-none absolute inset-0 -z-10 rounded-full border transition-[background-color,border-color,box-shadow] duration-200 ease-out',
			embedded
				? focused
					? 'border-primary/55 bg-surface-container-high [box-shadow:0_0_0_2px_color-mix(in_srgb,var(--accent)_14%,transparent)]'
					: 'border-outline-variant/65 bg-surface-container-high/85'
				: [
						'backdrop-blur-2xl',
						focused
							? 'border-primary/45 bg-surface-container-highest/90 [box-shadow:0_0_0_3px_color-mix(in_srgb,var(--accent)_16%,transparent),var(--seaow-glass-inset)]'
							: 'border-on-surface/10 bg-surface-container-low/78 [box-shadow:var(--seaow-shadow-floating),var(--seaow-glass-inset)]'
					]
		]}
	></div>
	<Search size={embedded ? 15 : 19} class={['shrink-0 transition-colors', focused ? 'text-primary' : 'text-on-surface-variant']} />
	<input
		bind:this={input}
		value={q}
		oninput={(e) => setQ(e.currentTarget.value)}
		onfocus={() => (focused = true)}
		onblur={blurInput}
		onkeydown={onKey}
		type="search"
		role="combobox"
		aria-expanded={open}
		aria-controls={open ? `${listId}-list` : undefined}
		aria-autocomplete="list"
		aria-activedescendant={open && sel >= 0 ? `${listId}-${sel}` : undefined}
		autocomplete="off"
		enterkeyhint="search"
		autocapitalize="off"
		placeholder={embedded ? t('desktop.searchPlaceholder') : t('search.placeholderLong')}
		aria-label={t('search.label')}
		tabindex={tab}
		style="outline: none"
		class={[
			'min-w-0 flex-1 truncate bg-transparent outline-none placeholder:truncate placeholder:text-on-surface-variant/70 [&::-webkit-search-cancel-button]:hidden',
			embedded ? 'text-[13px]' : 'text-body-md md:text-body-lg'
		]}
	/>
	{#if !q && !focused}
		<kbd
			class={[
				'shrink-0 items-center gap-0.5 rounded-md font-mono text-on-surface-variant select-none',
				embedded
					? 'hidden @[165px]:inline-flex border border-outline-variant/70 bg-surface-container-highest/80 px-1.5 py-0.5 text-[10px] font-medium'
					: 'hidden md:@[215px]:inline-flex rounded-full px-2.5 py-0.5 text-xs bg-on-surface/[0.06] border border-on-surface/10 opacity-80'
			]}
		>
			{searchShortcutLabel}
		</kbd>
	{/if}
	{#if q}
		<IconButton label={t('search.clear')} onclick={clear} class={isAndroid ? 'size-11 -mr-2' : embedded ? 'size-6' : 'size-8'}><X size={embedded ? 14 : 18} /></IconButton>
	{/if}
	{#if explore}
		<a
			href="/explore"
			tabindex={tab}
			aria-current={onExplore ? 'page' : undefined}
			class={[
				'state inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full px-3.5 text-label-md font-medium',
				onExplore ? 'bg-primary text-on-primary shadow-sm' : 'border border-on-surface/12 bg-on-surface/[0.04] text-on-surface-variant hover:text-on-surface'
			]}
		>
			<Compass size={16} fill={onExplore ? 'currentColor' : undefined} />
			{t('nav.explore')}
		</a>
	{/if}

	{#if open}
		<!-- mousedown is cancelled so the field keeps focus while a row is clicked. -->
		<div
			bind:this={dropdownEl}
			id="{listId}-list"
			role="listbox"
			aria-label={t('search.suggestions')}
			style={mobileMenuStyle}
			style:max-height={desktopMaxHeight === undefined ? undefined : `${desktopMaxHeight}px`}
			tabindex="-1"
			onmousedown={(e) => e.preventDefault()}
			onkeydown={popupKey}
			onfocusout={(e) => {
				if (e.relatedTarget !== input && !(e.relatedTarget instanceof Node && dropdownEl?.contains(e.relatedTarget))) focused = false;
			}}
			transition:scale={{ start: 0.98, duration: 150, easing: cubicOut }}
			class="max-md:fixed max-md:inset-x-2.5 max-md:top-16 max-md:mt-0 max-md:w-auto max-md:max-w-none max-md:max-h-[calc(100dvh-9rem)] overflow-y-auto overflow-x-hidden md:absolute md:top-full md:left-0 z-50 mt-2 w-[max(100%,26rem)] max-w-[calc(100vw-24px)] overscroll-contain rounded-2xl border border-on-surface/12 bg-surface-container-high/96 dark:bg-[#221c19]/96 p-2 [box-shadow:var(--seaow-shadow-dialog),var(--seaow-glass-inset)] backdrop-blur-2xl will-change-[transform,opacity] origin-top"
		>
			{#if typed}
				{#each results as s, i (s.kind + s.title + s.subtitle)}
					{@const Icon = icons[s.kind]}
					<button
						type="button"
						id="{listId}-{i}"
						role="option"
						aria-selected={sel === i}
						onclick={() => pick(i)}
						onmousemove={() => (sel = i)}
						class={[row, sel === i && 'bg-on-surface/8']}
					>
						<Cover hue={s.hue} mosaic={s.mosaic} src={s.track?.cover} px={40} round={s.kind === 'artist'} class="size-10" />
						<span class="min-w-0 flex-1">
							<span class="block truncate text-body-lg">{@render marked(s.title)}</span>
							{#if s.subtitle}<span class="block truncate text-body-md text-on-surface-variant">{s.subtitle}</span>{/if}
						</span>
						<span class="flex shrink-0 items-center gap-1 text-label-md text-on-surface-variant"><Icon size={16} /> {kindLabel(s.kind)}</span>
					</button>
				{/each}
				{#each queries as text, k (text)}
					{@const i = results.length + k}
					<button
						type="button"
						id="{listId}-{i}"
						role="option"
						aria-selected={sel === i}
						onclick={() => pick(i)}
						onmousemove={() => (sel = i)}
						class={[row, sel === i && 'bg-on-surface/8']}
					>
						<Search size={24} class="shrink-0 text-on-surface-variant" />
						<span class="min-w-0 flex-1 truncate text-body-lg">{@render marked(text)}</span>
					</button>
				{/each}
				<button
					type="button"
					id="{listId}-{total}"
					role="option"
					aria-selected={sel === total}
					onclick={() => pick(total)}
					onmousemove={() => (sel = total)}
					class={[row, 'mt-1 border-t border-outline-variant text-body-lg text-on-surface-variant', sel === total && 'bg-on-surface/8']}
				>
					<Search size={24} class="shrink-0" />
					<span class="truncate">{t('search.seeAll', { q: q.trim() })}</span>
				</button>
			{:else}
				<div class="flex items-center justify-between px-4 pt-2 pb-1">
					<span class="text-title-sm text-primary">{t('search.recent')}</span>
					<button
						type="button"
						tabindex={isAndroid ? -1 : 0}
						onclick={clearRecents}
						class="state -mr-2 rounded-full px-3 py-1.5 text-label-lg text-primary"
					>
						{t('search.clearRecent')}
					</button>
				</div>
				{#each recents as r, i (r)}
					<div class={['group/recent', row, 'py-1', sel === i && 'bg-on-surface/8']}>
						<button
							type="button"
							id="{listId}-{i}"
							role="option"
							aria-selected={sel === i}
							onclick={() => pick(i)}
							onmousemove={() => (sel = i)}
							class="flex min-w-0 flex-1 items-center gap-4 py-1 text-left"
						>
							<Clock size={24} class="shrink-0 text-on-surface-variant" />
							<span class="truncate text-body-lg">{r}</span>
						</button>
						<button
							type="button"
							tabindex={isAndroid ? -1 : 0}
							aria-label={t('search.removeRecent', { q: r })}
							onclick={() => recentSearches.remove(r)}
							class="state grid size-10 shrink-0 place-items-center rounded-full text-on-surface-variant max-md:opacity-75 opacity-0 transition-opacity group-hover/recent:opacity-100 group-focus-within/recent:opacity-100"
						>
							<X size={20} />
						</button>
					</div>
				{/each}
			{/if}
		</div>
	{/if}
</form>
