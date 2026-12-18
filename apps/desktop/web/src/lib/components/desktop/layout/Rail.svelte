<!--
  Desktop v3 Side Panel host for inline Lyrics (`Paroles`) and Queue (`File d'attente`).
  Stays zero-width when closed so the main editorial canvas breathes cleanly (Penpot N01/D01/N03 v3),
  and expands smoothly to 320–340px when triggered from the Floating Dock Player.
-->
<script lang="ts">
	import { cubicOut } from 'svelte/easing';
	import type { TransitionConfig } from 'svelte/transition';
	import SidePanel from './SidePanel.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	function panelContent(_node: Element): TransitionConfig {
		const reduced =
			typeof window !== 'undefined' &&
			window.matchMedia('(prefers-reduced-motion: reduce)').matches;
		return {
			duration: reduced ? 0 : 150,
			easing: cubicOut,
			css: (progress) =>
				`opacity:${progress};transform:translate3d(${(1 - progress) * 8}px,0,0)`
		};
	}
</script>

<aside
	data-desktop-rail
	class="rail seaow-desktop-flex relative shrink-0 flex-col overflow-hidden border-l border-[var(--seaow-v3-sidebar-border)] bg-[var(--seaow-v3-sidebar-bg)]"
	class:panel-open={ui.panel !== null}
	aria-hidden={ui.panel === null}
	aria-label={ui.panel === 'lyrics' ? t('player.lyrics') : ui.panel === 'queue' ? t('player.queue') : t('sidebar.label')}
>
	{#key ui.panel}
		{#if ui.panel}
			{@const panel = ui.panel}
			<div
				class="absolute inset-0 flex min-h-0"
				inert={ui.panel !== panel}
				aria-hidden={ui.panel !== panel}
				transition:panelContent|global
			>
				<SidePanel {panel} />
			</div>
		{/if}
	{/key}
</aside>

<style>
	.rail {
		width: 0;
		border-left-width: 0;
		opacity: 0;
		pointer-events: none;
		transition:
			width 200ms cubic-bezier(0.22, 1, 0.36, 1),
			opacity 140ms ease-out;
	}

	.rail.panel-open {
		width: 320px;
		border-left-width: 1px;
		opacity: 1;
		pointer-events: auto;
	}

	@media (min-width: 1280px) {
		.rail.panel-open {
			width: 340px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.rail {
			transition: none;
		}
	}
</style>
