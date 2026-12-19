<script lang="ts">
	/**
	 * Mobile Account & Sign-In modal (`MobileAccountSheet.svelte`).
	 * Displays the signed-in Google Account `Prénom Nom` (`auth.name`) with account switch & sign-out actions.
	 */
	import { fade, scale } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const displayName = $derived(auth.signedIn ? (auth.name.trim() || t('account.label')) : t('mobile.settings.notConnected'));
	const initials = $derived(displayName.trim().charAt(0).toUpperCase() || '•');

	function close() {
		ui.mobileAccountSheetOpen = false;
	}

	function handleSignIn() {
		close();
		void auth.login();
	}

	function handleSwitchAccount() {
		close();
		void auth.switchAccount();
	}

	function handleSignOut() {
		close();
		void auth.logout();
	}
</script>

{#if ui.mobileAccountSheetOpen}
	<!-- Validated Penpot Screen 16: Compte & Connexion (centered modal over blurred scrim) -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		class="fixed inset-0 z-[85] flex items-center justify-center bg-[var(--mob-scrim-modal)] px-5"
		onclick={(e) => {
			if (e.target === e.currentTarget) close();
		}}
		onkeydown={(e) => {
			if (e.key === 'Escape') {
				e.preventDefault();
				e.stopPropagation();
				close();
			}
		}}
	>
		<div
			transition:scale={{ start: 0.94, duration: 220, easing: cubicOut }}
			role="dialog"
			aria-modal="true"
			aria-label={t('mobile.account.title')}
			data-mobile-sheet="account"
			class="w-full max-w-[360px] rounded-[28px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-modal)] p-5 shadow-2xl"
		>
			<div class="mb-4 flex items-start justify-between gap-3">
				<div>
					<h2 class="text-[20px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('mobile.account.title')}
					</h2>
					<p class="mt-0.5 text-[13px] text-[var(--mob-ink-secondary)]">
						{t('mobile.account.subtitle')}
					</p>
				</div>
				<button
					type="button"
					onclick={close}
					aria-label={t('common.close')}
					class="grid size-9 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-secondary)] active:scale-95"
				>
					<PhosphorIcon name="x-bold" size={15} />
				</button>
			</div>

			{#if auth.signedIn}
				<div class="flex items-center gap-3 rounded-[20px] border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] p-3.5">
					{#if auth.avatar}
						<img src={auth.avatar} alt="" class="size-12 shrink-0 rounded-full object-cover" />
					{:else}
						<div class="grid size-12 shrink-0 place-items-center rounded-full bg-[var(--mob-accent-soft)] text-[18px] font-bold text-[var(--mob-accent-crimson)]">
							{initials}
						</div>
					{/if}
					<div class="min-w-0 flex-1">
						<p class="truncate text-[15px] font-bold text-[var(--mob-ink-primary)]">{displayName}</p>
						<p class="truncate text-[12px] font-medium text-[var(--mob-accent-success)]">
							{t('mobile.settings.connected')}
						</p>
					</div>
					<PhosphorIcon name="check-circle-fill" size={20} class="shrink-0 text-[var(--mob-accent-success)]" />
				</div>

				<div class="mt-3 flex flex-col gap-2">
					<button
						type="button"
						onclick={handleSwitchAccount}
						class="flex min-h-12 w-full items-center justify-center gap-2 rounded-full border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-4 text-[14px] font-semibold text-[var(--mob-ink-primary)] active:scale-[0.98]"
					>
						<PhosphorIcon name="plus-bold" size={16} />
						<span>{t('mobile.account.addAnother')}</span>
					</button>
					<button
						type="button"
						onclick={handleSignOut}
						class="flex min-h-12 w-full items-center justify-center gap-2 rounded-full bg-[var(--mob-accent-soft)] px-4 text-[14px] font-semibold text-[var(--mob-accent-crimson)] active:scale-[0.98]"
					>
						<PhosphorIcon name="sign-out-bold" size={16} />
						<span>{t('account.signOut')}</span>
					</button>
				</div>
			{:else}
				<button
					type="button"
					disabled={auth.busy}
					onclick={handleSignIn}
					class="flex min-h-12 w-full items-center justify-center gap-2 rounded-full bg-[var(--mob-play-cta-bg)] px-4 text-[15px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-[0.98] disabled:opacity-50"
				>
					<PhosphorIcon name="sign-in-bold" size={18} />
					<span>{t('mobile.settings.connectGoogle')}</span>
				</button>
			{/if}
		</div>
	</div>
{/if}
