<!--
  Docked 16:9 mobile portrait clip stage (Penpot D24/N24).
  Renders zero player controls on the video surface—only top-right fullscreen badge and
  bottom-right quality selector micro-pill with listbox popover.
-->
<script lang="ts">
	import { Maximize } from '#lib/icons/index.ts';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { inTauri } from '#lib/shared/settings.ts';

	let {
		dockedStage = $bindable(),
		dockedQualityOpen = $bindable(false),
		mobileClipBadgesVisible = $bindable(true)
	}: {
		dockedStage: HTMLElement | undefined;
		dockedQualityOpen: boolean;
		mobileClipBadgesVisible: boolean;
	} = $props();

	const mobileClipQualities: { id: 'auto' | '1080' | '720' | '480' | '360'; label: string }[] = $derived([
		{ id: 'auto', label: `${t('video.qualityAuto')} (HD)` },
		{ id: '1080', label: '1080p' },
		{ id: '720', label: '720p' },
		{ id: '480', label: '480p' },
		{ id: '360', label: '360p' }
	]);
</script>

<div data-no-swipe class="flex min-h-0 flex-1 items-center justify-center px-5">
	<!-- svelte-ignore a11y_click_events_have_key_events -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		data-mobile-clip-stage
		class="group relative aspect-video w-full rounded-[20px] shadow-2xl"
		role="region"
		aria-label={t('player.video')}
	>
		<div class="relative size-full overflow-hidden rounded-[20px] border border-white/12 bg-black">
			<div
				bind:this={dockedStage}
				onclick={() => {
					if (dockedQualityOpen) {
						dockedQualityOpen = false;
						return;
					}
					mobileClipBadgesVisible = !mobileClipBadgesVisible;
				}}
				ondblclick={() => void player.fullscreenVideo(true)}
				class="relative size-full cursor-pointer bg-black select-none"
			>
				{#if !inTauri}
					<div class="grid size-full place-items-center text-white/75">{t('player.video')}</div>
				{/if}
			</div>

			<!-- Subtle bottom gradient scrim for badge legibility (no player controls) -->
			<div
				aria-hidden="true"
				class={[
					'pointer-events-none absolute inset-x-0 bottom-0 h-[40%] bg-gradient-to-t from-black/55 via-black/15 to-transparent transition-opacity duration-200',
					mobileClipBadgesVisible || dockedQualityOpen ? 'opacity-100' : 'opacity-0'
				]}
			></div>
		</div>

		<!-- Top-right Fullscreen micro-badge (Penpot D24/N24) -->
		<button
			type="button"
			data-mobile-clip-fullscreen
			onclick={(e) => {
				e.stopPropagation();
				dockedQualityOpen = false;
				void player.fullscreenVideo(true);
			}}
			aria-label={t('video.fullscreen')}
			class={[
				'absolute top-1.5 right-1.5 z-20 grid size-11 place-items-center rounded-full transition-opacity duration-200 focus-visible:ring-2 focus-visible:ring-white',
				mobileClipBadgesVisible || dockedQualityOpen ? 'opacity-100' : 'pointer-events-none opacity-0'
			]}
		>
			<span class="grid size-[34px] place-items-center rounded-full border border-white/15 bg-[#0b0b0f]/68 text-white shadow-md backdrop-blur-md">
				<Maximize size={15} />
			</span>
		</button>

		<!-- Bottom-right compact HD / Quality micro-pill (Penpot D24/N24) -->
		<div
			class={[
				'absolute right-1.5 bottom-1.5 z-20 transition-opacity duration-200',
				mobileClipBadgesVisible || dockedQualityOpen ? 'opacity-100' : 'pointer-events-none opacity-0'
			]}
		>
			<button
				type="button"
				data-mobile-clip-quality
				aria-label={t('video.quality')}
				aria-haspopup="listbox"
				aria-expanded={dockedQualityOpen}
				onclick={(e) => {
					e.stopPropagation();
					dockedQualityOpen = !dockedQualityOpen;
				}}
				class="flex min-h-11 min-w-11 items-end justify-end p-2 focus-visible:outline-none"
			>
				<span class="inline-flex h-[24px] min-w-[40px] items-center justify-center rounded-full border border-white/15 bg-[#0b0b0f]/68 px-2.5 text-[10.5px] font-bold tracking-[0.02em] text-white shadow-md backdrop-blur-md">
					{player.videoQuality === 'auto' ? 'HD' : `${player.videoQuality}p`}
				</span>
			</button>

			{#if dockedQualityOpen}
				<div
					role="listbox"
					tabindex="-1"
					aria-label={t('video.quality')}
					onclick={(e) => e.stopPropagation()}
					onkeydown={(e) => {
						if (e.key === 'Escape') {
							e.stopPropagation();
							dockedQualityOpen = false;
						}
					}}
					class="absolute right-2 bottom-11 z-30 min-w-[136px] overflow-hidden rounded-[16px] border border-white/15 bg-[#121218]/94 p-1 text-white shadow-2xl backdrop-blur-xl"
				>
					{#each mobileClipQualities as opt (opt.id)}
						{@const active = player.videoQuality === opt.id}
						<button
							type="button"
							role="option"
							aria-selected={active}
							onclick={() => {
								player.setVideoQuality(opt.id);
								dockedQualityOpen = false;
							}}
							class={[
								'flex h-10 w-full items-center justify-between gap-2 rounded-[11px] px-3 text-left text-[12.5px] transition-colors',
								active ? 'bg-white/14 font-semibold text-white' : 'font-medium text-white/80 active:bg-white/10'
							]}
						>
							<span>{opt.label}</span>
							{#if active}
								<PhosphorIcon name="check-bold" size={13} class="text-[var(--mob-accent-crimson)]" />
							{/if}
						</button>
					{/each}
				</div>
			{/if}
		</div>
	</div>
</div>
