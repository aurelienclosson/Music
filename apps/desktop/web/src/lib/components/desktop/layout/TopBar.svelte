<!--
  Desktop Minimal Floating TopBar.
  Uses a 3-column symmetric CSS Grid (`grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)]`) with zero nested
  double right-padding so `SearchField` sits at the exact mathematical center while right controls
  align pixel-for-pixel with `WindowControls` (`124px` right reserve + `8px` divider spacing = `pr-[132px]`).
-->
<script lang="ts">
	import AccountMenu from '#lib/components/shared/auth/AccountMenu.svelte';
	import SearchField from '#lib/components/shared/ui/SearchField.svelte';
	import TogetherButton from '#lib/components/shared/ui/TogetherButton.svelte';
	import WindowNav from './WindowNav.svelte';
	import { Settings } from '#lib/icons/index.ts';
	import { appWindow } from '#lib/desktop/window.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<header
	data-topbar
	data-tauri-drag-region
	ondblclick={(e) => {
		if (!(e.target as Element | null)?.closest?.('[data-top-nav], button, a, input, form')) {
			appWindow.toggleMaximize();
		}
	}}
	class="@container seaow-desktop-block relative z-40 w-full min-w-0 shrink-0 select-none"
>
	<div
		data-tauri-drag-region
		class="grid h-[52px] w-full min-w-0 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-4"
	>
		<!-- Left: `<` `>` History Navigation -->
		<div data-tauri-drag-region class="flex min-w-0 items-center pl-5">
			<WindowNav />
		</div>

		<!-- Center: Mathematically Centered Pill Search Trigger / Input (`Ctrl K`) -->
		<div data-top-nav class="flex shrink-0 items-center justify-center">
			<SearchField
				embedded
				class="w-[210px] @[640px]:w-[290px] @[880px]:w-[360px] @[1120px]:w-[400px] transition-[width] duration-200"
			/>
		</div>

		<!-- Right: Listen Together · Settings · Avatar · WindowControls Divider (`pr-[132px]`, zero double padding) -->
		<div
			data-tauri-drag-region
			class={[
				'flex min-w-0 items-center justify-end',
				appWindow.available && !ui.panel ? 'pr-[132px]' : 'pr-5'
			]}
		>
			<div data-top-nav class="flex items-center gap-1.5">
				<TogetherButton compact />

				<button
					type="button"
					onclick={() => {
						ui.closeDesktopPopovers();
						ui.settingsOpen = true;
					}}
					aria-label={t('settings.title')}
					title={t('settings.title')}
					class="state grid size-8 shrink-0 place-items-center rounded-full text-on-surface-variant transition-[transform,color,background-color] duration-150 hover:bg-on-surface/[0.07] hover:text-on-surface active:scale-94 cursor-pointer"
				>
					<Settings size={16} />
				</button>

				<AccountMenu compact align="right" side="down" />

				{#if appWindow.available && !ui.panel}
					<span aria-hidden="true" class="ml-1.5 h-3.5 w-px shrink-0 bg-on-surface/12"></span>
				{/if}
			</div>
		</div>
	</div>
</header>
