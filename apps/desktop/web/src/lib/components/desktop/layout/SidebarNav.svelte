<!--
  Desktop v3 Left Sidebar Brand Header, Typographic Primary Navigation, and Quick Collections
  (Penpot N01 v3, D01 v3, N03 v3).
  Renders the crimson Seaow mark + collapse toggle, pure typographic primary nav (`Accueil`, `Explorer`,
  `Bibliothèque`) with crimson active dot, and quick collections (`Titres aimés`, `Hors-ligne`, `Podcasts`).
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

	const onPodcasts = $derived(
		(path.startsWith('/browse/podcasts') ||
			path.startsWith('/podcast/') ||
			path.startsWith('/playlist/MPSP')) &&
			!ui.expanded
	);

	const primaryNav = $derived([
		{
			href: '/',
			label: t('nav.home'),
			icon: House,
			active: path === '/' && !ui.expanded
		},
		{
			href: '/explore',
			label: t('nav.explore'),
			icon: Compass,
			active:
				(path.startsWith('/explore') ||
					(path.startsWith('/browse') && !path.startsWith('/browse/podcasts')) ||
					path.startsWith('/search')) &&
				!ui.expanded
		},
		{
			href: '/library',
			label: t('nav.library'),
			icon: Library,
			active: path === '/library' && !ui.expanded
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
</script>

<!-- Top Brand Header: Crimson Seaow mark + Seaow wordmark + Sidebar collapse toggle -->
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
			aria-label={t('sidebar.label')}
			title="Seaow"
			class="group grid size-8 shrink-0 place-items-center rounded-[9px] bg-primary text-white shadow-xs transition-transform duration-150 hover:scale-105 active:scale-95 cursor-pointer"
		>
			<svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true">
				<circle cx="12" cy="12" r="7.25" stroke="currentColor" stroke-width="2.1" />
				<circle cx="12" cy="12" r="2.6" fill="currentColor" />
			</svg>
		</button>
	{:else}
		<a
			href="/"
			onclick={handleNavClick}
			class="flex min-w-0 items-center gap-2.5 rounded-lg py-1 pr-2 outline-none transition-opacity hover:opacity-90"
		>
			<span class="grid size-[26px] shrink-0 place-items-center rounded-[7.5px] bg-primary text-white shadow-xs">
				<svg width="15" height="15" viewBox="0 0 24 24" fill="none" aria-hidden="true">
					<circle cx="12" cy="12" r="7.25" stroke="currentColor" stroke-width="2.15" />
					<circle cx="12" cy="12" r="2.6" fill="currentColor" />
				</svg>
			</span>
			<span class="truncate text-[15.5px] font-bold tracking-[-0.025em] text-on-surface">
				Seaow
			</span>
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

<!-- Primary Navigation: Accueil · Explorer · Bibliothèque (pure typographic alignment + crimson dot) -->
<nav
	aria-label={t('nav.label')}
	class={[
		'w-full shrink-0',
		compact ? 'flex flex-col items-center gap-1.5 px-2 pt-2 pb-2' : 'flex flex-col gap-0.5 px-4 pt-2 pb-2.5'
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
			class={[
				'relative flex items-center rounded-lg transition-colors duration-150',
				compact
					? [
							'size-10 justify-center',
							item.active
								? 'bg-primary/12 text-primary'
								: 'text-on-surface-variant hover:bg-on-surface/[0.06] hover:text-on-surface'
						]
					: [
							'h-[34px] pl-3.5 pr-2 text-[14px] tracking-[-0.01em]',
							item.active
								? 'font-bold text-on-surface'
								: 'font-medium text-on-surface-variant hover:text-on-surface'
						]
			]}
		>
			{#if compact}
				<Icon size={18} />
				{#if item.active}
					<span aria-hidden="true" class="absolute left-1 top-1/2 size-1.5 -translate-y-1/2 rounded-full bg-primary"></span>
				{/if}
			{:else}
				{#if item.active}
					<span aria-hidden="true" class="absolute left-0 top-1/2 size-[6px] -translate-y-1/2 rounded-full bg-primary"></span>
				{/if}
				<span class="truncate">{item.label}</span>
			{/if}
		</a>
	{/each}
</nav>

<!-- Quick Collections: ♥ Titres aimés · ↓✓ Hors-ligne · Podcasts -->
{#if !compact}
	<div class="mx-4 my-1.5 h-px shrink-0 bg-on-surface/[0.055]" aria-hidden="true"></div>

	<div class="flex w-full shrink-0 flex-col gap-0.5 px-3 py-1.5">
		<a
			href="/playlist/LM"
			data-sveltekit-preload-data="hover"
			onclick={handleNavClick}
			aria-current={activePlaylistId === 'LM' && !ui.expanded ? 'page' : undefined}
			class={[
				'flex h-[33px] items-center gap-2.5 rounded-lg px-2 text-[13px] transition-colors',
				activePlaylistId === 'LM' && !ui.expanded
					? 'bg-primary/[0.11] font-semibold text-on-surface'
					: 'font-medium text-on-surface-variant hover:bg-on-surface/[0.045] hover:text-on-surface'
			]}
		>
			<Heart size={15} fill="currentColor" class="shrink-0 text-primary" />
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
			aria-pressed={effectiveMode === 'offline'}
			class={[
				'flex h-[33px] w-full items-center gap-2.5 rounded-lg px-2 text-left text-[13px] transition-colors cursor-pointer',
				effectiveMode === 'offline'
					? 'bg-on-surface/[0.07] font-semibold text-on-surface'
					: 'font-medium text-on-surface-variant hover:bg-on-surface/[0.045] hover:text-on-surface'
			]}
		>
			<MobileStatusIcon kind="download-done" size={15} class="shrink-0" />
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
			class={[
				'flex h-[33px] items-center gap-2.5 rounded-lg px-2 text-[13px] transition-colors',
				onPodcasts
					? 'bg-primary/[0.11] font-semibold text-on-surface'
					: 'font-medium text-on-surface-variant hover:bg-on-surface/[0.045] hover:text-on-surface'
			]}
		>
			<svg width="15" height="15" viewBox="0 0 24 24" fill="none" class="shrink-0 text-on-surface-variant" aria-hidden="true">
				<circle cx="12" cy="11" r="2.1" fill="currentColor" />
				<path d="M8.4 14.6a5.1 5.1 0 1 1 7.2 0" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
				<path d="M5.6 17.4a9.05 9.05 0 1 1 12.8 0" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
				<path d="M12 15.5V21" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
			</svg>
			<span class="min-w-0 flex-1 truncate">{t('search.tab.podcasts')}</span>
		</a>
	</div>

	<div class="mx-4 my-1.5 h-px shrink-0 bg-on-surface/[0.055]" aria-hidden="true"></div>
{:else}
	<div class="my-1.5 h-px w-7 shrink-0 bg-on-surface/[0.08]" aria-hidden="true"></div>
{/if}
