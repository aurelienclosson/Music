<script lang="ts">
	import { untrack } from 'svelte';
	import { fade } from 'svelte/transition';
	import PhosphorIcon from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { createNativeBarcodeDetector, decodeQrFromVideo, type BarcodeDetectorLike } from '#lib/mobile/qrDecode.ts';
	import { connect, extractPairCode } from '#lib/shared/connect.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { toast } from '#lib/shared/toast.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let videoEl = $state<HTMLVideoElement | null>(null);
	let status = $state<'starting' | 'scanning' | 'linking' | 'denied' | 'unavailable'>('starting');
	let torchSupported = $state(false);
	let torchOn = $state(false);
	let retrySeed = $state(0);

	let activeStream: MediaStream | null = null;
	let activeTrack: MediaStreamTrack | null = null;
	let scanTimer: ReturnType<typeof setTimeout> | null = null;
	let offscreenCanvas: HTMLCanvasElement | null = null;
	let nativeDetector: BarcodeDetectorLike | null = null;
	let lastRejectedCode = '';
	let lastRejectedAt = 0;

	function stopCamera() {
		if (scanTimer !== null) {
			clearTimeout(scanTimer);
			scanTimer = null;
		}
		if (activeStream) {
			for (const track of activeStream.getTracks()) {
				try {
					track.stop();
				} catch {}
			}
			activeStream = null;
		}
		activeTrack = null;
		torchSupported = false;
		torchOn = false;
		if (videoEl) {
			try {
				videoEl.pause();
				videoEl.srcObject = null;
			} catch {}
		}
	}

	function close() {
		stopCamera();
		ui.mobileQrScannerOpen = false;
	}

	function switchToManual() {
		stopCamera();
		ui.mobileQrScannerOpen = false;
		ui.mobileLinkedDevicesOpen = true;
	}

	async function toggleTorch() {
		if (!activeTrack || !torchSupported) return;
		const next = !torchOn;
		try {
			await activeTrack.applyConstraints({
				advanced: [{ torch: next } as MediaTrackConstraintSet]
			});
			torchOn = next;
		} catch {
			torchSupported = false;
			torchOn = false;
		}
	}

	async function handleDetectedRaw(raw: string): Promise<boolean> {
		const code = extractPairCode(raw);
		if (!code) return false;
		const now = Date.now();
		if (code === lastRejectedCode && now - lastRejectedAt < 2500) {
			return false;
		}
		status = 'linking';
		stopCamera();
		try {
			navigator.vibrate?.(25);
		} catch {}
		const ok = await connect.claimPairingCode(code);
		if (ok) {
			toast.show(t('mobile.linked.linkedSuccess'));
			ui.mobileQrScannerOpen = false;
			return true;
		}
		lastRejectedCode = code;
		lastRejectedAt = Date.now();
		toast.show(connect.error === 'rate_limited' ? t('mobile.linked.rateLimited') : t('mobile.linked.invalidCode'));
		if (ui.mobileQrScannerOpen) {
			retrySeed += 1;
		}
		return false;
	}

	$effect(() => {
		const open = ui.mobileQrScannerOpen;
		const _seed = retrySeed;
		if (!open) {
			stopCamera();
			return;
		}

		let cancelled = false;
		untrack(() => {
			status = 'starting';
			lastRejectedCode = '';
			lastRejectedAt = 0;
		});

		async function startCamera() {
			if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia) {
				if (!cancelled) status = 'unavailable';
				return;
			}
			try {
				const stream = await navigator.mediaDevices.getUserMedia({
					video: {
						facingMode: { ideal: 'environment' },
						width: { ideal: 1280 },
						height: { ideal: 720 }
					},
					audio: false
				});
				if (cancelled) {
					for (const track of stream.getTracks()) track.stop();
					return;
				}
				activeStream = stream;
				const [track] = stream.getVideoTracks();
				activeTrack = track ?? null;
				try {
					const caps = track?.getCapabilities?.() as { torch?: boolean } | undefined;
					torchSupported = Boolean(caps?.torch);
				} catch {
					torchSupported = false;
				}

				if (videoEl) {
					videoEl.srcObject = stream;
					await videoEl.play().catch(() => {});
				}
				if (cancelled) return;
				status = 'scanning';

				if (!offscreenCanvas && typeof document !== 'undefined') {
					offscreenCanvas = document.createElement('canvas');
				}
				if (!nativeDetector) {
					nativeDetector = createNativeBarcodeDetector();
				}

				const scanLoop = async () => {
					if (cancelled || !ui.mobileQrScannerOpen || status !== 'scanning') return;
					if (videoEl && offscreenCanvas) {
						try {
							const raw = await decodeQrFromVideo(videoEl, offscreenCanvas, nativeDetector);
							if (raw && !cancelled) {
								const paired = await handleDetectedRaw(raw);
								if (paired || status !== 'scanning') return;
							}
						} catch {}
					}
					if (!cancelled && ui.mobileQrScannerOpen && status === 'scanning') {
						scanTimer = setTimeout(() => void scanLoop(), 160);
					}
				};
				scanTimer = setTimeout(() => void scanLoop(), 220);
			} catch (err) {
				if (cancelled) return;
				const name = err instanceof DOMException ? err.name : '';
				if (name === 'NotAllowedError' || name === 'PermissionDeniedError' || name === 'SecurityError') {
					status = 'denied';
				} else {
					status = 'unavailable';
				}
			}
		}

		void startCamera();

		return () => {
			cancelled = true;
			stopCamera();
		};
	});
</script>

{#if ui.mobileQrScannerOpen}
	<!-- Validated Penpot Screen 28 (D28 / N28): Fullscreen QR Scanner Seaow Connect -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		transition:fade={{ duration: 180 }}
		role="dialog"
		tabindex="-1"
		aria-modal="true"
		aria-label={t('mobile.scanner.title')}
		data-mobile-sheet="qr-scanner"
		onkeydown={(e) => {
			if (e.key === 'Escape') {
				e.preventDefault();
				e.stopPropagation();
				close();
			}
		}}
		class="fixed inset-0 z-[92] flex flex-col justify-between overflow-hidden bg-[#06060A] text-white"
	>
		<!-- Live rear camera feed -->
		<video
			bind:this={videoEl}
			playsinline
			muted
			autoplay
			class="pointer-events-none absolute inset-0 size-full object-cover"
		></video>

		<!-- Darkened radial vignette scrim so the center 248x248 viewfinder pops cleanly -->
		<div
			aria-hidden="true"
			class="pointer-events-none absolute inset-0"
			style="background: radial-gradient(circle at 50% 45%, rgba(6,6,10,0.08) 0%, rgba(6,6,10,0.28) 32%, rgba(6,6,10,0.82) 68%, rgba(6,6,10,0.94) 100%);"
		></div>

		<!-- Top Bar: Close · Title · Flash/Torch -->
		<header
			class="relative z-10 flex items-center justify-between px-4 pt-3"
			style:padding-top="calc(env(safe-area-inset-top, 0px) + 14px)"
		>
			<button
				type="button"
				onclick={close}
				aria-label={t('common.close')}
				class="grid size-11 place-items-center rounded-full bg-white/14 text-white backdrop-blur-md transition-transform active:scale-95"
			>
				<PhosphorIcon name="x-bold" size={18} />
			</button>

			<h2 class="text-[16.5px] font-bold tracking-[-0.02em] text-white">
				{t('mobile.scanner.title')}
			</h2>

			<button
				type="button"
				onclick={() => void toggleTorch()}
				disabled={!torchSupported}
				aria-label={t('mobile.scanner.torch')}
				aria-pressed={torchOn}
				class={[
					'grid size-11 place-items-center rounded-full backdrop-blur-md transition-all active:scale-95',
					torchOn
						? 'bg-[#F2B880] text-[#3A1D06]'
						: 'bg-white/14 text-white disabled:opacity-30'
				]}
			>
				<svg viewBox="0 0 24 24" class="size-[18px]" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
					<path d="M13 2L3 14h9l-1 8 10-12h-9l1-8z" />
				</svg>
			</button>
		</header>

		<!-- Center 248x248 Rounded Viewfinder + Espresso Corner Brackets + Guidance -->
		<div class="relative z-10 flex flex-1 flex-col items-center justify-center px-6">
			<div class="relative size-[248px] rounded-[28px] border border-white/16 bg-white/[0.03] shadow-[0_0_0_9999px_rgba(6,6,10,0.48)]">
				{#if status === 'scanning'}
					<!-- Animated Espresso Scan Sweep Beam -->
					<div
						aria-hidden="true"
						class="seaow-scan-beam pointer-events-none absolute inset-x-5 h-[2.5px] rounded-full bg-gradient-to-r from-transparent via-[#F2B880] to-transparent shadow-[0_0_12px_rgba(242,184,128,0.85)]"
					></div>
				{:else if status === 'starting' || status === 'linking'}
					<div class="absolute inset-0 flex flex-col items-center justify-center gap-3 rounded-[28px] bg-[#161210]/78 px-4 text-center backdrop-blur-sm">
						<span class="size-7 animate-spin rounded-full border-2 border-white/25 border-t-[#F2B880]"></span>
						<p class="text-[13px] font-semibold text-white/90">
							{status === 'linking' ? t('mobile.scanner.linking') : t('mobile.scanner.starting')}
						</p>
					</div>
				{:else}
					<div class="absolute inset-0 flex flex-col items-center justify-center gap-3 rounded-[28px] bg-[#0B0B10]/90 px-5 text-center backdrop-blur-md">
						<p class="text-[13px] leading-relaxed font-medium text-white/85">
							{status === 'denied' ? t('mobile.scanner.permissionDenied') : t('mobile.scanner.cameraUnavailable')}
						</p>
						<button
							type="button"
							onclick={() => (retrySeed += 1)}
							class="inline-flex min-h-9 items-center justify-center rounded-full bg-white/15 px-4 text-[12.5px] font-semibold text-white active:scale-95"
						>
							{t('mobile.scanner.retryCamera')}
						</button>
					</div>
				{/if}

				<!-- 4 Espresso Rounded Corner Brackets (always crisp above status overlays) -->
				<svg
					viewBox="0 0 248 248"
					class="pointer-events-none absolute inset-0 z-10 size-full text-[#F2B880]"
					fill="none"
					stroke="currentColor"
					stroke-width="4.5"
					stroke-linecap="round"
					aria-hidden="true"
				>
					<path d="M4 40V26A22 22 0 0 1 26 4h14" />
					<path d="M208 4h14a22 22 0 0 1 22 22v14" />
					<path d="M244 208v14a22 22 0 0 1-22 22h-14" />
					<path d="M40 244H26a22 22 0 0 1-22-22v-14" />
				</svg>
			</div>

			<p class="mt-7 max-w-[290px] text-center text-[14.5px] leading-snug font-medium text-[#F5F5F7]/92">
				{t('mobile.scanner.guide')}
			</p>

			<div class="mt-3.5 inline-flex items-center gap-2 rounded-full bg-white/10 px-3.5 py-1.5 backdrop-blur-md">
				<span class={['size-2 rounded-full', status === 'scanning' ? 'bg-[#7CD69B]' : status === 'linking' ? 'bg-[#F2B880] animate-pulse' : 'bg-white/40']}></span>
				<span class="text-[11.5px] font-medium text-[#D4D4DC]">
					{status === 'linking' ? t('mobile.scanner.linking') : t('mobile.scanner.autoDetect')}
				</span>
			</div>
		</div>

		<!-- Bottom Manual Fallback CTA -->
		<footer
			class="relative z-10 px-7 pt-3"
			style:padding-bottom="calc(env(safe-area-inset-bottom, 0px) + 28px)"
		>
			<button
				type="button"
				onclick={switchToManual}
				class="flex min-h-12 w-full items-center justify-center rounded-full border border-white/18 bg-[var(--mob-bg-modal)]/92 px-5 text-[14.5px] font-semibold text-[var(--mob-ink-primary)] shadow-lg backdrop-blur-xl transition-transform active:scale-[0.98]"
			>
				{t('mobile.scanner.manualFallback')}
			</button>
		</footer>
	</div>
{/if}

<style>
	@keyframes seaow-scan-beam {
		0% {
			top: 18px;
			opacity: 0.45;
		}
		50% {
			top: 224px;
			opacity: 1;
		}
		100% {
			top: 18px;
			opacity: 0.45;
		}
	}

	.seaow-scan-beam {
		animation: seaow-scan-beam 2.4s ease-in-out infinite;
	}

	@media (prefers-reduced-motion: reduce) {
		.seaow-scan-beam {
			top: 122px;
			animation: none;
		}
	}
</style>
