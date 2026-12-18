<script lang="ts">
	import { History, ListMusic, LogIn, LogOut, UserRound } from '#lib/icons/index.ts';
	import Avatar from './Avatar.svelte';
	import Popover from '#lib/components/shared/ui/Popover.svelte';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { openAccountService, type AccountService } from '#lib/desktop/accountServices.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let { align = 'right', side = 'down', compact = false }: { align?: 'left' | 'right'; side?: 'up' | 'down'; compact?: boolean } = $props();

	let open = $state(false);
	let serviceBusy = $state(false);
	let serviceError = $state(false);

	const item =
		'state mx-1 my-0.5 flex w-[calc(100%-8px)] items-center gap-3 min-h-11 px-3.5 py-2 text-left text-label-lg text-on-surface rounded-2xl transition-[transform,background-color] duration-200 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:bg-on-surface/8 focus-visible:bg-primary/12 disabled:opacity-40 disabled:pointer-events-none active:scale-[0.97]';
	const name = $derived((auth.signedIn || auth.switching) && auth.name ? auth.name : t('account.guest'));
	const profileHref = $derived(auth.signedIn && /^UC[A-Za-z0-9_-]{22}$/.test(auth.channelId ?? '') ? `/profile/${encodeURIComponent(auth.channelId!)}` : null);

	function closeForNavigation(close: () => void) {
		close();
		ui.expanded = false;
		ui.libraryOpen = false;
	}

	async function openService(action: AccountService, close: () => void) {
		if (serviceBusy || auth.busy || auth.switching || !auth.signedIn) return;
		serviceBusy = true;
		serviceError = false;
		try {
			await openAccountService(action);
			closeForNavigation(close);
		} catch {
			serviceError = true;
			open = true;
		} finally {
			serviceBusy = false;
		}
	}
</script>

<Popover bind:open {align} {side} label={t('account.label')}>
	{#snippet trigger({ toggle, controls })}
		<button
			type="button"
			onclick={toggle}
			aria-label={auth.switching ? t('account.switching') : t('account.label')}
			title={auth.switching ? t('account.switching') : name}
			aria-haspopup="menu"
			aria-expanded={open}
			aria-controls={open ? controls : undefined}
			aria-busy={auth.busy || auth.switching}
			class={[
				'state relative grid shrink-0 place-items-center rounded-full transition-[transform,border-color,background-color] duration-200 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.05] active:scale-[0.94]',
				compact
					? 'size-8 bg-surface-container-highest/90 border border-outline-variant/60 hover:border-on-surface/25'
					: 'size-11 md:size-12 border border-on-surface/10 bg-surface-container-low/78 backdrop-blur-2xl [box-shadow:var(--seaow-shadow-floating),var(--seaow-glass-inset)] hover:border-on-surface/20 hover:bg-surface-container/90'
			]}
		>
			<Avatar
				letter={name.charAt(0)}
				src={auth.avatar}
				class={`${compact ? 'size-7 text-xs' : 'size-10 md:size-11 text-sm md:text-base'} transition-opacity duration-200 ${auth.switching ? 'opacity-60' : ''}`}
			/>
			{#if auth.switching}
				<span class="pointer-events-none absolute inset-0 grid place-items-center">
					<span class="size-4 animate-spin rounded-full border-2 border-primary border-t-transparent"></span>
				</span>
			{/if}
		</button>
	{/snippet}

	{#snippet children({ close })}
		<div class="flex items-center gap-3 px-3.5 pt-2.5 pb-3">
			<div class="relative shrink-0">
				<Avatar
					letter={name.charAt(0)}
					src={auth.avatar}
					class={`size-10 text-sm transition-opacity duration-200 ${auth.switching ? 'opacity-60' : ''}`}
				/>
				{#if auth.switching}
					<span class="pointer-events-none absolute inset-0 grid place-items-center">
						<span class="size-4 animate-spin rounded-full border-2 border-primary border-t-transparent"></span>
					</span>
				{/if}
			</div>
			<div class="min-w-0 flex-1">
				<p class="truncate text-title-sm font-semibold text-on-surface">{name}</p>
				{#if auth.switching}
					<p class="truncate text-body-sm text-primary animate-pulse">{t('account.switching')}</p>
				{/if}
			</div>
		</div>
		<div role="separator" class="mb-1.5 h-px bg-on-surface/8"></div>
		{#if serviceError}
			<p role="alert" class="mx-3 mb-2 rounded-xl border border-on-surface/10 bg-surface-container-high px-3 py-2 text-body-sm text-on-surface">{t('account.serviceFailed')}</p>
		{/if}
		{#if auth.signedIn}
			{#if profileHref}
				<a
					href={profileHref}
					role="menuitem"
					tabindex="-1"
					class={item}
					aria-disabled={auth.busy || auth.switching || undefined}
					onclick={(event) => {
						if (auth.busy || auth.switching) { event.preventDefault(); return; }
						closeForNavigation(close);
					}}
				>
					<UserRound size={20} class="text-on-surface-variant" />
					<span>{t('account.viewProfile')}</span>
				</a>
			{:else}
				<button type="button" role="menuitem" tabindex="-1" class={item} disabled={auth.busy || auth.switching || serviceBusy} onclick={() => void openService('profile', close)}>
					<UserRound size={20} class="text-on-surface-variant" />
					<span>{t('account.viewProfile')}</span>
				</button>
			{/if}
		{/if}
		<a
			href="/history"
			role="menuitem"
			tabindex="-1"
			class={item}
			onclick={() => closeForNavigation(close)}
		>
			<History size={20} class="text-on-surface-variant" />
			<span>{t('nav.history')}</span>
		</a>
		{#if auth.signedIn}
			<button type="button" role="menuitem" tabindex="-1" class={item} disabled={auth.busy || auth.switching || serviceBusy} onclick={() => void openService('transfer', close)}>
				<ListMusic size={20} class="text-on-surface-variant" />
				<span>{t('account.transferPlaylists')}</span>
			</button>
		{/if}
		{#if auth.signedIn || auth.switching}
			<button
				type="button"
				role="menuitem"
				tabindex="-1"
				class={item}
				disabled={auth.busy || auth.switching}
				onclick={() => {
					close();
					void auth.switchAccount();
				}}
			>
				{#if auth.switching}
					<span class="grid size-5 place-items-center">
						<span class="size-3.5 animate-spin rounded-full border-2 border-on-surface-variant border-t-transparent"></span>
					</span>
					<span>{t('account.switching')}</span>
				{:else}
					<UserRound size={20} class="text-on-surface-variant" />
					<span>{t('account.switchAccount')}</span>
				{/if}
			</button>
			<div role="separator" class="my-1.5 h-px bg-on-surface/8"></div>
			<button
				type="button"
				role="menuitem"
				tabindex="-1"
				class={item}
				disabled={auth.busy || auth.switching}
				onclick={() => {
					close();
					void auth.logout();
				}}
			>
				<LogOut size={20} class="text-on-surface-variant" /> {t('account.signOut')}
			</button>
		{:else}
			<button
				type="button"
				role="menuitem"
				tabindex="-1"
				class={item}
				disabled={auth.busy}
				onclick={() => {
					close();
					void auth.login();
				}}
			>
				{#if auth.busy}
					<span class="grid size-5 place-items-center">
						<span class="size-3.5 animate-spin rounded-full border-2 border-on-surface-variant border-t-transparent"></span>
					</span>
					<span>{t('account.signingIn')}</span>
				{:else}
					<LogIn size={20} class="text-on-surface-variant" />
					<span>{t('account.signIn')}</span>
				{/if}
			</button>
		{/if}
	{/snippet}
</Popover>
