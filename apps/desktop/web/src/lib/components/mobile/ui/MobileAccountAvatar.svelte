<script lang="ts">
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let {
		size = 36,
		onclick,
		class: klass = ''
	}: {
		size?: 32 | 34 | 36 | 44;
		onclick?: () => void;
		class?: string;
	} = $props();

	let imgFailed = $state(false);
	$effect(() => {
		void auth.avatar;
		imgFailed = false;
	});

	const displayName = $derived(ui.displayName.trim() || auth.name.trim());
	const initial = $derived(displayName ? displayName[0].toUpperCase() : '');
	const ariaLabel = $derived(t('settings.title'));
	const dimClass = $derived(
		size === 44 ? 'size-11' : size === 36 ? 'size-9' : size === 34 ? 'size-[34px]' : 'size-8'
	);
</script>

<button
	type="button"
	onclick={() => (onclick ? onclick() : (ui.settingsOpen = true))}
	aria-label={ariaLabel}
	data-mobile-avatar
	data-mobile-settings-btn
	class={[
		'grid size-11 shrink-0 place-items-center rounded-full outline-none transition-transform duration-150 active:scale-95 focus-visible:ring-2 focus-visible:ring-[var(--mob-accent-crimson)]',
		klass
	]}
>
	<span
		class={[
			'relative grid place-items-center overflow-hidden rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-primary)] ring-1 ring-[var(--mob-border-hairline)]',
			dimClass
		]}
	>
		{#if auth.signedIn && auth.avatar && !imgFailed}
			<img
				src={auth.avatar}
				alt=""
				referrerpolicy="no-referrer"
				draggable="false"
				onerror={() => (imgFailed = true)}
				class="size-full object-cover"
			/>
		{:else if auth.signedIn && initial}
			<span class="text-[13px] font-bold tracking-tight text-[var(--mob-ink-primary)]">
				{initial}
			</span>
		{:else}
			<PhosphorIcon name="plus-bold" size={size === 44 ? 18 : 15} class="text-[var(--mob-ink-secondary)]" />
		{/if}
	</span>
</button>
