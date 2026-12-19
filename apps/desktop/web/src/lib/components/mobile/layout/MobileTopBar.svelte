<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import MobileAccountAvatar from '#lib/components/mobile/ui/MobileAccountAvatar.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const path = $derived(page.url.pathname);
	const isHome = $derived(path === '/');
	const hidden = $derived(
		path.startsWith('/search') ||
			path.startsWith('/library') ||
			path.startsWith('/songs') ||
			path.startsWith('/downloads') ||
			path.startsWith('/playlist/') ||
			path.startsWith('/artist/') ||
			path.startsWith('/album/')
	);

	let hour = $state(new Date().getHours());
	onMount(() => {
		const timer = setInterval(() => {
			hour = new Date().getHours();
		}, 60_000);
		return () => clearInterval(timer);
	});
	const greeting = $derived(
		hour >= 5 && hour < 12 ? t('home.morning') : hour >= 12 && hour < 18 ? t('home.afternoon') : t('home.evening')
	);
	const who = $derived(ui.displayName.trim() || auth.name.trim());
	const homeLabel = $derived(
		auth.signedIn ? (who ? `${greeting}, ${who}` : greeting) : t('mobile.discover')
	);

	const secondaryTitle = $derived.by(() => {
		if (path === '/explore') return t('nav.explore');
		if (path === '/history') return t('nav.history');
		if (path === '/browse/new') return t('explore.new');
		if (path === '/browse/charts') return t('explore.charts');
		if (path === '/browse/podcasts') return t('search.tab.podcasts');
		if (path.startsWith('/profile/')) return t('kind.profile');
		return '';
	});

	function goBack() {
		if (typeof history !== 'undefined' && history.length > 1) {
			history.back();
		} else {
			void goto('/');
		}
	}
</script>

{#if !ui.mobile || !hidden}
	<header
		data-topbar
		class={[
			'seaow-mobile-flex relative z-40 w-full min-w-0 shrink-0 items-center justify-between gap-2',
			isHome ? 'h-[58px] px-4 pt-1' : 'h-[52px] px-3'
		]}
	>
		{#if isHome}
			<!-- Validated Penpot Screen D01/N01 Accueil: Bold 28px greeting left + circular avatar only on right -->
			<h1 class="min-w-0 flex-1 truncate pb-[0.04em] text-[28px] font-bold leading-[1.24] tracking-[-0.025em] text-[var(--mob-ink-primary)]">
				{homeLabel}
			</h1>
			<div class="flex shrink-0 items-center">
				<MobileAccountAvatar size={36} />
			</div>
		{:else}
			<div class="flex min-w-0 flex-1 items-center gap-1">
				<button
					type="button"
					onclick={goBack}
					aria-label={t('nav.back')}
					class="grid size-11 shrink-0 place-items-center rounded-full text-[var(--mob-ink-primary)] transition-transform active:scale-90 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]"
				>
					<PhosphorIcon name="caret-left-bold" size={20} />
				</button>
				{#if secondaryTitle}
					<span class="truncate py-0.5 text-[17px] font-bold leading-snug tracking-[-0.015em] text-[var(--mob-ink-primary)]">
						{secondaryTitle}
					</span>
				{/if}
			</div>
			<div class="flex shrink-0 items-center">
				<MobileAccountAvatar size={34} />
			</div>
		{/if}
	</header>
{/if}
