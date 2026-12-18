<script lang="ts">
	import { page } from '$app/state';
	import AccountMenu from '#lib/components/shared/auth/AccountMenu.svelte';
	import SearchField from '#lib/components/shared/ui/SearchField.svelte';
	import TogetherButton from '#lib/components/shared/ui/TogetherButton.svelte';
	import { Compass, House, Library, Settings } from '#lib/icons/index.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const path = $derived(page.url.pathname);

	const navLinks = $derived([
		{ href: '/', label: t('nav.home'), icon: House, on: path === '/' && !ui.expanded },
		{
			href: '/explore',
			label: t('nav.explore'),
			icon: Compass,
			on: (path.startsWith('/explore') || path.startsWith('/browse') || path.startsWith('/search')) && !ui.expanded
		},
		{
			href: '/library',
			label: t('nav.library'),
			icon: Library,
			on: (path.startsWith('/library') || path.startsWith('/playlist/')) && !ui.expanded
		}
	]);
</script>

<!-- Desktop TopBar Capsule (validated Penpot N01/D01):
     Single centered 44px frosted pill uniting Avatar · Accueil/Explorer/Bibliothèque · Always-visible SearchField (Ctrl K) · Listen Together · Settings -->
<header
	data-topbar
	data-tauri-drag-region
	class="@container seaow-desktop-flex relative z-50 w-full min-w-0 shrink-0 items-center justify-center pt-0.5 pb-1"
>
	<div
		data-top-nav
		data-topbar-row
		class="relative z-20 inline-flex h-[44px] max-w-full min-w-0 items-center gap-1 rounded-full border border-outline-variant/75 bg-surface-container/92 px-1.5 backdrop-blur-2xl [box-shadow:var(--seaow-shadow-floating),var(--seaow-glass-inset)]"
	>
		<!-- Account Avatar -->
		<AccountMenu compact align="left" side="down" />

		<!-- 3 Sober Navigation Tabs (neutral frosted active pill + crisp 4px crimson dot) -->
		<nav
			aria-label={t('nav.label')}
			class="flex min-w-0 items-center gap-0.5"
		>
			{#each navLinks as item (item.href)}
				{@const Icon = item.icon}
				<a
					href={item.href}
					data-sveltekit-preload-code="viewport"
					data-sveltekit-preload-data="hover"
					onclick={(event) => {
						if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
						ui.setExpanded(false);
						ui.libraryOpen = false;
						ui.closeDesktopPopovers();
					}}
					title={item.label}
					aria-label={item.label}
					aria-current={item.on ? 'page' : undefined}
					class={[
						'relative inline-flex h-[34px] shrink-0 items-center justify-center gap-1.5 rounded-full px-3 text-[13px] whitespace-nowrap transition-[background-color,color,transform] duration-200 ease-[cubic-bezier(0.22,1,0.36,1)] active:scale-[0.96]',
						item.on
							? 'bg-surface-container-highest text-on-surface font-semibold'
							: 'text-on-surface-variant font-medium hover:bg-on-surface/[0.05] hover:text-on-surface'
					]}
				>
					<Icon size={15} fill={item.on ? 'currentColor' : 'none'} />
					<span class={item.on ? 'hidden @[520px]:inline' : 'hidden @[680px]:inline'}>{item.label}</span>
					{#if item.on}
						<span aria-hidden="true" class="pointer-events-none absolute bottom-[3px] left-1/2 size-1 -translate-x-1/2 rounded-full bg-primary"></span>
					{/if}
				</a>
			{/each}
		</nav>

		<span aria-hidden="true" class="mx-1 h-5 w-px shrink-0 bg-outline-variant/75"></span>

		<!-- Always-visible inline Search Field (Ctrl K) -->
		<SearchField
			embedded
			class="w-[148px] @[640px]:w-[186px] @[820px]:w-[228px] @[1000px]:w-[258px] transition-[width] duration-200"
		/>

		<span aria-hidden="true" class="mx-1 h-5 w-px shrink-0 bg-outline-variant/75"></span>

		<!-- Listen Together -->
		<TogetherButton compact />

		<!-- Settings -->
		<button
			type="button"
			onclick={() => {
				ui.closeDesktopPopovers();
				ui.settingsOpen = true;
			}}
			aria-label={t('settings.title')}
			title={t('settings.title')}
			class="state grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant transition-[transform,color,background-color] duration-200 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.05] hover:bg-on-surface/[0.07] hover:text-on-surface active:scale-[0.94] cursor-pointer"
		>
			<Settings size={16} />
		</button>
	</div>
</header>
