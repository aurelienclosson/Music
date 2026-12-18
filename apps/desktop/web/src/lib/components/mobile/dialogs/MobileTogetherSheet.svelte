<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import Cover from '#lib/components/shared/cards/Cover.svelte';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { swipeSheet } from '#lib/mobile/gestures.ts';
	import { registerMobileOverlay } from '#lib/mobile/back.ts';
	import { t, tn } from '#lib/shared/i18n.svelte.ts';
	import { menu } from '#lib/shared/menu.svelte.ts';
	import { offline } from '#lib/shared/offline.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { together } from '#lib/shared/together.svelte.ts';
	import { normalizeInviteCode, parseInvite } from '#lib/shared/together.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let code = $state('');
	let badCode = $state(false);
	let busy = $state(false);
	let hostedByMe = $state(false);

	$effect(() => {
		if (!together.active) {
			hostedByMe = false;
		}
	});

	$effect(() => {
		if (!ui.togetherOpen) {
			badCode = false;
			return;
		}
		menu.close();
		return registerMobileOverlay(() => {
			ui.togetherOpen = false;
		});
	});

	const cur = $derived(player.current);
	const curCover = $derived(cur ? (offline.getTrack(cur.id)?.cover ?? cur.cover) : undefined);
	const totalMembers = $derived(together.members.length + 1);
	const shortInviteCode = $derived.by(() => {
		const raw = together.invitation.trim();
		if (!raw) return null;
		const direct = normalizeInviteCode(raw);
		if (direct) return direct;
		return parseInvite(raw)?.code ?? null;
	});

	const errorText = $derived(
		badCode || together.problem === 'invite'
			? t('together.invalid')
			: together.problem === 'full'
				? t('together.full')
				: together.problem === 'server'
					? t('together.unreachable')
					: ''
	);

	async function startSession() {
		if (busy) return;
		busy = true;
		badCode = false;
		try {
			await together.start();
			hostedByMe = together.active;
			if (together.active) {
				await together.copyInvite();
			}
		} finally {
			busy = false;
		}
	}

	async function joinWith(raw: string) {
		const trimmed = raw.trim();
		if (!trimmed || busy) return;
		busy = true;
		badCode = false;
		hostedByMe = false;
		try {
			const ok = await together.join(trimmed);
			if (!ok) {
				badCode = true;
			} else {
				code = '';
			}
		} finally {
			busy = false;
		}
	}

	function submitJoin(e: SubmitEvent) {
		e.preventDefault();
		void joinWith(code);
	}

	function onPaste(e: ClipboardEvent) {
		if (together.active || busy) return;
		const text = e.clipboardData?.getData('text') ?? '';
		if (text && parseInvite(text)) {
			e.preventDefault();
			void joinWith(text);
		}
	}

	function handleKey(e: KeyboardEvent) {
		if (!ui.togetherOpen || e.defaultPrevented || e.key !== 'Escape') return;
		e.preventDefault();
		ui.togetherOpen = false;
	}

	function initialOf(name: string): string {
		const s = name.trim();
		return s ? s[0].toUpperCase() : '?';
	}
</script>

<svelte:window onkeydown={handleKey} />

{#if ui.togetherOpen}
	<div
		role="dialog"
		aria-modal="true"
		aria-label={t('player.together')}
		data-mobile-together-sheet
		onpastecapture={onPaste}
		class="fixed inset-0 z-[85] flex flex-col justify-end"
	>
		<!-- Backdrop -->
		<button
			transition:fade={{ duration: 180 }}
			type="button"
			aria-label={t('common.close')}
			onclick={() => (ui.togetherOpen = false)}
			class="absolute inset-0 bg-[var(--mob-scrim-modal)]"
		></button>

		<!-- Bottom Sheet -->
		<div
			transition:fly={{ y: 340, duration: 260, easing: cubicOut }}
			use:swipeSheet={{ onClose: () => (ui.togetherOpen = false) }}
			class="sheet-scroll relative z-10 max-h-[85dvh] w-full overflow-y-auto rounded-t-[28px] border-t border-[var(--mob-border-hairline)] bg-[var(--mob-bg-canvas)] px-5 pt-3 pb-[max(1.5rem,env(safe-area-inset-bottom,0px))] text-[var(--mob-ink-primary)] [box-shadow:0_-12px_36px_-8px_var(--mob-shadow-soft)]"
		>
			<!-- Drag Handle -->
			<div data-sheet-handle class="mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--mob-ink-muted)]/35" aria-hidden="true"></div>

			<!-- Header -->
			<div class="mb-4 flex items-start justify-between gap-3">
				<div class="min-w-0">
					<h2 class="text-[22px] font-bold tracking-[-0.02em] text-[var(--mob-ink-primary)]">
						{t('player.together')}
					</h2>
					{#if together.active}
						<p class="mt-0.5 text-[13px] font-semibold text-[var(--mob-accent-crimson)]">
							{together.status === 'connecting'
								? t('together.connecting')
								: tn('mobile.together.participants', totalMembers)}
						</p>
					{/if}
				</div>
				<button
					type="button"
					onclick={() => (ui.togetherOpen = false)}
					aria-label={t('common.close')}
					class="grid size-11 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[var(--mob-ink-primary)] active:scale-90"
				>
					<PhosphorIcon name="x-bold" size={18} />
				</button>
			</div>

			{#if together.active}
				<div class="space-y-4">
					<!-- Synced Now Playing Card -->
					{#if cur}
						<div class="flex items-center gap-3 rounded-[16px] bg-[var(--mob-bg-subtle)] p-3">
							<Cover hue={cur.hue} src={curCover} px={96} class="size-12 rounded-[10px]" />
							<div class="min-w-0 flex-1">
								<p class="truncate text-[14px] font-semibold text-[var(--mob-ink-primary)]">{cur.title}</p>
								<p class="truncate text-[12px] text-[var(--mob-ink-secondary)]">{cur.artist}</p>
							</div>
							<span class="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-[var(--mob-accent-soft)] px-2.5 py-1 text-[11px] font-semibold text-[var(--mob-accent-crimson)]">
								<span class="size-1.5 rounded-full bg-[var(--mob-accent-crimson)]"></span>
								{t('mobile.together.liveStatus')}
							</span>
						</div>
					{/if}

					<!-- Live Listeners -->
					<div>
						<h3 class="mb-2 px-1 text-[11px] font-semibold uppercase tracking-[0.06em] text-[var(--mob-ink-muted)]">
							{t('mobile.together.liveListeners')}
						</h3>
						<div class="overflow-hidden rounded-[16px] bg-[var(--mob-bg-subtle)] divide-y divide-[var(--mob-border-hairline)]">
							<div class="flex items-center gap-3 px-3.5 py-2.5">
								<span class="grid size-9 shrink-0 place-items-center rounded-full bg-[var(--mob-accent-soft)] text-[13px] font-bold text-[var(--mob-accent-crimson)]">
									{initialOf(together.name)}
								</span>
								<span class="min-w-0 flex-1 truncate text-[14px] font-semibold text-[var(--mob-ink-primary)]">
									{together.name} ({t('together.you')})
								</span>
								{#if hostedByMe}
									<span class="rounded-full bg-[var(--mob-bg-surface)] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--mob-ink-secondary)]">
										{t('mobile.together.host')}
									</span>
								{/if}
							</div>
							{#each together.members as member (member.id)}
								<div class="flex items-center gap-3 px-3.5 py-2.5">
									<span class="grid size-9 shrink-0 place-items-center rounded-full bg-[var(--mob-bg-surface)] text-[13px] font-bold text-[var(--mob-ink-primary)]">
										{initialOf(member.name)}
									</span>
									<span class="min-w-0 flex-1 truncate text-[14px] font-medium text-[var(--mob-ink-primary)]">
										{member.name}
									</span>
								</div>
							{/each}
						</div>
						{#if together.members.length === 0}
							<p class="mt-2 px-1 text-[12px] text-[var(--mob-ink-secondary)]">
								{t('together.alone')}
							</p>
						{/if}
					</div>

					<!-- Invite Code + Copy -->
					{#if together.invitation}
						<div class="flex items-center justify-between gap-3 rounded-[16px] bg-[var(--mob-bg-subtle)] px-4 py-3">
							<span class="truncate text-[13px] font-semibold tabular-nums text-[var(--mob-ink-primary)]">
								{shortInviteCode
									? t('mobile.together.codeLabel', { code: shortInviteCode })
									: t('mobile.together.inviteReady')}
							</span>
							<button
								type="button"
								onclick={() => void together.copyInvite()}
								class="inline-flex h-11 shrink-0 items-center gap-1.5 rounded-full bg-[var(--mob-play-cta-bg)] px-4 text-[13px] font-semibold text-[var(--mob-play-cta-ink)] active:scale-95"
							>
								<PhosphorIcon name="copy-bold" size={15} />
								{t('mobile.together.copy')}
							</button>
						</div>
					{/if}

					<!-- Leave Session -->
					<button
						type="button"
						onclick={() => together.leave()}
						class="h-12 w-full rounded-full bg-[var(--mob-accent-soft)] text-[14px] font-semibold text-[var(--mob-accent-crimson)] active:scale-[0.98]"
					>
						{t('together.leave')}
					</button>
				</div>
			{:else}
				<div class="space-y-4">
					<p class="text-[14px] leading-relaxed text-[var(--mob-ink-secondary)]">
						{t('together.about')}
					</p>

					<button
						type="button"
						disabled={busy}
						onclick={() => void startSession()}
						class="flex h-12 w-full items-center justify-center gap-2 rounded-full bg-[var(--mob-play-cta-bg)] text-[14px] font-semibold text-[var(--mob-play-cta-ink)] disabled:opacity-50 active:scale-[0.98]"
					>
						<PhosphorIcon name="users-fill" size={18} />
						{t('mobile.together.start')}
					</button>

					<div class="border-t border-[var(--mob-border-hairline)] pt-4">
						<p class="mb-2 text-[13px] font-semibold text-[var(--mob-ink-primary)]">
							{t('together.haveCode')}
						</p>
						<form onsubmit={submitJoin} class="flex gap-2">
							<input
								type="text"
								value={code}
								placeholder={t('together.codePlaceholder')}
								aria-label={t('mobile.together.joinHint')}
								oninput={(e) => {
									code = (e.currentTarget as HTMLInputElement).value;
									badCode = false;
								}}
								class="h-11 min-w-0 flex-1 rounded-full border border-[var(--mob-border-hairline)] bg-[var(--mob-bg-surface)] px-4 text-[14px] text-[var(--mob-ink-primary)] placeholder:text-[var(--mob-ink-muted)] outline-none focus:border-[var(--mob-accent-crimson)]"
							/>
							<button
								type="submit"
								disabled={busy || !code.trim()}
								class="h-11 shrink-0 rounded-full bg-[var(--mob-accent-crimson)] px-5 text-[14px] font-semibold text-white disabled:opacity-40 active:scale-95"
							>
								{t('together.join')}
							</button>
						</form>
						{#if errorText}
							<p class="mt-2 text-[12px] font-medium text-[var(--mob-accent-crimson)]" role="alert">
								{errorText}
							</p>
						{/if}
					</div>
				</div>
			{/if}
		</div>
	</div>
{/if}
