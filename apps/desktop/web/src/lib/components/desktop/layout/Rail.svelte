<script lang="ts">
	import { cubicOut } from 'svelte/easing';
	import type { TransitionConfig } from 'svelte/transition';
	import { ListMusic, MicVocal, PictureInPicture2 } from '#lib/icons/index.ts';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import SidePanel from './SidePanel.svelte';
	import { toggleMini } from '#lib/desktop/mini.ts';
	import { sleepTimer } from '#lib/mobile/sleepTimer.svelte.ts';
	import { connect } from '#lib/shared/connect.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inMini, inTauri } from '#lib/shared/settings.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	function panelContent(_node: Element): TransitionConfig {
		const reduced = typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
		return {
			duration: reduced ? 0 : 130,
			easing: cubicOut,
			css: (progress) => `opacity:${progress};transform:translate3d(${(1 - progress) * 5}px,0,0)`
		};
	}

	const hasExternalAudio = $derived(
		connect.activeOutput?.kind === 'bluetooth' ||
			connect.activeOutput?.kind === 'wired' ||
			connect.remoteDevices.some((d) => d.online)
	);

	function toggleDevices() {
		ui.desktopTimerOpen = false;
		ui.desktopDevicesOpen = !ui.desktopDevicesOpen;
	}

	function toggleTimer() {
		ui.desktopDevicesOpen = false;
		ui.desktopTimerOpen = !ui.desktopTimerOpen;
	}

	const railBtn =
		'state relative grid size-9 shrink-0 place-items-center rounded-xl transition-[background-color,color,transform] duration-150 hover:bg-on-surface/[0.07] active:scale-[0.92] disabled:pointer-events-none disabled:opacity-35 cursor-pointer';
</script>

<!-- Seaow Desktop Interactive Action Rail (Penpot N01/D01 & N08/D08):
     52px wide when collapsed with 5 quick actions + Mini-player; expands smoothly to 336px SidePanel for Lyrics / Queue. -->
<aside
	data-desktop-rail
	class="rail seaow-desktop-flex relative shrink-0 flex-col overflow-hidden border-solid border-outline-variant/65 bg-surface-container-low/95 backdrop-blur-2xl [box-shadow:var(--seaow-shadow-floating),var(--seaow-glass-inset)]"
	class:panel-open={ui.panel !== null}
	aria-label={ui.panel === 'lyrics' ? t('player.lyrics') : ui.panel === 'queue' ? t('player.queue') : t('sidebar.label')}
>
	{#key ui.panel}
		{#if ui.panel}
			{@const panel = ui.panel}
			<div class="absolute inset-0 flex min-h-0" inert={ui.panel !== panel} aria-hidden={ui.panel !== panel} transition:panelContent|global>
				<SidePanel {panel} />
			</div>
		{:else}
			<div class="absolute inset-0 flex min-h-0 flex-col items-center justify-between py-4 select-none overflow-hidden" transition:panelContent|global>
				<!-- Top subtle architectural hairline + live playback pulse dot -->
				<div class="flex flex-col items-center gap-2.5 pt-1" aria-hidden="true">
					<div class="h-6 w-px bg-gradient-to-b from-transparent via-outline-variant to-outline-variant/60"></div>
					<span
						class={[
							'size-1.5 rounded-full transition-all duration-200',
							player.playing
								? 'bg-primary shadow-[0_0_8px_var(--accent)] scale-110'
								: 'bg-on-surface-variant/35'
						]}
					></span>
				</div>

				<!-- 5 Quick Action Triggers: Paroles · File d'attente · Appareils · Minuteur · Mode Focus -->
				<div class="flex flex-col items-center gap-2">
					<button
						type="button"
						onclick={() => ui.togglePanel('lyrics')}
						aria-label={t('player.lyrics')}
						title={t('player.lyrics')}
						aria-pressed={ui.panel === 'lyrics'}
						class={[railBtn, 'text-on-surface-variant hover:text-on-surface']}
					>
						<MicVocal size={18} />
					</button>

					<button
						type="button"
						onclick={() => ui.togglePanel('queue')}
						aria-label={t('player.queue')}
						title={t('player.queue')}
						aria-pressed={ui.panel === 'queue'}
						class={[railBtn, 'text-on-surface-variant hover:text-on-surface']}
					>
						<ListMusic size={18} />
					</button>

					<button
						type="button"
						data-desktop-devices-trigger
						onclick={toggleDevices}
						aria-label={t('desktop.rail.devices')}
						title={t('desktop.rail.devices')}
						aria-expanded={ui.desktopDevicesOpen}
						class={[
							railBtn,
							ui.desktopDevicesOpen
								? 'bg-primary/14 text-primary'
								: 'text-on-surface-variant hover:text-on-surface'
						]}
					>
						<PhosphorIcon name="headphones-bold" size={18} />
						{#if hasExternalAudio || ui.desktopDevicesOpen}
							<span aria-hidden="true" class="absolute top-1.5 right-1.5 size-1.5 rounded-full bg-primary"></span>
						{/if}
					</button>

					<button
						type="button"
						data-desktop-timer-trigger
						onclick={toggleTimer}
						aria-label={t('desktop.rail.timer')}
						title={sleepTimer.active ? `${t('desktop.rail.timer')} · ${sleepTimer.formattedRemaining}` : t('desktop.rail.timer')}
						aria-expanded={ui.desktopTimerOpen}
						class={[
							railBtn,
							ui.desktopTimerOpen || sleepTimer.active
								? 'bg-primary/14 text-primary'
								: 'text-on-surface-variant hover:text-on-surface'
						]}
					>
						<PhosphorIcon name="timer-bold" size={18} />
						{#if sleepTimer.active}
							<span aria-hidden="true" class="absolute top-1.5 right-1.5 size-1.5 rounded-full bg-primary"></span>
						{/if}
					</button>

					<button
						type="button"
						onclick={() => ui.openDesktopFocus()}
						disabled={!player.current}
						aria-label={t('desktop.rail.focus')}
						title={t('desktop.rail.focus')}
						aria-pressed={ui.focusMode}
						class={[
							railBtn,
							ui.focusMode
								? 'bg-primary/14 text-primary'
								: 'text-on-surface-variant hover:text-on-surface'
						]}
					>
						<PhosphorIcon name="crosshair-fill" size={18} />
					</button>
				</div>

				<!-- Bottom separator + Mini-player toggle -->
				<div class="flex flex-col items-center gap-2.5 pb-0.5">
					<div class="h-px w-6 bg-outline-variant/65" aria-hidden="true"></div>
					<button
						type="button"
						onclick={() => void toggleMini()}
						disabled={!inTauri || inMini}
						aria-label={t('player.mini')}
						title={t('player.mini')}
						class={[railBtn, 'text-on-surface-variant hover:text-on-surface']}
					>
						<PictureInPicture2 size={17} />
					</button>
				</div>
			</div>
		{/if}
	{/key}
</aside>

<style>
	/* Keeping the shell mounted lets narrow Desktop open from zero without a display jump. */
	.rail {
		width: 0;
		margin-inline-start: calc(-1 * var(--shell-gap, 0.875rem));
		border-width: 0;
		border-radius: 20px;
		opacity: 0;
		transition: width 170ms cubic-bezier(0.2, 0, 0, 1), margin-inline-start 170ms cubic-bezier(0.2, 0, 0, 1), border-radius 170ms cubic-bezier(0.2, 0, 0, 1), opacity 110ms ease-out;
	}

	.rail.panel-open {
		width: 316px;
		margin-inline-start: 0;
		border-width: 1px;
		opacity: 1;
	}

	@media (min-width: 1024px) {
		.rail {
			width: 52px;
			margin-inline-start: 0;
			border-width: 1px;
			border-radius: 20px;
			opacity: 1;
		}

		.rail.panel-open {
			width: 320px;
			border-radius: 20px;
		}
	}

	@media (min-width: 1280px) {
		.rail.panel-open {
			width: 336px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.rail {
			transition: none;
		}
	}
</style>
