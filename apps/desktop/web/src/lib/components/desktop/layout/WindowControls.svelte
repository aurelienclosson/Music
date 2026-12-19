<!--
  Borderless Desktop window controls (`- □ ×`) and 7-edge resize hit zones (`fixed top-0 right-3`, `124px` right reserve).
  Vertically aligned to the 52px Desktop TopBar, SidePanel header, and Expanded Sanctuary Player header.
-->
<script lang="ts">
	import { onMount } from 'svelte';
	import { Copy, Minus, Square, X } from '#lib/icons/index.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { appWindow } from '#lib/desktop/window.ts';

	let maximized = $state(false);

	onMount(() => {
		let disposed = false;
		let off = () => {};
		const sync = async () => {
			const value = await appWindow.isMaximized();
			if (!disposed) maximized = value;
		};
		void sync();
		void appWindow.onResized(sync).then((u) => {
			if (disposed) u();
			else off = u;
		});
		return () => {
			disposed = true;
			off();
		};
	});

	const btn =
		'state grid h-8 w-9 place-items-center rounded-lg text-on-surface-variant transition-colors hover:bg-on-surface/[0.08] hover:text-on-surface cursor-pointer';
</script>

{#if appWindow.available}
	<div class="hidden md:block">
		{#if !maximized}
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="fixed inset-x-2 top-0 z-[70] h-1 cursor-n-resize" onmousedown={() => appWindow.startResizeDragging('North')}></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="fixed inset-x-2 bottom-0 z-[70] h-1 cursor-s-resize" onmousedown={() => appWindow.startResizeDragging('South')}></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="fixed inset-y-2 left-0 z-[70] w-1 cursor-w-resize" onmousedown={() => appWindow.startResizeDragging('West')}></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="fixed top-12 bottom-2 right-0 z-[70] w-1 cursor-e-resize" onmousedown={() => appWindow.startResizeDragging('East')}></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="fixed top-0 left-0 z-[71] size-2 cursor-nw-resize" onmousedown={() => appWindow.startResizeDragging('NorthWest')}></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="fixed bottom-0 left-0 z-[71] size-2 cursor-sw-resize" onmousedown={() => appWindow.startResizeDragging('SouthWest')}></div>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="fixed bottom-0 right-0 z-[71] size-2 cursor-se-resize" onmousedown={() => appWindow.startResizeDragging('SouthEast')}></div>
		{/if}
		<div class="fixed top-0 right-3 z-[60] flex h-[52px] items-center gap-0.5">
			<button type="button" class={btn} aria-label={t('window.minimize')} title={t('window.minimize')} onclick={() => appWindow.minimize()}>
				<Minus size={16} />
			</button>
			<button
				type="button"
				class={btn}
				aria-label={maximized ? t('window.restore') : t('window.maximize')}
				title={maximized ? t('window.restore') : t('window.maximize')}
				onclick={() => appWindow.toggleMaximize()}
			>
				{#if maximized}<Copy size={13} class="-scale-x-100" />{:else}<Square size={13} />{/if}
			</button>
			<button
				type="button"
				class="{btn} hover:bg-error! hover:text-on-error!"
				aria-label={t('common.close')}
				title={t('common.close')}
				onclick={() => appWindow.close()}
			>
				<X size={16} />
			</button>
		</div>
	</div>
{/if}
