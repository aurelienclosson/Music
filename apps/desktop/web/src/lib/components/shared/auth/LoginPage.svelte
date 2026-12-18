<script lang="ts">
	import { LogIn } from '#lib/icons/index.ts';
	import Logo from '#lib/components/shared/ui/Logo.svelte';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';

	function signIn() {
		void auth.login();
	}
</script>

<!-- Frameless Minimalist Login (Penpot 15_login_logs) -->
<div class={['fixed inset-0 z-10 flex select-none bg-surface pointer-events-none', isAndroid ? 'flex-col items-center overflow-y-auto px-6 pt-[max(24px,env(safe-area-inset-top,0px))] pb-[max(24px,env(safe-area-inset-bottom,0px))]' : 'flex-col items-center justify-center p-8']}>
	<!-- Top drag area so the window can be repositioned -->
	<div class="pointer-events-auto absolute inset-x-0 top-0 h-11 shrink-0 z-20" data-tauri-drag-region></div>

	<!-- Subtle top-center ambient crimson glow -->
	<div class="pointer-events-none absolute inset-0 overflow-hidden">
		<div
			class="absolute -top-36 left-1/2 h-[440px] w-[720px] -translate-x-1/2 rounded-full blur-3xl"
			style="background: radial-gradient(closest-side, color-mix(in srgb, var(--accent) 22%, transparent), transparent 76%);"
		></div>
	</div>

	<!-- Frameless Centered Stack -->
	<div
		class="pointer-events-auto relative z-30 flex w-full max-w-[440px] flex-col items-center text-center {isAndroid ? 'my-auto shrink-0' : ''}"
	>
		<div class="mb-6 grid size-[72px] place-items-center rounded-[22px] bg-primary/14 ring-1 ring-primary/25 shadow-[0_14px_34px_-10px_color-mix(in_srgb,var(--accent)_45%,transparent)]">
			<Logo class="size-12 transition-transform duration-200 hover:scale-105" />
		</div>

		<h1 class="text-[32px] leading-tight font-extrabold tracking-[-0.035em] text-on-surface sm:text-[36px]">
			Seaow Music
		</h1>

		<p class="mt-2.5 max-w-sm text-[15px] leading-relaxed text-on-surface-variant">
			{isAndroid ? t('login.description') : t('desktop.login.tagline')}
		</p>

		{#if auth.loginError}
			<p id="login-error" role="alert" class="mt-5 rounded-[14px] border border-error/30 bg-error/10 px-4 py-2.5 text-[13px] font-medium leading-relaxed text-error">
				{t(isAndroid ? 'login.mobileFailed' : 'login.openFailed')}
			</p>
		{/if}

		<button
			type="button"
			onclick={signIn}
			disabled={auth.busy}
			aria-busy={auth.busy ? true : undefined}
			aria-describedby={auth.loginError ? 'login-error' : undefined}
			class={[
				'mt-8 inline-flex h-12 w-full max-w-[300px] items-center justify-center gap-2.5 rounded-full bg-[var(--seaow-play-cta-bg)] px-6 text-[14px] font-bold text-[var(--seaow-play-cta-ink)] shadow-lg transition-[transform,opacity] duration-150 hover:scale-[1.015] active:scale-[0.98] cursor-pointer',
				auth.busy && 'opacity-60'
			]}
		>
			{#if auth.busy}
				<span class="inline-block size-4 animate-spin rounded-full border-2 border-current border-t-transparent"></span>
				<span>{t('login.connecting')}</span>
			{:else}
				<LogIn size={18} class="shrink-0" />
				<span>{t(auth.loginError ? 'common.retry' : 'login.googleSignIn')}</span>
			{/if}
		</button>

		{#if !isAndroid}
			<div class="mt-8 flex flex-wrap items-center justify-center gap-2">
				{#each [t('desktop.login.pillHifi'), t('desktop.login.pillOffline'), t('desktop.login.pillLyrics')] as pill (pill)}
					<span class="inline-flex h-7 items-center rounded-full border border-outline-variant/65 bg-surface-container-low/85 px-3 text-[11.5px] font-medium text-on-surface-variant">
						{pill}
					</span>
				{/each}
			</div>
			<p class="mt-6 text-[11.5px] font-medium text-on-surface-variant/75">
				{t('desktop.login.footer')}
			</p>
		{/if}
	</div>
</div>
