<!--
  Desktop Left Sidebar header and unified 6-item navigation list (`Accueil`, `Explorer`,
  `Bibliothèque`, `Titres aimés`, `Hors-ligne`, `Podcasts`).
  Enforces pictogram-only `<Logo />` header (zero `"Seaow"` chrome text), a single aligned `20px`
  icon column across all 6 items, and zero horizontal divider lines.
-->
<script lang="ts" module>
	let likedCountCache = $state<number | null>(null);
</script>

<script lang="ts">
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import { Compass, Heart, House, Library, X } from '#lib/icons/index.ts';
	import MobileStatusIcon from '#lib/components/mobile/ui/MobileStatusIcon.svelte';
	import IconButton from '#lib/components/shared/ui/IconButton.svelte';
	import Logo from '#lib/components/shared/ui/Logo.svelte';
	import { api } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { library } from '#lib/shared/library.svelte.ts';
	import { membership, playlistKey } from '#lib/shared/membership.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { LIBRARY_MIN, LIBRARY_WIDE_MIN, ui } from '#lib/shared/ui.svelte.ts';

	let {
		compact = false,
		drawer = false,
		activePlaylistId = '',
		viewMode = $bindable<'playlists' | 'offline'>('playlists')
	}: {
		compact?: boolean;
		drawer?: boolean;
		activePlaylistId?: string;
		viewMode?: 'playlists' | 'offline';
	} = $props();

	const path = $derived(page.url.pathname);
	const effectiveMode = $derived(compact ? 'playlists' : viewMode);

	let likedEpoch = -1;
	let seenEdit = untrack(() => membership.last?.seq ?? 0);

	$effect(() => {
		const edit = membership.last;
		if (!edit || edit.seq <= seenEdit) return;
		seenEdit = edit.seq;
		if (playlistKey(edit.playlist) === 'LM' && likedCountCache !== null) {
			likedCountCache = Math.max(0, likedCountCache + (edit.add ? 1 : -1));
		}
	});

	$effect(() => {
		const curEpoch = auth.epoch;
		const signedIn = auth.signedIn;
		return untrack(() => {
			if (curEpoch !== likedEpoch) {
				likedEpoch = curEpoch;
				likedCountCache = null;
			}
			if (!signedIn || likedCountCache !== null) return;
			const ctl = new AbortController();
			api
				.page('playlist', 'LM', ctl.signal)
				.then((v) => {
					if (ctl.signal.aborted) return;
					const first = membership.reconcile('LM', v.tracks, 'newest-first');
					membership.seed('LM', first.map((tr) => tr.id));
					likedCountCache = v.count ?? first.length;
				})
				.catch(() => {});
			return () => ctl.abort();
		});
	});

	const likedCount = $derived.by(() => {
		const fromPl = library.playlists.find((p) => playlistKey(p.id) === 'LM')?.count;
		if (typeof fromPl === 'number' && fromPl > 0) return fromPl;
		if (likedCountCache !== null && likedCountCache > 0) return likedCountCache;
		return ui.liked.size > 0 ? ui.liked.size : 0;
	});

	const offlineCount = $derived(offline.tracks.length);
	const offlineActive = $derived(effectiveMode === 'offline');

	const onPodcasts = $derived(
		!offlineActive &&
			(path.startsWith('/browse/podcasts') ||
				path.startsWith('/podcast/') ||
				path.startsWith('/playlist/MPSP')) &&
			!ui.expanded
	);

	const likedActive = $derived(!offlineActive && activePlaylistId === 'LM' && !ui.expanded);

	const primaryNav = $derived([
		{
			href: '/',
			label: t('nav.home'),
			icon: House,
			active: !offlineActive && path === '/' && !ui.expanded
		},
		{
			href: '/explore',
			label: t('nav.explore'),
			icon: Compass,
			active:
				!offlineActive &&
				(path.startsWith('/explore') ||
					(path.startsWith('/browse') && !path.startsWith('/browse/podcasts')) ||
					path.startsWith('/search')) &&
				!ui.expanded
		},
		{
			href: '/library',
			label: t('nav.library'),
			icon: Library,
			active: !offlineActive && path === '/library' && !ui.expanded
		}
	]);

	function handleNavClick(event: MouseEvent) {
		if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
		viewMode = 'playlists';
		ui.setExpanded(false);
		if (drawer) ui.libraryOpen = false;
		ui.closeDesktopPopovers();
	}

	function toggleSidebarCollapse() {
		ui.setLibraryWidth(ui.libraryCompact ? LIBRARY_WIDE_MIN : LIBRARY_MIN);
	}

	const rowBase =
		'group flex h-9 w-full items-center gap-3 rounded-[10px] px-3 text-[13px] tracking-[-0.01em] transition-colors duration-150';
	const rowActive = 'bg-primary/10 font-semibold text-on-surface';
	const rowIdle = 'font-medium text-on-surface-variant hover:bg-on-surface/[0.045] hover:text-on-surface';
</script>

<!-- Top Header: Pictogram Emblem ONLY on Left Axis (`px-4`) + Collapse Toggle Right -->
<div
	data-tauri-drag-region
	class={[
		'flex h-[52px] w-full shrink-0 items-center',
		compact ? 'justify-center px-2' : 'justify-between px-4'
	]}
>
	{#if compact}
		<button
			type="button"
			onclick={toggleSidebarCollapse}
			aria-label={t('sidebar.resize')}
			title={t('sidebar.resize')}
			class="grid size-9 shrink-0 place-items-center rounded-[10px] transition-transform duration-150 hover:bg-on-surface/[0.05] hover:scale-105 active:scale-95 cursor-pointer"
		>
			<Logo class="size-6.5 shrink-0" />
		</button>
	{:else}
		<a
			href="/"
			onclick={handleNavClick}
			aria-label={t('nav.home')}
			class="flex items-center rounded-lg py-1 outline-none transition-transform duration-150 hover:scale-105 active:scale-95"
		>
			<Logo class="size-7 shrink-0" />
		</a>

		<div class="flex shrink-0 items-center gap-1">
			{#if drawer}
				<IconButton label={t('panel.close')} class="size-7.5" onclick={() => (ui.libraryOpen = false)}>
					<X size={16} />
				</IconButton>
			{:else}
				<button
					type="button"
					onclick={toggleSidebarCollapse}
					aria-label={t('sidebar.resize')}
					title={t('sidebar.resize')}
					class="state grid size-7 place-items-center rounded-lg text-on-surface-variant transition-colors hover:bg-on-surface/[0.06] hover:text-on-surface cursor-pointer"
				>
					<svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true">
						<rect x="3.5" y="4.5" width="17" height="15" rx="3" stroke="currentColor" stroke-width="1.8" />
						<path d="M9.25 4.5v15" stroke="currentColor" stroke-width="1.8" />
					</svg>
				</button>
			{/if}
		</div>
	{/if}
</div>

<!-- Unified 6-Item Navigation List (Zero Divider Line, Uniform 20px Icon Column) -->
<nav
	aria-label={t('nav.label')}
	class={[
		'w-full shrink-0',
		compact ? 'flex flex-col items-center gap-1.5 px-2 pt-1.5 pb-2.5' : 'flex flex-col gap-0.5 px-2 pt-1 pb-2.5'
	]}
>
	{#each primaryNav as item (item.href)}
		{@const Icon = item.icon}
		<a
			href={item.href}
			data-sveltekit-preload-code="viewport"
			data-sveltekit-preload-data="hover"
			onclick={handleNavClick}
			title={compact ? item.label : undefined}
			aria-label={compact ? item.label : undefined}
			aria-current={item.active ? 'page' : undefined}
			class={compact
				? [
						'flex size-10 items-center justify-center rounded-[10px] transition-colors duration-150',
						item.active
							? 'bg-primary/12 text-primary'
							: 'text-on-surface-variant hover:bg-on-surface/[0.06] hover:text-on-surface'
					]
				: [rowBase, item.active ? rowActive : rowIdle]}
		>
			{#if compact}
				<Icon size={18} />
			{:else}
				<span
					class={[
						'grid size-5 shrink-0 place-items-center transition-colors duration-150',
						item.active ? 'text-primary' : 'text-on-surface-variant group-hover:text-on-surface'
					]}
				>
					<Icon size={18} />
				</span>
				<span class="min-w-0 flex-1 truncate">{item.label}</span>
			{/if}
		</a>
	{/each}

	{#if compact}
		<a
			href="/playlist/LM"
			data-sveltekit-preload-data="hover"
			onclick={handleNavClick}
			title={t('library.liked')}
			aria-label={t('library.liked')}
			aria-current={likedActive ? 'page' : undefined}
			class={[
				'flex size-10 items-center justify-center rounded-[10px] transition-colors duration-150',
				likedActive
					? 'bg-primary/12 text-primary'
					: 'text-primary/85 hover:bg-on-surface/[0.06] hover:text-primary'
			]}
		>
			<Heart size={18} fill="currentColor" />
		</a>
		<a
			href="/browse/podcasts"
			data-sveltekit-preload-data="hover"
			onclick={handleNavClick}
			title={t('search.tab.podcasts')}
			aria-label={t('search.tab.podcasts')}
			aria-current={onPodcasts ? 'page' : undefined}
			class={[
				'flex size-10 items-center justify-center rounded-[10px] transition-colors duration-150',
				onPodcasts
					? 'bg-primary/12 text-primary'
					: 'text-on-surface-variant hover:bg-on-surface/[0.06] hover:text-on-surface'
			]}
		>
			<svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
				<circle cx="12" cy="11" r="2.1" fill="currentColor" />
				<path d="M8.4 14.6a5.1 5.1 0 1 1 7.2 0" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
				<path d="M5.6 17.4a9.05 9.05 0 1 1 12.8 0" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
				<path d="M12 15.5V21" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
			</svg>
		</a>
	{:else}
		<a
			href="/playlist/LM"
			data-sveltekit-preload-data="hover"
			onclick={handleNavClick}
			aria-current={likedActive ? 'page' : undefined}
			class={[rowBase, likedActive ? rowActive : rowIdle]}
		>
			<span class="grid size-5 shrink-0 place-items-center text-primary">
				<Heart size={18} fill="currentColor" />
			</span>
			<span class="min-w-0 flex-1 truncate">{t('library.liked')}</span>
			{#if likedCount > 0}
				<span class="shrink-0 text-[11.5px] font-medium tabular-nums text-on-surface-variant/80">
					{likedCount}
				</span>
			{/if}
		</a>

		<button
			type="button"
			onclick={() => {
				viewMode = viewMode === 'offline' ? 'playlists' : 'offline';
			}}
			aria-pressed={offlineActive}
			class={[rowBase, 'text-left cursor-pointer', offlineActive ? rowActive : rowIdle]}
		>
			<span class="grid size-5 shrink-0 place-items-center">
				<MobileStatusIcon kind="download-done" size={18} />
			</span>
			<span class="min-w-0 flex-1 truncate">{t('desktop.sidebar.offline')}</span>
			{#if offlineCount > 0}
				<span class="shrink-0 text-[11.5px] font-medium tabular-nums text-on-surface-variant/80">
					{offlineCount}
				</span>
			{/if}
		</button>

		<a
			href="/browse/podcasts"
			data-sveltekit-preload-data="hover"
			onclick={handleNavClick}
			aria-current={onPodcasts ? 'page' : undefined}
			class={[rowBase, onPodcasts ? rowActive : rowIdle]}
		>
			<span
				class={[
					'grid size-5 shrink-0 place-items-center transition-colors duration-150',
					onPodcasts ? 'text-primary' : 'text-on-surface-variant group-hover:text-on-surface'
				]}
			>
				<svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
					<circle cx="12" cy="11" r="2.1" fill="currentColor" />
					<path d="M8.4 14.6a5.1 5.1 0 1 1 7.2 0" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
					<path d="M5.6 17.4a9.05 9.05 0 1 1 12.8 0" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
					<path d="M12 15.5V21" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
				</svg>
			</span>
			<span class="min-w-0 flex-1 truncate">{t('search.tab.podcasts')}</span>
		</a>
	{/if}
</nav>
