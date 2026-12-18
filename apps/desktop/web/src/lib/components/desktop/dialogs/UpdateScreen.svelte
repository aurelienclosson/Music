<script lang="ts">
	import { asset } from '$app/paths';
	import { fade } from 'svelte/transition';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { updater } from '#lib/desktop/updater.svelte.ts';

	const statusText = $derived.by(() => {
		if (updater.stage === 'installing') {
			return t('update.installingTitle');
		}
		if (updater.stage === 'downloading') {
			return updater.downloadPercent > 0
				? `${t('update.downloading')} ${updater.downloadPercent}%`
				: `${t('update.downloading')}…`;
		}
		return t('update.preparing');
	});
</script>

{#if updater.status === 'installing'}
	<div
		transition:fade={{ duration: 220 }}
		class="fixed inset-0 z-[80] flex flex-col items-center justify-center bg-[#050507] text-white select-none"
		role="status"
		aria-live="polite"
	>
		<!-- Window drag bar at top -->
		<div
			class="absolute inset-x-0 top-0 h-9"
			data-tauri-drag-region
		></div>

		<div class="flex flex-col items-center px-6 text-center">
			<!-- Spinning Seaow Music logo -->
			<div class="relative mb-6 flex items-center justify-center">
				<img
					src={asset('logo.png')}
					alt="Seaow Music"
					draggable="false"
					class="size-16 invert animate-[spin_2.8s_linear_infinite]"
				/>
			</div>

			<!-- Status text & progress bar -->
			<p class="text-[12px] font-semibold tracking-[0.06em] text-white/85 uppercase tabular-nums">
				{statusText}
			</p>

			<div class="mt-3 h-1 w-48 overflow-hidden rounded-full bg-white/12">
				{#if updater.stage === 'preparing'}
					<div class="h-full w-1/3 animate-pulse rounded-full bg-white/85"></div>
				{:else}
					<div
						class="h-full rounded-full bg-white/90 transition-[width] duration-200 ease-out"
						style:width="{Math.max(4, updater.downloadPercent)}%"
					></div>
				{/if}
			</div>
		</div>
	</div>
{/if}
