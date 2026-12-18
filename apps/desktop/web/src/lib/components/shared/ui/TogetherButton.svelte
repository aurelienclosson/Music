<script lang="ts">
	import { onDestroy, tick } from 'svelte';
	import { Check, Copy, LogOut, Users, X } from '#lib/icons/index.ts';
	import { fly } from 'svelte/transition';
	import Avatar from '#lib/components/shared/auth/Avatar.svelte';
	import IconButton from './IconButton.svelte';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { together } from '#lib/shared/together.svelte.ts';
	import { parseInvite } from '#lib/shared/together.ts';
	import { isAndroid } from '#lib/shared/settings.ts';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { fitMobileMenu, visibleViewport } from '#lib/mobile/viewport.ts';

	// Listening together, from the top bar: start a session and invite people to it in one move (the
	// invitation goes to the clipboard), join with an invitation, see who is there, leave.
	let { compact = false, class: klass = '' }: { compact?: boolean; class?: string } = $props();

	let open = $state(false);
	let root = $state<HTMLElement>();
	let triggerButton = $state<HTMLButtonElement>();
	let panel = $state<HTMLElement>();
	let mobileStyle = $state<string | undefined>();
	let dialogOwner = $state<string | undefined>();
	let code = $state('');
	let invalid = $state(false);
	let busy = $state(false);

	const live = $derived(together.active);
	const count = $derived(together.members.length + 1);
	const dialogId = $props.id();
	const inputId = `${dialogId}-invitation`;
	const problem = $derived(
		invalid || together.problem === 'invite'
			? t('together.invalid')
			: together.problem === 'full'
				? t('together.full')
				: together.problem === 'server'
					? t('together.unreachable')
					: ''
	);

	function close(restoreFocus = true) {
		open = false;
		panel?.setAttribute('inert', '');
		if (restoreFocus) triggerButton?.focus({ preventScroll: true });
	}

	function toggle() {
		if (open) close();
		else {
			panel?.removeAttribute('inert');
			open = true;
		}
	}

	function portal(node: HTMLElement) {
		document.body.appendChild(node);
		return { destroy: () => node.remove() };
	}

	$effect(() => {
		if (open && isAndroid) return registerMobileOverlay(() => close());
	});

	$effect(() => {
		if (!open || !root || !panel) {
			mobileStyle = undefined;
			return;
		}
		const anchor = root;
		const dialog = panel;
		let frame = 0;
		const place = () => {
			dialogOwner = anchor.closest('[data-dialog-id]')?.getAttribute('data-dialog-id') ?? undefined;
			const position = fitMobileMenu(anchor.getBoundingClientRect(), 340, dialog.scrollHeight, visibleViewport());
			mobileStyle = `position: fixed; left: ${position.left}px; right: auto; top: ${position.top}px; bottom: auto; width: ${position.width}px; max-height: ${position.maxHeight}px; margin: 0; overflow-y: auto; overscroll-behavior: contain;`;
			cancelAnimationFrame(frame);
			frame = requestAnimationFrame(() => {
				const active = document.activeElement;
				if (active instanceof HTMLElement && dialog.contains(active) && active.matches('input')) {
					active.scrollIntoView({ block: 'nearest', inline: 'nearest' });
				}
			});
		};
		place();
		const content = new MutationObserver(place);
		content.observe(dialog, { childList: true, subtree: true, characterData: true });
		const onScroll = (event: Event) => {
			if (!(event.target instanceof Node) || !dialog.contains(event.target)) place();
		};
		window.addEventListener('scroll', onScroll, true);
		window.addEventListener('resize', place);
		window.visualViewport?.addEventListener('resize', place);
		window.visualViewport?.addEventListener('scroll', place);
		return () => {
			cancelAnimationFrame(frame);
			content.disconnect();
			window.removeEventListener('scroll', onScroll, true);
			window.removeEventListener('resize', place);
			window.visualViewport?.removeEventListener('resize', place);
			window.visualViewport?.removeEventListener('scroll', place);
		};
	});

	$effect(() => {
		if (!open) return;
		let disposed = false;
		void tick().then(() => {
			if (!disposed && open && !isAndroid) panel?.focus({ preventScroll: true });
		});
		return () => { disposed = true; };
	});
	onDestroy(() => {
		if (panel?.contains(document.activeElement)) triggerButton?.focus({ preventScroll: true });
	});

	function outside(e: Event) {
		const target = e.target;
		if (open && target instanceof Node && !root?.contains(target) && !panel?.contains(target)) close(false);
	}

	function onKey(e: KeyboardEvent) {
		if (!open || e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.isComposing) return;
		const target = e.target;
		if (!(target instanceof Node) || (!root?.contains(target) && !panel?.contains(target))) return;
		if (e.key === 'Escape') {
			e.preventDefault();
			e.stopImmediatePropagation();
			close();
			return;
		}
		if (e.key !== 'Tab' || !panel?.contains(document.activeElement)) return;
		const controls = [...panel.querySelectorAll<HTMLElement>('button:not([disabled]), input:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])')]
			.filter((item) => !item.closest('[inert]') && item.getClientRects().length > 0);
		const active = document.activeElement;
		// This is a non-modal panel: leave it at either end instead of trapping Tab in a cycle.
		if (!controls.length || (e.shiftKey ? active === controls[0] || active === panel : active === controls.at(-1))) close();
	}

	async function invite() {
		if (busy) return;
		busy = true;
		try {
			await together.start();
			await together.copyInvite();
		} finally {
			busy = false;
		}
	}

	async function join() {
		if (busy || !code.trim()) return;
		invalid = false;
		busy = true;
		try {
			if (await together.join(code)) code = '';
			else invalid = true;
		} finally {
			busy = false;
		}
	}

	function pasted(e: ClipboardEvent) {
		if (busy) {
			e.preventDefault();
			return;
		}
		// An invitation that is pasted (with or without hyphen) joins straight away.
		const text = (e.clipboardData?.getData('text') ?? '').trim();
		const parsed = parseInvite(text);
		if (!parsed) return;
		e.preventDefault();
		// Keep the relay address in complete invitations, including custom-server short codes.
		code = text;
		void join();
	}

	function joinKey(e: KeyboardEvent) {
		if (e.key !== 'Enter' || e.isComposing || e.defaultPrevented || !code.trim()) return;
		e.preventDefault();
		e.stopPropagation();
		void join();
	}
</script>

<svelte:window onpointerdown={outside} onfocusin={outside} onkeydowncapture={onKey} />

<div class={['relative shrink-0', klass]} bind:this={root}>
	<button
		bind:this={triggerButton}
		type="button"
		onclick={toggle}
		aria-label={t('player.together')}
		title={t('player.together')}
		aria-haspopup="dialog"
		aria-expanded={open}
		aria-controls={open ? dialogId : undefined}
		class={[
			'state relative grid shrink-0 place-items-center rounded-full transition-[transform,color,background-color,border-color] duration-200 ease-[cubic-bezier(0.34,1.45,0.64,1)] hover:scale-[1.05] active:scale-[0.94]',
			compact
				? open || live
					? 'size-8 bg-primary/14 text-primary border border-primary/35'
					: 'size-8 bg-transparent text-on-surface-variant hover:bg-on-surface/[0.07] hover:text-on-surface'
				: [
						'size-11 md:size-12 border bg-surface-container-low/78 backdrop-blur-2xl [box-shadow:var(--seaow-shadow-floating),var(--seaow-glass-inset)] hover:bg-surface-container/90',
						open || live
							? 'border-primary/40 text-primary'
							: 'border-on-surface/10 text-on-surface-variant hover:border-on-surface/20 hover:text-on-surface'
					]
		]}
	>
		<Users size={compact ? 16 : 20} fill={live ? 'currentColor' : undefined} />
		{#if live && together.status === 'on' && count > 1}
			<span class="absolute -top-0.5 -right-0.5 grid size-4 place-items-center rounded-full bg-primary text-[9px] font-bold text-on-primary shadow-sm">{count}</span>
		{/if}
	</button>

	{#if open}
		<div
			bind:this={panel}
			id={dialogId}
			role="dialog"
			tabindex="-1"
			data-ui-overlay="together"
			data-dialog-owner={dialogOwner}
			inert={!open}
			use:portal
			style={mobileStyle}
			aria-label={t('player.together')}
			aria-describedby={`${dialogId}-description`}
			aria-busy={busy || undefined}
			transition:fly={{ y: -8, duration: 200 }}
			class="fixed z-[120] w-[348px] max-w-[calc(100vw-24px)] overscroll-contain rounded-[20px] border border-outline-variant/75 bg-surface-container/96 p-5 text-on-surface [box-shadow:var(--seaow-shadow-dialog),var(--seaow-glass-inset)] backdrop-blur-2xl"
		>
			<div class="flex items-center justify-between gap-2">
				<div class="flex min-w-0 items-center gap-2">
					<h2 class="min-w-0 truncate text-[16px] font-bold tracking-[-0.015em]">{t('player.together')}</h2>
					{#if live}
						<span class="inline-flex shrink-0 items-center rounded-full bg-[var(--seaow-color-success-soft)] px-2 py-0.5 text-[11px] font-semibold text-success">
							{together.status === 'on' ? t('mobile.together.liveStatus') : t('together.connecting')}
						</span>
					{/if}
				</div>
				<IconButton label={t('common.close')} class="size-8" onclick={() => close()}><X size={16} /></IconButton>
			</div>

			{#if live}
				<p id={`${dialogId}-description`} role="status" class="sr-only">{together.status === 'on' ? t('together.live') : t('together.connecting')}</p>

				{#if together.invitation}
					<div class="mt-3.5 rounded-2xl border border-outline-variant/65 bg-surface-container-high/80 p-3.5">
						<div class="flex items-center justify-between gap-3">
							<div class="min-w-0 flex-1">
								<p class="text-[10px] font-semibold uppercase tracking-[0.08em] text-on-surface-variant">{t('mobile.together.inviteReady')}</p>
								<p class="mt-1 select-text truncate font-mono text-[15px] font-bold tracking-wide text-on-surface">{together.invitation}</p>
							</div>
							<button
								type="button"
								disabled={busy || !together.invitation}
								onclick={() => void together.copyInvite()}
								class="inline-flex h-8.5 shrink-0 items-center gap-1.5 rounded-full bg-[var(--seaow-play-cta-bg)] px-3.5 text-[12px] font-semibold text-[var(--seaow-play-cta-ink)] transition-transform hover:scale-[1.03] active:scale-[0.96] disabled:opacity-40 cursor-pointer"
							>
								<Copy size={13} />
								<span>{t('mobile.together.copy')}</span>
							</button>
						</div>
					</div>
				{/if}

				<p class="mt-4 text-[10.5px] font-semibold uppercase tracking-[0.08em] text-on-surface-variant">
					{t('mobile.together.liveListeners')} ({count})
				</p>
				<ul class="mt-2 max-h-48 space-y-1.5 overflow-y-auto">
					<li class="flex items-center gap-3 rounded-xl border border-outline-variant/50 bg-surface-container-high/60 px-3 py-2">
						<Avatar letter={(together.name[0] ?? '?').toUpperCase()} src={auth.avatar} class="size-8 text-xs" />
						<div class="min-w-0 flex-1">
							<p class="truncate text-[13px] font-semibold text-on-surface">{together.name}</p>
							<p class="truncate text-[11px] text-on-surface-variant">{t('together.you')}</p>
						</div>
						<span class="size-2 shrink-0 rounded-full bg-success" aria-hidden="true"></span>
					</li>
					{#each together.members as m (m.id)}
						<li class="flex items-center gap-3 rounded-xl border border-outline-variant/50 bg-surface-container-high/60 px-3 py-2">
							<Avatar letter={(m.name[0] ?? '?').toUpperCase()} class="size-8 text-xs" />
							<span class="min-w-0 flex-1 truncate text-[13px] font-semibold text-on-surface">{m.name}</span>
							<span class="size-2 shrink-0 rounded-full bg-success" aria-hidden="true"></span>
						</li>
					{/each}
				</ul>
				{#if together.members.length === 0 && together.status === 'on'}
					<p class="mt-2.5 text-[12px] text-on-surface-variant">{t('together.alone')}</p>
				{/if}

				<button
					type="button"
					disabled={busy}
					onclick={() => together.leave()}
					class="mt-4 flex h-10 w-full items-center justify-center gap-2 rounded-xl border border-primary/25 bg-primary/12 text-[13px] font-semibold text-primary transition-colors hover:bg-primary/20 active:scale-[0.98] disabled:opacity-40 cursor-pointer"
				>
					<LogOut size={15} />
					<span>{t('together.leave')}</span>
				</button>
			{:else}
				<p id={`${dialogId}-description`} class="mt-1.5 text-[13px] leading-relaxed text-on-surface-variant">{t('together.about')}</p>

				<button
					type="button"
					disabled={busy}
					onclick={() => void invite()}
					class="mt-4 flex h-10 w-full items-center justify-center gap-2 rounded-full bg-[var(--seaow-play-cta-bg)] px-4 text-[13px] font-semibold text-[var(--seaow-play-cta-ink)] transition-transform hover:scale-[1.01] active:scale-[0.98] disabled:opacity-40 cursor-pointer"
				>
					<Users size={16} />
					<span>{t('together.invite')}</span>
				</button>

				<div class="mt-4 border-t border-outline-variant/60 pt-4">
					<p class="mb-2.5 text-[11px] font-semibold uppercase tracking-[0.07em] text-on-surface-variant">{t('together.haveCode')}</p>
					<div class="flex items-end gap-2">
						<div class="min-w-0 flex-1" onpastecapture={pasted}>
							<label for={inputId} class="sr-only">{t('together.codePlaceholder')}</label>
							<input
								id={inputId}
								type="text"
								bind:value={code}
								placeholder={t('together.codePlaceholder')}
								autocomplete="off"
								autocapitalize="off"
								spellcheck="false"
								aria-invalid={invalid || together.problem === 'invite'}
								aria-describedby={problem ? `${inputId}-error` : undefined}
								oninput={() => (invalid = false)}
								onkeydown={joinKey}
								class="h-10 w-full rounded-xl border border-outline-variant/75 bg-surface-container-high px-3.5 text-[13px] text-on-surface transition-[border-color,box-shadow] duration-150 placeholder:text-on-surface-variant/60 hover:border-on-surface/25 focus:border-primary focus:ring-2 focus:ring-primary/20 focus:outline-none"
							/>
						</div>
						<IconButton variant="tonal" class={isAndroid ? 'size-11' : 'size-10'} label={t('together.join')} disabled={busy || !code.trim()} onclick={() => void join()}><Check size={18} /></IconButton>
					</div>
					{#if problem}
						<p id={`${inputId}-error`} role="alert" class="mt-2 text-[12px] text-error">{problem}</p>
					{/if}
				</div>
			{/if}
		</div>
	{/if}
</div>
