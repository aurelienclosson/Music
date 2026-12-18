/**
 * Muted `<video>` compositor synchronization for Seaow Music video clip playback.
 * Renders video frames via the WebView compositor while audio plays exclusively through
 * libmpv / the WebAudio DSP pipeline so HTML overlays stay composited above video.
 */

let webVideoEl: HTMLVideoElement | null = null;
let webVideoHost: HTMLElement | null = null;
let webVideoActive = false;
let webVideoPlaying = false;
let currentVideoUrl: string | null = null;
let currentVideoPosition = 0;
let lastWebVideoSeekAt = 0;

function ensureWebVideo(): HTMLVideoElement | null {
	if (typeof document === 'undefined') return null;
	if (!webVideoEl) {
		const v = document.createElement('video');
		v.muted = true;
		v.playsInline = true;
		v.preload = 'auto';
		v.crossOrigin = 'anonymous';
		v.className = 'h-full w-full object-contain pointer-events-none select-none rounded-[2px] overflow-hidden';
		v.style.display = 'none';
		v.addEventListener('seeked', () => {
			if (webVideoActive && webVideoPlaying && webVideoHost && v.paused) {
				void v.play().catch(() => {});
			}
		});
		webVideoEl = v;
	}
	if (webVideoHost && webVideoEl.parentElement !== webVideoHost) {
		webVideoHost.appendChild(webVideoEl);
	}
	return webVideoEl;
}

export function mountWebVideo(container: HTMLElement | null): void {
	webVideoHost = container;
	if (!webVideoEl) {
		if (container && webVideoActive) {
			ensureWebVideo();
		}
		return;
	}
	if (container) {
		if (webVideoEl.parentElement !== container) {
			container.appendChild(webVideoEl);
		}
		webVideoEl.style.display = webVideoActive ? 'block' : 'none';
		if (webVideoActive && webVideoPlaying && webVideoEl.readyState >= 1 && !webVideoEl.seeking && webVideoEl.paused && !webVideoEl.ended) {
			void webVideoEl.play().catch(() => {});
		}
	} else if (webVideoEl.parentElement) {
		webVideoEl.parentElement.removeChild(webVideoEl);
	}
}

/**
 * Synchronizes the shared `<video>` element with the desktop/mobile player state.
 */
export function syncWebVideo(
	videoUrl: string | null,
	active: boolean,
	playing: boolean,
	position: number
): void {
	webVideoPlaying = playing;
	currentVideoPosition = Number.isFinite(position) ? Math.max(0, position) : 0;
	if (!active || !videoUrl) {
		if (webVideoActive) {
			stopWebVideo();
		}
		return;
	}
	const v = ensureWebVideo();
	if (!v) return;
	webVideoActive = true;
	v.style.display = webVideoHost ? 'block' : 'none';

	if (currentVideoUrl !== videoUrl) {
		currentVideoUrl = videoUrl;
		v.src = videoUrl;
		v.load();
		const onReady = () => {
			if (currentVideoUrl !== videoUrl) return;
			const targetPos = currentVideoPosition;
			if (targetPos > 0 && Math.abs(v.currentTime - targetPos) > 0.35) {
				try {
					lastWebVideoSeekAt = performance.now();
					v.currentTime = targetPos;
				} catch {}
			}
			if (webVideoPlaying && webVideoHost && v.paused) {
				void v.play().catch(() => {});
			}
		};
		if (v.readyState >= 1) {
			onReady();
		} else {
			v.addEventListener('loadedmetadata', onReady, { once: true });
		}
		return;
	}

	if (
		!v.seeking &&
		v.readyState >= 2 &&
		Number.isFinite(position) &&
		Number.isFinite(v.currentTime)
	) {
		const drift = Math.abs(v.currentTime - position);
		const now = performance.now();
		if (drift > 2.5 || (drift > 0.9 && now - lastWebVideoSeekAt > 1500)) {
			try {
				lastWebVideoSeekAt = now;
				v.currentTime = position;
			} catch {}
		}
	}

	if (playing && webVideoHost) {
		if (v.readyState >= 1 && !v.seeking && v.paused) {
			void v.play().catch(() => {});
		}
	} else if (!v.paused) {
		v.pause();
	}
}

export function stopWebVideo(): void {
	webVideoActive = false;
	webVideoPlaying = false;
	currentVideoUrl = null;
	if (webVideoEl) {
		webVideoEl.style.display = 'none';
		webVideoEl.pause();
		webVideoEl.removeAttribute('src');
		webVideoEl.load();
	}
}

export function pauseWebVideoIfActive(): void {
	if (webVideoActive && webVideoEl && !webVideoEl.paused) {
		webVideoEl.pause();
	}
}

export function playWebVideoIfActive(): void {
	if (webVideoActive && webVideoEl && webVideoEl.paused) {
		void webVideoEl.play().catch(() => {});
	}
}

export function seekWebVideo(target: number): void {
	currentVideoPosition = target;
	if (webVideoActive && webVideoEl) {
		try {
			webVideoEl.currentTime = target;
		} catch {}
	}
}

export function syncActiveWebVideoPosition(playing: boolean, pos: number): void {
	if (webVideoActive && currentVideoUrl) {
		syncWebVideo(currentVideoUrl, true, playing, pos);
	}
}
